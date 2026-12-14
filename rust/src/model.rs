//! Domain data models for Meerkat snapshots, rollups, and citation manifests.
//!
//! JSON field names preserve 100% compatibility with Meerkat schema v1
//! (`stats.json` and `adoption_rollup.json`) while adding optional `codebase`
//! (`tokei`) and `git_health` sections.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RollupMeta {
    pub title: String,
    pub scope: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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
fn is_zero(v: &u64) -> bool {
    *v == 0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
