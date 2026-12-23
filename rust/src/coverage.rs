//! Which sources did not answer in a run, and how a page shows what is left of them.
//!
//! A row that was not measured keeps its last figures and says of which day they are. A row that
//! never was measured has no figure, and a zero in its place would be a claim nobody made.

use std::fmt;

use crate::config::ProjectConfig;
use crate::model::{
    CollectorStatus, PackageMetrics, RollupProject, StatsSnapshot, UpstreamContribution,
};

/// A source that did not answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Gap {
    pub source: String,
    /// The day of the figures that are kept, or `None` when there never were any.
    pub kept_from: Option<String>,
}

impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kept_from {
            Some(day) => write!(f, "{} (kept from {day})", self.source),
            None => write!(f, "{} (no figures so far)", self.source),
        }
    }
}

/// A document that was written, and what did not answer for it.
#[derive(Clone, Debug)]
pub struct Updated<T> {
    pub document: T,
    pub gaps: Vec<Gap>,
}

/// The day of a time stamp.
pub(crate) fn day(stamp: &str) -> &str {
    stamp.get(..10).unwrap_or("an unknown day")
}

pub(crate) fn gap(source: String, status: CollectorStatus, stamp: &str) -> Option<Gap> {
    let kept_from = match status {
        CollectorStatus::Ok | CollectorStatus::Skipped => return None,
        CollectorStatus::Cached => Some(day(stamp).to_string()),
        CollectorStatus::Error => None,
    };
    Some(Gap { source, kept_from })
}

/// `figures` of a row, with their day when it is not that of the page, or `n/a` without any.
pub(crate) fn shown(status: CollectorStatus, stamp: &str, figures: String) -> String {
    match status {
        CollectorStatus::Ok | CollectorStatus::Skipped => figures,
        CollectorStatus::Cached => format!("{figures} (as of {})", day(stamp)),
        CollectorStatus::Error => "n/a".into(),
    }
}

/// The sources of a project page that did not answer.
pub(crate) fn snapshot_gaps(cfg: &ProjectConfig, stats: &StatsSnapshot) -> Vec<Gap> {
    let registries = [
        ("crates.io", &stats.crates),
        ("PyPI", &stats.pypi),
        ("conda-forge", &stats.conda_forge),
        ("npm", &stats.npm),
        ("CRAN", &stats.cran),
    ];
    let packages = registries.into_iter().flat_map(|(registry, rows)| {
        rows.iter()
            .filter_map(move |(name, row): (_, &PackageMetrics)| {
                gap(format!("{registry} {name}"), row.status, &row.fetched_at)
            })
    });
    let github = stats
        .github
        .iter()
        .filter_map(|row| gap(format!("GitHub {}", row.repo), row.status, &row.fetched_at));
    let works = stats.scholarly.works.iter().filter_map(|row| {
        gap(
            format!("citations of {}", row.doi),
            row.status,
            &row.fetched_at,
        )
    });
    let archives = stats.scholarly.zenodo.iter().filter_map(|row| {
        gap(
            format!("Zenodo {}", row.record_id),
            row.status,
            &row.fetched_at,
        )
    });
    let dependencies = stats
        .sustainability
        .iter()
        .filter_map(|row| gap("crates.io index".into(), row.status, &row.fetched_at));
    // Without a token nobody asks for the dashboard, so its last figures are no gap.
    let polled = cfg
        .antics
        .as_ref()
        .is_some_and(|a| !a.share_token.is_empty());
    let antics = stats
        .antics
        .iter()
        .filter(|_| polled)
        .filter_map(|row| gap("Antics".into(), row.status, &row.fetched_at));

    packages
        .chain(github)
        .chain(works)
        .chain(archives)
        .chain(dependencies)
        .chain(antics)
        .collect()
}

/// The upstream projects and packages that did not answer.
pub(crate) fn contribution_gaps(rows: &[UpstreamContribution]) -> Vec<Gap> {
    let mut gaps = Vec::new();
    for row in rows {
        gaps.extend(gap(row.name.clone(), row.status, &row.fetched_at));
        for package in &row.packages {
            gaps.extend(gap(
                format!("{} {}", package.registry, package.name),
                package.status,
                &row.fetched_at,
            ));
        }
    }
    gaps
}

/// The projects of a portfolio that did not report.
pub(crate) fn project_gaps(rows: &[RollupProject]) -> Vec<Gap> {
    rows.iter()
        .filter_map(|row| gap(row.name.clone(), row.status, &row.updated_utc))
        .collect()
}
