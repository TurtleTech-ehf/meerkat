//! Domain data models for Meerkat snapshots, rollups, sustainability, FAIR4RS,
//! and citation manifests.
//!
//! JSON field names preserve 100% compatibility with Meerkat schema v1/v2
//! (`stats.json` and `adoption_rollup.json`) while adding v0.4.0 downstream
//! dependency counts, DataCite + OpenAlex citing fields, Software Heritage SWHID,
//! CHAOSS sustainability metrics, and FAIR4RS readiness checks.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The present moment as every snapshot writes it, such as 2026-12-24T23:05:00Z.
pub fn now() -> String {
    let now = jiff::Timestamp::now();
    now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollectorStatus {
    #[default]
    Ok,
    Cached,
    Error,
    Skipped,
}

impl CollectorStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Cached => "cached",
            Self::Error => "error",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub docs_url: String,
    #[serde(default)]
    pub repo: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PackageMetrics {
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default = "default_na")]
    pub latest_version: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub recent_downloads: u64,
    #[serde(default)]
    pub last_day: u64,
    #[serde(default)]
    pub last_week: u64,
    #[serde(default)]
    pub last_month: u64,
    #[serde(default)]
    pub versions: u32,
    #[serde(default)]
    pub releases: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_packages: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_repos: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub direct_dependents: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct GitHubMetrics {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub stars: u64,
    #[serde(default)]
    pub forks: u64,
    #[serde(default)]
    pub watchers: u64,
    #[serde(default)]
    pub open_issues: u32,
    #[serde(default)]
    pub release_count: u32,
    #[serde(default)]
    pub release_downloads: u64,
    #[serde(default)]
    pub contributors: u32,
    #[serde(default = "default_na")]
    pub latest_tag: String,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScholarlyWork {
    pub doi: String,
    pub label: String,
    #[serde(default = "default_paper")]
    pub kind: String,
    #[serde(default = "default_true")]
    pub own: bool,
    #[serde(default)]
    pub crossref_citations: u64,
    #[serde(default)]
    pub openalex_citations: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub datacite_citations: u64,
    #[serde(default)]
    pub citations: u64,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ZenodoRecord {
    pub record_id: String,
    #[serde(default)]
    pub doi: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub unique_downloads: u64,
    #[serde(default)]
    pub unique_views: u64,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CitationField {
    pub field: String,
    pub count: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScholarlyMetrics {
    #[serde(default)]
    pub works: Vec<ScholarlyWork>,
    #[serde(default)]
    pub zenodo: Vec<ZenodoRecord>,
    #[serde(default)]
    pub total_citations: u64,
    #[serde(default)]
    pub zenodo_downloads: u64,
    #[serde(default)]
    pub zenodo_views: u64,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citing_fields: Vec<CitationField>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AnticsBreakdownRow {
    pub label: String,
    #[serde(default)]
    pub visitors: u64,
    #[serde(default)]
    pub pageviews: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AnticsMetrics {
    #[serde(default = "default_dashboard")]
    pub mode: String,
    #[serde(default = "default_period")]
    pub period: String,
    #[serde(default)]
    pub embed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub domain: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default)]
    pub dashboard_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub widget_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end: String,
    #[serde(default)]
    pub visitor_days: u64,
    #[serde(default)]
    pub pageviews: u64,
    #[serde(default)]
    pub top_pages: Vec<AnticsBreakdownRow>,
    #[serde(default)]
    pub top_sources: Vec<AnticsBreakdownRow>,
    #[serde(default)]
    pub top_countries: Vec<AnticsBreakdownRow>,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct EcosystemNote {
    pub channel: String,
    #[serde(default)]
    pub artifact: String,
    #[serde(default = "default_na")]
    pub latest: String,
    #[serde(default = "default_na")]
    pub downloads_label: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SnapshotTotals {
    #[serde(default)]
    pub all_downloads: u64,
    #[serde(default)]
    pub crates_downloads: u64,
    #[serde(default)]
    pub pypi_downloads: u64,
    #[serde(default)]
    pub conda_forge_downloads: u64,
    #[serde(default)]
    pub npm_downloads: u64,
    #[serde(default)]
    pub cran_downloads: u64,
    #[serde(default)]
    pub github_release_downloads: u64,
    #[serde(default)]
    pub zenodo_downloads: u64,
    #[serde(default)]
    pub citations: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_packages: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_repos: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub date: String,
    #[serde(default)]
    pub all_downloads: u64,
    #[serde(default)]
    pub crates_downloads: u64,
    #[serde(default)]
    pub pypi_downloads: u64,
    #[serde(default)]
    pub conda_forge_downloads: u64,
    #[serde(default)]
    pub github_releases: u64,
    #[serde(default)]
    pub github_stars: u64,
    #[serde(default)]
    pub citations: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub antics_visitor_days: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub antics_pageviews: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LanguageStat {
    pub name: String,
    pub files: u32,
    pub code: u64,
    pub comments: u64,
    pub blanks: u64,
    pub lines: u64,
    #[serde(default)]
    pub inaccurate: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CodebaseMetrics {
    pub total_files: u32,
    pub total_code: u64,
    pub total_comments: u64,
    pub total_blanks: u64,
    pub total_lines: u64,
    #[serde(default)]
    pub languages: Vec<LanguageStat>,
    #[serde(default)]
    pub scanned_at: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct GitHealthMetrics {
    pub total_commits: u64,
    pub commits_90d: u32,
    pub commits_365d: u32,
    pub author_count: u32,
    #[serde(default)]
    pub first_commit_utc: String,
    #[serde(default)]
    pub last_commit_utc: String,
    #[serde(default = "default_na")]
    pub latest_tag: String,
    #[serde(default)]
    pub tag_count: u32,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub workflow_count: u32,
    #[serde(default)]
    pub has_ci: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub swhid: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SustainabilityMetrics {
    #[serde(default)]
    pub bus_factor: u32,
    #[serde(default)]
    pub new_contributors_90d: u32,
    #[serde(default)]
    pub new_contributors_365d: u32,
    #[serde(default = "default_neg_one")]
    pub openssf_score: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub openssf_date: String,
    #[serde(default = "default_neg_one")]
    pub libyears: f64,
    #[serde(default)]
    pub outdated_deps: u32,
    #[serde(default)]
    pub total_deps: u32,
    /// Of the figures about the dependencies. The score has its own date, and the figures from the
    /// history are measured in every run; without a complete history the bus factor is 0.
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

impl Default for SustainabilityMetrics {
    fn default() -> Self {
        Self {
            bus_factor: 0,
            new_contributors_90d: 0,
            new_contributors_365d: 0,
            openssf_score: -1.0,
            openssf_date: String::new(),
            libyears: -1.0,
            outdated_deps: 0,
            total_deps: 0,
            status: CollectorStatus::Ok,
            fetched_at: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct FairCheckItem {
    pub id: String,
    pub label: String,
    pub passed: bool,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct FairnessReport {
    pub passed_count: u32,
    pub total_count: u32,
    #[serde(default)]
    pub checks: Vec<FairCheckItem>,
    #[serde(default)]
    pub checked_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatsSnapshot {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    #[serde(default)]
    pub updated_utc: String,
    #[serde(default)]
    pub project: ProjectMeta,
    #[serde(default)]
    pub crates: BTreeMap<String, PackageMetrics>,
    #[serde(default)]
    pub pypi: BTreeMap<String, PackageMetrics>,
    #[serde(default)]
    pub conda_forge: BTreeMap<String, PackageMetrics>,
    #[serde(default)]
    pub npm: BTreeMap<String, PackageMetrics>,
    #[serde(default)]
    pub cran: BTreeMap<String, PackageMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<GitHubMetrics>,
    #[serde(default)]
    pub scholarly: ScholarlyMetrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antics: Option<AnticsMetrics>,
    #[serde(default)]
    pub ecosystems: Vec<EcosystemNote>,
    #[serde(default)]
    pub totals: SnapshotTotals,
    #[serde(default)]
    pub history: Vec<HistoryPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codebase: Option<CodebaseMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_health: Option<GitHealthMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sustainability: Option<SustainabilityMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fairness: Option<FairnessReport>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RollupMeta {
    pub title: String,
    pub scope: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RollupProject {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub status: CollectorStatus,
    pub stats_json_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stats_capnp_url: String,
    #[serde(default)]
    pub docs_url: String,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default)]
    pub all_downloads: u64,
    #[serde(default)]
    pub stars: u64,
    #[serde(default)]
    pub citations: u64,
    /// Citations of the project's own DOIs, so that the portfolio counts a shared one once.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub citations_by_doi: BTreeMap<String, u64>,
    #[serde(default)]
    pub antics_visitor_days: u64,
    #[serde(default)]
    pub antics_pageviews: u64,
    #[serde(default)]
    pub antics_dashboard_url: String,
    #[serde(default)]
    pub updated_utc: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total_code: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub total_files: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub primary_language: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_packages: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_repos: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub bus_factor: u32,
    #[serde(default = "default_neg_one", skip_serializing_if = "is_neg")]
    pub openssf_score: f64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub fair_passed: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub fair_total: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub since: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl RollupProject {
    /// Whether the row shows the figures of a report, from this run or an earlier one.
    pub fn has_figures(&self) -> bool {
        matches!(self.status, CollectorStatus::Ok | CollectorStatus::Cached)
    }

    pub fn is_maintainer_role(&self) -> bool {
        let r = self.role.to_lowercase();
        r.contains("creator")
            || r.contains("maintainer")
            || r.contains("lead")
            || r.contains("owner")
            || r.contains("author")
            || r == "core"
    }

    pub fn display_role(&self) -> Option<String> {
        if self.role.is_empty() {
            return None;
        }
        let mut chars = self.role.chars();
        let first = chars.next()?;
        let base = first.to_uppercase().collect::<String>() + chars.as_str();
        if self.area.is_empty() {
            Some(base)
        } else {
            Some(format!("{base} ({})", self.area))
        }
    }
}

impl Default for RollupProject {
    fn default() -> Self {
        Self {
            name: String::new(),
            slug: String::new(),
            category: String::new(),
            status: CollectorStatus::Ok,
            stats_json_url: String::new(),
            stats_capnp_url: String::new(),
            docs_url: String::new(),
            repo_url: String::new(),
            all_downloads: 0,
            stars: 0,
            citations: 0,
            citations_by_doi: BTreeMap::new(),
            antics_visitor_days: 0,
            antics_pageviews: 0,
            antics_dashboard_url: String::new(),
            updated_utc: String::new(),
            total_code: 0,
            total_files: 0,
            primary_language: String::new(),
            dependent_packages: 0,
            dependent_repos: 0,
            bus_factor: 0,
            openssf_score: -1.0,
            fair_passed: 0,
            fair_total: 0,
            role: String::new(),
            area: String::new(),
            since: String::new(),
            note: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RollupTotals {
    pub project_count: u32,
    pub ok_count: u32,
    pub all_downloads: u64,
    pub stars: u64,
    pub unique_doi_count: u32,
    pub citations: u64,
    pub antics_visitor_days: u64,
    pub antics_pageviews: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total_code: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub total_files: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_packages: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_repos: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub maintainer_count: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct UpstreamPackageReach {
    pub registry: String,
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default = "default_na")]
    pub latest_version: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dependent_packages: u64,
    #[serde(default)]
    pub status: CollectorStatus,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct UpstreamContribution {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default = "default_github_forge")]
    pub forge: String,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default = "default_contributor_role")]
    pub role: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub since: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub highlights: Vec<String>,
    #[serde(default)]
    pub merged_prs: u64,
    #[serde(default)]
    pub reviewed_prs: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub commits: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub contributor_rank: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub total_contributors: u32,
    #[serde(default)]
    pub stars: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub forks: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub primary_language: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ecosystem_downloads: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<UpstreamPackageReach>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub merged_prs_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reviewed_prs_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub latest_merged_utc: String,
    #[serde(default)]
    pub status: CollectorStatus,
    #[serde(default)]
    pub fetched_at: String,
}

impl UpstreamContribution {
    pub fn is_maintainer_role(&self) -> bool {
        let r = self.role.to_lowercase();
        r.contains("maintainer") || r == "core" || r.contains("lead") || r.contains("owner")
    }

    pub fn display_role(&self) -> String {
        let base = if self.role.is_empty() {
            "Contributor".to_string()
        } else {
            let mut chars = self.role.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "Contributor".to_string(),
            }
        };
        if self.area.is_empty() {
            base
        } else {
            format!("{base} ({})", self.area)
        }
    }

    pub fn rank_label(&self) -> Option<String> {
        if self.contributor_rank == 0 {
            None
        } else {
            Some(format!("#{} committer", self.contributor_rank))
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContributorProfile {
    pub handle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub orcid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContributionsTotals {
    #[serde(default)]
    pub project_count: u32,
    #[serde(default)]
    pub ok_count: u32,
    #[serde(default)]
    pub merged_prs: u64,
    #[serde(default)]
    pub reviewed_prs: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub commits: u64,
    #[serde(default)]
    pub upstream_stars: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub upstream_ecosystem_downloads: u64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub maintainer_count: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContributionsSnapshot {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    #[serde(default)]
    pub updated_utc: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub contributor: ContributorProfile,
    #[serde(default)]
    pub contributions: Vec<UpstreamContribution>,
    #[serde(default)]
    pub totals: ContributionsTotals,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PortfolioRollup {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    #[serde(default)]
    pub updated_utc: String,
    pub rollup: RollupMeta,
    #[serde(default)]
    pub projects: Vec<RollupProject>,
    #[serde(default)]
    pub totals: RollupTotals,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contributor: Option<ContributorProfile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contributions: Vec<UpstreamContribution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contributions_totals: Option<ContributionsTotals>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CitationEntry {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub doi: String,
    pub citation: String,
    pub bibtex: String,
    #[serde(default = "default_true")]
    pub own: bool,
    #[serde(default)]
    pub always: bool,
    #[serde(default)]
    pub trigger: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CitationManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    pub software: String,
    pub slug: String,
    pub env_disable: String,
    pub bibtex_filename: String,
    pub banner_header: String,
    pub entries: Vec<CitationEntry>,
}

/// Add up counters from published feeds without wrapping around on an absurd one.
pub fn saturating_sum(counters: impl IntoIterator<Item = u64>) -> u64 {
    counters.into_iter().fold(0, u64::saturating_add)
}

fn default_schema_version() -> u16 {
    1
}
fn default_na() -> String {
    "n/a".to_string()
}
fn default_paper() -> String {
    "paper".to_string()
}
fn default_true() -> bool {
    true
}
fn default_dashboard() -> String {
    "dashboard".to_string()
}
fn default_period() -> String {
    "30d".to_string()
}
fn default_neg_one() -> f64 {
    -1.0
}
fn default_github_forge() -> String {
    "github".to_string()
}
fn default_contributor_role() -> String {
    "contributor".to_string()
}
fn is_zero(v: &u64) -> bool {
    *v == 0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_neg(v: &f64) -> bool {
    *v < 0.0
}
