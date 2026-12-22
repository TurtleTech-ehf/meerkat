//! Upstream open-source contributions collector & orchestrator.
//!
//! Measures verified contributions to external repositories (merged PRs authored,
//! peer reviews of *other* contributors' PRs, commit count & committer rank,
//! upstream project stars, and optional attached package registry reach) using
//! public APIs only — zero runtime telemetry, with cached fallback when offline
//! or rate-limited.
//!
//! When a GitHub token is available (`GITHUB_TOKEN` / `GH_TOKEN`), discovery
//! and metric verification use a 2-stage GitHub GraphQL pipeline:
//! 1. Multi-year `contributionsCollection` discovery across the contributor's
//!    full public history (both authored PRs and peer reviews, bypassing the
//!    100-item / 1000-item REST Search caps).
//! 2. Batched GraphQL Search (10 repositories per request) to verify exact
//!    merged PR counts (`is:pr is:merged`), peer review counts excluding
//!    self-reviews (`reviewed-by:{handle} -author:{handle}`), stars, forks,
//!    and primary language without triggering REST Search's 30 req/min limit.
//!
//! When unauthenticated or when GraphQL is unavailable, the collector falls
//! back gracefully to the GitHub REST API and cached snapshots.

use anyhow::Result;
use chrono::Utc;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::collectors::{
    collect_conda_forge, collect_cran, collect_crate, collect_npm, collect_pypi, github_token,
    is_github_slug, status_for, update, val_str, val_u64,
};
use crate::config::{ContributionSpec, ContributionsConfig, DiscoveryConfig};
use crate::cv::{CvFormat, CvRenderOptions, render_cv, write_cv_outputs};
use crate::fetch::{atomic_write, read_copies};
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, ContributionsSnapshot, ContributionsTotals, ContributorProfile,
    PackageMetrics, UpstreamContribution, UpstreamPackageReach, saturating_sum,
};
use crate::render::render_contributions_page;
use crate::svg::render_contributions_svg;
use crate::wire::{decode_contributions_packed, encode_contributions_packed};

const GITHUB_GRAPHQL_URL: &str = "https://api.github.com/graphql";
const GRAPHQL_BATCH_SIZE: usize = 10;

const CREATED_AT_QUERY: &str = r#"
query($login: String!) {
  user(login: $login) {
    createdAt
  }
}
"#;

const CONTRIBUTIONS_COLLECTION_QUERY: &str = r#"
query($login: String!, $from: DateTime!, $to: DateTime!) {
  user(login: $login) {
    contributionsCollection(from: $from, to: $to) {
      pullRequestContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
          owner { login }
        }
      }
      pullRequestReviewContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
          owner { login }
        }
      }
    }
  }
}
"#;

#[derive(Clone, Debug, Default)]
struct GraphqlRepoStats {
    repo_url: String,
    stars: u64,
    forks: u64,
    primary_language: String,
    merged_prs: u64,
    reviewed_prs: u64,
    latest_merged_utc: String,
}

pub fn github_merged_prs_url(repo: &str, handle: &str) -> String {
    format!("https://github.com/{repo}/pulls?q=is%3Apr+is%3Amerged+author%3A{handle}")
}

pub fn github_reviewed_prs_url(repo: &str, handle: &str) -> String {
    format!("https://github.com/{repo}/pulls?q=is%3Apr+reviewed-by%3A{handle}+-author%3A{handle}")
}

pub fn passes_discovery_threshold(
    merged_prs: u64,
    reviewed_prs: u64,
    discovery: &DiscoveryConfig,
) -> bool {
    let ok_merged = discovery.min_merged_prs > 0 && merged_prs >= discovery.min_merged_prs;
    let ok_reviewed = discovery.min_reviewed_prs > 0 && reviewed_prs >= discovery.min_reviewed_prs;
    if discovery.min_merged_prs == 0 && discovery.min_reviewed_prs == 0 {
        merged_prs > 0 || reviewed_prs > 0
    } else {
        ok_merged || ok_reviewed
    }
}

fn prev_pkg_metrics(
    prev: Option<&UpstreamContribution>,
    reg: &str,
    name: &str,
) -> Option<PackageMetrics> {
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
        let pm = collect_crate(
            name,
            prev_pkg_metrics(prev, "crates.io", name).as_ref(),
            now,
            fetcher,
        );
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
        let pm = collect_pypi(
            name,
            prev_pkg_metrics(prev, "PyPI", name).as_ref(),
            now,
            fetcher,
        );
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
        let pm = collect_npm(
            name,
            prev_pkg_metrics(prev, "npm", name).as_ref(),
            now,
            fetcher,
        );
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
        let pm = collect_cran(
            name,
            prev_pkg_metrics(prev, "CRAN", name).as_ref(),
            now,
            fetcher,
        );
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

fn fetch_contributor_rank(
    repo: &str,
    handle: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
    out: &mut UpstreamContribution,
) -> bool {
    if !is_github_slug(repo) {
        return false;
    }
    let contribs_api = format!("https://api.github.com/repos/{repo}/contributors?per_page=100");
    let Some(arr) = fetcher
        .get_json(&contribs_api, tok)
        .and_then(|v| v.as_array().cloned())
    else {
        return false;
    };
    out.total_contributors = arr.len() as u32;
    let handle_lc = handle.to_lowercase();
    let mut found_rank = 0u32;
    let mut found_commits = 0u64;
    for (idx, item) in arr.iter().enumerate() {
        if let Some(login) = val_str(item.get("login"))
            && login.to_lowercase() == handle_lc
        {
            found_rank = (idx + 1) as u32;
            found_commits = val_u64(item.get("contributions"));
            break;
        }
    }
    out.contributor_rank = found_rank;
    if found_commits > 0 {
        out.commits = found_commits;
    }
    true
}

fn build_row_from_graphql(
    spec: &ContributionSpec,
    handle: &str,
    gql: &GraphqlRepoStats,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> UpstreamContribution {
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
    } else if !gql.repo_url.is_empty() {
        out.repo_url = gql.repo_url.clone();
    } else if !spec.repo.is_empty() {
        out.repo_url = format!("https://github.com/{}", spec.repo);
    }

    out.merged_prs_url = github_merged_prs_url(&spec.repo, handle);
    out.reviewed_prs_url = github_reviewed_prs_url(&spec.repo, handle);
    out.stars = gql.stars;
    out.forks = gql.forks;
    if !gql.primary_language.is_empty() {
        out.primary_language = gql.primary_language.clone();
    }
    out.merged_prs = gql.merged_prs;
    out.reviewed_prs = gql.reviewed_prs;
    if !gql.latest_merged_utc.is_empty() {
        out.latest_merged_utc = gql.latest_merged_utc.clone();
    }

    let packages = collect_attached_packages(spec, prev, now, fetcher);
    if !packages.is_empty() {
        out.ecosystem_downloads = saturating_sum(packages.iter().map(|p| p.downloads));
        out.packages = packages;
    }

    out.status = CollectorStatus::Ok;
    out.fetched_at = now.to_string();
    out
}

/// Batch-fetch exact repository metadata, merged PR counts, and peer review
/// counts (excluding self-reviews) for GitHub repositories via GraphQL.
fn batch_fetch_github_graphql(
    repos: &[String],
    handle: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> HashMap<String, GraphqlRepoStats> {
    let mut out = HashMap::new();
    if repos.is_empty() || handle.is_empty() {
        return out;
    }

    for (batch_idx, chunk) in repos.chunks(GRAPHQL_BATCH_SIZE).enumerate() {
        let mut parts = Vec::with_capacity(chunk.len());
        let mut valid_indices = Vec::with_capacity(chunk.len());
        for (i, slug) in chunk.iter().enumerate() {
            let Some((owner, name)) = slug.split_once('/').filter(|_| is_github_slug(slug)) else {
                continue;
            };
            let owner_lit = serde_json::to_string(owner).unwrap_or_default();
            let name_lit = serde_json::to_string(name).unwrap_or_default();
            let q_merged = serde_json::to_string(&format!(
                "repo:{slug} is:pr is:merged author:{handle} sort:updated-desc"
            ))
            .unwrap_or_default();
            let q_rev = serde_json::to_string(&format!(
                "repo:{slug} is:pr reviewed-by:{handle} -author:{handle}"
            ))
            .unwrap_or_default();
            parts.push(format!(
                "  r{i}: repository(owner: {owner_lit}, name: {name_lit}) {{\n\
                 \x20   url\n\
                 \x20   stargazerCount\n\
                 \x20   forkCount\n\
                 \x20   primaryLanguage {{ name }}\n\
                 \x20 }}\n\
                 \x20 m{i}: search(query: {q_merged}, type: ISSUE, first: 1) {{\n\
                 \x20   issueCount\n\
                 \x20   nodes {{ ... on PullRequest {{ mergedAt updatedAt }} }}\n\
                 \x20 }}\n\
                 \x20 v{i}: search(query: {q_rev}, type: ISSUE, first: 1) {{\n\
                 \x20   issueCount\n\
                 \x20 }}"
            ));
            valid_indices.push((i, slug));
        }

        if parts.is_empty() {
            continue;
        }
        let query = format!("query {{\n{}\n}}", parts.join("\n"));
        let body = json!({ "query": query });
        let Some(resp) = fetcher.post_json(GITHUB_GRAPHQL_URL, &body, tok) else {
            if batch_idx == 0 {
                // GraphQL unavailable or unauthenticated; abort early so REST fallback runs.
                break;
            }
            continue;
        };
        let Some(data) = resp.get("data").and_then(|v| v.as_object()) else {
            if batch_idx == 0 {
                break;
            }
            continue;
        };

        for (i, slug) in valid_indices {
            let repo_obj = data.get(&format!("r{i}"));
            let m_obj = data.get(&format!("m{i}"));
            let v_obj = data.get(&format!("v{i}"));
            let any_present = repo_obj.is_some_and(|v| v.is_object())
                || m_obj.is_some_and(|v| v.is_object())
                || v_obj.is_some_and(|v| v.is_object());
            if !any_present {
                continue;
            }
            let repo_url = repo_obj
                .and_then(|r| val_str(r.get("url")))
                .unwrap_or_else(|| format!("https://github.com/{slug}"));
            let stars = repo_obj
                .map(|r| val_u64(r.get("stargazerCount")))
                .unwrap_or(0);
            let forks = repo_obj.map(|r| val_u64(r.get("forkCount"))).unwrap_or(0);
            let primary_language = repo_obj
                .and_then(|r| r.get("primaryLanguage"))
                .and_then(|p| val_str(p.get("name")))
                .unwrap_or_default();
            let merged_prs = m_obj.map(|m| val_u64(m.get("issueCount"))).unwrap_or(0);
            let reviewed_prs = v_obj.map(|v| val_u64(v.get("issueCount"))).unwrap_or(0);
            let latest_merged_utc = m_obj
                .and_then(|m| m.get("nodes"))
                .and_then(|n| n.as_array())
                .and_then(|a| a.first())
                .and_then(|node| {
                    val_str(node.get("mergedAt")).or_else(|| val_str(node.get("updatedAt")))
                })
                .unwrap_or_default();

            out.insert(
                slug.to_lowercase(),
                GraphqlRepoStats {
                    repo_url,
                    stars,
                    forks,
                    primary_language,
                    merged_prs,
                    reviewed_prs,
                    latest_merged_utc,
                },
            );
        }
    }

    out
}

/// Collect live upstream contribution metrics for a single external repository
/// via GitHub REST API, with graceful cached fallback when offline or rate-limited.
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

    if spec.forge == "github" && !spec.repo.is_empty() && !is_github_slug(&spec.repo) {
        eprintln!(
            "[warn] GitHub is not queried: {:?} is not an owner/name repository",
            spec.repo
        );
    } else if spec.forge == "github" && !spec.repo.is_empty() && !handle.is_empty() {
        out.merged_prs_url = github_merged_prs_url(&spec.repo, handle);
        out.reviewed_prs_url = github_reviewed_prs_url(&spec.repo, handle);

        // 1. Repository metadata (stars, forks, primary language)
        let repo_url = format!("https://api.github.com/repos/{}", spec.repo);
        if let Some(meta) = fetcher.get_json(&repo_url, tok)
            && update(&mut out.stars, meta.get("stargazers_count"))
        {
            any_ok = true;
            update(&mut out.forks, meta.get("forks_count"));
            if let Some(html) = val_str(meta.get("html_url"))
                && spec.url.is_empty()
                && !html.is_empty()
            {
                out.repo_url = html;
            }
            if let Some(lang) = val_str(meta.get("language")) {
                out.primary_language = lang;
            }
        }

        // 2. Merged pull requests authored by `handle`
        let merged_api = format!(
            "https://api.github.com/search/issues?q=repo:{}+is:pr+is:merged+author:{handle}&sort=updated&order=desc&per_page=1",
            spec.repo
        );
        if let Some(res) = fetcher.get_json(&merged_api, tok)
            && update(&mut out.merged_prs, res.get("total_count"))
        {
            any_ok = true;
            if let Some(first) = res
                .get("items")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                && let Some(ts) =
                    val_str(first.get("closed_at")).or_else(|| val_str(first.get("updated_at")))
                && !ts.is_empty()
            {
                out.latest_merged_utc = ts;
            }
        }

        // 3. Other people's pull requests reviewed by `handle` (-author:{handle} excludes self-reviews)
        let reviewed_api = format!(
            "https://api.github.com/search/issues?q=repo:{}+is:pr+reviewed-by:{handle}+-author:{handle}&per_page=1",
            spec.repo
        );
        if let Some(res) = fetcher.get_json(&reviewed_api, tok)
            && update(&mut out.reviewed_prs, res.get("total_count"))
        {
            any_ok = true;
        }

        // 4. Contributor rank & commit count (top 100 contributors endpoint)
        if fetch_contributor_rank(&spec.repo, handle, tok, fetcher, &mut out) {
            any_ok = true;
        }
    }

    // 5. Optional upstream package ecosystem reach (tracked separately from owned totals)
    let packages = collect_attached_packages(spec, prev, now, fetcher);
    if !packages.is_empty() {
        let pkg_ok = packages.iter().any(|p| p.status == CollectorStatus::Ok);
        any_ok = any_ok || pkg_ok;
        out.ecosystem_downloads = saturating_sum(packages.iter().map(|p| p.downloads));
        out.packages = packages;
    }

    out.status = status_for(any_ok, prev.map(|p| p.status));
    if any_ok || out.fetched_at.is_empty() {
        out.fetched_at = now.to_string();
    }
    out
}

fn build_discovered_specs(
    candidates: Vec<String>,
    curated_specs: &[ContributionSpec],
) -> Vec<ContributionSpec> {
    let mut short_counts: HashMap<String, usize> = HashMap::new();
    for spec in curated_specs {
        *short_counts.entry(spec.name.to_lowercase()).or_insert(0) += 1;
        if let Some((_, short)) = spec.repo.split_once('/') {
            *short_counts.entry(short.to_lowercase()).or_insert(0) += 1;
        }
    }
    for repo in &candidates {
        let short = repo.rsplit('/').next().unwrap_or(repo);
        *short_counts.entry(short.to_lowercase()).or_insert(0) += 1;
    }

    candidates
        .into_iter()
        .map(|repo| {
            let short = repo.rsplit('/').next().unwrap_or(&repo).to_string();
            let name = if short_counts
                .get(&short.to_lowercase())
                .copied()
                .unwrap_or(0)
                > 1
            {
                repo.clone()
            } else {
                short
            };
            let slug = repo.to_lowercase().replace(['/', '_', ' '], "-");
            ContributionSpec {
                name,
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

#[allow(clippy::too_many_arguments)]
fn discover_via_graphql(
    handle: &str,
    discovery: &DiscoveryConfig,
    curated_repos: &HashSet<String>,
    excl_owners: &HashSet<String>,
    excl_repos: &HashSet<String>,
    now: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> Option<Vec<String>> {
    let end_year: u32 = now
        .get(..4)
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_else(|| Utc::now().format("%Y").to_string().parse().unwrap_or(2026));

    let start_year = if let Some(y) = discovery.since_year {
        y.clamp(2008, end_year)
    } else {
        let body = json!({
            "query": CREATED_AT_QUERY,
            "variables": { "login": handle }
        });
        let resp = fetcher.post_json(GITHUB_GRAPHQL_URL, &body, tok)?;
        let created = resp
            .get("data")
            .and_then(|d| d.get("user"))
            .and_then(|u| val_str(u.get("createdAt")))?;
        created
            .get(..4)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(2016)
            .clamp(2008, end_year)
    };

    let handle_lc = handle.to_lowercase();
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut any_year_ok = false;

    for year in start_year..=end_year {
        let body = json!({
            "query": CONTRIBUTIONS_COLLECTION_QUERY,
            "variables": {
                "login": handle,
                "from": format!("{year}-01-01T00:00:00Z"),
                "to": format!("{year}-12-31T23:59:59Z"),
            }
        });
        let Some(resp) = fetcher.post_json(GITHUB_GRAPHQL_URL, &body, tok) else {
            if !any_year_ok {
                return None;
            }
            continue;
        };
        let Some(cc) = resp
            .get("data")
            .and_then(|d| d.get("user"))
            .and_then(|u| u.get("contributionsCollection"))
        else {
            if !any_year_ok {
                return None;
            }
            continue;
        };
        any_year_ok = true;

        for field in [
            "pullRequestContributionsByRepository",
            "pullRequestReviewContributionsByRepository",
        ] {
            let Some(arr) = cc.get(field).and_then(|v| v.as_array()) else {
                continue;
            };
            for entry in arr {
                let Some(repo) = entry.get("repository") else {
                    continue;
                };
                if repo
                    .get("isPrivate")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    continue;
                }
                let Some(slug) = val_str(repo.get("nameWithOwner")) else {
                    continue;
                };
                let slug_lc = slug.to_lowercase();
                let owner_lc = repo
                    .get("owner")
                    .and_then(|o| val_str(o.get("login")))
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| slug_lc.split('/').next().unwrap_or_default().to_string());
                if owner_lc == handle_lc
                    || curated_repos.contains(&slug_lc)
                    || excl_owners.contains(&owner_lc)
                    || excl_repos.contains(&slug_lc)
                {
                    continue;
                }
                found.entry(slug_lc).or_insert(slug);
            }
        }
    }

    if !any_year_ok {
        return None;
    }
    Some(found.into_values().collect())
}

fn discover_via_rest(
    handle: &str,
    curated_repos: &HashSet<String>,
    excl_owners: &HashSet<String>,
    excl_repos: &HashSet<String>,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let handle_lc = handle.to_lowercase();

    for page in 1..=3usize {
        let url = format!(
            "https://api.github.com/search/issues?q=is:pr+is:merged+author:{handle}+-user:{handle}&sort=updated&order=desc&per_page=100&page={page}"
        );
        let Some(data) = fetcher.get_json(&url, tok) else {
            break;
        };
        let Some(items) = data.get("items").and_then(|v| v.as_array()) else {
            break;
        };
        if items.is_empty() {
            break;
        }
        for item in items {
            let Some(repo_api) = val_str(item.get("repository_url")) else {
                continue;
            };
            let Some(slug) = repo_api.strip_prefix("https://api.github.com/repos/") else {
                continue;
            };
            let slug_lc = slug.to_lowercase();
            let owner_lc = slug_lc.split('/').next().unwrap_or_default().to_string();
            if owner_lc == handle_lc
                || curated_repos.contains(&slug_lc)
                || excl_owners.contains(&owner_lc)
                || excl_repos.contains(&slug_lc)
            {
                continue;
            }
            *counts.entry(slug.to_string()).or_insert(0) += 1;
        }
        if items.len() < 100 {
            break;
        }
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().map(|(slug, _)| slug).collect()
}

/// Discover external public repositories where `handle` has authored or reviewed PRs.
/// Uses multi-year GitHub GraphQL `contributionsCollection` when available, falling
/// back to multi-page REST Search when unauthenticated.
pub fn discover_external_repos(
    handle: &str,
    discovery: &DiscoveryConfig,
    curated_repos: &HashSet<String>,
    fetcher: &dyn HttpFetcher,
) -> Vec<ContributionSpec> {
    let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    discover_external_repos_at(handle, discovery, &[], curated_repos, &now, fetcher)
}

fn discover_external_repos_at(
    handle: &str,
    discovery: &DiscoveryConfig,
    curated_specs: &[ContributionSpec],
    curated_repos: &HashSet<String>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> Vec<ContributionSpec> {
    if !discovery.enabled || handle.is_empty() {
        return Vec::new();
    }
    let token = github_token();
    let tok = token.as_deref();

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

    let candidates = discover_via_graphql(
        handle,
        discovery,
        curated_repos,
        &excl_owners,
        &excl_repos,
        now,
        tok,
        fetcher,
    )
    .unwrap_or_else(|| {
        discover_via_rest(
            handle,
            curated_repos,
            &excl_owners,
            &excl_repos,
            tok,
            fetcher,
        )
    });

    build_discovered_specs(candidates, curated_specs)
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
    let maintainer_count = items.iter().filter(|c| c.is_maintainer_role()).count() as u32;

    ContributionsTotals {
        project_count: items.len() as u32,
        ok_count,
        merged_prs: saturating_sum(items.iter().map(|c| c.merged_prs)),
        reviewed_prs: saturating_sum(items.iter().map(|c| c.reviewed_prs)),
        commits: saturating_sum(items.iter().map(|c| c.commits)),
        upstream_stars: saturating_sum(items.iter().map(|c| c.stars)),
        upstream_ecosystem_downloads: saturating_sum(items.iter().map(|c| c.ecosystem_downloads)),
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
    let token = github_token();
    let tok = token.as_deref();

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

    let discovered = discover_external_repos_at(
        &profile.handle,
        discovery,
        specs,
        &curated_repos,
        now,
        fetcher,
    );

    // Collect all GitHub repo slugs across curated + discovered for batched GraphQL verification
    let mut all_gh_repos: Vec<String> = Vec::with_capacity(specs.len() + discovered.len());
    for spec in specs.iter().chain(discovered.iter()) {
        if spec.forge == "github" && !spec.repo.is_empty() {
            all_gh_repos.push(spec.repo.clone());
        }
    }
    let gql_map = batch_fetch_github_graphql(&all_gh_repos, &profile.handle, tok, fetcher);

    // 1. Curated entries (always included, always track committer rank)
    let mut curated_rows = Vec::with_capacity(specs.len());
    for spec in specs {
        let prev = prev_by_repo
            .get(&spec.repo.to_lowercase())
            .or_else(|| prev_by_slug.get(&spec.slug.to_lowercase()))
            .copied();
        let mut row = if spec.forge == "github"
            && let Some(gql) = gql_map.get(&spec.repo.to_lowercase())
        {
            let mut r = build_row_from_graphql(spec, &profile.handle, gql, prev, now, fetcher);
            fetch_contributor_rank(&spec.repo, &profile.handle, tok, fetcher, &mut r);
            r
        } else {
            collect_upstream_contribution(spec, &profile.handle, prev, now, fetcher)
        };
        if row.repo_url.is_empty() && spec.forge == "github" && !spec.repo.is_empty() {
            row.repo_url = format!("https://github.com/{}", spec.repo);
        }
        curated_rows.push(row);
    }

    // 2. Discovered entries (verified via GraphQL batch or REST fallback, filtered by threshold)
    let mut discovered_rows = Vec::with_capacity(discovered.len());
    for spec in &discovered {
        let prev = prev_by_repo
            .get(&spec.repo.to_lowercase())
            .or_else(|| prev_by_slug.get(&spec.slug.to_lowercase()))
            .copied();
        let row = if let Some(gql) = gql_map.get(&spec.repo.to_lowercase()) {
            build_row_from_graphql(spec, &profile.handle, gql, prev, now, fetcher)
        } else {
            collect_upstream_contribution(spec, &profile.handle, prev, now, fetcher)
        };
        if passes_discovery_threshold(row.merged_prs, row.reviewed_prs, discovery) {
            discovered_rows.push(row);
        }
    }

    sort_contributions(&mut discovered_rows);
    if discovery.max_discovered > 0 && discovered_rows.len() > discovery.max_discovered {
        discovered_rows.truncate(discovery.max_discovered);
    }

    // Fetch committer rank selectively for top discovered repositories
    let rank_limit = discovery.track_rank_limit.min(discovered_rows.len());
    for row in discovered_rows.iter_mut().take(rank_limit) {
        if row.contributor_rank == 0 && row.commits == 0 && !row.repo.is_empty() {
            let repo = row.repo.clone();
            fetch_contributor_rank(&repo, &profile.handle, tok, fetcher, row);
        }
    }

    let mut rows = Vec::with_capacity(curated_rows.len() + discovered_rows.len());
    rows.extend(curated_rows);
    rows.extend(discovered_rows);

    sort_contributions(&mut rows);
    let totals = compute_contributions_totals(&rows);
    (rows, totals)
}

fn load_previous_contributions(
    json_path: &Path,
    capnp_path: Option<&Path>,
) -> Vec<UpstreamContribution> {
    let (newest, _) = read_copies(json_path, capnp_path, decode_contributions_packed, |snap| {
        snap.updated_utc.as_str()
    });
    newest.map(|snap| snap.contributions).unwrap_or_default()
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

    let json_text = serde_json::to_string_pretty(&snap)? + "\n";
    atomic_write(&json_abs, json_text.as_bytes())?;

    if let Some(ref cp_abs) = capnp_abs {
        atomic_write(cp_abs, &encode_contributions_packed(&snap)?)?;
    }

    if let Some(ref svg_rel) = cfg.svg_path {
        let svg_abs = cfg.root_dir.join(svg_rel);
        atomic_write(&svg_abs, render_contributions_svg(&snap).as_bytes())?;
    }

    if cfg.format != "json" {
        let page_abs = cfg.root_dir.join(&cfg.page_path);
        let content = match cfg.format.as_str() {
            "latex" => render_cv(&snap, CvFormat::Latex, &CvRenderOptions::default()),
            "typst" => render_cv(&snap, CvFormat::Typst, &CvRenderOptions::default()),
            "json-resume" => render_cv(&snap, CvFormat::JsonResume, &CvRenderOptions::default()),
            "html" => render_cv(&snap, CvFormat::Html, &CvRenderOptions::default()),
            "prose" => render_cv(&snap, CvFormat::Prose, &CvRenderOptions::default()),
            _ => render_contributions_page(cfg, &snap),
        };
        atomic_write(&page_abs, content.as_bytes())?;
    }

    write_cv_outputs(&snap, &cfg.cv, &cfg.root_dir)?;

    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::fs;
    use std::sync::Mutex;
    use tempfile::TempDir;

    #[test]
    fn a_stale_capnp_copy_does_not_replace_newer_contributions() {
        let dir = TempDir::new().unwrap();
        let json_path = dir.path().join("contributions.json");
        let capnp_path = dir.path().join("contributions.capnp.bin");
        let snapshot = |updated_utc: &str, merged_prs: u64| ContributionsSnapshot {
            updated_utc: updated_utc.into(),
            contributions: vec![UpstreamContribution {
                slug: "widgets".into(),
                merged_prs,
                ..Default::default()
            }],
            ..Default::default()
        };
        let newer = snapshot("2026-12-15T06:00:00Z", 9);
        let older = snapshot("2026-12-08T06:00:00Z", 4);
        for (json, capnp) in [(&newer, &older), (&older, &newer)] {
            fs::write(&json_path, serde_json::to_vec(json).unwrap()).unwrap();
            fs::write(&capnp_path, encode_contributions_packed(capnp).unwrap()).unwrap();
            let prev = load_previous_contributions(&json_path, Some(&capnp_path));
            assert_eq!(prev, newer.contributions);
        }
    }

    /// Refuses every request and records its URL or its GraphQL query.
    #[derive(Default)]
    struct Offline(Mutex<Vec<String>>);

    impl HttpFetcher for Offline {
        fn get_json(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Value> {
            self.0.lock().unwrap().push(url.to_string());
            None
        }

        fn get_bytes(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Vec<u8>> {
            self.0.lock().unwrap().push(url.to_string());
            None
        }

        fn post_json(&self, _url: &str, body: &Value, _auth: Option<&str>) -> Option<Value> {
            self.0.lock().unwrap().push(body.to_string());
            None
        }
    }

    fn curated(repo: &str) -> ContributionSpec {
        ContributionSpec {
            name: repo.into(),
            slug: repo.into(),
            repo: repo.into(),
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
    }

    #[test]
    fn github_is_not_asked_about_a_repository_that_is_not_owner_name() {
        let profile = ContributorProfile {
            handle: "octocat".into(),
            ..Default::default()
        };
        let collect = |repo: &str| {
            let offline = Offline::default();
            let (rows, _) = collect_contributions_batch(
                &profile,
                &[curated(repo)],
                &DiscoveryConfig::default(),
                &[],
                "2026-12-15T06:00:00Z",
                &offline,
            );
            assert_eq!(rows[0].status, CollectorStatus::Error, "{repo}");
            offline.0.into_inner().unwrap()
        };
        for repo in ["../user", "acme/../../user", "acme/widgets is:private"] {
            assert_eq!(collect(repo), Vec::<String>::new(), "{repo}");
        }
        assert!(!collect("acme/widgets").is_empty());
    }

    #[test]
    fn contribution_totals_stop_at_the_largest_counter() {
        let row = |merged_prs: u64, stars: u64| UpstreamContribution {
            merged_prs,
            stars,
            ..Default::default()
        };
        let totals = compute_contributions_totals(&[row(u64::MAX, 3), row(5, 4)]);
        assert_eq!(totals.merged_prs, u64::MAX);
        assert_eq!(totals.upstream_stars, 7);
    }
}
