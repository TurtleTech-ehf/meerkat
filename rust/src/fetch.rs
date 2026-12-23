//! Orchestrate per-repository adoption fetch, `tokei` codebase scan, Git health,
//! longitudinal history, CHAOSS sustainability, FAIR4RS checks, and atomic dual
//! Cap'n Proto packed binary + JSON artifact output.

use anyhow::{Context, Result, bail};
use chrono::Utc;
use rayon::prelude::*;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::codebase::{collect_git_health, scan_codebase};
use crate::collectors::{
    collect_antics, collect_conda_forge, collect_cran, collect_crate, collect_github, collect_npm,
    collect_pypi, collect_scholarly, collect_swhid,
};
use crate::config::ProjectConfig;
use crate::coverage::{Updated, snapshot_gaps};
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, HistoryPoint, PackageMetrics, ProjectMeta, SnapshotTotals, StatsSnapshot,
    saturating_sum,
};
use crate::render::render_project_page;
use crate::sustainability::{collect_sustainability, evaluate_fair4rs};
use crate::svg::{render_codebase_svg, render_field_radar_svg, render_project_svg};
use crate::wire::{decode_snapshot_packed, encode_snapshot_packed};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Atomically write `bytes` to `path` via a synced sibling temporary file + `fs::rename`,
/// preventing partial or torn snapshot artifacts if the process or the host is interrupted.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating directory {}", parent.display()))?;
    }
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("artifact");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path =
        path.with_file_name(format!(".{fname}.meerkat-tmp.{}.{seq}", std::process::id()));

    let write_res = (|| -> Result<()> {
        let mut f = fs::File::create(&tmp_path)
            .with_context(|| format!("creating temp file {}", tmp_path.display()))?;
        f.write_all(bytes)
            .with_context(|| format!("writing temp file {}", tmp_path.display()))?;
        f.sync_all()
            .with_context(|| format!("syncing temp file {}", tmp_path.display()))?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e).with_context(|| {
            format!(
                "atomically renaming {} -> {}",
                tmp_path.display(),
                path.display()
            )
        });
    }
    Ok(())
}

/// Read one published copy. A missing file is a first run; a file that is there but
/// cannot be used is named, because the next write replaces it.
fn read_copy<T>(path: &Path, decode: impl FnOnce(&[u8]) -> Result<T>) -> Option<T> {
    let copy = match fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        read => read
            .map_err(anyhow::Error::from)
            .and_then(|bytes| decode(&bytes)),
    };
    copy.inspect_err(|e| eprintln!("[warn] ignoring {}: {e:#}", path.display()))
        .ok()
}

/// Read the JSON and Cap'n Proto copies of one published document, newest first.
///
/// JSON is written first, so an interrupted run or a copy that is no longer committed
/// leaves the two apart. Equal stamps keep JSON in front.
pub(crate) fn read_copies<T: DeserializeOwned>(
    json_path: &Path,
    capnp_path: Option<&Path>,
    decode_capnp: fn(&[u8]) -> Result<T>,
    updated_utc: fn(&T) -> &str,
) -> (Option<T>, Option<T>) {
    let json: Option<T> = read_copy(json_path, |bytes| Ok(serde_json::from_slice(bytes)?));
    let capnp = capnp_path.and_then(|path| read_copy(path, decode_capnp));
    match (json, capnp) {
        (Some(json), Some(capnp)) if updated_utc(&capnp) > updated_utc(&json) => {
            (Some(capnp), Some(json))
        }
        (None, capnp) => (capnp, None),
        copies => copies,
    }
}

/// The newest published snapshot with the history of both copies, so that a day only
/// the older one recorded is not dropped by the next write.
fn load_previous(json_path: &Path, capnp_path: Option<&Path>) -> StatsSnapshot {
    let (newest, older) = read_copies(json_path, capnp_path, decode_snapshot_packed, |snap| {
        snap.updated_utc.as_str()
    });
    let mut prev = newest.unwrap_or_default();
    if let Some(older) = older {
        let by_date: BTreeMap<String, HistoryPoint> = older
            .history
            .into_iter()
            .chain(prev.history)
            .map(|point| (point.date.clone(), point))
            .collect();
        prev.history = by_date.into_values().collect();
    }
    prev
}

pub fn run_fetch(
    cfg: &ProjectConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<StatsSnapshot> {
    Ok(update_stats(cfg, fetcher, now_utc)?.document)
}

/// Write the files of a project anew and name what did not answer for them.
pub fn update_stats(
    cfg: &ProjectConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<Updated<StatsSnapshot>> {
    let json_abs = cfg.root_dir.join(&cfg.output.json_path);
    let capnp_abs = cfg.output.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));
    let svg_abs = cfg.root_dir.join(&cfg.output.svg_path);
    let page_abs = cfg.root_dir.join(&cfg.output.page_path);

    let prev = load_previous(&json_abs, capnp_abs.as_deref());
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let today = now.get(..10).unwrap_or(&now).to_string();

    // Overlap all network registry/scholarly/sustainability collectors with local
    // CPU/disk analytics (`tokei` codebase scan + single-pass `git_health`).
    let (
        ((crates, pypi, conda_forge, npm, cran), (github, scholarly, antics)),
        ((codebase, mut git_health), (swhid, sustainability)),
    ) = rayon::join(
        || {
            rayon::join(
                || {
                    let ((crates, pypi), (conda_forge, (npm, cran))) = rayon::join(
                        || {
                            rayon::join(
                                || -> BTreeMap<String, PackageMetrics> {
                                    cfg.crates
                                        .par_iter()
                                        .map(|name| {
                                            (
                                                name.clone(),
                                                collect_crate(
                                                    name,
                                                    prev.crates.get(name),
                                                    &now,
                                                    fetcher,
                                                ),
                                            )
                                        })
                                        .collect()
                                },
                                || -> BTreeMap<String, PackageMetrics> {
                                    cfg.pypi
                                        .par_iter()
                                        .map(|pkg| {
                                            (
                                                pkg.clone(),
                                                collect_pypi(
                                                    pkg,
                                                    prev.pypi.get(pkg),
                                                    &now,
                                                    fetcher,
                                                ),
                                            )
                                        })
                                        .collect()
                                },
                            )
                        },
                        || {
                            rayon::join(
                                || -> BTreeMap<String, PackageMetrics> {
                                    cfg.conda_forge
                                        .par_iter()
                                        .map(|pkg| {
                                            (
                                                pkg.clone(),
                                                collect_conda_forge(
                                                    pkg,
                                                    prev.conda_forge.get(pkg),
                                                    &now,
                                                    fetcher,
                                                ),
                                            )
                                        })
                                        .collect()
                                },
                                || {
                                    rayon::join(
                                        || -> BTreeMap<String, PackageMetrics> {
                                            cfg.npm
                                                .par_iter()
                                                .map(|pkg| {
                                                    (
                                                        pkg.clone(),
                                                        collect_npm(
                                                            pkg,
                                                            prev.npm.get(pkg),
                                                            &now,
                                                            fetcher,
                                                        ),
                                                    )
                                                })
                                                .collect()
                                        },
                                        || -> BTreeMap<String, PackageMetrics> {
                                            cfg.cran
                                                .par_iter()
                                                .map(|pkg| {
                                                    (
                                                        pkg.clone(),
                                                        collect_cran(
                                                            pkg,
                                                            prev.cran.get(pkg),
                                                            &now,
                                                            fetcher,
                                                        ),
                                                    )
                                                })
                                                .collect()
                                        },
                                    )
                                },
                            )
                        },
                    );
                    (crates, pypi, conda_forge, npm, cran)
                },
                || {
                    let (github, (scholarly, antics)) = rayon::join(
                        || {
                            if !cfg.repo.is_empty() {
                                Some(collect_github(
                                    &cfg.repo,
                                    prev.github.as_ref(),
                                    &now,
                                    fetcher,
                                ))
                            } else {
                                None
                            }
                        },
                        || {
                            rayon::join(
                                || {
                                    collect_scholarly(
                                        &cfg.dois,
                                        &cfg.zenodo,
                                        Some(&prev.scholarly),
                                        &now,
                                        fetcher,
                                    )
                                },
                                || {
                                    cfg.antics.as_ref().map(|acfg| {
                                        collect_antics(acfg, prev.antics.as_ref(), &now, fetcher)
                                    })
                                },
                            )
                        },
                    );
                    (github, scholarly, antics)
                },
            )
        },
        || {
            rayon::join(
                || {
                    rayon::join(
                        || {
                            if cfg.codebase.enabled {
                                Some(scan_codebase(
                                    &cfg.root_dir,
                                    &cfg.codebase.paths,
                                    &cfg.codebase.exclude,
                                    &now,
                                ))
                            } else {
                                None
                            }
                        },
                        || {
                            if cfg.codebase.git_health {
                                collect_git_health(&cfg.root_dir)
                            } else {
                                None
                            }
                        },
                    )
                },
                || {
                    let prev_swhid = prev
                        .git_health
                        .as_ref()
                        .map(|g| g.swhid.as_str())
                        .unwrap_or("");
                    rayon::join(
                        || {
                            if cfg.codebase.git_health {
                                collect_swhid(&cfg.repo, prev_swhid, fetcher)
                            } else {
                                String::new()
                            }
                        },
                        || {
                            Some(collect_sustainability(
                                &cfg.root_dir,
                                &cfg.repo,
                                prev.sustainability.as_ref(),
                                &now,
                                fetcher,
                            ))
                        },
                    )
                },
            )
        },
    );

    if let Some(ref mut gh) = git_health {
        gh.swhid = swhid;
    }

    // Check if every configured external collector failed with no cache
    let mut statuses = Vec::new();
    for map in [&crates, &pypi, &conda_forge, &npm, &cran] {
        statuses.extend(map.values().map(|v| v.status));
    }
    if let Some(ref gh) = github {
        statuses.push(gh.status);
    }
    if !cfg.dois.is_empty() || !cfg.zenodo.is_empty() {
        statuses.push(scholarly.status);
    }
    if let (Some(acfg), Some(ant)) = (cfg.antics.as_ref(), antics.as_ref())
        && !acfg.share_token.is_empty()
    {
        statuses.push(ant.status);
    }
    if !statuses.is_empty() && statuses.iter().all(|&s| s == CollectorStatus::Error) {
        bail!("all configured collectors failed with no cached snapshot");
    }

    let crates_downloads = saturating_sum(crates.values().map(|v| v.downloads));
    let pypi_downloads = saturating_sum(pypi.values().map(|v| v.downloads));
    let conda_downloads = saturating_sum(conda_forge.values().map(|v| v.downloads));
    let npm_downloads = saturating_sum(npm.values().map(|v| v.last_month));
    let cran_downloads = saturating_sum(cran.values().map(|v| v.last_month));
    let gh_release_downloads = github.as_ref().map(|g| g.release_downloads).unwrap_or(0);
    let zenodo_downloads = scholarly.zenodo_downloads;

    let registries = [&crates, &pypi, &conda_forge, &npm, &cran];
    let packages = || registries.into_iter().flat_map(|map| map.values());
    let dependent_packages = saturating_sum(packages().map(|p| p.dependent_packages));
    let dependent_repos = saturating_sum(packages().map(|p| p.dependent_repos));

    let all_downloads = saturating_sum([
        crates_downloads,
        pypi_downloads,
        conda_downloads,
        npm_downloads,
        cran_downloads,
        gh_release_downloads,
        zenodo_downloads,
    ]);

    let mut history: Vec<HistoryPoint> = prev
        .history
        .into_iter()
        .filter(|h| h.date != today)
        .collect();
    history.push(HistoryPoint {
        date: today,
        all_downloads,
        crates_downloads,
        pypi_downloads,
        conda_forge_downloads: conda_downloads,
        github_releases: gh_release_downloads,
        github_stars: github.as_ref().map(|g| g.stars).unwrap_or(0),
        citations: scholarly.total_citations,
        antics_visitor_days: antics.as_ref().map(|a| a.visitor_days).unwrap_or(0),
        antics_pageviews: antics.as_ref().map(|a| a.pageviews).unwrap_or(0),
    });
    if history.len() > cfg.output.history_limit {
        let drop_n = history.len() - cfg.output.history_limit;
        history.drain(0..drop_n);
    }

    let fairness = Some(evaluate_fair4rs(
        &cfg.root_dir,
        Some(cfg),
        git_health.as_ref(),
        &now,
    ));

    let stats = StatsSnapshot {
        schema_version: 2,
        updated_utc: now,
        project: ProjectMeta {
            name: cfg.name.clone(),
            slug: cfg.slug.clone(),
            docs_url: cfg.docs_url.clone(),
            repo: cfg.repo.clone(),
        },
        crates,
        pypi,
        conda_forge,
        npm,
        cran,
        github,
        scholarly: scholarly.clone(),
        antics,
        ecosystems: cfg.ecosystems.clone(),
        totals: SnapshotTotals {
            all_downloads,
            crates_downloads,
            pypi_downloads,
            conda_forge_downloads: conda_downloads,
            npm_downloads,
            cran_downloads,
            github_release_downloads: gh_release_downloads,
            zenodo_downloads,
            citations: scholarly.total_citations,
            dependent_packages,
            dependent_repos,
        },
        history,
        codebase,
        git_health,
        sustainability,
        fairness,
    };

    let json_text = serde_json::to_string_pretty(&stats)? + "\n";
    atomic_write(&json_abs, json_text.as_bytes())?;

    if let Some(ref cp) = capnp_abs {
        let packed = encode_snapshot_packed(&stats)?;
        atomic_write(cp, &packed)?;
    }

    atomic_write(&svg_abs, render_project_svg(&stats).as_bytes())?;

    if let (Some(cb_svg_rel), Some(cb)) = (&cfg.codebase.svg_path, &stats.codebase) {
        let cb_svg_abs = cfg.root_dir.join(cb_svg_rel);
        atomic_write(&cb_svg_abs, render_codebase_svg(&cfg.name, cb).as_bytes())?;
    }

    if stats.scholarly.citing_fields.len() >= 3 {
        let stem = svg_abs
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("adoption_stats");
        let radar_abs = svg_abs.with_file_name(format!("{stem}_fields.svg"));
        atomic_write(
            &radar_abs,
            render_field_radar_svg(&cfg.name, &stats.scholarly.citing_fields).as_bytes(),
        )?;
    }

    atomic_write(&page_abs, render_project_page(cfg, &stats).as_bytes())?;

    let gaps = snapshot_gaps(cfg, &stats);
    Ok(Updated {
        document: stats,
        gaps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn snapshot(name: &str, updated_utc: &str, history: &[(&str, u64)]) -> StatsSnapshot {
        StatsSnapshot {
            updated_utc: updated_utc.into(),
            project: ProjectMeta {
                name: name.into(),
                ..Default::default()
            },
            history: history
                .iter()
                .map(|&(date, all_downloads)| HistoryPoint {
                    date: date.into(),
                    all_downloads,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_newer_copy_wins_and_keeps_the_history_of_both() {
        let dir = TempDir::new().unwrap();
        let json_path = dir.path().join("stats.json");
        let capnp_path = dir.path().join("stats.capnp.bin");
        let write = |json: &StatsSnapshot, capnp: &StatsSnapshot| {
            fs::write(&json_path, serde_json::to_vec(json).unwrap()).unwrap();
            fs::write(&capnp_path, encode_snapshot_packed(capnp).unwrap()).unwrap();
        };
        let load = || {
            let snap = load_previous(&json_path, Some(&capnp_path));
            let history: Vec<(String, u64)> = snap
                .history
                .into_iter()
                .map(|point| (point.date, point.all_downloads))
                .collect();
            (snap.project.name, history)
        };
        let day = |date: &str, all_downloads: u64| (date.to_string(), all_downloads);

        let newer = snapshot(
            "newer",
            "2026-12-15T06:00:00Z",
            &[("2026-12-08", 20), ("2026-12-15", 30)],
        );
        let older = snapshot(
            "older",
            "2026-12-08T06:00:00Z",
            &[("2026-12-01", 10), ("2026-12-08", 19)],
        );
        let merged = vec![
            day("2026-12-01", 10),
            day("2026-12-08", 20),
            day("2026-12-15", 30),
        ];
        write(&newer, &older);
        assert_eq!(load(), ("newer".to_string(), merged.clone()));
        write(&older, &newer);
        assert_eq!(load(), ("newer".to_string(), merged));

        write(&newer, &snapshot("tied", &newer.updated_utc, &[]));
        assert_eq!(load().0, "newer");
    }

    #[test]
    fn an_unreadable_copy_leaves_the_other_one_in_use() {
        let dir = TempDir::new().unwrap();
        let json_path = dir.path().join("stats.json");
        let capnp_path = dir.path().join("stats.capnp.bin");
        assert_eq!(
            load_previous(&json_path, Some(&capnp_path)),
            StatsSnapshot::default()
        );

        let kept = snapshot("kept", "2026-12-15T06:00:00Z", &[("2026-12-15", 30)]);
        fs::write(&json_path, "{\"history\": [").unwrap();
        fs::write(&capnp_path, encode_snapshot_packed(&kept).unwrap()).unwrap();
        assert_eq!(load_previous(&json_path, Some(&capnp_path)), kept);
    }

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temporary_behind() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("out/stats.json");
        atomic_write(&path, b"first, longer content").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read_dir(dir.path().join("out")).unwrap().count(), 1);
    }
}
