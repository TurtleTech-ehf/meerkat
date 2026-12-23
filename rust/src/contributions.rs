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
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::collectors::{
    collect_conda_forge, collect_cran, collect_crate, collect_npm, collect_pypi, count,
    github_token, is_github_slug, status_for, update, val_str,
};
use crate::config::{ContributionSpec, ContributionsConfig, DiscoveryConfig};
use crate::coverage::{Gap, Updated, contribution_gaps, gap};
use crate::cv::{CvFormat, CvRenderOptions, render_cv, write_cv_outputs};
use crate::fetch::{atomic_write, read_copies};
use crate::http::{HttpFetcher, encode_component, encode_path};
use crate::model::{
    CollectorStatus, ContributionsSnapshot, ContributionsTotals, ContributorProfile,
    PackageMetrics, UpstreamContribution, UpstreamPackageReach, saturating_sum,
};
use crate::render::render_contributions_page;
use crate::svg::render_contributions_svg;
use crate::wire::{decode_contributions_packed, encode_contributions_packed};

const GITHUB_GRAPHQL_URL: &str = "https://api.github.com/graphql";
const GRAPHQL_BATCH_SIZE: usize = 10;
/// GitHub links only the first 500 author addresses of a repository to accounts and lists nobody
/// past them.
const CONTRIBUTOR_PAGES: usize = 5;
/// GitHub returns at most this many repositories for one kind of contribution in one year.
const REPOSITORIES_PER_YEAR: usize = 100;
const GITHUB_LAUNCH_YEAR: u32 = 2008;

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
        }
      }
      pullRequestReviewContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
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

/// What one GraphQL lookup says about many repositories. The keys are the names that were asked
/// for, and every name is in lowercase.
#[derive(Debug, Default)]
struct GraphqlBatch {
    stats: HashMap<String, GraphqlRepoStats>,
    /// The current names of the repositories that were renamed or transferred.
    moved: HashMap<String, String>,
    /// Whether GitHub called a repository private. Without an answer a name is missing here.
    private: HashMap<String, bool>,
}

pub fn github_merged_prs_url(repo: &str, handle: &str) -> String {
    let (repo, handle) = (encode_path(repo), encode_component(handle));
    format!("https://github.com/{repo}/pulls?q=is%3Apr+is%3Amerged+author%3A{handle}")
}

pub fn github_reviewed_prs_url(repo: &str, handle: &str) -> String {
    let (repo, handle) = (encode_path(repo), encode_component(handle));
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
        // npm and CRAN rows show the last month as their downloads.
        last_month: p.downloads,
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
            downloads: pm.last_month,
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
            downloads: pm.last_month,
            dependent_packages: pm.dependent_packages,
            status: pm.status,
        });
    }
    pkgs
}

/// Look up the committer rank and the commit count of `handle`. The list is sorted by commits
/// and read until the handle shows up. A list that cannot be read keeps the last rank.
fn update_contributor_rank(
    row: &mut UpstreamContribution,
    handle: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) {
    if !is_github_slug(&row.repo) {
        return;
    }
    let mut listed = 0;
    for page in 1..=CONTRIBUTOR_PAGES {
        let url = format!(
            "https://api.github.com/repos/{}/contributors?per_page=100&page={page}",
            row.repo
        );
        let reply = fetcher.get_json(&url, tok);
        let Some(people) = reply.as_ref().and_then(|v| v.as_array()) else {
            return;
        };
        let found = people.iter().enumerate().find(|(_, person)| {
            val_str(person.get("login")).is_some_and(|login| login.eq_ignore_ascii_case(handle))
        });
        if let Some((above, person)) = found {
            row.contributor_rank = (listed + above + 1) as u32;
            row.total_contributors = (listed + people.len()) as u32;
            update(&mut row.commits, person.get("contributions"));
            return;
        }
        listed += people.len();
        if people.len() < 100 {
            break;
        }
    }
    row.contributor_rank = 0;
    row.total_contributors = listed as u32;
}

/// The previous row under what the configuration says today. Its packages are collected anew.
fn row_from_spec(
    spec: &ContributionSpec,
    prev: Option<&UpstreamContribution>,
) -> UpstreamContribution {
    UpstreamContribution {
        name: spec.name.clone(),
        slug: spec.slug.clone(),
        repo: spec.repo.clone(),
        forge: spec.forge.clone(),
        role: spec.role.clone(),
        area: spec.area.clone(),
        note: spec.note.clone(),
        since: spec.since.clone(),
        highlights: spec.highlights.clone(),
        packages: Vec::new(),
        ecosystem_downloads: 0,
        ..prev.cloned().unwrap_or_default()
    }
}

/// Collect the packages of a row. `true` when at least one registry answered.
fn update_packages(
    out: &mut UpstreamContribution,
    spec: &ContributionSpec,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> bool {
    out.packages = collect_attached_packages(spec, prev, now, fetcher);
    out.ecosystem_downloads = saturating_sum(out.packages.iter().map(|p| p.downloads));
    out.packages.iter().any(|p| p.status == CollectorStatus::Ok)
}

fn build_row_from_graphql(
    spec: &ContributionSpec,
    handle: &str,
    gql: &GraphqlRepoStats,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> UpstreamContribution {
    let mut out = row_from_spec(spec, prev);
    out.repo_url = if spec.url.is_empty() {
        gql.repo_url.clone()
    } else {
        spec.url.clone()
    };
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

    update_packages(&mut out, spec, prev, now, fetcher);
    out.status = CollectorStatus::Ok;
    out.fetched_at = now.to_string();
    out
}

/// The errors of a GraphQL reply.
fn graphql_errors(reply: &Value) -> &[Value] {
    reply
        .get("errors")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// Batch-fetch exact repository metadata, merged PR counts, and peer review
/// counts (excluding self-reviews) for GitHub repositories via GraphQL. A repository
/// has no numbers unless all of them arrived, so the REST lookup can answer for it.
fn batch_fetch_github_graphql(
    repos: &[String],
    handle: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> GraphqlBatch {
    let mut out = GraphqlBatch::default();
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
                 \x20   nameWithOwner\n\
                 \x20   isPrivate\n\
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

        // An error without a path is about the whole reply, as when GitHub cuts a query short.
        let errors = graphql_errors(&resp);
        let failed = |alias: &str| {
            errors.iter().any(|error| {
                error
                    .pointer("/path/0")
                    .is_none_or(|part| part.as_str() == Some(alias))
            })
        };
        for (i, slug) in valid_indices {
            let part = |kind: char| {
                let alias = format!("{kind}{i}");
                data.get(&alias)
                    .filter(|v| v.is_object() && !failed(&alias))
            };
            let Some(repo) = part('r') else {
                continue;
            };
            if let Some(private) = repo.get("isPrivate").and_then(|v| v.as_bool()) {
                out.private.insert(slug.to_lowercase(), private);
            }
            // A search finds nothing under a former name, unlike the lookup of a repository.
            if let Some(name) = val_str(repo.get("nameWithOwner"))
                .filter(|name| is_github_slug(name) && !name.eq_ignore_ascii_case(slug))
            {
                out.moved.insert(slug.to_lowercase(), name.to_lowercase());
                continue;
            }
            let (Some(merged), Some(reviewed)) = (part('m'), part('v')) else {
                continue;
            };
            let (Some(stars), Some(forks), Some(merged_prs), Some(reviewed_prs)) = (
                count(repo.get("stargazerCount")),
                count(repo.get("forkCount")),
                count(merged.get("issueCount")),
                count(reviewed.get("issueCount")),
            ) else {
                continue;
            };
            let repo_url =
                val_str(repo.get("url")).unwrap_or_else(|| format!("https://github.com/{slug}"));
            let primary_language = repo
                .get("primaryLanguage")
                .and_then(|p| val_str(p.get("name")))
                .unwrap_or_default();
            let latest_merged_utc = merged
                .get("nodes")
                .and_then(|n| n.as_array())
                .and_then(|a| a.first())
                .and_then(|node| {
                    val_str(node.get("mergedAt")).or_else(|| val_str(node.get("updatedAt")))
                })
                .unwrap_or_default();

            out.stats.insert(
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

/// The total of a search reply, or `None` when GitHub gave up before it had seen every match.
fn search_total(reply: &Value) -> Option<&Value> {
    let cut_short = reply
        .get("incomplete_results")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    reply.get("total_count").filter(|_| !cut_short)
}

/// Whether a reply about a repository says that everybody can read it. A token may see private
/// repositories, so an answer alone proves nothing.
fn is_public(meta: &Value) -> Option<bool> {
    meta.get("private").and_then(|v| v.as_bool()).map(|v| !v)
}

/// What the REST lookup says about one repository.
struct RestAnswer {
    row: UpstreamContribution,
    /// The name GitHub has for the repository now.
    current: String,
    /// GitHub called the repository private.
    private: bool,
}

/// Collect live upstream contribution metrics for a single external repository
/// via GitHub REST API, with graceful cached fallback when offline or rate-limited.
/// A GitHub row is `Ok` when its repository, merged and reviewed numbers were all read.
pub fn collect_upstream_contribution(
    spec: &ContributionSpec,
    handle: &str,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> UpstreamContribution {
    collect_via_rest(spec, handle, prev, now, fetcher).row
}

fn collect_via_rest(
    spec: &ContributionSpec,
    handle: &str,
    prev: Option<&UpstreamContribution>,
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> RestAnswer {
    let token = github_token();
    let tok = token.as_deref();

    let mut out = row_from_spec(spec, prev);
    let mut current = spec.repo.clone();
    let mut private = false;
    if !spec.url.is_empty() {
        out.repo_url = spec.url.clone();
    } else if spec.forge == "github" && !spec.repo.is_empty() {
        out.repo_url = format!("https://github.com/{}", spec.repo);
    }

    let on_github = spec.forge == "github" && !spec.repo.is_empty() && !handle.is_empty();
    let mut measured = false;

    if on_github && !is_github_slug(&spec.repo) {
        eprintln!(
            "[warn] GitHub is not queried: {:?} is not an owner/name repository",
            spec.repo
        );
    } else if on_github {
        out.merged_prs_url = github_merged_prs_url(&spec.repo, handle);
        out.reviewed_prs_url = github_reviewed_prs_url(&spec.repo, handle);

        // 1. Repository metadata (stars, forks, primary language)
        let repo_url = format!("https://api.github.com/repos/{}", spec.repo);
        let mut has_repo = false;
        let meta = fetcher.get_json(&repo_url, tok);
        private = meta.as_ref().and_then(is_public) == Some(false);
        if let Some(meta) = meta
            && update(&mut out.stars, meta.get("stargazers_count"))
        {
            has_repo = true;
            // GitHub answers for a former name too, but the searches below do not.
            if let Some(name) = val_str(meta.get("full_name")).filter(|name| is_github_slug(name)) {
                current = name;
            }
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
        let author = encode_component(handle);
        let merged_api = format!(
            "https://api.github.com/search/issues?q=repo:{current}+is:pr+is:merged+author:{author}&sort=updated&order=desc&per_page=1"
        );
        let mut has_merged = false;
        if let Some(res) = fetcher.get_json(&merged_api, tok)
            && update(&mut out.merged_prs, search_total(&res))
        {
            has_merged = true;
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
            "https://api.github.com/search/issues?q=repo:{current}+is:pr+reviewed-by:{author}+-author:{author}&per_page=1"
        );
        let has_reviewed = fetcher
            .get_json(&reviewed_api, tok)
            .is_some_and(|res| update(&mut out.reviewed_prs, search_total(&res)));

        // The same holds for the searches here, and nobody is left to ask after them.
        let had_some = prev.is_some_and(|p| p.merged_prs > 0 || p.reviewed_prs > 0);
        let has_none = out.merged_prs == 0 && out.reviewed_prs == 0;
        if had_some && has_none {
            out.merged_prs = prev.map_or(0, |p| p.merged_prs);
            out.reviewed_prs = prev.map_or(0, |p| p.reviewed_prs);
        }
        measured = has_repo && has_merged && has_reviewed && !(had_some && has_none);

        // 4. Contributor rank & commit count. GitHub never lists the contributors of a very large
        // repository, so this does not decide the status.
        update_contributor_rank(&mut out, handle, tok, fetcher);
    }

    // 5. Optional upstream package ecosystem reach (tracked separately from owned totals)
    let has_packages = update_packages(&mut out, spec, prev, now, fetcher);

    let ok = if on_github { measured } else { has_packages };
    out.status = match status_for(ok, prev.map(|p| p.status)) {
        // Without a repository on GitHub and without packages nothing was asked, so nothing failed.
        CollectorStatus::Error if !on_github && out.packages.is_empty() => CollectorStatus::Skipped,
        status => status,
    };
    if ok || out.fetched_at.is_empty() {
        out.fetched_at = now.to_string();
    }
    RestAnswer {
        row: out,
        current,
        private,
    }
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

/// Repositories that discovery leaves out: those of the contributor, the curated ones and the
/// excluded ones.
struct LeftOut<'a> {
    handle: String,
    curated: &'a HashSet<String>,
    owners: HashSet<String>,
    repos: HashSet<String>,
}

impl<'a> LeftOut<'a> {
    fn new(handle: &str, discovery: &DiscoveryConfig, curated: &'a HashSet<String>) -> Self {
        let lowercase = |names: &[String]| -> HashSet<String> {
            names.iter().map(|name| name.to_lowercase()).collect()
        };
        Self {
            handle: handle.to_lowercase(),
            curated,
            owners: lowercase(&discovery.exclude_owners),
            repos: lowercase(&discovery.exclude_repos),
        }
    }

    fn contains(&self, repo: &str) -> bool {
        let repo = repo.to_lowercase();
        let owner = repo.split('/').next().unwrap_or_default();
        owner == self.handle
            || self.curated.contains(&repo)
            || self.owners.contains(owner)
            || self.repos.contains(&repo)
    }
}

/// What a discovery run came across, and which kinds of contribution it could go through to the
/// end.
struct Discovered {
    repos: Vec<String>,
    merged_complete: bool,
    reviews_complete: bool,
    /// A request had no complete answer. Without this an incomplete run went as far as it can.
    failed: bool,
}

fn discover_via_graphql(
    handle: &str,
    discovery: &DiscoveryConfig,
    left_out: &LeftOut,
    now: &str,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> Option<Discovered> {
    let end_year: u32 = now
        .get(..4)
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_else(|| Utc::now().format("%Y").to_string().parse().unwrap_or(2026));
    if end_year < GITHUB_LAUNCH_YEAR {
        return None;
    }

    let start_year = if let Some(y) = discovery.since_year {
        y.clamp(GITHUB_LAUNCH_YEAR, end_year)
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
            .clamp(GITHUB_LAUNCH_YEAR, end_year)
    };

    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let (mut merged_complete, mut reviews_complete) = (true, true);
    let (mut merged_seen, mut reviews_seen) = (false, false);
    let mut any_year_ok = false;
    let mut failed = false;

    for year in start_year..=end_year {
        let body = json!({
            "query": CONTRIBUTIONS_COLLECTION_QUERY,
            "variables": {
                "login": handle,
                "from": format!("{year}-01-01T00:00:00Z"),
                "to": format!("{year}-12-31T23:59:59Z"),
            }
        });
        let resp = fetcher
            .post_json(GITHUB_GRAPHQL_URL, &body, tok)
            .unwrap_or_default();
        let Some(cc) = resp
            .pointer("/data/user/contributionsCollection")
            .filter(|v| v.is_object())
        else {
            if !any_year_ok {
                return None;
            }
            (merged_complete, reviews_complete) = (false, false);
            failed = true;
            continue;
        };
        any_year_ok = true;
        // A reply with an error may lack repositories.
        let whole = graphql_errors(&resp).is_empty();
        failed |= !whole;

        for (field, complete, seen) in [
            (
                "pullRequestContributionsByRepository",
                &mut merged_complete,
                &mut merged_seen,
            ),
            (
                "pullRequestReviewContributionsByRepository",
                &mut reviews_complete,
                &mut reviews_seen,
            ),
        ] {
            let entries = cc.get(field).and_then(|v| v.as_array());
            failed |= entries.is_none();
            *seen |= entries.is_some_and(|e| !e.is_empty());
            *complete &= whole && entries.is_some_and(|e| e.len() < REPOSITORIES_PER_YEAR);
            for entry in entries.into_iter().flatten() {
                let Some(repo) = entry.get("repository") else {
                    continue;
                };
                // A token may see private repositories. Publish only what GitHub calls public.
                if repo.get("isPrivate").and_then(|v| v.as_bool()) != Some(false) {
                    continue;
                }
                let Some(slug) = val_str(repo.get("nameWithOwner")) else {
                    continue;
                };
                if !left_out.contains(&slug) {
                    found.entry(slug.to_lowercase()).or_insert(slug);
                }
            }
        }
    }

    // Contributions of a kind do not disappear all at once. When no year has any, the reply is
    // empty rather than complete, and says nothing about the projects that are published.
    any_year_ok.then(|| Discovered {
        repos: found.into_values().collect(),
        merged_complete: merged_complete && merged_seen,
        reviews_complete: reviews_complete && reviews_seen,
        failed,
    })
}

fn discover_via_rest(
    handle: &str,
    left_out: &LeftOut,
    tok: Option<&str>,
    fetcher: &dyn HttpFetcher,
) -> Discovered {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut seen = 0;
    let mut merged_complete = false;
    let mut failed = true;
    let handle = encode_component(handle);

    for page in 1..=3usize {
        let url = format!(
            "https://api.github.com/search/issues?q=is:pr+is:merged+author:{handle}+-user:{handle}+is:public&sort=updated&order=desc&per_page=100&page={page}"
        );
        let data = fetcher.get_json(&url, tok).unwrap_or_default();
        failed = search_total(&data).is_none();
        let Some(items) = data.get("items").and_then(|v| v.as_array()) else {
            failed = true;
            break;
        };
        seen += items.len() as u64;
        merged_complete =
            count(search_total(&data)).is_some_and(|total| total > 0 && seen >= total);
        for item in items {
            let Some(repo_api) = val_str(item.get("repository_url")) else {
                continue;
            };
            let Some(slug) = repo_api.strip_prefix("https://api.github.com/repos/") else {
                continue;
            };
            if !left_out.contains(slug) {
                *counts.entry(slug.to_string()).or_insert(0) += 1;
            }
        }
        if items.len() < 100 {
            break;
        }
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Discovered {
        repos: ranked.into_iter().map(|(slug, _)| slug).collect(),
        merged_complete,
        // This search covers authored pull requests only.
        reviews_complete: false,
        failed,
    }
}

/// Projects beyond the curated list.
#[derive(Default)]
struct DiscoveredProjects {
    /// Seen by this run.
    found: Vec<ContributionSpec>,
    /// Published before, and out of sight of this run.
    kept: Vec<ContributionSpec>,
    failed: bool,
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
    discover_projects(handle, discovery, &[], curated_repos, &[], &now, fetcher).found
}

/// Discover projects, and name the previous ones that this run could not have come across.
fn discover_projects(
    handle: &str,
    discovery: &DiscoveryConfig,
    curated_specs: &[ContributionSpec],
    curated_repos: &HashSet<String>,
    prev_items: &[UpstreamContribution],
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> DiscoveredProjects {
    if !discovery.enabled || handle.is_empty() {
        return DiscoveredProjects::default();
    }
    let token = github_token();
    let tok = token.as_deref();

    let left_out = LeftOut::new(handle, discovery, curated_repos);
    let Discovered {
        mut repos,
        merged_complete,
        reviews_complete,
        failed,
    } = discover_via_graphql(handle, discovery, &left_out, now, tok, fetcher)
        .unwrap_or_else(|| discover_via_rest(handle, &left_out, tok, fetcher));

    let found = repos.len();
    for row in prev_items {
        let out_of_sight = if row.merged_prs > 0 {
            !merged_complete
        } else {
            !reviews_complete
        };
        if out_of_sight
            && is_github_slug(&row.repo)
            && !left_out.contains(&row.repo)
            && !repos
                .iter()
                .any(|repo| repo.eq_ignore_ascii_case(&row.repo))
        {
            repos.push(row.repo.clone());
        }
    }
    let mut specs = build_discovered_specs(repos, curated_specs);
    let kept = specs.split_off(found);
    DiscoveredProjects {
        found: specs,
        kept,
        failed,
    }
}

/// Most merged pull requests first, then most reviews, most stars and the name.
pub(crate) fn by_activity(a: &UpstreamContribution, b: &UpstreamContribution) -> Ordering {
    b.merged_prs
        .cmp(&a.merged_prs)
        .then_with(|| b.reviewed_prs.cmp(&a.reviewed_prs))
        .then_with(|| b.stars.cmp(&a.stars))
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
}

pub fn sort_contributions(items: &mut [UpstreamContribution]) {
    items.sort_by(by_activity);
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
    let batch = collect_batch(profile, specs, discovery, prev_items, now, fetcher);
    (batch.rows, batch.totals)
}

/// The projects of one run, and what kept the list from being complete.
pub(crate) struct ContributionsBatch {
    pub(crate) rows: Vec<UpstreamContribution>,
    pub(crate) totals: ContributionsTotals,
    pub(crate) gaps: Vec<Gap>,
}

pub(crate) fn collect_batch(
    profile: &ContributorProfile,
    specs: &[ContributionSpec],
    discovery: &DiscoveryConfig,
    prev_items: &[UpstreamContribution],
    now: &str,
    fetcher: &dyn HttpFetcher,
) -> ContributionsBatch {
    let token = github_token();
    let tok = token.as_deref();

    // The slug decides only when a repository is missing. Two different repositories under one
    // slug are two projects, and so are two of the same name on different forges. One must not
    // inherit the numbers of the other.
    let previous = |spec: &ContributionSpec| {
        let mut rows = prev_items
            .iter()
            .filter(|c| c.forge.is_empty() || c.forge == spec.forge);
        rows.clone()
            .find(|c| !c.repo.is_empty() && c.repo.eq_ignore_ascii_case(&spec.repo))
            .or_else(|| {
                rows.find(|c| {
                    c.slug.eq_ignore_ascii_case(&spec.slug)
                        && (c.repo.is_empty() || spec.repo.is_empty())
                        && (spec.url.is_empty() || c.repo_url.is_empty() || c.repo_url == spec.url)
                })
            })
    };

    let curated_repos: HashSet<String> = specs
        .iter()
        .filter(|s| s.forge == "github" && !s.repo.is_empty())
        .map(|s| s.repo.to_lowercase())
        .collect();

    let discovered = discover_projects(
        &profile.handle,
        discovery,
        specs,
        &curated_repos,
        prev_items,
        now,
        fetcher,
    );

    // Collect all GitHub repo slugs across curated + discovered for batched GraphQL verification
    let all_gh_repos: Vec<String> = specs
        .iter()
        .chain(&discovered.found)
        .chain(&discovered.kept)
        .filter(|spec| spec.forge == "github" && !spec.repo.is_empty())
        .map(|spec| spec.repo.clone())
        .collect();
    let GraphqlBatch {
        stats,
        moved,
        private,
    } = batch_fetch_github_graphql(&all_gh_repos, &profile.handle, tok, fetcher);

    // A search that finds nothing at all where there was something may just have no index. Then
    // the numbers do not count, and the REST lookup gives a second answer.
    let trusted = |spec: &ContributionSpec, prev: Option<&UpstreamContribution>| {
        let gql = stats.get(&spec.repo.to_lowercase())?;
        let had_some = prev.is_some_and(|p| p.merged_prs > 0 || p.reviewed_prs > 0);
        let has_none = gql.merged_prs == 0 && gql.reviewed_prs == 0;
        (!(had_some && has_none)).then_some(gql)
    };

    // The former and current names of the projects below. A project under both has one row.
    let mut listed = curated_repos;

    // 1. Curated entries (always included, always track committer rank)
    let mut curated_rows = Vec::with_capacity(specs.len());
    for spec in specs {
        let prev = previous(spec);
        let mut row = if spec.forge == "github"
            && let Some(gql) = trusted(spec, prev)
        {
            let mut r = build_row_from_graphql(spec, &profile.handle, gql, prev, now, fetcher);
            update_contributor_rank(&mut r, &profile.handle, tok, fetcher);
            r
        } else {
            let answer = collect_via_rest(spec, &profile.handle, prev, now, fetcher);
            listed.insert(answer.current.to_lowercase());
            answer.row
        };
        listed.extend(moved.get(&spec.repo.to_lowercase()).cloned());
        if row.repo_url.is_empty() && spec.forge == "github" && !spec.repo.is_empty() {
            row.repo_url = format!("https://github.com/{}", spec.repo);
        }
        curated_rows.push(row);
    }

    // 2. Discovered entries (verified via GraphQL batch or REST fallback, filtered by threshold)
    let mut discovered_rows = Vec::with_capacity(discovered.found.len() + discovered.kept.len());
    let mut without_rank: HashSet<String> = HashSet::new();
    for spec in &discovered.found {
        let repo = spec.repo.to_lowercase();
        if !listed.insert(repo.clone()) {
            continue;
        }
        if private.get(&repo) == Some(&true) {
            continue;
        }
        let prev = previous(spec);
        let row = if let Some(gql) = trusted(spec, prev) {
            without_rank.insert(repo);
            build_row_from_graphql(spec, &profile.handle, gql, prev, now, fetcher)
        } else {
            let answer = collect_via_rest(spec, &profile.handle, prev, now, fetcher);
            if answer.private {
                continue;
            }
            answer.row
        };
        discovered_rows.push(row);
    }
    // An earlier version published private names too, and a repository can become private. So a
    // name that this run did not come across stays only when GitHub calls it public now.
    let mut unconfirmed = 0;
    for spec in &discovered.kept {
        let repo = spec.repo.to_lowercase();
        let confirmed = private.get(&repo).map(|private| !private).or_else(|| {
            let url = format!("https://api.github.com/repos/{}", spec.repo);
            is_public(&fetcher.get_json(&url, tok)?)
        });
        if confirmed != Some(true) {
            unconfirmed += usize::from(confirmed.is_none());
            continue;
        }
        if !listed.insert(moved.get(&repo).cloned().unwrap_or(repo)) {
            continue;
        }
        let prev = previous(spec);
        let mut row = row_from_spec(spec, prev);
        row.status = status_for(false, prev.map(|p| p.status));
        discovered_rows.push(row);
    }
    let mut gaps = Vec::new();
    if discovered.failed {
        gaps.extend(gap(
            "the search for projects on GitHub".into(),
            CollectorStatus::Error,
            "",
        ));
    }
    if unconfirmed > 0 {
        // The log of a public workflow is public as well, so the names stay out of it.
        gaps.extend(gap(
            format!("the visibility of {unconfirmed} published project(s), now taken off"),
            CollectorStatus::Error,
            "",
        ));
    }
    discovered_rows
        .retain(|row| passes_discovery_threshold(row.merged_prs, row.reviewed_prs, discovery));

    sort_contributions(&mut discovered_rows);
    if discovery.max_discovered > 0 && discovered_rows.len() > discovery.max_discovered {
        discovered_rows.truncate(discovery.max_discovered);
    }

    // Fetch committer rank selectively for top discovered repositories. The REST lookup has
    // already done it for its own rows.
    for row in discovered_rows.iter_mut().take(discovery.track_rank_limit) {
        if without_rank.contains(&row.repo.to_lowercase()) {
            update_contributor_rank(row, &profile.handle, tok, fetcher);
        }
    }

    let mut rows = Vec::with_capacity(curated_rows.len() + discovered_rows.len());
    rows.extend(curated_rows);
    rows.extend(discovered_rows);

    sort_contributions(&mut rows);
    let totals = compute_contributions_totals(&rows);
    gaps.extend(contribution_gaps(&rows));
    ContributionsBatch { rows, totals, gaps }
}

/// The published rows, when they are those of the same person.
pub(crate) fn rows_of(
    profile: &ContributorProfile,
    published: Option<&ContributorProfile>,
    rows: Vec<UpstreamContribution>,
) -> Vec<UpstreamContribution> {
    let handle = published.map_or("", |p| p.handle.as_str());
    if handle.is_empty() || handle.eq_ignore_ascii_case(&profile.handle) {
        rows
    } else {
        Vec::new()
    }
}

fn load_previous_contributions(
    json_path: &Path,
    capnp_path: Option<&Path>,
) -> ContributionsSnapshot {
    let (newest, _) = read_copies(json_path, capnp_path, decode_contributions_packed, |snap| {
        snap.updated_utc.as_str()
    });
    newest.unwrap_or_default()
}

pub fn run_contributions(
    cfg: &ContributionsConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<ContributionsSnapshot> {
    Ok(update_contributions(cfg, fetcher, now_utc)?.document)
}

/// Write the contribution files anew and name what did not answer for them.
pub fn update_contributions(
    cfg: &ContributionsConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
) -> Result<Updated<ContributionsSnapshot>> {
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());

    let json_abs = cfg.root_dir.join(&cfg.json_path);
    let capnp_abs = cfg.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));
    let prev = load_previous_contributions(&json_abs, capnp_abs.as_deref());
    let prev = rows_of(
        &cfg.contributor,
        Some(&prev.contributor),
        prev.contributions,
    );

    let ContributionsBatch {
        rows: contributions,
        totals,
        gaps,
    } = collect_batch(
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

    Ok(Updated {
        document: snap,
        gaps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
            assert_eq!(prev.contributions, newer.contributions);
        }
    }

    const NOW: &str = "2026-12-15T06:00:00Z";

    /// Answers a request with the first route its URL or its GraphQL query contains, refuses the
    /// others, and records them all.
    struct Replies {
        routes: Vec<(&'static str, Value)>,
        asked: Mutex<Vec<String>>,
    }

    impl Replies {
        fn new(routes: Vec<(&'static str, Value)>) -> Self {
            Self {
                routes,
                asked: Mutex::default(),
            }
        }

        fn answer(&self, request: String) -> Option<Value> {
            let mut routes = self.routes.iter();
            let reply = routes.find(|(route, _)| request.contains(*route));
            self.asked.lock().unwrap().push(request);
            reply.map(|(_, reply)| reply.clone())
        }
    }

    impl HttpFetcher for Replies {
        fn get_json(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Value> {
            self.answer(url.to_string())
        }

        fn get_bytes(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Vec<u8>> {
            self.answer(url.to_string())
                .map(|reply| reply.to_string().into_bytes())
        }

        fn post_json(&self, _url: &str, body: &Value, _auth: Option<&str>) -> Option<Value> {
            self.answer(body.to_string())
        }
    }

    fn octocat() -> ContributorProfile {
        ContributorProfile {
            handle: "octocat".into(),
            ..Default::default()
        }
    }

    /// The row an earlier run published for a repository.
    fn published(repo: &str) -> UpstreamContribution {
        UpstreamContribution {
            slug: repo.into(),
            repo: repo.into(),
            merged_prs: 9,
            reviewed_prs: 4,
            stars: 30,
            fetched_at: "2026-12-08T06:00:00Z".into(),
            ..Default::default()
        }
    }

    fn collect_widgets(
        prev: &[UpstreamContribution],
        fetcher: &dyn HttpFetcher,
    ) -> UpstreamContribution {
        let specs = [curated("acme/widgets")];
        let discovery = DiscoveryConfig::default();
        let (mut rows, _) =
            collect_contributions_batch(&octocat(), &specs, &discovery, prev, NOW, fetcher);
        rows.remove(0)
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
        let collect = |repo: &str| {
            let offline = Replies::new(vec![]);
            let (rows, _) = collect_contributions_batch(
                &octocat(),
                &[curated(repo)],
                &DiscoveryConfig::default(),
                &[],
                NOW,
                &offline,
            );
            assert_eq!(rows[0].status, CollectorStatus::Error, "{repo}");
            offline.asked.into_inner().unwrap()
        };
        for repo in ["../user", "acme/../../user", "acme/widgets is:private"] {
            assert_eq!(collect(repo), Vec::<String>::new(), "{repo}");
        }
        assert!(!collect("acme/widgets").is_empty());
    }

    #[test]
    fn a_project_without_anything_to_look_up_is_skipped() {
        let collect = |crates: &[&str], prev: &[UpstreamContribution]| {
            let spec = ContributionSpec {
                forge: "gitlab".into(),
                crates: crates.iter().map(|name| name.to_string()).collect(),
                ..curated("acme/widgets")
            };
            let offline = Replies::new(vec![]);
            let discovery = DiscoveryConfig::default();
            let (mut rows, totals) =
                collect_contributions_batch(&octocat(), &[spec], &discovery, prev, NOW, &offline);
            (rows.remove(0), totals.ok_count)
        };
        let (row, reported) = collect(&[], &[]);
        assert_eq!((row.status, reported), (CollectorStatus::Skipped, 0));
        let (again, _) = collect(&[], &[row]);
        assert_eq!(again.status, CollectorStatus::Skipped);

        let (row, _) = collect(&["widgets"], &[]);
        assert_eq!(
            row.status,
            CollectorStatus::Error,
            "the registry did not answer"
        );
        let (row, reported) = collect(&[], &[published("acme/widgets")]);
        assert_eq!((row.status, reported), (CollectorStatus::Cached, 1));
    }

    #[test]
    fn a_graphql_reply_counts_only_when_every_part_arrived() {
        let complete = json!({ "data": {
            "r0": { "url": "https://github.com/acme/widgets", "stargazerCount": 31, "forkCount": 2 },
            "m0": { "issueCount": 10, "nodes": [{ "mergedAt": "2026-12-14T00:00:00Z" }] },
            "v0": { "issueCount": 5 },
        }});
        let numbers =
            |row: UpstreamContribution| (row.status, row.merged_prs, row.reviewed_prs, row.stars);
        let before = [published("acme/widgets")];

        let with_error = |error: Value| {
            let mut reply = complete.clone();
            reply["errors"] = json!([error]);
            reply
        };
        let elsewhere = with_error(json!({ "message": "not found", "path": ["r1"] }));
        for reply in [complete.clone(), elsewhere] {
            let fetcher = Replies::new(vec![("r0: repository", reply)]);
            let row = collect_widgets(&before, &fetcher);
            assert_eq!(numbers(row), (CollectorStatus::Ok, 10, 5, 31));
        }

        let with = |part: &str, value: Value| {
            let mut reply = complete.clone();
            reply["data"][part] = value;
            reply
        };
        for reply in [
            with("r0", Value::Null),
            with("m0", Value::Null),
            with("v0", Value::Null),
            with("m0", json!({ "nodes": [] })),
            with_error(json!({ "message": "timeout", "path": ["v0", "issueCount"] })),
            with_error(json!({ "message": "resource limits exceeded" })),
        ] {
            let fetcher = Replies::new(vec![("r0: repository", reply.clone())]);
            let row = collect_widgets(&before, &fetcher);
            let kept = (CollectorStatus::Cached, 9, 4, 30);
            assert_eq!(numbers(row), kept, "{reply}");
            let row = collect_widgets(&[], &fetcher);
            assert_eq!(numbers(row), (CollectorStatus::Error, 0, 0, 0), "{reply}");
        }
    }

    #[test]
    fn a_search_that_lost_every_match_does_not_replace_the_numbers() {
        let batch = |merged: u64| {
            let reply = json!({ "data": {
                "r0": { "stargazerCount": 31, "forkCount": 2 },
                "m0": { "issueCount": merged },
                "v0": { "issueCount": 0 },
            }});
            ("r0: repository", reply)
        };
        let rest = |merged: u64| {
            vec![
                ("+is:merged+", json!({ "total_count": merged })),
                ("+reviewed-by:", json!({ "total_count": 0 })),
                ("/repos/acme/widgets", json!({ "stargazers_count": 31 })),
            ]
        };
        let collect = |before: &[UpstreamContribution], routes| {
            let row = collect_widgets(before, &Replies::new(routes));
            (row.status, row.merged_prs, row.reviewed_prs)
        };
        let before = [published("acme/widgets")];
        let kept = (CollectorStatus::Cached, 9, 4);
        assert_eq!(collect(&before, vec![batch(0)]), kept);
        assert_eq!(collect(&before, rest(0)), kept);
        let both = |merged| [vec![batch(0)], rest(merged)].concat();
        assert_eq!(collect(&before, both(0)), kept);
        // The other lookup still finds them, and a count that only went down is one
        assert_eq!(collect(&before, both(8)), (CollectorStatus::Ok, 8, 0));
        assert_eq!(
            collect(&before, vec![batch(3)]),
            (CollectorStatus::Ok, 3, 0)
        );
        // Without any numbers before, zero is an answer
        assert_eq!(collect(&[], vec![batch(0)]), (CollectorStatus::Ok, 0, 0));
    }

    #[test]
    fn the_numbers_of_one_person_are_not_kept_for_another() {
        let snapshot = |handle: &str| ContributionsSnapshot {
            contributor: ContributorProfile {
                handle: handle.into(),
                ..Default::default()
            },
            contributions: vec![published("acme/widgets")],
            ..Default::default()
        };
        for (handle, kept) in [("OctoCat", 1), ("", 1), ("hubot", 0)] {
            let snap = snapshot(handle);
            let rows = rows_of(&octocat(), Some(&snap.contributor), snap.contributions);
            assert_eq!(rows.len(), kept, "{handle}");
        }
    }

    #[test]
    fn a_renamed_repository_is_counted_under_its_current_name() {
        let batch = json!({ "data": {
            "r0": { "nameWithOwner": "gadgets/widgets", "stargazerCount": 31, "forkCount": 2 },
            "m0": { "issueCount": 0 },
            "v0": { "issueCount": 0 },
        }});
        let batch = ("r0: repository", batch);
        let repo = json!({ "full_name": "gadgets/widgets", "stargazers_count": 31 });
        let rest = vec![
            (
                "q=repo:gadgets/widgets+is:pr+is:merged",
                json!({ "total_count": 10 }),
            ),
            (
                "q=repo:gadgets/widgets+is:pr+reviewed-by",
                json!({ "total_count": 5 }),
            ),
            ("/repos/acme/widgets/contributors", json!([])),
            ("/repos/acme/widgets", repo),
        ];
        let collect = |routes| {
            let row = collect_widgets(&[published("acme/widgets")], &Replies::new(routes));
            assert_eq!(row.repo, "acme/widgets");
            (row.status, row.merged_prs, row.reviewed_prs, row.stars)
        };
        let both = [vec![batch.clone()], rest.clone()].concat();
        assert_eq!(collect(both), (CollectorStatus::Ok, 10, 5, 31));
        assert_eq!(collect(rest), (CollectorStatus::Ok, 10, 5, 31));
        assert_eq!(collect(vec![batch]), (CollectorStatus::Cached, 9, 4, 30));
    }

    #[test]
    fn a_renamed_project_is_listed_once() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            ..Default::default()
        };
        let before = [published("acme/widgets")];
        let collect = |specs: &[ContributionSpec], routes| {
            let fetcher = Replies::new(routes);
            let (rows, _) =
                collect_contributions_batch(&octocat(), specs, &discovery, &before, NOW, &fetcher);
            rows.iter()
                .map(|row| format!("{} {}", row.repo, row.merged_prs))
                .collect::<Vec<_>>()
        };

        // The error leaves the discovery incomplete, so published projects are kept.
        let discovered = json!({
            "data": { "user": { "contributionsCollection": {
                "pullRequestContributionsByRepository": [
                    { "repository": { "nameWithOwner": "gadgets/widgets", "isPrivate": false } },
                ],
                "pullRequestReviewContributionsByRepository": [],
            }}},
            "errors": [{ "message": "resource limits exceeded" }],
        });
        let current =
            json!({ "nameWithOwner": "gadgets/widgets", "stargazerCount": 31, "forkCount": 2 });
        let batch = json!({ "data": {
            "r0": current, "m0": { "issueCount": 10 }, "v0": { "issueCount": 5 },
            "r1": current, "m1": { "issueCount": 10 }, "v1": { "issueCount": 5 },
        }});
        let graphql = vec![
            ("contributionsCollection", discovered),
            ("r0: repository", batch),
        ];
        let (former, new) = ([curated("acme/widgets")], [curated("gadgets/widgets")]);
        assert_eq!(collect(&former, graphql.clone()), ["acme/widgets 9"]);
        assert_eq!(collect(&new, graphql.clone()), ["gadgets/widgets 10"]);
        assert_eq!(collect(&[], graphql), ["gadgets/widgets 10"]);

        let found = json!({ "repository_url": "https://api.github.com/repos/gadgets/widgets" });
        let rest = vec![
            (
                "+-user:octocat",
                json!({ "total_count": 1, "items": [found] }),
            ),
            (
                "q=repo:gadgets/widgets+is:pr+is:merged",
                json!({ "total_count": 10 }),
            ),
            (
                "/repos/acme/widgets",
                json!({ "full_name": "gadgets/widgets", "stargazers_count": 31 }),
            ),
        ];
        assert_eq!(collect(&former, rest), ["acme/widgets 10"]);
    }

    #[test]
    fn a_search_that_gave_up_early_does_not_lower_a_count() {
        let collect = |merged: Value| {
            let fetcher = Replies::new(vec![
                ("is:merged+author:octocat", merged),
                ("reviewed-by:octocat", json!({ "total_count": 5 })),
                ("/repos/acme/widgets/contributors", json!([])),
                ("/repos/acme/widgets", json!({ "stargazers_count": 31 })),
            ]);
            collect_widgets(&[published("acme/widgets")], &fetcher)
        };
        let row = collect(json!({ "total_count": 2, "incomplete_results": true }));
        assert_eq!(row.status, CollectorStatus::Cached);
        assert_eq!((row.merged_prs, row.reviewed_prs, row.stars), (9, 5, 31));
        assert_eq!(row.fetched_at, "2026-12-08T06:00:00Z");

        let row = collect(json!({ "total_count": 10, "incomplete_results": false }));
        assert_eq!(row.status, CollectorStatus::Ok);
        assert_eq!(row.merged_prs, 10);
        assert_eq!(row.fetched_at, NOW);
    }

    #[test]
    fn a_row_takes_over_only_what_belongs_to_it() {
        let offline = Replies::new(vec![]);
        let other_project = UpstreamContribution {
            slug: "acme/widgets".into(),
            ..published("elsewhere/widgets")
        };
        let row = collect_widgets(&[other_project], &offline);
        assert_eq!(row.status, CollectorStatus::Error);
        assert_eq!((row.merged_prs, row.stars), (0, 0));

        let with_package = UpstreamContribution {
            packages: vec![UpstreamPackageReach {
                registry: "crates.io".into(),
                name: "no-longer-configured".into(),
                downloads: 7,
                ..Default::default()
            }],
            ecosystem_downloads: 7,
            ..published("acme/widgets")
        };
        let row = collect_widgets(&[with_package], &offline);
        assert_eq!((row.merged_prs, row.stars), (9, 30));
        assert_eq!((row.packages.len(), row.ecosystem_downloads), (0, 0));
    }

    #[test]
    fn a_repository_of_the_same_name_on_another_forge_is_another_project() {
        let lab = ContributionSpec {
            forge: "gitlab".into(),
            url: "https://gitlab.com/acme/widgets".into(),
            crates: vec!["widgets".into()],
            ..curated("acme/widgets")
        };
        let on_github = UpstreamContribution {
            forge: "github".into(),
            ..published("acme/widgets")
        };
        let on_lab = UpstreamContribution {
            forge: "gitlab".into(),
            merged_prs: 0,
            packages: vec![UpstreamPackageReach {
                registry: "crates.io".into(),
                name: "widgets".into(),
                downloads: 90,
                ..Default::default()
            }],
            ..published("acme/widgets")
        };
        let collect = |specs: &[ContributionSpec], before: &[UpstreamContribution]| {
            let offline = Replies::new(vec![]);
            let discovery = DiscoveryConfig::default();
            let (rows, _) =
                collect_contributions_batch(&octocat(), specs, &discovery, before, NOW, &offline);
            rows.into_iter()
                .map(|row| (row.forge, row.merged_prs, row.ecosystem_downloads))
                .collect::<Vec<_>>()
        };
        let both = [curated("acme/widgets"), lab.clone()];
        for before in [
            [on_lab.clone(), on_github.clone()],
            [on_github.clone(), on_lab],
        ] {
            assert_eq!(
                collect(&both, &before),
                [("github".into(), 9, 0), ("gitlab".into(), 0, 90)]
            );
        }
        assert_eq!(collect(&[lab], &[on_github]), [("gitlab".into(), 0, 0)]);
    }

    #[test]
    fn a_package_counted_by_the_month_can_go_down() {
        let spec = ContributionSpec {
            npm: vec!["widgets".into()],
            cran: vec!["widgets".into()],
            ..curated("acme/widgets")
        };
        let package = |registry: &str| UpstreamPackageReach {
            registry: registry.into(),
            name: "widgets".into(),
            downloads: 90,
            ..Default::default()
        };
        let before = UpstreamContribution {
            packages: vec![package("npm"), package("CRAN")],
            ..published("acme/widgets")
        };
        let downloads = |routes| {
            let fetcher = Replies::new(routes);
            let row = collect_upstream_contribution(&spec, "octocat", Some(&before), NOW, &fetcher);
            row.packages.iter().map(|p| p.downloads).collect::<Vec<_>>()
        };
        let npm = ("api.npmjs.org/downloads", json!({ "downloads": 40 }));
        let cran = ("cranlogs.r-pkg.org/downloads", json!([{ "downloads": 30 }]));
        assert_eq!(downloads(vec![npm, cran]), [40, 30]);
        assert_eq!(downloads(vec![]), [90, 90]);
    }

    #[test]
    fn the_committer_rank_is_read_past_the_first_page() {
        let first_page: Vec<Value> = (0..100)
            .map(|n| json!({ "login": format!("dev{n}"), "contributions": 900 - n }))
            .collect();
        let second_page = json!([
            { "login": "maintainer", "contributions": 80 },
            { "login": "OctoCat", "contributions": 64 },
        ]);
        let before = UpstreamContribution {
            contributor_rank: 101,
            commits: 60,
            ..published("acme/widgets")
        };
        let rank = |routes| {
            let row = collect_widgets(std::slice::from_ref(&before), &Replies::new(routes));
            (row.contributor_rank, row.commits, row.total_contributors)
        };

        let first = ("contributors?per_page=100&page=1", json!(first_page));
        let second = ("contributors?per_page=100&page=2", second_page);
        assert_eq!(rank(vec![first.clone(), second]), (102, 64, 102));
        assert_eq!(rank(vec![first.clone()]), (101, 60, 0));
        let nobody_else = ("contributors?per_page=100&page=2", json!([]));
        assert_eq!(rank(vec![first, nobody_else]), (0, 60, 100));
    }

    #[test]
    fn the_rank_of_a_discovered_project_follows_github() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            ..Default::default()
        };
        let widgets = json!({ "repository": {
            "nameWithOwner": "acme/widgets", "isPrivate": false,
        }});
        let fetcher = Replies::new(vec![
            (
                "contributionsCollection",
                json!({ "data": { "user": { "contributionsCollection": {
                    "pullRequestContributionsByRepository": [widgets],
                    "pullRequestReviewContributionsByRepository": [],
                }}}}),
            ),
            (
                "r0: repository",
                json!({ "data": {
                    "r0": { "stargazerCount": 31, "forkCount": 2 },
                    "m0": { "issueCount": 10 },
                    "v0": { "issueCount": 5 },
                }}),
            ),
            (
                "acme/widgets/contributors",
                json!([{ "login": "octocat", "contributions": 70 }]),
            ),
        ]);
        let before = UpstreamContribution {
            contributor_rank: 3,
            commits: 60,
            ..published("acme/widgets")
        };
        let (rows, _) =
            collect_contributions_batch(&octocat(), &[], &discovery, &[before], NOW, &fetcher);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].contributor_rank, rows[0].commits), (1, 70));
    }

    #[test]
    fn only_public_repositories_are_discovered() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            ..Default::default()
        };
        let curated_repos = HashSet::new();
        let discover = |fetcher: &Replies| -> Vec<String> {
            discover_projects(
                "octocat",
                &discovery,
                &[],
                &curated_repos,
                &[],
                NOW,
                fetcher,
            )
            .found
            .into_iter()
            .map(|spec| spec.repo)
            .collect()
        };

        let seen = |repo: &str, private: Value| {
            let repository = json!({ "nameWithOwner": repo, "isPrivate": private });
            json!({ "repository": repository })
        };
        let graphql = Replies::new(vec![(
            "contributionsCollection",
            json!({ "data": { "user": { "contributionsCollection": {
                "pullRequestContributionsByRepository": [
                    seen("acme/public", json!(false)),
                    seen("acme/private", json!(true)),
                    seen("acme/unknown", Value::Null),
                ],
                "pullRequestReviewContributionsByRepository": [],
            }}}}),
        )]);
        assert_eq!(discover(&graphql), ["acme/public"]);

        let rest = Replies::new(vec![]);
        assert_eq!(discover(&rest), Vec::<String>::new());
        let asked = rest.asked.into_inner().unwrap();
        let search = asked
            .iter()
            .find(|request| request.contains("/search/issues"));
        assert!(search.unwrap().contains("+is:public&"), "{search:?}");
    }

    #[test]
    fn a_project_stays_published_until_a_run_can_look_for_it() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            exclude_repos: vec!["acme/excluded".into()],
            ..Default::default()
        };
        let reviews_only = UpstreamContribution {
            merged_prs: 0,
            ..published("acme/reviews")
        };
        let before = [
            published("acme/merges"),
            reviews_only,
            published("acme/excluded"),
            published("octocat/own"),
        ];
        let collect = |mut routes: Vec<(&'static str, Value)>| {
            routes.push((
                "https://api.github.com/repos/acme/",
                json!({ "private": false }),
            ));
            let fetcher = Replies::new(routes);
            let (rows, totals) =
                collect_contributions_batch(&octocat(), &[], &discovery, &before, NOW, &fetcher);
            assert!(rows.iter().all(|r| r.status == CollectorStatus::Cached));
            assert_eq!(totals.reviewed_prs, 4 * rows.len() as u64);
            let asked = fetcher.asked.into_inner().unwrap();
            let looked_up = asked.iter().filter(|request| request.contains("/repos/"));
            assert_eq!(looked_up.count(), rows.len());
            rows.into_iter().map(|r| r.repo).collect::<Vec<_>>()
        };

        assert_eq!(collect(vec![]), ["acme/merges", "acme/reviews"]);

        let graphql = |merged: Value, reviews: Value| {
            let years = json!({
                "pullRequestContributionsByRepository": merged,
                "pullRequestReviewContributionsByRepository": reviews,
            });
            let reply = json!({ "data": { "user": { "contributionsCollection": years } } });
            vec![("contributionsCollection", reply)]
        };
        let full_page = json!(vec![json!({}); REPOSITORIES_PER_YEAR]);
        // Some other project, so that the reply is not an empty one
        let nothing = json!([{ "repository": { "isPrivate": true } }]);
        assert_eq!(
            collect(graphql(nothing.clone(), nothing.clone())),
            Vec::<String>::new()
        );
        // Without any contribution at all the reply says nothing about the published projects
        for (merged, reviews, kept) in [
            (json!([]), json!([]), vec!["acme/merges", "acme/reviews"]),
            (json!([]), nothing.clone(), vec!["acme/merges"]),
            (nothing.clone(), json!([]), vec!["acme/reviews"]),
        ] {
            assert_eq!(collect(graphql(merged, reviews)), kept);
        }
        assert_eq!(
            collect(graphql(full_page, nothing.clone())),
            ["acme/merges"]
        );
        let mut cut_short = graphql(nothing.clone(), nothing.clone());
        cut_short[0].1["errors"] = json!([{ "message": "resource limits exceeded" }]);
        assert_eq!(collect(cut_short), ["acme/merges", "acme/reviews"]);
        assert_eq!(collect(graphql(nothing, Value::Null)), ["acme/reviews"]);

        let search = |reply: Value| vec![("+-user:octocat", reply)];
        let all_seen = json!({ "total_count": 1, "items": [{}] });
        assert_eq!(collect(search(all_seen)), ["acme/reviews"]);
        for unfinished in [
            json!({ "total_count": 0, "items": [] }),
            json!({ "total_count": 400, "items": [] }),
            json!({ "total_count": 0, "items": [], "incomplete_results": true }),
        ] {
            let kept = collect(search(unfinished.clone()));
            assert_eq!(kept, ["acme/merges", "acme/reviews"], "{unfinished}");
        }
    }

    /// A GraphQL lookup that says of each repository in turn whether it is private.
    fn visibility(private: &[Value]) -> Value {
        let mut data = json!({});
        for (i, flag) in private.iter().enumerate() {
            data[format!("r{i}")] =
                json!({ "isPrivate": flag, "stargazerCount": 31, "forkCount": 2 });
            data[format!("m{i}")] = json!({ "issueCount": 5 });
            data[format!("v{i}")] = json!({ "issueCount": 5 });
        }
        json!({ "data": data })
    }

    #[test]
    fn a_published_name_stays_only_while_github_calls_it_public() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            ..Default::default()
        };
        let before = [published("acme/private"), published("acme/public")];
        let listed = |routes| {
            let fetcher = Replies::new(routes);
            let (rows, _) =
                collect_contributions_batch(&octocat(), &[], &discovery, &before, NOW, &fetcher);
            rows.into_iter().map(|r| r.repo).collect::<Vec<_>>()
        };
        let nobody = Vec::<String>::new();
        let (yes, no) = (json!(true), json!(false));

        // No answer, and answers that do not mention the visibility, confirm nothing.
        assert_eq!(listed(vec![]), nobody);
        let silent = vec![("/repos/acme/", json!({ "stargazers_count": 31 }))];
        assert_eq!(listed(silent), nobody);
        let batch = |private: &[Value]| ("r0: repository", visibility(private));
        assert_eq!(listed(vec![batch(&[Value::Null, Value::Null])]), nobody);

        let rest = vec![
            (
                "/repos/acme/private",
                json!({ "private": true, "stargazers_count": 31 }),
            ),
            ("/repos/acme/public", json!({ "private": false })),
        ];
        assert_eq!(listed(rest.clone()), ["acme/public"]);
        assert_eq!(listed(vec![batch(&[yes, no.clone()])]), ["acme/public"]);
        // A failed part of a lookup does not count, and the other lookup answers for it.
        let mut failed = batch(&[no.clone(), no]);
        failed.1["errors"] = json!([{ "message": "timeout", "path": ["r0"] }]);
        assert_eq!(
            listed([vec![failed], rest.clone()].concat()),
            ["acme/public"]
        );
    }

    #[test]
    fn a_project_that_turned_private_since_it_was_found_is_not_listed() {
        let discovery = DiscoveryConfig {
            enabled: true,
            since_year: Some(2026),
            ..Default::default()
        };
        let seen = json!({ "data": { "user": { "contributionsCollection": {
            "pullRequestContributionsByRepository": [
                { "repository": { "nameWithOwner": "acme/widgets", "isPrivate": false } },
            ],
            "pullRequestReviewContributionsByRepository": [],
        }}}});
        let rest = json!({ "private": true, "stargazers_count": 31, "total_count": 5 });
        for answer in [
            ("r0: repository", visibility(&[json!(true)])),
            ("https://api.github.com/", rest),
        ] {
            let fetcher = Replies::new(vec![("contributionsCollection", seen.clone()), answer]);
            let before = [published("acme/widgets")];
            let (rows, _) =
                collect_contributions_batch(&octocat(), &[], &discovery, &before, NOW, &fetcher);
            assert_eq!(rows, []);
        }
    }

    #[test]
    fn a_date_before_github_existed_finds_nothing() {
        let fetcher = Replies::new(vec![(
            "createdAt",
            json!({ "data": { "user": { "createdAt": "2012-03-04T00:00:00Z" } } }),
        )]);
        let before = "1999-12-31T23:59:59Z";
        for since_year in [None, Some(2015)] {
            let discovery = DiscoveryConfig {
                enabled: true,
                since_year,
                ..Default::default()
            };
            let (rows, _) =
                collect_contributions_batch(&octocat(), &[], &discovery, &[], before, &fetcher);
            assert!(rows.is_empty());
        }
    }

    #[test]
    fn a_handle_stays_inside_its_search_term() {
        assert_eq!(
            github_merged_prs_url("acme/widgets", "octo&q=is:private#"),
            "https://github.com/acme/widgets/pulls?q=is%3Apr+is%3Amerged+author%3Aocto%26q%3Dis%3Aprivate%23"
        );
        assert_eq!(
            github_reviewed_prs_url("acme/widgets", "octocat"),
            "https://github.com/acme/widgets/pulls?q=is%3Apr+reviewed-by%3Aoctocat+-author%3Aoctocat"
        );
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
