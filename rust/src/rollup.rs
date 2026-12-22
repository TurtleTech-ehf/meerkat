//! Scoped portfolio rollups aggregating live per-project `stats.capnp.bin` or
//! `stats.json` snapshots with automatic cross-paper DOI deduplication.

use anyhow::Result;
use chrono::Utc;
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::config::{RollupConfig, RollupProjectRef};
use crate::contributions::collect_contributions_batch;
use crate::cv::{contributions_from_rollup, write_cv_outputs};
use crate::fetch::atomic_write;
use crate::http::HttpFetcher;
use crate::model::{
    CollectorStatus, PortfolioRollup, RollupMeta, RollupProject, RollupTotals, StatsSnapshot,
    UpstreamContribution, saturating_sum,
};
use crate::render::render_rollup_page;
use crate::svg::{render_contributions_svg, render_rollup_svg};
use crate::wire::{decode_rollup_packed, decode_snapshot_packed, encode_rollup_packed};

fn fetch_project_snapshot(
    pref: &RollupProjectRef,
    fetcher: &dyn HttpFetcher,
    local_map: Option<&HashMap<String, PathBuf>>,
) -> Option<StatsSnapshot> {
    // Prefer Cap'n Proto packed binary when configured, falling back to JSON
    if !pref.stats_capnp_url.is_empty()
        && let Some(bytes) = fetcher.get_bytes(&pref.stats_capnp_url, None)
        && let Ok(snap) = decode_snapshot_packed(&bytes)
    {
        return Some(snap);
    }
    if let Some(val) = fetcher.get_json(&pref.stats_json_url, None)
        && let Ok(snap) = serde_json::from_value::<StatsSnapshot>(val)
    {
        return Some(snap);
    }
    if let Some(lm) = local_map
        && let Some(lp) = lm.get(&pref.slug)
        && let Ok(bytes) = fs::read(lp)
    {
        if let Ok(snap) = decode_snapshot_packed(&bytes) {
            return Some(snap);
        }
        if let Ok(snap) = serde_json::from_slice::<StatsSnapshot>(&bytes) {
            return Some(snap);
        }
    }
    None
}

fn summarize_project(
    pref: &RollupProjectRef,
    snap: Option<StatsSnapshot>,
) -> (RollupProject, HashMap<String, u64>) {
    let mut own_cites: HashMap<String, u64> = HashMap::new();
    let Some(s) = snap else {
        return (
            RollupProject {
                name: pref.name.clone(),
                slug: pref.slug.clone(),
                category: pref.category.clone(),
                status: CollectorStatus::Error,
                stats_json_url: pref.stats_json_url.clone(),
                stats_capnp_url: pref.stats_capnp_url.clone(),
                docs_url: pref.docs_url.clone(),
                repo_url: pref.repo_url.clone(),
                role: pref.role.clone(),
                area: pref.area.clone(),
                since: pref.since.clone(),
                note: pref.note.clone(),
                ..Default::default()
            },
            own_cites,
        );
    };

    for w in &s.scholarly.works {
        if w.own && !w.doi.is_empty() {
            let doi = w.doi.trim().to_lowercase();
            let cites = w
                .citations
                .max(w.crossref_citations.max(w.openalex_citations));
            let entry = own_cites.entry(doi).or_insert(0);
            *entry = (*entry).max(cites);
        }
    }
    let proj_cites = if !own_cites.is_empty() {
        saturating_sum(own_cites.values().copied())
    } else {
        s.totals.citations
    };

    let docs_url = if !pref.docs_url.is_empty() {
        pref.docs_url.clone()
    } else {
        s.project.docs_url.clone()
    };
    let repo_url = if !pref.repo_url.is_empty() {
        pref.repo_url.clone()
    } else {
        s.github.as_ref().map(|g| g.url.clone()).unwrap_or_default()
    };
    let (total_code, total_files, primary_language) = s
        .codebase
        .as_ref()
        .map(|cb| {
            let primary = cb
                .languages
                .first()
                .map(|l| l.name.clone())
                .unwrap_or_default();
            (cb.total_code, cb.total_files, primary)
        })
        .unwrap_or((0, 0, String::new()));

    (
        RollupProject {
            name: pref.name.clone(),
            slug: pref.slug.clone(),
            category: pref.category.clone(),
            status: CollectorStatus::Ok,
            stats_json_url: pref.stats_json_url.clone(),
            stats_capnp_url: pref.stats_capnp_url.clone(),
            docs_url,
            repo_url,
            all_downloads: s.totals.all_downloads,
            stars: s.github.as_ref().map(|g| g.stars).unwrap_or(0),
            citations: proj_cites,
            antics_visitor_days: s.antics.as_ref().map(|a| a.visitor_days).unwrap_or(0),
            antics_pageviews: s.antics.as_ref().map(|a| a.pageviews).unwrap_or(0),
            antics_dashboard_url: s
                .antics
                .as_ref()
                .map(|a| a.dashboard_url.clone())
                .unwrap_or_default(),
            updated_utc: s.updated_utc,
            total_code,
            total_files,
            primary_language,
            dependent_packages: s.totals.dependent_packages,
            dependent_repos: s.totals.dependent_repos,
            bus_factor: s.sustainability.as_ref().map(|x| x.bus_factor).unwrap_or(0),
            openssf_score: s
                .sustainability
                .as_ref()
                .map(|x| x.openssf_score)
                .unwrap_or(-1.0),
            fair_passed: s.fairness.as_ref().map(|f| f.passed_count).unwrap_or(0),
            fair_total: s.fairness.as_ref().map(|f| f.total_count).unwrap_or(0),
            role: pref.role.clone(),
            area: pref.area.clone(),
            since: pref.since.clone(),
            note: pref.note.clone(),
        },
        own_cites,
    )
}

pub fn run_rollup(
    cfg: &RollupConfig,
    fetcher: &dyn HttpFetcher,
    now_utc: Option<&str>,
    local_map: Option<&HashMap<String, PathBuf>>,
) -> Result<PortfolioRollup> {
    let now = now_utc
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());

    let results: Vec<(RollupProject, HashMap<String, u64>)> = cfg
        .projects
        .par_iter()
        .map(|pref| {
            let snap = fetch_project_snapshot(pref, fetcher, local_map);
            summarize_project(pref, snap)
        })
        .collect();

    let mut rows = Vec::with_capacity(results.len());
    let mut dedup_dois: HashMap<String, u64> = HashMap::new();
    for (row, cites) in results {
        rows.push(row);
        for (doi, count) in cites {
            let e = dedup_dois.entry(doi).or_insert(0);
            *e = (*e).max(count);
        }
    }

    let totals = RollupTotals {
        project_count: rows.len() as u32,
        ok_count: rows
            .iter()
            .filter(|r| r.status == CollectorStatus::Ok)
            .count() as u32,
        all_downloads: saturating_sum(rows.iter().map(|r| r.all_downloads)),
        stars: saturating_sum(rows.iter().map(|r| r.stars)),
        unique_doi_count: dedup_dois.len() as u32,
        citations: saturating_sum(dedup_dois.values().copied()),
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
    };

    let json_abs = cfg.root_dir.join(&cfg.json_path);
    let capnp_abs = cfg.capnp_path.as_ref().map(|p| cfg.root_dir.join(p));

    // Load previous upstream contributions for graceful cached fallback on rate limits
    let prev_contribs: Vec<UpstreamContribution> = capnp_abs
        .as_deref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| decode_rollup_packed(&b).ok())
        .map(|r| r.contributions)
        .or_else(|| {
            fs::read_to_string(&json_abs)
                .ok()
                .and_then(|s| serde_json::from_str::<PortfolioRollup>(&s).ok())
                .map(|r| r.contributions)
        })
        .unwrap_or_default();

    let (contributor, contributions, contributions_totals) = if let Some(ref prof) = cfg.contributor
    {
        if !cfg.contributions.is_empty() || cfg.discovery.enabled {
            let (items, ctot) = collect_contributions_batch(
                prof,
                &cfg.contributions,
                &cfg.discovery,
                &prev_contribs,
                &now,
                fetcher,
            );
            (Some(prof.clone()), items, Some(ctot))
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

    if !rollup.contributions.is_empty() {
        let csnap = contributions_from_rollup(&rollup);
        if let Some(ref csvg_rel) = cfg.contributions_svg_path {
            let csvg_abs = cfg.root_dir.join(csvg_rel);
            atomic_write(&csvg_abs, render_contributions_svg(&csnap).as_bytes())?;
        }
        write_cv_outputs(&csnap, &cfg.cv, &cfg.root_dir)?;
    }

    if cfg.format != "json" {
        let page_abs = cfg.root_dir.join(&cfg.page_path);
        atomic_write(&page_abs, render_rollup_page(cfg, &rollup).as_bytes())?;
    }

    Ok(rollup)
}
