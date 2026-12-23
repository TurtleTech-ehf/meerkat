//! Scoped portfolio rollups aggregating live per-project `stats.capnp.bin` or
//! `stats.json` snapshots with automatic cross-paper DOI deduplication.

use anyhow::Result;
use chrono::Utc;
use rayon::prelude::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

use crate::config::{RollupConfig, RollupProjectRef};
use crate::contributions::{ContributionsBatch, collect_batch, rows_of};
use crate::coverage::{Updated, project_gaps};
use crate::cv::{contributions_from_rollup, write_cv_outputs};
use crate::fetch::{atomic_write, read_copies};
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, PortfolioRollup, RollupMeta, RollupProject, RollupTotals, StatsSnapshot,
    saturating_sum,
};
use crate::render::render_rollup_page;
use crate::svg::{render_contributions_svg, render_rollup_svg};
use crate::wire::{decode_rollup_packed, decode_snapshot_packed, encode_rollup_packed};

/// An error page or a stub can be valid JSON too, so a report has to carry a figure section.
fn report_from_json(value: Value) -> Option<StatsSnapshot> {
    let has_figures = ["totals", "github", "scholarly", "antics"]
        .iter()
        .filter_map(|section| value.get(section)?.as_object())
        .any(|fields| !fields.is_empty());
    if !has_figures {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// Cap'n Proto reads an empty or foreign message as zeros, so a report has to name itself.
fn report_from_capnp(bytes: &[u8]) -> Option<StatsSnapshot> {
    decode_snapshot_packed(bytes)
        .ok()
        .filter(|report| !report.project.slug.is_empty() && !report.updated_utc.is_empty())
}

/// Host, owner and name of the repository behind an address, all in lowercase.
fn repository(url: &str) -> Option<String> {
    let url = url.trim().to_lowercase();
    let address = url.split_once("://")?.1;
    let address = address.split(['?', '#']).next()?;
    let mut parts = address.split('/').filter(|part| !part.is_empty());
    let host = parts.next()?.trim_start_matches("www.").to_string();
    // Other forges nest groups, and put their own pages behind a dash.
    let depth = if host == "github.com" { 2 } else { usize::MAX };
    let path: Vec<&str> = parts.take(depth).take_while(|&part| part != "-").collect();
    if path.len() < 2 {
        return None;
    }
    let path = path.join("/");
    Some(format!("{host}/{}", path.trim_end_matches(".git")))
}

/// The row an earlier run published for a project.
///
/// Slugs are short names that two projects can share, so they decide nothing here. The address of
/// the report does, or the repository when it holds this project alone.
fn last_row<'a>(
    pref: &RollupProjectRef,
    projects: &[RollupProjectRef],
    rows: &'a [RollupProject],
) -> Option<&'a RollupProject> {
    if let Some(row) = rows
        .iter()
        .find(|row| row.stats_json_url == pref.stats_json_url)
    {
        return Some(row);
    }
    let repo = repository(&pref.repo_url)?;
    let same = |url: &str| repository(url).as_deref() == Some(repo.as_str());
    let mut candidates = rows.iter().filter(|row| same(&row.repo_url));
    let row = candidates.next()?;
    let shared = candidates.next().is_some()
        || projects.iter().filter(|p| same(&p.repo_url)).count() > 1
        || projects
            .iter()
            .any(|p| p.stats_json_url == row.stats_json_url);
    (!shared).then_some(row)
}

/// The local report of a project: by its repository, or by its slug when no other project has it.
fn local_report<'a>(
    pref: &RollupProjectRef,
    projects: &[RollupProjectRef],
    local_map: &'a HashMap<String, PathBuf>,
) -> Option<&'a PathBuf> {
    let by_repository = repository(&pref.repo_url).and_then(|repo| local_map.get(&repo));
    let same_slug = projects.iter().filter(|p| p.slug == pref.slug).count();
    by_repository.or_else(|| local_map.get(&pref.slug).filter(|_| same_slug == 1))
}

fn fetch_project_snapshot(
    pref: &RollupProjectRef,
    fetcher: &dyn HttpFetcher,
    local: Option<&PathBuf>,
) -> Option<StatsSnapshot> {
    // Prefer Cap'n Proto packed binary when configured, falling back to JSON
    if !pref.stats_capnp_url.is_empty()
        && let Some(bytes) = fetcher.get_bytes(&pref.stats_capnp_url, None)
        && let Some(report) = report_from_capnp(&bytes)
    {
        return Some(report);
    }
    if let Some(value) = fetcher.get_json(&pref.stats_json_url, None)
        && let Some(report) = report_from_json(value)
    {
        return Some(report);
    }
    let bytes = fs::read(local?).ok()?;
    report_from_capnp(&bytes).or_else(|| report_from_json(serde_json::from_slice(&bytes).ok()?))
}

/// The columns of a portfolio row that come from the project's own report.
fn reported_figures(report: StatsSnapshot) -> RollupProject {
    let mut citations_by_doi: BTreeMap<String, u64> = BTreeMap::new();
    for work in report.scholarly.works.iter().filter(|work| work.own) {
        let doi = work.doi.trim().to_lowercase();
        if doi.is_empty() {
            continue;
        }
        let citations = work
            .citations
            .max(work.crossref_citations.max(work.openalex_citations));
        let highest = citations_by_doi.entry(doi).or_default();
        *highest = citations.max(*highest);
    }
    let citations = if citations_by_doi.is_empty() {
        report.totals.citations
    } else {
        saturating_sum(citations_by_doi.values().copied())
    };

    let github = report.github.unwrap_or_default();
    let antics = report.antics.unwrap_or_default();
    let codebase = report.codebase.unwrap_or_default();
    let sustainability = report.sustainability.unwrap_or_default();
    let fairness = report.fairness.unwrap_or_default();
    RollupProject {
        status: CollectorStatus::Ok,
        docs_url: report.project.docs_url,
        repo_url: github.url,
        all_downloads: report.totals.all_downloads,
        stars: github.stars,
        citations,
        citations_by_doi,
        antics_visitor_days: antics.visitor_days,
        antics_pageviews: antics.pageviews,
        antics_dashboard_url: antics.dashboard_url,
        updated_utc: report.updated_utc,
        total_code: codebase.total_code,
        total_files: codebase.total_files,
        primary_language: codebase
            .languages
            .into_iter()
            .next()
            .map(|language| language.name)
            .unwrap_or_default(),
        dependent_packages: report.totals.dependent_packages,
        dependent_repos: report.totals.dependent_repos,
        bus_factor: sustainability.bus_factor,
        openssf_score: sustainability.openssf_score,
        fair_passed: fairness.passed_count,
        fair_total: fairness.total_count,
        ..Default::default()
    }
}

/// One row per configured project: this run's report, or the figures of its last one.
///
/// `updated_utc` keeps naming the report that the figures come from.
fn project_row(
    pref: &RollupProjectRef,
    report: Option<StatsSnapshot>,
    last_row: Option<&RollupProject>,
) -> RollupProject {
    let figures = match (report, last_row) {
        (Some(report), _) => reported_figures(report),
        (None, Some(last)) if last.has_figures() => RollupProject {
            status: CollectorStatus::Cached,
            ..last.clone()
        },
        _ => RollupProject {
            status: CollectorStatus::Error,
            ..Default::default()
        },
    };
    let configured_or = |configured: &str, reported: String| {
        if configured.is_empty() {
            reported
        } else {
            configured.to_string()
        }
    };
    RollupProject {
        name: pref.name.clone(),
        slug: pref.slug.clone(),
        category: pref.category.clone(),
        stats_json_url: pref.stats_json_url.clone(),
        stats_capnp_url: pref.stats_capnp_url.clone(),
        docs_url: configured_or(&pref.docs_url, figures.docs_url),
        repo_url: configured_or(&pref.repo_url, figures.repo_url),
        role: pref.role.clone(),
        area: pref.area.clone(),
        since: pref.since.clone(),
        note: pref.note.clone(),
        ..figures
    }
}

fn rollup_totals(rows: &[RollupProject]) -> RollupTotals {
    let mut by_doi: HashMap<&str, u64> = HashMap::new();
    for (doi, &citations) in rows.iter().flat_map(|row| &row.citations_by_doi) {
        let highest = by_doi.entry(doi).or_default();
        *highest = citations.max(*highest);
    }
    // A project that names no DOI has nothing to share, so its own total counts as it is.
    let without_doi = rows
        .iter()
        .filter(|row| row.citations_by_doi.is_empty())
        .map(|row| row.citations);

    RollupTotals {
        project_count: rows.len() as u32,
        ok_count: rows
            .iter()
            .filter(|r| r.status == CollectorStatus::Ok)
            .count() as u32,
        all_downloads: saturating_sum(rows.iter().map(|r| r.all_downloads)),
        stars: saturating_sum(rows.iter().map(|r| r.stars)),
        unique_doi_count: by_doi.len() as u32,
        citations: saturating_sum(by_doi.values().copied().chain(without_doi)),
        antics_visitor_days: saturating_sum(rows.iter().map(|r| r.antics_visitor_days)),
        antics_pageviews: saturating_sum(rows.iter().map(|r| r.antics_pageviews)),
        total_code: saturating_sum(rows.iter().map(|r| r.total_code)),
        total_files: rows
            .iter()
            .map(|r| r.total_files)
            .fold(0, u32::saturating_add),
        dependent_packages: saturating_sum(rows.iter().map(|r| r.dependent_packages)),
        dependent_repos: saturating_sum(rows.iter().map(|r| r.dependent_repos)),
        maintainer_count: rows.iter().filter(|r| r.is_maintainer_role()).count() as u32,
    }
}

pub fn run_rollup(
    cfg: &RollupConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
    local_map: Option<&HashMap<String, PathBuf>>,
) -> Result<PortfolioRollup> {
    Ok(update_rollup(cfg, fetcher, now_utc, local_map)?.document)
}

/// Write the portfolio files anew and name what did not answer for them.
pub fn update_rollup(
    cfg: &RollupConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
    local_map: Option<&HashMap<String, PathBuf>>,
) -> Result<Updated<PortfolioRollup>> {
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());

    let json_abs = cfg.root_dir.join(&cfg.json_path);
    let capnp_abs = cfg.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));

    // Projects and contributions that do not answer in this run keep their last figures
    let (previous, _) = read_copies(
        &json_abs,
        capnp_abs.as_deref(),
        decode_rollup_packed,
        |rollup| rollup.updated_utc.as_str(),
    );
    let previous = previous.unwrap_or_default();

    let rows: Vec<RollupProject> = cfg
        .projects
        .par_iter()
        .map(|pref| {
            let local = local_map.and_then(|map| local_report(pref, &cfg.projects, map));
            let report = fetch_project_snapshot(pref, fetcher, local);
            let last = last_row(pref, &cfg.projects, &previous.projects);
            project_row(pref, report, last)
        })
        .collect();
    let totals = rollup_totals(&rows);
    let mut missing = project_gaps(&rows);

    let (contributor, contributions, contributions_totals) = if let Some(ref prof) = cfg.contributor
    {
        if !cfg.contributions.is_empty() || cfg.discovery.enabled {
            let published = rows_of(prof, previous.contributor.as_ref(), previous.contributions);
            let ContributionsBatch { rows, totals, gaps } = collect_batch(
                prof,
                &cfg.contributions,
                &cfg.discovery,
                &published,
                &now,
                fetcher,
            );
            missing.extend(gaps);
            (Some(prof.clone()), rows, Some(totals))
        } else {
            (Some(prof.clone()), Vec::new(), None)
        }
    } else {
        (None, Vec::new(), None)
    };

    let rollup = PortfolioRollup {
        schema_version: 2,
        updated_utc: now,
        rollup: RollupMeta {
            title: cfg.title.clone(),
            scope: cfg.scope.clone(),
            description: cfg.description.clone(),
        },
        projects: rows,
        totals,
        contributor,
        contributions,
        contributions_totals,
    };

    atomic_write(
        &json_abs,
        (serde_json::to_string_pretty(&rollup)? + "\n").as_bytes(),
    )?;

    if let Some(ref cp_abs) = capnp_abs {
        atomic_write(cp_abs, &encode_rollup_packed(&rollup)?)?;
    }

    if let Some(ref svg_rel) = cfg.svg_path {
        let svg_abs = cfg.root_dir.join(svg_rel);
        atomic_write(&svg_abs, render_rollup_svg(&rollup).as_bytes())?;
    }

    // Without any project left these files are written too, or they would keep the old names
    let csnap = contributions_from_rollup(&rollup);
    if let Some(ref csvg_rel) = cfg.contributions_svg_path {
        let csvg_abs = cfg.root_dir.join(csvg_rel);
        atomic_write(&csvg_abs, render_contributions_svg(&csnap).as_bytes())?;
    }
    write_cv_outputs(&csnap, &cfg.cv, &cfg.root_dir)?;

    if cfg.format != "json" {
        let page_abs = cfg.root_dir.join(&cfg.page_path);
        atomic_write(&page_abs, render_rollup_page(cfg, &rollup).as_bytes())?;
    }

    Ok(Updated {
        document: rollup,
        gaps: missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_is_known_by_host_owner_and_name() {
        for url in [
            "https://github.com/Acme/Widgets",
            "https://www.github.com/acme/widgets.git",
            "http://github.com/acme/widgets/tree/main?tab=readme#top",
        ] {
            assert_eq!(
                repository(url).as_deref(),
                Some("github.com/acme/widgets"),
                "{url}"
            );
        }
        assert_eq!(
            repository("https://gitlab.com/acme/tools/widgets/-/issues").as_deref(),
            Some("gitlab.com/acme/tools/widgets")
        );
        for url in ["", "acme/widgets", "https://github.com/acme", "https://"] {
            assert_eq!(repository(url), None, "{url}");
        }
    }
}
