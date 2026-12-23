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
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::codebase::full_history;
use crate::config::ProjectConfig;
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, FairCheckItem, FairnessReport, GitHealthMetrics, SustainabilityMetrics,
    saturating_sum,
};

/// Compute CHAOSS Contributor Absence Factor (Bus Factor):
/// smallest number of authors accounting for >= 50% of commits.
pub fn compute_bus_factor_from_counts(counts: &[u64]) -> u32 {
    let total = saturating_sum(counts.iter().copied());
    if total == 0 {
        return 0;
    }
    let mut sorted = counts.to_vec();
    sorted.sort_by(|a, b| b.cmp(a));
    let mut acc = 0u64;
    let mut n = 0u32;
    for c in sorted {
        acc = acc.saturating_add(c);
        n += 1;
        if acc >= total.div_ceil(2) {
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
        let Ok(ts) = ts_str.trim().parse::<i64>() else {
            continue;
        };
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

/// The figures from the history of a checkout, or `None` when it does not hold all of it.
fn compute_git_chaoss(root_dir: &Path) -> Option<(u32, u32, u32)> {
    let log = full_history(root_dir, "%ct\t%ae")?;
    Some(parse_git_chaoss_log(&log, Utc::now().timestamp()))
}

#[derive(Deserialize)]
struct Manifest {
    package: ManifestPackage,
    #[serde(default)]
    dependencies: toml::Table,
    #[serde(default)]
    workspace: ManifestWorkspace,
}

#[derive(Deserialize)]
struct ManifestPackage {
    name: String,
}

#[derive(Default, Deserialize)]
struct ManifestWorkspace {
    #[serde(default)]
    dependencies: toml::Table,
}

#[derive(Deserialize)]
struct LockFile {
    #[serde(default)]
    package: Vec<LockedPackage>,
}

#[derive(Deserialize)]
struct LockedPackage {
    name: String,
    version: String,
    source: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
}

impl LockedPackage {
    /// Cargo names the registry by the protocol it reads the index with.
    fn is_from_crates_io(&self) -> bool {
        matches!(
            self.source.as_deref(),
            Some(
                "registry+https://github.com/rust-lang/crates.io-index"
                    | "sparse+https://index.crates.io/"
            )
        )
    }
}

/// Names in the registry of the crates under `[dependencies]`. The code can use another name.
fn registry_names(manifest: &Manifest) -> HashSet<&str> {
    let shared = &manifest.workspace.dependencies;
    manifest
        .dependencies
        .iter()
        .map(|(name, spec)| {
            let inherited = spec.get("workspace").is_some();
            let spec = shared.get(name).filter(|_| inherited).unwrap_or(spec);
            spec.get("package")
                .and_then(|package| package.as_str())
                .unwrap_or(name)
        })
        .collect()
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> Option<T> {
    toml::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// The direct dependencies from crates.io, each in the version that the project itself uses.
///
/// Other dependencies can bring further versions of the same crate into the lock file.
fn direct_crates(root_dir: &Path) -> Option<Vec<LockedPackage>> {
    let manifest: Manifest = read_toml(&root_dir.join("Cargo.toml"))?;
    let lock: LockFile = read_toml(&root_dir.join("Cargo.lock"))?;
    let names = registry_names(&manifest);
    let project = lock
        .package
        .iter()
        .find(|package| package.source.is_none() && package.name == manifest.package.name)?;
    // An entry is `name`, or `name version` when the lock file holds more than one version.
    let used: Vec<(String, Option<String>)> = project
        .dependencies
        .iter()
        .map(|entry| {
            let mut parts = entry.split(' ').map(str::to_string);
            (parts.next().unwrap_or_default(), parts.next())
        })
        .filter(|(name, _)| names.contains(name.as_str()))
        .collect();
    let is_used = |package: &LockedPackage| {
        used.iter().any(|(name, version)| {
            *name == package.name && version.as_ref().is_none_or(|v| *v == package.version)
        })
    };
    let crates = lock.package.into_iter();
    Some(
        crates
            .filter(|package| package.is_from_crates_io() && is_used(package))
            .collect(),
    )
}

/// A line of the index of crates.io, as far as the age of a version needs it.
#[derive(Deserialize)]
struct IndexEntry {
    vers: String,
    #[serde(default)]
    yanked: bool,
    pubtime: Option<DateTime<Utc>>,
}

/// The document that lists the versions of a crate.
fn index_url(name: &str) -> Option<String> {
    let name = name.to_ascii_lowercase();
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    if name.is_empty() || !name.bytes().all(allowed) {
        return None;
    }
    let folder = match name.len() {
        1 | 2 => name.len().to_string(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    };
    Some(format!("https://index.crates.io/{folder}/{name}"))
}

/// What versions are compared by: their numbers, and a release comes after its pre-releases.
fn precedence(version: &str) -> Option<([u64; 3], bool)> {
    let version = version.split_once('+').map_or(version, |(head, _)| head);
    let (numbers, is_release) = match version.split_once('-') {
        Some((numbers, _)) => (numbers, false),
        None => (version, true),
    };
    let mut parts = numbers.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((numbers, is_release))
}

struct Lag {
    years: f64,
    outdated: bool,
}

/// How far a crate is behind its highest release that can still be used. `None` when the index
/// did not answer for it.
fn lag(package: &LockedPackage, fetcher: &dyn HttpFetcher) -> Option<Lag> {
    let index = fetcher.get_bytes(&index_url(&package.name)?, None)?;
    let entries = serde_json::Deserializer::from_slice(&index)
        .into_iter::<IndexEntry>()
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let used = entries.iter().find(|entry| entry.vers == package.version)?;
    let newest = entries
        .iter()
        .filter(|entry| !entry.yanked)
        .filter_map(|entry| Some((precedence(&entry.vers)?, entry)))
        .filter(|((_, is_release), _)| *is_release)
        .max_by_key(|(order, _)| *order);
    match newest {
        Some((order, newest)) if order > precedence(&used.vers)? => {
            // A fix for an old series can be younger than the highest release.
            let seconds = (newest.pubtime? - used.pubtime?).num_seconds().max(0);
            Some(Lag {
                years: seconds as f64 / (365.25 * 86_400.0),
                outdated: true,
            })
        }
        _ => Some(Lag {
            years: 0.0,
            outdated: false,
        }),
    }
}

/// Libyears (Cox et al., 2015) of all `crates`, and how many of them are outdated. `None` unless
/// every one of them could be looked up, because the rest makes no total.
fn libyears(crates: &[LockedPackage], fetcher: &dyn HttpFetcher) -> Option<(f64, u32)> {
    let lags: Vec<Lag> = crates
        .par_iter()
        .map(|package| lag(package, fetcher))
        .collect::<Option<_>>()?;
    let years: f64 = lags.iter().map(|lag| lag.years).sum();
    let outdated = lags.iter().filter(|lag| lag.outdated).count() as u32;
    Some(((years * 100.0).round() / 100.0, outdated))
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
    let crates = direct_crates(root_dir).unwrap_or_default();
    let (history, (scan, dependencies)) = rayon::join(
        || compute_git_chaoss(root_dir),
        || {
            rayon::join(
                || {
                    if repo.is_empty() {
                        return None;
                    }
                    let url =
                        format!("https://api.securityscorecards.dev/projects/github.com/{repo}");
                    fetcher.get_json(&url, None)
                },
                || libyears(&crates, fetcher),
            )
        },
    );

    if history.is_none() {
        eprintln!(
            "[warn] no complete Git history in {}: commits, authors and the bus factor are left out",
            root_dir.display()
        );
    }
    let (bus_factor, new_contributors_90d, new_contributors_365d) = history.unwrap_or_default();

    // A score belongs to the day of its scan.
    let (openssf_score, openssf_date) = scan
        .and_then(|scan| {
            let score = scan.get("score")?.as_f64()?;
            let date = scan.get("date").and_then(|day| day.as_str());
            Some((
                (score * 10.0).round() / 10.0,
                date.unwrap_or_default().to_string(),
            ))
        })
        .or_else(|| prev.map(|p| (p.openssf_score, p.openssf_date.clone())))
        .unwrap_or((-1.0, String::new()));

    let total_deps = crates.len() as u32;
    let measured = SustainabilityMetrics {
        bus_factor,
        new_contributors_90d,
        new_contributors_365d,
        openssf_score,
        openssf_date,
        libyears: -1.0,
        outdated_deps: 0,
        total_deps,
        status: CollectorStatus::Ok,
        fetched_at: now.to_string(),
    };
    if crates.is_empty() {
        return measured;
    }
    match (dependencies, prev.filter(|p| p.libyears >= 0.0)) {
        (Some((libyears, outdated_deps)), _) => SustainabilityMetrics {
            libyears,
            outdated_deps,
            ..measured
        },
        (None, Some(last)) => SustainabilityMetrics {
            libyears: last.libyears,
            outdated_deps: last.outdated_deps,
            total_deps: last.total_deps,
            status: CollectorStatus::Cached,
            fetched_at: last.fetched_at.clone(),
            ..measured
        },
        (None, None) => SustainabilityMetrics {
            status: CollectorStatus::Error,
            ..measured
        },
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
    let swhid = git_health
        .map(|g| g.swhid.as_str())
        .filter(|swhid| !swhid.is_empty());
    let pid_detail = match (has_doi, swhid) {
        (true, Some(_)) => "DOI + Software Heritage SWHID present".into(),
        (true, None) => "DOI configured in meerkat.toml / citations.toml".into(),
        (false, Some(swhid)) => format!("Software Heritage SWHID ({swhid})"),
        (false, None) => "Add Zenodo/paper DOI or archive in Software Heritage".into(),
    };
    checks.push(FairCheckItem {
        id: "FRSM-01".into(),
        label: "Persistent Identifier (DOI / SWHID)".into(),
        passed: has_doi || swhid.is_some(),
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
    let license = git_health.map(|g| g.license.as_str()).unwrap_or("");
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tempfile::TempDir;

    const BEFORE: &str = "2026-12-08T06:00:00Z";
    const NOW: &str = "2026-12-15T06:00:00Z";
    const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

    /// Has the index lines of some crates, and one answer to every request for JSON.
    #[derive(Default)]
    struct Registry {
        index: HashMap<&'static str, String>,
        scan: Option<Value>,
    }

    impl Registry {
        fn publish(mut self, name: &'static str, lines: &[Value]) -> Self {
            let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
            self.index.insert(name, lines.join("\n"));
            self
        }
    }

    impl HttpFetcher for Registry {
        fn get_json(&self, _url: &str, _auth: Option<&str>) -> Option<Value> {
            self.scan.clone()
        }

        fn get_bytes(&self, url: &str, _auth: Option<&str>) -> Option<Vec<u8>> {
            let (_, name) = url.rsplit_once('/')?;
            self.index.get(name).map(|lines| lines.clone().into_bytes())
        }
    }

    fn version(vers: &str, day: &str) -> Value {
        json!({"vers": vers, "yanked": false, "pubtime": format!("{day}T00:00:00Z"), "deps": []})
    }

    fn locked(name: &str, version: &str, source: Option<&str>) -> LockedPackage {
        LockedPackage {
            name: name.into(),
            version: version.into(),
            source: source.map(str::to_string),
            dependencies: Vec::new(),
        }
    }

    fn project(manifest: &str, lock: &str) -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("Cargo.toml"), manifest).unwrap();
        fs::write(dir.path().join("Cargo.lock"), lock).unwrap();
        dir
    }

    /// Uses `itoa` 1.0.0 and `ryu` 1.0.0.
    fn two_crates() -> TempDir {
        project(
            r#"
                [package]
                name = "demo"
                version = "1.0.0"
                [dependencies]
                itoa = "1"
                ryu = "1"
            "#,
            &format!(
                r#"
                    version = 4
                    [[package]]
                    name = "demo"
                    version = "1.0.0"
                    dependencies = ["itoa", "ryu"]
                    [[package]]
                    name = "itoa"
                    version = "1.0.0"
                    source = "{CRATES_IO}"
                    [[package]]
                    name = "ryu"
                    version = "1.0.0"
                    source = "{CRATES_IO}"
                "#
            ),
        )
    }

    #[test]
    fn the_version_that_the_project_itself_uses_counts() {
        let dir = project(
            r#"
                [package]
                name = "demo"
                version = "1.0.0"

                [dependencies]
                itoa = "1"
                json = { package = "serde_json", version = "1" }
                facade.workspace = true
                helper = { path = "helper" }
                tool = { git = "https://git.example.org/tool" }

                [dev-dependencies]
                tempfile = "3"

                [workspace.dependencies]
                facade = { package = "log", version = "0.4" }
            "#,
            &format!(
                r#"
                    version = 4

                    [[package]]
                    name = "demo"
                    version = "1.0.0"
                    dependencies = ["helper", "itoa 1.0.9", "log", "serde_json", "tempfile", "tool"]

                    [[package]]
                    name = "helper"
                    version = "0.1.0"
                    dependencies = ["itoa 0.4.8", "ryu"]

                    [[package]]
                    name = "itoa"
                    version = "0.4.8"
                    source = "{CRATES_IO}"

                    [[package]]
                    name = "itoa"
                    version = "1.0.9"
                    source = "{CRATES_IO}"

                    [[package]]
                    name = "log"
                    version = "0.4.28"
                    source = "sparse+https://index.crates.io/"

                    [[package]]
                    name = "ryu"
                    version = "1.0.20"
                    source = "{CRATES_IO}"

                    [[package]]
                    name = "serde_json"
                    version = "1.0.140"
                    source = "{CRATES_IO}"

                    [[package]]
                    name = "tempfile"
                    version = "3.19.0"
                    source = "{CRATES_IO}"

                    [[package]]
                    name = "tool"
                    version = "0.2.0"
                    source = "git+https://git.example.org/tool#0123456789abcdef0123456789abcdef01234567"
                "#
            ),
        );
        let crates: Vec<(String, String)> = direct_crates(dir.path())
            .unwrap()
            .into_iter()
            .map(|package| (package.name, package.version))
            .collect();
        let expected = [
            ("itoa", "1.0.9"),
            ("log", "0.4.28"),
            ("serde_json", "1.0.140"),
        ];
        assert_eq!(crates, expected.map(|(n, v)| (n.into(), v.into())));
    }

    #[test]
    fn a_crate_is_as_old_as_its_way_to_the_highest_release() {
        let mut withdrawn = version("1.2.0", "2026-12-02");
        withdrawn["yanked"] = json!(true);
        let mut undated = version("3.0.0", "2026-12-04");
        undated.as_object_mut().unwrap().remove("pubtime");
        let versions = vec![
            version("1.0.0", "2026-01-01"),
            version("1.9.0", "2026-02-01"),
            version("1.10.0", "2026-07-02"),
            // Younger than 1.10.0: a fix for an old series, a withdrawn one and a preview.
            version("1.0.1", "2026-12-01"),
            withdrawn,
            version("2.0.0-rc.1", "2026-12-03"),
        ];
        let registry = Registry::default().publish("itoa", &versions);
        let age = |used: &str, registry: &Registry| {
            lag(&locked("itoa", used, Some(CRATES_IO)), registry)
                .map(|lag| ((lag.years * 1000.0).round() as u64, lag.outdated))
        };
        // 182 days of a year of 365.25
        assert_eq!(age("1.0.0", &registry), Some((498, true)));
        assert_eq!(age("1.0.1", &registry), Some((0, true)));
        assert_eq!(age("1.10.0", &registry), Some((0, false)));
        assert_eq!(age("2.0.0-rc.1", &registry), Some((0, false)));
        assert_eq!(age("7.0.0", &registry), None);
        assert_eq!(age("1.0.0", &Registry::default()), None);

        let registry = Registry::default().publish("itoa", &[versions[0].clone(), undated]);
        assert_eq!(age("1.0.0", &registry), None);
    }

    #[test]
    fn the_age_of_the_dependencies_needs_an_answer_for_each() {
        let itoa = [
            version("1.0.0", "2026-01-01"),
            version("1.1.0", "2026-07-02"),
        ];
        let half = || Registry::default().publish("itoa", &itoa);
        let whole = half().publish("ryu", &[version("1.0.0", "2026-01-01")]);
        let last = SustainabilityMetrics {
            libyears: 0.34,
            outdated_deps: 3,
            total_deps: 11,
            status: CollectorStatus::Ok,
            fetched_at: BEFORE.into(),
            ..Default::default()
        };
        let never = SustainabilityMetrics {
            libyears: -1.0,
            ..last.clone()
        };
        let dir = two_crates();
        let collect = |prev: Option<&SustainabilityMetrics>, registry: &Registry| {
            let s = collect_sustainability(dir.path(), "", prev, NOW, registry);
            let figures = (s.libyears, s.outdated_deps, s.total_deps);
            (figures, s.status, s.fetched_at)
        };

        let measured = ((0.5, 1, 2), CollectorStatus::Ok, NOW.to_string());
        assert_eq!(collect(Some(&last), &whole), measured);
        let kept = ((0.34, 3, 11), CollectorStatus::Cached, BEFORE.to_string());
        assert_eq!(collect(Some(&last), &half()), kept);
        for prev in [None, Some(&never)] {
            let failed = ((-1.0, 0, 2), CollectorStatus::Error, NOW.to_string());
            assert_eq!(collect(prev, &half()), failed);
        }

        // Nothing to look up is no failure.
        let empty = TempDir::new().unwrap();
        let s = collect_sustainability(empty.path(), "", Some(&last), NOW, &half());
        assert_eq!((s.libyears, s.total_deps), (-1.0, 0));
        assert_eq!(s.status, CollectorStatus::Ok);
    }

    #[test]
    fn a_score_and_its_date_are_from_one_scan() {
        let last = SustainabilityMetrics {
            openssf_score: 7.1,
            openssf_date: "2026-12-01".into(),
            ..Default::default()
        };
        let dir = TempDir::new().unwrap();
        for (scan, score, date) in [
            (
                Some(json!({"score": 8.44, "date": "2026-12-14"})),
                8.4,
                "2026-12-14",
            ),
            (Some(json!({"date": "2026-12-14"})), 7.1, "2026-12-01"),
            (Some(json!({"score": 8.44})), 8.4, ""),
            (None, 7.1, "2026-12-01"),
        ] {
            let registry = Registry {
                scan: scan.clone(),
                ..Default::default()
            };
            let s = collect_sustainability(dir.path(), "org/demo", Some(&last), NOW, &registry);
            assert_eq!(
                (s.openssf_score, s.openssf_date.as_str()),
                (score, date),
                "{scan:?}"
            );
        }
    }

    #[test]
    fn the_index_keeps_a_crate_under_the_start_of_its_name() {
        for (name, path) in [
            ("a", Some("1/a")),
            ("cc", Some("2/cc")),
            ("Log", Some("3/l/log")),
            ("serde_json", Some("se/rd/serde_json")),
            ("", None),
            ("../crates", None),
            ("s\u{e9}rde", None),
        ] {
            let url = path.map(|path| format!("https://index.crates.io/{path}"));
            assert_eq!(index_url(name), url, "{name}");
        }
    }
}
