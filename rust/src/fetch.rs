//! Orchestrate per-repository adoption fetch, `tokei` codebase scan, Git health,
//! longitudinal history, and dual Cap'n Proto packed binary + JSON artifact output.

use anyhow::{Context, Result, bail};
use chrono::Utc;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::codebase::{collect_git_health, scan_codebase};
use crate::collectors::{
    collect_antics, collect_conda_forge, collect_cran, collect_crate, collect_github, collect_npm,
    collect_pypi, collect_scholarly, collect_swhid,
};
use crate::config::ProjectConfig;
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, HistoryPoint, PackageMetrics, ProjectMeta, SnapshotTotals, StatsSnapshot,
};
use crate::render::render_project_page;
use crate::sustainability::{collect_sustainability, evaluate_fair4rs};
use crate::svg::{render_codebase_svg, render_field_radar_svg, render_project_svg};
use crate::wire::{decode_snapshot_packed, encode_snapshot_packed};

fn load_previous(json_path: &Path, capnp_path: Option<&Path>) -> StatsSnapshot {
    if let Some(cp) = capnp_path {
        if let Ok(bytes) = fs::read(cp) {
            if let Ok(snap) = decode_snapshot_packed(&bytes) {
                return snap;
            }
        }
    }
    if let Ok(text) = fs::read_to_string(json_path) {
        if let Ok(snap) = serde_json::from_str::<StatsSnapshot>(&text) {
            return snap;
        }
    }
    StatsSnapshot::default()
}

pub fn run_fetch(
    cfg: &ProjectConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<StatsSnapshot> {
    let json_abs = cfg.root_dir.join(&cfg.output.json_path);
    let capnp_abs = cfg.output.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));
    let svg_abs = cfg.root_dir.join(&cfg.output.svg_path);
    let page_abs = cfg.root_dir.join(&cfg.output.page_path);

    let prev = load_previous(&json_abs, capnp_abs.as_deref());
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let today = now.get(..10).unwrap_or(&now).to_string();

    let crates: BTreeMap<String, PackageMetrics> = cfg
        .crates
        .par_iter()
        .map(|name| (name.clone(), collect_crate(name, prev.crates.get(name), &now, fetcher)))
        .collect();
    let pypi: BTreeMap<String, PackageMetrics> = cfg
        .pypi
        .par_iter()
        .map(|pkg| (pkg.clone(), collect_pypi(pkg, prev.pypi.get(pkg), &now, fetcher)))
        .collect();
    let conda_forge: BTreeMap<String, PackageMetrics> = cfg
        .conda_forge
        .par_iter()
        .map(|pkg| {
            (
                pkg.clone(),
                collect_conda_forge(pkg, prev.conda_forge.get(pkg), &now, fetcher),
            )
        })
        .collect();
    let npm: BTreeMap<String, PackageMetrics> = cfg
        .npm
        .par_iter()
        .map(|pkg| (pkg.clone(), collect_npm(pkg, prev.npm.get(pkg), &now, fetcher)))
        .collect();
    let cran: BTreeMap<String, PackageMetrics> = cfg
        .cran
        .par_iter()
        .map(|pkg| (pkg.clone(), collect_cran(pkg, prev.cran.get(pkg), &now, fetcher)))
        .collect();

    let github = if !cfg.repo.is_empty() {
        Some(collect_github(&cfg.repo, prev.github.as_ref(), &now, fetcher))
    } else {
        None
    };

    let scholarly = collect_scholarly(
        &cfg.dois,
        &cfg.zenodo,
        Some(&prev.scholarly),
        &now,
        fetcher,
    );

    let antics = cfg
        .antics
        .as_ref()
        .map(|acfg| collect_antics(acfg, prev.antics.as_ref(), &now, fetcher));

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
    if let (Some(acfg), Some(ant)) = (cfg.antics.as_ref(), antics.as_ref()) {
        if !acfg.share_token.is_empty() {
            statuses.push(ant.status);
        }
    }
    if !statuses.is_empty() && statuses.iter().all(|&s| s == CollectorStatus::Error) {
        bail!("all configured collectors failed with no cached snapshot");
    }

    let crates_downloads: u64 = crates.values().map(|v| v.downloads).sum();
    let pypi_downloads: u64 = pypi.values().map(|v| v.downloads).sum();
    let conda_downloads: u64 = conda_forge.values().map(|v| v.downloads).sum();
    let npm_downloads: u64 = npm.values().map(|v| v.last_month).sum();
    let cran_downloads: u64 = cran.values().map(|v| v.last_month).sum();
    let gh_release_downloads = github.as_ref().map(|g| g.release_downloads).unwrap_or(0);
    let zenodo_downloads = scholarly.zenodo_downloads;

    let dependent_packages: u64 = crates
        .values()
        .chain(pypi.values())
        .chain(conda_forge.values())
        .chain(npm.values())
        .chain(cran.values())
        .map(|p| p.dependent_packages)
        .sum();
    let dependent_repos: u64 = crates
        .values()
        .chain(pypi.values())
        .chain(conda_forge.values())
        .chain(npm.values())
        .chain(cran.values())
        .map(|p| p.dependent_repos)
        .sum();

    let all_downloads = crates_downloads
        + pypi_downloads
        + conda_downloads
        + npm_downloads
        + cran_downloads
        + gh_release_downloads
        + zenodo_downloads;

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

    let codebase = if cfg.codebase.enabled {
        Some(scan_codebase(
            &cfg.root_dir,
            &cfg.codebase.paths,
            &cfg.codebase.exclude,
            &now,
        ))
    } else {
        None
    };

    let mut git_health = if cfg.codebase.git_health {
        collect_git_health(&cfg.root_dir)
    } else {
        None
    };
    if let Some(ref mut gh) = git_health {
        let prev_swhid = prev
            .git_health
            .as_ref()
            .map(|g| g.swhid.as_str())
            .unwrap_or("");
        gh.swhid = collect_swhid(&cfg.repo, prev_swhid, fetcher);
    }

    let sustainability = Some(collect_sustainability(
        &cfg.root_dir,
        &cfg.repo,
        prev.sustainability.as_ref(),
        &now,
        fetcher,
    ));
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

    for p in [&json_abs, &svg_abs, &page_abs] {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
    }

    let json_text = serde_json::to_string_pretty(&stats)? + "\n";
    fs::write(&json_abs, json_text)
        .with_context(|| format!("writing {}", json_abs.display()))?;

    if let Some(ref cp) = capnp_abs {
        if let Some(parent) = cp.parent() {
            fs::create_dir_all(parent)?;
        }
        let packed = encode_snapshot_packed(&stats)?;
        fs::write(cp, packed).with_context(|| format!("writing {}", cp.display()))?;
    }

    fs::write(&svg_abs, render_project_svg(&stats))
        .with_context(|| format!("writing {}", svg_abs.display()))?;

    if let (Some(cb_svg_rel), Some(cb)) = (&cfg.codebase.svg_path, &stats.codebase) {
        let cb_svg_abs = cfg.root_dir.join(cb_svg_rel);
        if let Some(parent) = cb_svg_abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&cb_svg_abs, render_codebase_svg(&cfg.name, cb))
            .with_context(|| format!("writing {}", cb_svg_abs.display()))?;
    }

    if stats.scholarly.citing_fields.len() >= 3 {
        let stem = svg_abs
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("adoption_stats");
        let radar_abs = svg_abs.with_file_name(format!("{stem}_fields.svg"));
        fs::write(
            &radar_abs,
            render_field_radar_svg(&cfg.name, &stats.scholarly.citing_fields),
        )
        .with_context(|| format!("writing {}", radar_abs.display()))?;
    }

    fs::write(&page_abs, render_project_page(cfg, &stats))
        .with_context(|| format!("writing {}", page_abs.display()))?;

    Ok(stats)
}
