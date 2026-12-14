//! Upstream open-source contributions collector & orchestrator.
//!
//! Measures verified contributions to external repositories (merged PRs authored,
//! peer reviews of *other* contributors' PRs, commit count & committer rank,
//! upstream project stars, and optional attached package registry reach) using
//! public APIs only — zero runtime telemetry, with cached fallback when offline
//! or rate-limited.

use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;

use crate::collectors::{
    collect_conda_forge, collect_cran, collect_crate, collect_npm, collect_pypi,
};
use crate::config::{ContributionSpec, ContributionsConfig, DiscoveryConfig};
use crate::cv::{CvFormat, CvRenderOptions, render_cv, write_cv_outputs};
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, ContributionsSnapshot, ContributionsTotals, ContributorProfile,
    PackageMetrics, UpstreamContribution, UpstreamPackageReach,
};
use crate::render::render_contributions_page;
use crate::svg::render_contributions_svg;
use crate::wire::{decode_contributions_packed, encode_contributions_packed};

fn status_for(ok: bool, had_prev: bool) -> CollectorStatus {
    if ok {
        CollectorStatus::Ok
    } else if had_prev {
        CollectorStatus::Cached
    } else {
        CollectorStatus::Error
    }
}

fn val_u64(v: Option<&Value>) -> u64 {
    v.and_then(|x| x.as_u64().or_else(|| x.as_i64().map(|n| n.max(0) as u64)))
        .unwrap_or(0)
}

fn val_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn github_token() -> Option<String> {
    env::var("GITHUB_TOKEN")
        .or_else(|_| env::var("GH_TOKEN"))
        .ok()
        .filter(|s| !s.is_empty())
}

pub fn github_merged_prs_url(repo: &str, handle: &str) -> String {
    format!("https://github.com/{repo}/pulls?q=is%3Apr+is%3Amerged+author%3A{handle}")
}

pub fn github_reviewed_prs_url(repo: &str, handle: &str) -> String {
    format!(
        "https://github.com/{repo}/pulls?q=is%3Apr+reviewed-by%3A{handle}+-author%3A{handle}"
    )
}

fn prev_pkg_metrics(prev: Option<&UpstreamContribution>, reg: &str, name: &str) -> Option<PackageMetrics> {
    let p = prev?
        .packages
        .iter()
        .find(|pkg| pkg.registry == reg && pkg.name == name)?;
    Some(PackageMetrics {
        name: p.name.clone(),
        url: p.url.clone(),
        latest_version: p.latest_version.clone(),
        downloads: p.downloads,
        dependent_packages: p.dependent_packages,
        status: p.status,
        ..Default::default()
    })
}

fn collect_attached_packages(
    spec: &ContributionSpec,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> Vec<UpstreamPackageReach> {
    let mut pkgs = Vec::new();
    for name in &spec.crates {
        let pm = collect_crate(name, prev_pkg_metrics(prev, "crates.io", name).as_ref(), now, fetcher);
        pkgs.push(UpstreamPackageReach {
            registry: "crates.io".into(),
            name: pm.name,
            url: pm.url,
            latest_version: pm.latest_version,
            downloads: pm.downloads,
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    for name in &spec.pypi {
        let pm = collect_pypi(name, prev_pkg_metrics(prev, "PyPI", name).as_ref(), now, fetcher);
        pkgs.push(UpstreamPackageReach {
            registry: "PyPI".into(),
            name: pm.name,
            url: pm.url,
            latest_version: pm.latest_version,
            downloads: pm.downloads,
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    for name in &spec.conda_forge {
        let pm = collect_conda_forge(
            name,
            prev_pkg_metrics(prev, "conda-forge", name).as_ref(),
            now,
            fetcher,
        );
        pkgs.push(UpstreamPackageReach {
            registry: "conda-forge".into(),
            name: pm.name,
            url: pm.url,
            latest_version: pm.latest_version,
            downloads: pm.downloads,
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    for name in &spec.npm {
        let pm = collect_npm(name, prev_pkg_metrics(prev, "npm", name).as_ref(), now, fetcher);
        pkgs.push(UpstreamPackageReach {
            registry: "npm".into(),
            name: pm.name,
            url: pm.url,
            latest_version: pm.latest_version,
            downloads: pm.downloads.max(pm.last_month),
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    for name in &spec.cran {
        let pm = collect_cran(name, prev_pkg_metrics(prev, "CRAN", name).as_ref(), now, fetcher);
        pkgs.push(UpstreamPackageReach {
            registry: "CRAN".into(),
            name: pm.name,
            url: pm.url,
            latest_version: pm.latest_version,
            downloads: pm.downloads.max(pm.last_month),
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    pkgs
}

/// Collect live upstream contribution metrics for a single external repository
/// with graceful cached fallback when offline or rate-limited.
pub fn collect_upstream_contribution(
    spec: &ContributionSpec,
    handle: &str,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> UpstreamContribution {
    let token = github_token();
    let tok = token.as_deref();

    let mut out = prev.cloned().unwrap_or_default();
    out.name = spec.name.clone();
    out.slug = spec.slug.clone();
    out.repo = spec.repo.clone();
    out.forge = spec.forge.clone();
    out.role = spec.role.clone();
    out.area = spec.area.clone();
    out.note = spec.note.clone();
    out.since = spec.since.clone();
    out.highlights = spec.highlights.clone();

    if !spec.url.is_empty() {
        out.repo_url = spec.url.clone();
    } else if spec.forge == "github" && !spec.repo.is_empty() {
        out.repo_url = format!("https://github.com/{}", spec.repo);
    }

    let mut any_ok = false;

    if spec.forge == "github" && !spec.repo.is_empty() && !handle.is_empty() {
        out.merged_prs_url = github_merged_prs_url(&spec.repo, handle);
        out.reviewed_prs_url = github_reviewed_prs_url(&spec.repo, handle);

        // 1. Repository metadata (stars, forks, primary language)
        let repo_url = format!("https://api.github.com/repos/{}", spec.repo);
        if let Some(meta) = fetcher.get_json(&repo_url, tok) {
            if meta.get("stargazers_count").is_some() {
                any_ok = true;
                out.stars = val_u64(meta.get("stargazers_count"));
                out.forks = val_u64(meta.get("forks_count"));
                if let Some(html) = val_str(meta.get("html_url")) {
                    if spec.url.is_empty() && !html.is_empty() {
                        out.repo_url = html;
                    }
                }
                if let Some(lang) = val_str(meta.get("language")) {
                    out.primary_language = lang;
                }
            }
        }

        // 2. Merged pull requests authored by `handle`
        let merged_api = format!(
            "https://api.github.com/search/issues?q=repo:{}+is:pr+is:merged+author:{handle}&sort=updated&order=desc&per_page=1",
            spec.repo
        );
        if let Some(res) = fetcher.get_json(&merged_api, tok) {
            if res.get("total_count").is_some() {
                any_ok = true;
                out.merged_prs = val_u64(res.get("total_count"));
                if let Some(first) = res
                    .get("items")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                {
                    if let Some(ts) = val_str(first.get("closed_at"))
                        .or_else(|| val_str(first.get("updated_at")))
                    {
                        if !ts.is_empty() {
                            out.latest_merged_utc = ts;
                        }
                    }
                }
            }
        }

        // 3. Other people's pull requests reviewed by `handle` (-author:{handle} excludes self-reviews)
        let reviewed_api = format!(
            "https://api.github.com/search/issues?q=repo:{}+is:pr+reviewed-by:{handle}+-author:{handle}&per_page=1",
            spec.repo
        );
        if let Some(res) = fetcher.get_json(&reviewed_api, tok) {
            if res.get("total_count").is_some() {
                any_ok = true;
                out.reviewed_prs = val_u64(res.get("total_count"));
            }
        }

        // 4. Contributor rank & commit count (top 100 contributors endpoint)
        let contribs_api = format!(
            "https://api.github.com/repos/{}/contributors?per_page=100",
            spec.repo
        );
        if let Some(arr) = fetcher
            .get_json(&contribs_api, tok)
            .and_then(|v| v.as_array().cloned())
        {
            any_ok = true;
            out.total_contributors = arr.len() as u32;
            let handle_lc = handle.to_lowercase();
            let mut found_rank = 0u32;
            let mut found_commits = 0u64;
            for (idx, item) in arr.iter().enumerate() {
                if let Some(login) = val_str(item.get("login")) {
                    if login.to_lowercase() == handle_lc {
                        found_rank = (idx + 1) as u32;
                        found_commits = val_u64(item.get("contributions"));
                        break;
                    }
                }
            }
            out.contributor_rank = found_rank;
            if found_commits > 0 {
                out.commits = found_commits;
            }
        }
    }

    // 5. Optional upstream package ecosystem reach (tracked separately from owned totals)
    let packages = collect_attached_packages(spec, prev, now, fetcher);
    if !packages.is_empty() {
        let pkg_ok = packages.iter().any(|p| p.status == CollectorStatus::Ok);
        any_ok = any_ok || pkg_ok;
        out.ecosystem_downloads = packages.iter().map(|p| p.downloads).sum();
        out.packages = packages;
    }

    out.status = status_for(any_ok, prev.is_some());
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.to_string();
    }
    out
}

/// Optional GitHub Search auto-discovery of external repositories where `handle`
/// has merged pull requests (`-user:{handle}` excludes own-user repositories).
pub fn discover_external_repos(
    handle: &str,
    discovery: &DiscoveryConfig,
    curated_repos: &HashSet<String>,
    fetcher: &dyn HttpFetcher,
) -> Vec<ContributionSpec> {
    if !discovery.enabled || handle.is_empty() {
        return Vec::new();
    }
    let token = github_token();
    let tok = token.as_deref();
    let url = format!(
        "https://api.github.com/search/issues?q=is:pr+is:merged+author:{handle}+-user:{handle}&sort=updated&order=desc&per_page=100"
    );
    let Some(data) = fetcher.get_json(&url, tok) else {
        return Vec::new();
    };
    let Some(items) = data.get("items").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let excl_owners: HashSet<String> = discovery
        .exclude_owners
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    let excl_repos: HashSet<String> = discovery
        .exclude_repos
        .iter()
        .map(|s| s.to_lowercase())
        .collect();

    let mut counts: HashMap<String, usize> = HashMap::new();
    for item in items {
        let Some(repo_api) = val_str(item.get("repository_url")) else {
            continue;
        };
        let Some(slug) = repo_api.strip_prefix("https://api.github.com/repos/") else {
            continue;
        };
        let slug_lc = slug.to_lowercase();
        let owner_lc = slug_lc.split('/').next().unwrap_or_default().to_string();
        if curated_repos.contains(&slug_lc)
            || excl_owners.contains(&owner_lc)
            || excl_repos.contains(&slug_lc)
        {
            continue;
        }
        *counts.entry(slug.to_string()).or_insert(0) += 1;
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(discovery.max_discovered);

    ranked
        .into_iter()
        .map(|(repo, _)| {
            let short = repo.rsplit('/').next().unwrap_or(&repo).to_string();
            let slug = short.to_lowercase().replace(' ', "-");
            ContributionSpec {
                name: short,
                slug,
                repo,
                forge: "github".into(),
                role: "contributor".into(),
                area: String::new(),
                note: String::new(),
                since: String::new(),
                url: String::new(),
                highlights: Vec::new(),
                crates: Vec::new(),
                pypi: Vec::new(),
                conda_forge: Vec::new(),
                npm: Vec::new(),
                cran: Vec::new(),
            }
        })
        .collect()
}

pub fn sort_contributions(items: &mut [UpstreamContribution]) {
    items.sort_by(|a, b| {
        b.merged_prs
            .cmp(&a.merged_prs)
            .then_with(|| b.reviewed_prs.cmp(&a.reviewed_prs))
            .then_with(|| b.stars.cmp(&a.stars))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

pub fn compute_contributions_totals(items: &[UpstreamContribution]) -> ContributionsTotals {
    let ok_count = items
        .iter()
        .filter(|c| matches!(c.status, CollectorStatus::Ok | CollectorStatus::Cached))
        .count() as u32;
    let maintainer_count = items
        .iter()
        .filter(|c| c.is_maintainer_role())
        .count() as u32;

    ContributionsTotals {
        project_count: items.len() as u32,
        ok_count,
        merged_prs: items.iter().map(|c| c.merged_prs).sum(),
        reviewed_prs: items.iter().map(|c| c.reviewed_prs).sum(),
        commits: items.iter().map(|c| c.commits).sum(),
        upstream_stars: items.iter().map(|c| c.stars).sum(),
        upstream_ecosystem_downloads: items.iter().map(|c| c.ecosystem_downloads).sum(),
        maintainer_count,
    }
}

/// Collect a full list of curated + optional auto-discovered upstream contributions.
pub fn collect_contributions_batch(
    profile: &ContributorProfile,
    specs: &[ContributionSpec],
    discovery: &DiscoveryConfig,
    prev_items: &[UpstreamContribution],
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> (Vec<UpstreamContribution>, ContributionsTotals) {
    let prev_by_repo: HashMap<String, &UpstreamContribution> = prev_items
        .iter()
        .filter(|c| !c.repo.is_empty())
        .map(|c| (c.repo.to_lowercase(), c))
        .collect();
    let prev_by_slug: HashMap<String, &UpstreamContribution> = prev_items
        .iter()
        .map(|c| (c.slug.to_lowercase(), c))
        .collect();

    let curated_repos: HashSet<String> = specs
        .iter()
        .filter(|s| !s.repo.is_empty())
        .map(|s| s.repo.to_lowercase())
        .collect();

    let discovered = discover_external_repos(&profile.handle, discovery, &curated_repos, fetcher);

    let mut rows = Vec::with_capacity(specs.len() + discovered.len());
    // Collect sequentially to respect GitHub Search API secondary rate limits cleanly
    for spec in specs {
        let prev = prev_by_repo
            .get(&spec.repo.to_lowercase())
            .or_else(|| prev_by_slug.get(&spec.slug.to_lowercase()))
            .copied();
        rows.push(collect_upstream_contribution(
            spec,
            &profile.handle,
            prev,
            now,
            fetcher,
        ));
    }
    for spec in &discovered {
        let prev = prev_by_repo
            .get(&spec.repo.to_lowercase())
            .or_else(|| prev_by_slug.get(&spec.slug.to_lowercase()))
            .copied();
        let row = collect_upstream_contribution(spec, &profile.handle, prev, now, fetcher);
        if row.merged_prs >= discovery.min_merged_prs {
            rows.push(row);
        }
    }

    sort_contributions(&mut rows);
    let totals = compute_contributions_totals(&rows);
    (rows, totals)
}

fn load_previous_contributions(
    json_path: &Path,
    capnp_path: Option<&Path>,
) -> Vec<UpstreamContribution> {
    if let Some(cp) = capnp_path {
        if let Ok(bytes) = fs::read(cp) {
            if let Ok(snap) = decode_contributions_packed(&bytes) {
                return snap.contributions;
            }
        }
    }
    if let Ok(text) = fs::read_to_string(json_path) {
        if let Ok(snap) = serde_json::from_str::<ContributionsSnapshot>(&text) {
            return snap.contributions;
        }
    }
    Vec::new()
}

pub fn run_contributions(
    cfg: &ContributionsConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<ContributionsSnapshot> {
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());

    let json_abs = cfg.root_dir.join(&cfg.json_path);
    let capnp_abs = cfg.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));
    let prev = load_previous_contributions(&json_abs, capnp_abs.as_deref());

    let (contributions, totals) = collect_contributions_batch(
        &cfg.contributor,
        &cfg.contributions,
        &cfg.discovery,
        &prev,
        &now,
        fetcher,
    );

    let snap = ContributionsSnapshot {
        schema_version: 2,
        updated_utc: now,
        title: cfg.title.clone(),
        description: cfg.description.clone(),
        contributor: cfg.contributor.clone(),
        contributions,
        totals,
    };

    if let Some(parent) = json_abs.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&json_abs, serde_json::to_string_pretty(&snap)? + "\n")
        .with_context(|| format!("writing {}", json_abs.display()))?;

    if let Some(ref cp_abs) = capnp_abs {
        if let Some(parent) = cp_abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(cp_abs, encode_contributions_packed(&snap)?)
            .with_context(|| format!("writing {}", cp_abs.display()))?;
    }

    if let Some(ref svg_rel) = cfg.svg_path {
        let svg_abs = cfg.root_dir.join(svg_rel);
        if let Some(parent) = svg_abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&svg_abs, render_contributions_svg(&snap))
            .with_context(|| format!("writing {}", svg_abs.display()))?;
    }

    if cfg.format != "json" {
        let page_abs = cfg.root_dir.join(&cfg.page_path);
        if let Some(parent) = page_abs.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = match cfg.format.as_str() {
            "latex" => render_cv(&snap, CvFormat::Latex, &CvRenderOptions::default()),
            "typst" => render_cv(&snap, CvFormat::Typst, &CvRenderOptions::default()),
            "json-resume" => render_cv(&snap, CvFormat::JsonResume, &CvRenderOptions::default()),
            "html" => render_cv(&snap, CvFormat::Html, &CvRenderOptions::default()),
            "prose" => render_cv(&snap, CvFormat::Prose, &CvRenderOptions::default()),
            _ => render_contributions_page(cfg, &snap),
        };
        fs::write(&page_abs, content)
            .with_context(|| format!("writing {}", page_abs.display()))?;
    }

    write_cv_outputs(&snap, &cfg.cv, &cfg.root_dir)?;

    Ok(snap)
}
