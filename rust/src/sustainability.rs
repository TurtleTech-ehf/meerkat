//! CHAOSS sustainability & viability metrics (T3) and automated FAIR-IMPACT
//! FRSM v1.0 / FAIR4RS readiness checklist (T4).
//!
//! References:
//! - CHAOSS Practitioner Guide: Research Software Impact (2026)
//! - CHAOSS OSS Viability Model: Contributor Absence Factor (Bus Factor) & Libyears
//! - Cox et al., "Measuring Dependency Freshness in Software Systems" (ICSE 2015)
//! - FAIR-IMPACT Metrics for Automated FAIR Software Assessment (FRSM v1.0)
//! - OpenSSF Scorecard API (`https://api.securityscorecards.dev/`)

use chrono::{DateTime, Utc};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::config::ProjectConfig;
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, FairCheckItem, FairnessReport, GitHealthMetrics, SustainabilityMetrics,
};

fn git_output(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Compute CHAOSS Contributor Absence Factor (Bus Factor):
/// smallest number of authors accounting for >= 50% of commits.
pub fn compute_bus_factor_from_counts(counts: &[u64]) -> u32 {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return 0;
    }
    let mut sorted = counts.to_vec();
    sorted.sort_by(|a, b| b.cmp(a));
    let mut acc = 0u64;
    let mut n = 0u32;
    for c in sorted {
        acc += c;
        n += 1;
        if acc * 2 >= total {
            break;
        }
    }
    n
}

/// Single-pass parser for `git log --format=%ct\t%ae` computing BOTH trailing
/// 365-day CHAOSS Bus Factor (with full-history fallback) and first-time
/// contributor counts over 90d and 365d.
pub fn parse_git_chaoss_log(all_log: &str, now_ts: i64) -> (u32, u32, u32) {
    let cut_90 = now_ts - 90 * 86_400;
    let cut_365 = now_ts - 365 * 86_400;
    let mut author_365: HashMap<String, u64> = HashMap::new();
    let mut author_all: HashMap<String, u64> = HashMap::new();
    let mut first_seen: HashMap<String, i64> = HashMap::new();

    for line in all_log.lines() {
        let mut parts = line.splitn(2, '\t');
        let Some(ts_str) = parts.next() else { continue };
        let Some(email) = parts.next() else { continue };
        let Ok(ts) = ts_str.trim().parse::<i64>() else { continue };
        let key = email.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        *author_all.entry(key.clone()).or_insert(0) += 1;
        if ts >= cut_365 {
            *author_365.entry(key.clone()).or_insert(0) += 1;
        }
        first_seen
            .entry(key)
            .and_modify(|cur| {
                if ts < *cur {
                    *cur = ts;
                }
            })
            .or_insert(ts);
    }

    let counts: Vec<u64> = if !author_365.is_empty() {
        author_365.values().copied().collect()
    } else {
        author_all.values().copied().collect()
    };
    let bus_factor = compute_bus_factor_from_counts(&counts);
    let new_90 = first_seen
        .values()
        .filter(|&&ts| ts >= cut_90 && ts <= now_ts + 86_400)
        .count() as u32;
    let new_365 = first_seen
        .values()
        .filter(|&&ts| ts >= cut_365 && ts <= now_ts + 86_400)
        .count() as u32;

    (bus_factor, new_90, new_365)
}

fn compute_git_chaoss(root_dir: &Path) -> (u32, u32, u32) {
    let all_log = git_output(root_dir, &["log", "--format=%ct\t%ae"]).unwrap_or_default();
    parse_git_chaoss_log(&all_log, Utc::now().timestamp())
}

/// Extract direct Cargo dependencies with their locked versions from Cargo.toml + Cargo.lock.
fn parse_direct_cargo_deps(root_dir: &Path) -> Vec<(String, String)> {
    let Ok(toml_txt) = fs::read_to_string(root_dir.join("Cargo.toml")) else {
        return Vec::new();
    };
    let Ok(lock_txt) = fs::read_to_string(root_dir.join("Cargo.lock")) else {
        return Vec::new();
    };
    let Ok(manifest) = toml::from_str::<toml::Table>(&toml_txt) else {
        return Vec::new();
    };
    let Ok(lock) = toml::from_str::<toml::Table>(&lock_txt) else {
        return Vec::new();
    };

    let mut direct_names: Vec<String> = Vec::new();
    if let Some(deps) = manifest.get("dependencies").and_then(|v| v.as_table()) {
        for (name, _) in deps {
            direct_names.push(name.clone());
        }
    }
    if direct_names.is_empty() {
        return Vec::new();
    }

    let mut locked_versions: HashMap<String, String> = HashMap::new();
    if let Some(pkgs) = lock.get("package").and_then(|v| v.as_array()) {
        for p in pkgs {
            if let Some(tbl) = p.as_table() {
                let name = tbl.get("name").and_then(|v| v.as_str()).unwrap_or_default();
                let ver = tbl
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if !name.is_empty() && !ver.is_empty() {
                    locked_versions
                        .entry(name.to_string())
                        .or_insert_with(|| ver.to_string());
                }
            }
        }
    }

    direct_names
        .into_iter()
        .filter_map(|n| locked_versions.get(&n).map(|v| (n, v.clone())))
        .collect()
}

/// Compute Libyears (Cox et al., 2015) for direct Cargo dependencies against
/// crates.io / ecosyste.ms timestamps in parallel via rayon. Caps network
/// queries at 16 direct deps to remain fast and polite.
fn compute_libyears(root_dir: &Path, fetcher: &dyn HttpFetcher) -> (f64, u32, u32) {
    let direct = parse_direct_cargo_deps(root_dir);
    if direct.is_empty() {
        return (-1.0, 0, 0);
    }
    let total_deps = direct.len() as u32;

    let sample: Vec<&(String, String)> = direct.iter().take(16).collect();
    let results: Vec<Option<f64>> = sample
        .par_iter()
        .map(|(name, locked_ver)| {
            let url = format!(
                "https://packages.ecosyste.ms/api/v1/registries/crates.io/packages/{name}/versions"
            );
            let val = fetcher.get_json(&url, None)?;
            let arr = val.as_array()?;

            let mut locked_ts: Option<DateTime<Utc>> = None;
            let mut latest_ts: Option<DateTime<Utc>> = None;
            let mut latest_ver = String::new();

            for item in arr {
                let num = item
                    .get("number")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if num.contains('-') && num != locked_ver {
                    continue;
                }
                let pub_str = item
                    .get("published_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let Ok(dt) =
                    DateTime::parse_from_rfc3339(pub_str).map(|d| d.with_timezone(&Utc))
                else {
                    continue;
                };
                if num == locked_ver {
                    locked_ts = Some(dt);
                }
                if latest_ts.map(|cur| dt > cur).unwrap_or(true) {
                    latest_ts = Some(dt);
                    latest_ver = num.to_string();
                }
            }

            let (cur_dt, lat_dt) = (locked_ts?, latest_ts?);
            if lat_dt > cur_dt && latest_ver != *locked_ver {
                let secs = (lat_dt - cur_dt).num_seconds().max(0) as f64;
                Some(secs / (365.25 * 86_400.0))
            } else {
                Some(0.0)
            }
        })
        .collect();

    let mut sum_years = 0.0f64;
    let mut outdated = 0u32;
    let mut any_resolved = false;
    for res in results.into_iter().flatten() {
        any_resolved = true;
        if res > 0.0 {
            outdated += 1;
            sum_years += res;
        }
    }

    if !any_resolved {
        return (-1.0, 0, total_deps);
    }
    let rounded = (sum_years * 100.0).round() / 100.0;
    (rounded, outdated, total_deps)
}

/// Collect CHAOSS sustainability metrics + OpenSSF Scorecard + Libyears
/// concurrently (local git pass overlapped with OpenSSF + Libyears network I/O).
pub fn collect_sustainability(
    root_dir: &Path,
    repo: &str,
    prev: Option<&SustainabilityMetrics>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> SustainabilityMetrics {
    let ((bus_factor, new_90, new_365), (scorecard, (libyears, outdated_deps, total_deps))) =
        rayon::join(
            || compute_git_chaoss(root_dir),
            || {
                rayon::join(
                    || {
                        if repo.is_empty() {
                            return None;
                        }
                        let url = format!(
                            "https://api.securityscorecards.dev/projects/github.com/{repo}"
                        );
                        fetcher.get_json(&url, None)
                    },
                    || compute_libyears(root_dir, fetcher),
                )
            },
        );

    let mut openssf_score = prev.map(|p| p.openssf_score).unwrap_or(-1.0);
    let mut openssf_date = prev.map(|p| p.openssf_date.clone()).unwrap_or_default();
    if let Some(val) = scorecard {
        if let Some(sc) = val.get("score").and_then(|v| v.as_f64()) {
            openssf_score = (sc * 10.0).round() / 10.0;
        }
        if let Some(d) = val.get("date").and_then(|v| v.as_str()) {
            openssf_date = d.to_string();
        }
    }
    let final_libyears = if libyears >= 0.0 {
        libyears
    } else {
        prev.map(|p| p.libyears).unwrap_or(-1.0)
    };
    let final_outdated = if libyears >= 0.0 {
        outdated_deps
    } else {
        prev.map(|p| p.outdated_deps).unwrap_or(0)
    };
    let final_total = if total_deps > 0 {
        total_deps
    } else {
        prev.map(|p| p.total_deps).unwrap_or(0)
    };

    SustainabilityMetrics {
        bus_factor,
        new_contributors_90d: new_90,
        new_contributors_365d: new_365,
        openssf_score,
        openssf_date,
        libyears: final_libyears,
        outdated_deps: final_outdated,
        total_deps: final_total,
        status: CollectorStatus::Ok,
        fetched_at: now.to_string(),
    }
}

/// Evaluate transparent, machine-verifiable FAIR-IMPACT FRSM v1.0 / FAIR4RS
/// readiness checks against a repository root and optional config/git metrics.
pub fn evaluate_fair4rs(
    root_dir: &Path,
    cfg: Option<&ProjectConfig>,
    git_health: Option<&GitHealthMetrics>,
    checked_at: &str,
) -> FairnessReport {
    let mut checks = Vec::new();

    // FRSM-01: Persistent Identifier (DOI or Software Heritage SWHID)
    let has_doi = cfg
        .map(|c| !c.dois.is_empty() || !c.zenodo.is_empty())
        .unwrap_or(false);
    let has_swhid = git_health
        .map(|g| !g.swhid.is_empty())
        .unwrap_or(false);
    let pid_detail = match (has_doi, has_swhid) {
        (true, true) => "DOI + Software Heritage SWHID present".into(),
        (true, false) => "DOI configured in meerkat.toml / citations.toml".into(),
        (false, true) => format!("Software Heritage SWHID ({})", git_health.unwrap().swhid),
        (false, false) => "Add Zenodo/paper DOI or archive in Software Heritage".into(),
    };
    checks.push(FairCheckItem {
        id: "FRSM-01".into(),
        label: "Persistent Identifier (DOI / SWHID)".into(),
        passed: has_doi || has_swhid,
        detail: pid_detail,
    });

    // FRSM-02: Machine-readable citation metadata (CITATION.cff or citations.toml)
    let has_cff = root_dir.join("CITATION.cff").exists();
    let has_ctoml = root_dir.join("citations.toml").exists();
    checks.push(FairCheckItem {
        id: "FRSM-02".into(),
        label: "Citation Metadata (CITATION.cff / citations.toml)".into(),
        passed: has_cff || has_ctoml,
        detail: if has_cff && has_ctoml {
            "Both CITATION.cff and citations.toml present".into()
        } else if has_cff {
            "CITATION.cff present".into()
        } else if has_ctoml {
            "citations.toml present (run `meerkat export-metadata` for CITATION.cff)".into()
        } else {
            "Missing CITATION.cff and citations.toml".into()
        },
    });

    // FRSM-03: Machine-readable software metadata (codemeta.json / Cargo.toml / pyproject.toml)
    let has_codemeta = root_dir.join("codemeta.json").exists();
    let has_pkg_meta = root_dir.join("Cargo.toml").exists()
        || root_dir.join("pyproject.toml").exists()
        || root_dir.join("package.json").exists();
    checks.push(FairCheckItem {
        id: "FRSM-03".into(),
        label: "Software Metadata (codemeta.json / package manifest)".into(),
        passed: has_codemeta || has_pkg_meta,
        detail: if has_codemeta {
            "codemeta.json present".into()
        } else if has_pkg_meta {
            "Package manifest present (add codemeta.json for CodeMeta v3.1 interop)".into()
        } else {
            "Missing codemeta.json and package manifest".into()
        },
    });

    // FRSM-04: Clear open-source SPDX license
    let license = git_health
        .map(|g| g.license.as_str())
        .unwrap_or("");
    let has_license_file = ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"]
        .iter()
        .any(|f| root_dir.join(f).exists());
    let lic_ok = (!license.is_empty() && license != "Custom") || has_license_file;
    checks.push(FairCheckItem {
        id: "FRSM-04".into(),
        label: "Open-Source License (SPDX)".into(),
        passed: lic_ok,
        detail: if !license.is_empty() {
            format!("Detected license: {license}")
        } else if has_license_file {
            "LICENSE file present".into()
        } else {
            "Missing LICENSE file".into()
        },
    });

    // FRSM-05: Human-readable documentation (README + docs/)
    let has_readme = ["README.md", "README.rst", "README.org", "README"]
        .iter()
        .any(|f| root_dir.join(f).exists());
    let has_docs = root_dir.join("docs").is_dir();
    checks.push(FairCheckItem {
        id: "FRSM-05".into(),
        label: "Documentation (README & docs/)".into(),
        passed: has_readme,
        detail: match (has_readme, has_docs) {
            (true, true) => "README and docs/ directory present".into(),
            (true, false) => "README present".into(),
            (false, _) => "Missing README".into(),
        },
    });

    // FRSM-06: Versioned releases (git tags or releases)
    let tag_count = git_health.map(|g| g.tag_count).unwrap_or(0);
    checks.push(FairCheckItem {
        id: "FRSM-06".into(),
        label: "Versioned Releases (Git tags)".into(),
        passed: tag_count > 0,
        detail: if tag_count > 0 {
            format!("{tag_count} version tag(s) detected")
        } else {
            "No version tags detected".into()
        },
    });

    // FRSM-07: Automated Testing & Continuous Integration
    let wf_count = git_health.map(|g| g.workflow_count).unwrap_or(0);
    let has_ci = git_health.map(|g| g.has_ci).unwrap_or(false)
        || root_dir.join(".github/workflows").is_dir()
        || root_dir.join(".gitlab-ci.yml").exists();
    checks.push(FairCheckItem {
        id: "FRSM-07".into(),
        label: "Automated Testing / CI".into(),
        passed: has_ci,
        detail: if wf_count > 0 {
            format!("{wf_count} GitHub Actions workflow(s)")
        } else if has_ci {
            "CI configuration detected".into()
        } else {
            "No CI workflows found".into()
        },
    });

    // FRSM-08: Reproducible dependency lockfile / SBOM readiness
    let lockfiles = [
        "Cargo.lock",
        "uv.lock",
        "poetry.lock",
        "pixi.lock",
        "package-lock.json",
        "bun.lock",
        "flake.lock",
        "sbom.json",
    ];
    let found_locks: Vec<&str> = lockfiles
        .iter()
        .copied()
        .filter(|f| root_dir.join(f).exists())
        .collect();
    checks.push(FairCheckItem {
        id: "FRSM-08".into(),
        label: "Reproducible Lockfile / SBOM Readiness".into(),
        passed: !found_locks.is_empty(),
        detail: if !found_locks.is_empty() {
            format!("Present: {}", found_locks.join(", "))
        } else {
            "No dependency lockfile or SBOM found".into()
        },
    });

    let passed_count = checks.iter().filter(|c| c.passed).count() as u32;
    let total_count = checks.len() as u32;

    FairnessReport {
        passed_count,
        total_count,
        checks,
        checked_at: checked_at.to_string(),
    }
}
