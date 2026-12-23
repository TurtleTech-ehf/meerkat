//! Multi-format CV, Resume, and embeddable component exporters for upstream
//! open-source contributions.
//!
//! Supported formats:
//! - `latex`: Drop-in `\input{...}` snippet compatible with `moderncv`, Awesome-CV,
//!   or plain `article` + `booktabs` + `hyperref`, with clickable PR provenance links.
//! - `typst`: Modern Typst module exporting structured data + ready-to-render
//!   `#contributions-table()` and `#contributions-bullets()` helpers.
//! - `org`: Emacs Org-mode table + highlights (ox-hugo / ox-latex ready).
//! - `markdown`: GitHub-Flavored Markdown table + prose summary + highlights.
//! - `json-resume`: Standard JSON Resume v1 (`projects` + `meta.meerkat`).
//! - `html`: Zero-JS, responsive, dark/light & print-friendly HTML5 component.
//! - `prose`: Crisp, factual 1-paragraph CV / cover-letter summary computed
//!   strictly from verified counts (never conflates downloads with users).

use anyhow::{Context, Result};
use serde_json::json;
use std::path::{Path, PathBuf};

use crate::config::CvOutputsConfig;
use crate::contributions::{by_activity, compute_contributions_totals};
use crate::coverage::day;
use crate::fetch::atomic_write;
use crate::markup::{Markup, html, latex, latex_url, link_target, one_line, typst};
use crate::model::{
    CollectorStatus, ContributionsSnapshot, ContributionsTotals, ContributorProfile,
    PortfolioRollup, UpstreamContribution, saturating_sum,
};
use crate::paths::inside;
use crate::svg::format_commas;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CvFormat {
    Latex,
    Typst,
    Org,
    Markdown,
    JsonResume,
    Html,
    Prose,
}

#[derive(Clone, Debug)]
pub struct CvRenderOptions {
    pub max_items: Option<usize>,
    pub min_merged_prs: u64,
    pub include_header: bool,
}

impl Default for CvRenderOptions {
    fn default() -> Self {
        Self {
            max_items: None,
            min_merged_prs: 0,
            include_header: true,
        }
    }
}

/// Construct a `ContributionsSnapshot` view from a `PortfolioRollup`.
pub fn contributions_from_rollup(rollup: &PortfolioRollup) -> ContributionsSnapshot {
    let contributor = rollup.contributor.clone().unwrap_or_default();
    let totals = rollup
        .contributions_totals
        .clone()
        .unwrap_or_else(|| compute_contributions_totals(&rollup.contributions));
    ContributionsSnapshot {
        schema_version: rollup.schema_version,
        updated_utc: rollup.updated_utc.clone(),
        title: if rollup.rollup.title.is_empty() {
            "Contributions to Other Projects".into()
        } else {
            format!("{} — Upstream Contributions", rollup.rollup.title)
        },
        description: rollup.rollup.description.clone(),
        contributor,
        contributions: rollup.contributions.clone(),
        totals,
    }
}

/// The projects of a CV and the numbers of its headline.
struct Selection<'a> {
    /// The projects to show, those with the most merged pull requests first.
    rows: Vec<&'a UpstreamContribution>,
    /// These count every project with enough merged pull requests, shown or not.
    project_count: usize,
    merged_prs: u64,
    reviewed_prs: u64,
    maintainer_count: usize,
}

impl<'a> Selection<'a> {
    fn new(snap: &'a ContributionsSnapshot, opts: &CvRenderOptions) -> Self {
        let mut rows: Vec<&UpstreamContribution> = snap
            .contributions
            .iter()
            // Without an answer there are no numbers yet, and zeros would be wrong
            .filter(|c| c.status != CollectorStatus::Error)
            .filter(|c| c.merged_prs >= opts.min_merged_prs)
            .collect();
        rows.sort_by(|a, b| by_activity(a, b));
        let project_count = rows.len();
        let merged_prs = saturating_sum(rows.iter().map(|c| c.merged_prs));
        let reviewed_prs = saturating_sum(rows.iter().map(|c| c.reviewed_prs));
        let maintainer_count = rows.iter().filter(|c| c.is_maintainer_role()).count();
        if let Some(limit) = opts.max_items {
            rows.truncate(limit);
        }
        Self {
            rows,
            project_count,
            merged_prs,
            reviewed_prs,
            maintainer_count,
        }
    }

    fn truncated(&self) -> bool {
        self.rows.len() < self.project_count
    }

    /// What the numbers of an Org or Markdown page cover.
    fn scope_note(&self) -> String {
        let mut note = format!("{} upstream open-source projects", self.project_count);
        if self.truncated() {
            note.push_str(&format!(" (top {} listed below)", self.rows.len()));
        }
        note
    }
}

/// `label`, which is LaTeX, as a link to `url`, or alone when that is no web address.
fn latex_link(label: &str, url: &str) -> String {
    match latex_url(url) {
        Some(url) => format!(r"\meerkatHref{{{url}}}{{{label}}}"),
        None => label.to_string(),
    }
}

/// `label`, which is HTML, as a link to `url`, or alone when that is no web address.
fn html_link(label: &str, url: &str) -> String {
    match link_target(url) {
        Some(url) => format!(r#"<a href="{}" rel="noopener">{label}</a>"#, html(&url)),
        None => label.to_string(),
    }
}

/// One project in the table of an Org or Markdown page.
fn table_row(page: Markup, c: &UpstreamContribution) -> String {
    let link = |label: &str, url: &str| page.link(label, url).unwrap_or_else(|| page.text(label));
    format!(
        "| {} | {} | {} | {} | {} | {} |",
        link(&c.name, &c.repo_url),
        page.cell(&c.display_role()),
        link(&format_commas(c.merged_prs), &c.merged_prs_url),
        link(&format_commas(c.reviewed_prs), &c.reviewed_prs_url),
        format_commas(c.stars),
        page.cell(&format_reach_notes(c)),
    )
}

/// The day of the numbers of a project that did not answer in the run of the snapshot.
fn kept_from(c: &UpstreamContribution) -> Option<String> {
    (c.status == CollectorStatus::Cached).then(|| format!("as of {}", day(&c.fetched_at)))
}

fn format_reach_notes(c: &UpstreamContribution) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(rank) = c.rank_label() {
        parts.push(rank);
    }
    for p in &c.packages {
        if p.downloads > 0 {
            parts.push(format!(
                "{} {} downloads ({})",
                format_commas(p.downloads),
                p.registry,
                p.name
            ));
        }
    }
    if !c.note.is_empty() {
        parts.push(c.note.clone());
    }
    parts.extend(kept_from(c));
    parts.join("; ")
}

fn format_project_clause(c: &UpstreamContribution) -> String {
    let target = if c.area.is_empty() {
        c.name.clone()
    } else {
        format!("{}'s {}", c.name, c.area)
    };
    let mut details = Vec::new();
    if c.merged_prs > 0 {
        let noun = if c.merged_prs == 1 {
            "merged PR"
        } else {
            "merged PRs"
        };
        details.push(format!("{} {noun}", format_commas(c.merged_prs)));
    }
    if c.reviewed_prs > 0 {
        let noun = if c.reviewed_prs == 1 {
            "review"
        } else {
            "reviews"
        };
        details.push(format!("{} {noun}", format_commas(c.reviewed_prs)));
    }
    if let Some(rank) = c.rank_label()
        && c.contributor_rank <= 5
    {
        details.push(rank);
    }
    if let Some(top_pkg) = c.packages.iter().max_by_key(|p| p.downloads)
        && top_pkg.downloads >= 10_000
    {
        details.push(format!(
            "{} {} downloads",
            format_commas(top_pkg.downloads),
            top_pkg.registry
        ));
    }
    details.extend(kept_from(c));
    let clause = if details.is_empty() {
        target
    } else {
        format!("{target} ({})", details.join(", "))
    };
    one_line(&clause)
}

fn join_english(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        _ => {
            let head = items[..items.len() - 1].join(", ");
            format!("{head}, and {}", items[items.len() - 1])
        }
    }
}

/// Generate a crisp, factual, non-hyped 1-paragraph CV / cover-letter summary
/// directly from verified snapshot numbers. Never equates downloads to users.
pub fn render_cv_prose(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let cv = Selection::new(snap, opts);
    if cv.rows.is_empty() {
        return "No upstream open-source contributions recorded.\n".into();
    }

    let mut maintainers = Vec::new();
    let mut co_maintainers = Vec::new();
    let mut contributors = Vec::new();

    for c in &cv.rows {
        let r = c.role.to_lowercase();
        if r.contains("co-maintainer") {
            co_maintainers.push(format_project_clause(c));
        } else if c.is_maintainer_role() {
            maintainers.push(format_project_clause(c));
        } else {
            contributors.push(format_project_clause(c));
        }
    }

    let mut clauses = Vec::new();
    if !maintainers.is_empty() {
        clauses.push(format!("Maintain {}", join_english(&maintainers)));
    }
    if !co_maintainers.is_empty() {
        let verb = if clauses.is_empty() {
            "Co-maintain"
        } else {
            "co-maintain"
        };
        clauses.push(format!("{verb} {}", join_english(&co_maintainers)));
    }
    if !contributors.is_empty() {
        let verb = if clauses.is_empty() {
            "Contribute to"
        } else {
            "contribute to"
        };
        clauses.push(format!("{verb} {}", join_english(&contributors)));
    }

    let first_sentence = format!("{}.", join_english(&clauses));
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);

    let second_sentence = format!(
        "Across {} tracked upstream open-source projects (verified {} UTC): {} merged pull requests authored and {} pull requests by other contributors reviewed.",
        cv.project_count,
        one_line(date_only),
        format_commas(cv.merged_prs),
        format_commas(cv.reviewed_prs),
    );

    if !snap.contributor.summary.is_empty() {
        format!(
            "{}\n\n{first_sentence} {second_sentence}\n",
            snap.contributor.summary
        )
    } else {
        format!("{first_sentence} {second_sentence}\n")
    }
}

pub fn render_cv_latex(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let cv = Selection::new(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let handle = &snap.contributor.handle;

    let mut lines = vec![
        format!(
            "% Generated by TurtleTech-ehf/meerkat on {} UTC (zero-telemetry public GitHub/registry data)",
            one_line(&snap.updated_utc)
        ),
        "% Drop-in CV component: \\input{cv_contributions.tex}".into(),
        "% Optional packages: booktabs, hyperref (graceful fallback if hyperref is absent)".into(),
        r"\providecommand{\meerkatHref}[2]{\ifdefined\href\href{#1}{#2}\else #2\fi}".into(),
        String::new(),
        format!(
            r"\newcommand{{\meerkatContribSummary}}{{{} merged pull requests authored and {} peer reviews of others' pull requests across {} upstream open-source projects (as of {} UTC).}}",
            format_commas(cv.merged_prs),
            format_commas(cv.reviewed_prs),
            cv.project_count,
            latex(date_only)
        ),
        String::new(),
        r"\newcommand{\meerkatContribTable}{%".into(),
        r"\begin{tabular}{llrrrl}".into(),
        r"\hline".into(),
        r"\textbf{Project} & \textbf{Role} & \textbf{Merged PRs} & \textbf{Reviews} & \textbf{Project Stars} & \textbf{Scope / Reach} \\".into(),
        r"\hline".into(),
    ];

    for c in &cv.rows {
        lines.push(format!(
            "{} & {} & {} & {} & {} & {} \\\\",
            latex_link(&latex(&c.name), &c.repo_url),
            latex(&c.display_role()),
            latex_link(&format_commas(c.merged_prs), &c.merged_prs_url),
            latex_link(&format_commas(c.reviewed_prs), &c.reviewed_prs_url),
            format_commas(c.stars),
            latex(&format_reach_notes(c)),
        ));
    }

    let total_label = if cv.truncated() {
        format!(
            "Total ({} projects; top {} shown)",
            cv.project_count,
            cv.rows.len()
        )
    } else {
        format!("Total ({} projects)", cv.project_count)
    };
    lines.extend([
        r"\hline".into(),
        format!(
            r"\textbf{{{total_label}}} & --- & \textbf{{{}}} & \textbf{{{}}} & --- & \emph{{Public GitHub (@{})}} \\",
            format_commas(cv.merged_prs),
            format_commas(cv.reviewed_prs),
            latex(handle)
        ),
        r"\hline".into(),
        r"\end{tabular}".into(),
        r"}".into(),
        String::new(),
        r"\newcommand{\meerkatContribItems}{%".into(),
        r"\begin{itemize}".into(),
    ]);

    for c in &cv.rows {
        let proj = latex_link(&format!(r"\textbf{{{}}}", latex(&c.name)), &c.repo_url);
        let mut stats_bits = vec![
            format!("{} merged PRs", format_commas(c.merged_prs)),
            format!("{} reviews of others' PRs", format_commas(c.reviewed_prs)),
            format!("{} stars", format_commas(c.stars)),
        ];
        let reach = format_reach_notes(c);
        if !reach.is_empty() {
            stats_bits.push(latex(&reach));
        }
        lines.push(format!(
            r"  \item {proj} --- {}: {}.",
            latex(&c.display_role()),
            stats_bits.join("; ")
        ));
        for hl in &c.highlights {
            lines.push(format!(r"    \\ \emph{{Highlight:}} {}", latex(hl)));
        }
    }

    lines.extend([
        r"\end{itemize}".into(),
        r"}".into(),
        String::new(),
        format!(
            r"% Note: Project stars and package downloads reflect upstream project reach (downloads include repeat installations), not individual ownership. Verified via GitHub handle @{}.",
            latex(handle)
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_typst(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let cv = Selection::new(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);

    let mut lines = vec![
        format!(
            "// Generated by TurtleTech-ehf/meerkat on {} UTC (zero-telemetry public GitHub/registry data)",
            one_line(&snap.updated_utc)
        ),
        "// Import in any Typst CV: #import \"cv_contributions.typ\": contributions-table, contributions-bullets, contributions-data".into(),
        String::new(),
        "#let contributions-meta = (".into(),
        format!("  updated: \"{}\",", typst(date_only)),
        format!("  handle: \"{}\",", typst(&snap.contributor.handle)),
        format!("  name: \"{}\",", typst(&snap.contributor.name)),
        format!("  orcid: \"{}\",", typst(&snap.contributor.orcid)),
        format!("  project_count: {},", cv.project_count),
        format!("  shown_count: {},", cv.rows.len()),
        format!("  merged_prs: {},", cv.merged_prs),
        format!("  reviewed_prs: {},", cv.reviewed_prs),
        ")".into(),
        String::new(),
        "#let contributions-data = (".into(),
    ];

    // The table and the list below show a project without a link when its address is empty.
    let url = |address: &str| typst(&link_target(address).unwrap_or_default());
    for c in &cv.rows {
        lines.push("  (".into());
        lines.push(format!("    name: \"{}\",", typst(&c.name)));
        lines.push(format!("    repo: \"{}\",", typst(&c.repo)));
        lines.push(format!("    repo_url: \"{}\",", url(&c.repo_url)));
        lines.push(format!("    role: \"{}\",", typst(&c.display_role())));
        lines.push(format!("    area: \"{}\",", typst(&c.area)));
        lines.push(format!("    merged_prs: {},", c.merged_prs));
        lines.push(format!("    reviewed_prs: {},", c.reviewed_prs));
        lines.push(format!("    commits: {},", c.commits));
        lines.push(format!("    contributor_rank: {},", c.contributor_rank));
        lines.push(format!("    stars: {},", c.stars));
        lines.push(format!(
            "    ecosystem_downloads: {},",
            c.ecosystem_downloads
        ));
        lines.push(format!(
            "    merged_prs_url: \"{}\",",
            url(&c.merged_prs_url)
        ));
        lines.push(format!(
            "    reviewed_prs_url: \"{}\",",
            url(&c.reviewed_prs_url)
        ));
        lines.push(format!("    reach: \"{}\",", typst(&format_reach_notes(c))));
        lines.push("  ),".into());
    }

    lines.extend([
        ")".into(),
        String::new(),
        "#let contributions-table() = {".into(),
        "  table(".into(),
        "    columns: (auto, auto, auto, auto, auto, 1fr),".into(),
        "    align: (left, left, right, right, right, left),".into(),
        "    stroke: (x: none, y: 0.5pt + luma(210)),".into(),
        "    inset: 5pt,".into(),
        "    table.header([*Project*], [*Role*], [*Merged PRs*], [*Reviews*], [*Stars*], [*Scope / Reach*]),".into(),
        "    ..contributions-data.map(c => (".into(),
        "      if c.repo_url != \"\" { link(c.repo_url)[#strong(c.name)] } else { strong(c.name) },".into(),
        "      [#c.role],".into(),
        "      if c.merged_prs_url != \"\" { link(c.merged_prs_url)[#c.merged_prs] } else { [#c.merged_prs] },".into(),
        "      if c.reviewed_prs_url != \"\" { link(c.reviewed_prs_url)[#c.reviewed_prs] } else { [#c.reviewed_prs] },".into(),
        "      [#c.stars],".into(),
        "      [#c.reach],".into(),
        "    )).flatten(),".into(),
        "  )".into(),
        "}".into(),
        String::new(),
        "#let contributions-bullets() = {".into(),
        "  for c in contributions-data [".into(),
        "    - #if c.repo_url != \"\" { link(c.repo_url)[*#c.name*] } else { [*#c.name*] } (#c.role): #c.merged_prs merged PRs, #c.reviewed_prs peer reviews (#c.stars GitHub stars)#if c.reach != \"\" [; #c.reach].".into(),
        "  ]".into(),
        "}".into(),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_org(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let page = Markup::Org;
    let handle = &snap.contributor.handle;
    let cv = Selection::new(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);

    let mut lines = Vec::new();
    if opts.include_header {
        lines.extend(["* Contributions to Other Projects".into(), String::new()]);
    }
    let scope_note = cv.scope_note();
    lines.extend([
        format!(
            "*{} merged pull requests* authored and *{} peer reviews* of other contributors' pull requests across *{scope_note}* (verified {} UTC via GitHub {}).",
            format_commas(cv.merged_prs),
            format_commas(cv.reviewed_prs),
            page.text(date_only),
            page.code(&format!("@{handle}")),
        ),
        String::new(),
        "| Project | Role | Merged PRs | Other People's Reviewed | Project Stars | Ecosystem Reach / Notes |".into(),
        "|---------+------+------------+-------------------------+---------------+-------------------------|".into(),
    ]);

    lines.extend(cv.rows.iter().map(|c| table_row(page, c)));

    lines.extend([
        String::new(),
        format!(
            "/Note: Counts reflect merged pull requests authored by {} and peer reviews of others' pull requests ({}). Project stars and package downloads measure upstream project reach (downloads include repeat installations), not individual ownership./",
            page.code(&format!("@{handle}")),
            page.code(&format!("reviewed-by:{handle} -author:{handle}")),
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_markdown(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let page = Markup::Markdown;
    let handle = &snap.contributor.handle;
    let cv = Selection::new(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);

    let mut lines = Vec::new();
    if opts.include_header {
        lines.extend(["## Contributions to Other Projects".into(), String::new()]);
    }
    let scope_note = cv.scope_note();
    lines.extend([
        format!(
            "**{} merged pull requests** authored and **{} peer reviews** of other contributors' pull requests across **{scope_note}** (verified {} UTC via GitHub {}).",
            format_commas(cv.merged_prs),
            format_commas(cv.reviewed_prs),
            page.text(date_only),
            page.code(&format!("@{handle}")),
        ),
        String::new(),
        "| Project | Role | Merged PRs | Other People's Reviewed | Project Stars | Ecosystem Reach / Notes |".into(),
        "|---|---|---:|---:|---:|---|".into(),
    ]);

    lines.extend(cv.rows.iter().map(|c| table_row(page, c)));

    let has_highlights = cv.rows.iter().any(|c| !c.highlights.is_empty());
    if has_highlights {
        lines.extend([
            String::new(),
            "### Selected Highlights".into(),
            String::new(),
        ]);
        for c in &cv.rows {
            for hl in &c.highlights {
                lines.push(format!("- **{}**: {}", page.text(&c.name), one_line(hl)));
            }
        }
    }

    lines.extend([
        String::new(),
        format!(
            "*Counts reflect merged pull requests authored by {} and peer reviews on others' pull requests ({}). Project stars and registry downloads represent upstream project reach (downloads include repeat installations and CI), kept strictly separate from owned project totals.*",
            page.code(&format!("@{handle}")),
            page.code(&format!("reviewed-by:{handle} -author:{handle}")),
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_json_resume(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let cv = Selection::new(snap, opts);
    let projects: Vec<serde_json::Value> = cv
        .rows
        .iter()
        .map(|c| {
            let mut highlights = vec![format!(
                "{} merged pull requests authored; {} pull requests by other contributors reviewed ({} project GitHub stars)",
                format_commas(c.merged_prs),
                format_commas(c.reviewed_prs),
                format_commas(c.stars),
            )];
            if let Some(rank) = c.rank_label() {
                highlights.push(format!("{rank} ({} commits)", format_commas(c.commits)));
            }
            for p in &c.packages {
                if p.downloads > 0 {
                    highlights.push(format!(
                        "Upstream package reach: {} {} downloads on {} (includes repeat installs)",
                        format_commas(p.downloads),
                        p.name,
                        p.registry
                    ));
                }
            }
            highlights.extend(kept_from(c).map(|day| format!("Numbers {day}")));
            highlights.extend(c.highlights.iter().cloned());

            let mut keywords = vec!["open-source".to_string(), c.role.clone()];
            if !c.primary_language.is_empty() {
                keywords.push(c.primary_language.clone());
            }
            if !c.area.is_empty() {
                keywords.push(c.area.clone());
            }

            let mut obj = json!({
                "name": c.name,
                "description": if c.note.is_empty() {
                    format!("Upstream open-source contributions to {}", c.repo)
                } else {
                    c.note.clone()
                },
                "highlights": highlights,
                "keywords": keywords,
                "url": link_target(&c.repo_url).unwrap_or_default(),
                "roles": [c.display_role()],
                "entity": c.repo,
                "type": "open-source",
            });
            if !c.since.is_empty() {
                obj["startDate"] = json!(c.since);
            }
            obj
        })
        .collect();

    let payload = json!({
        "$schema": "https://raw.githubusercontent.com/jsonresume/resume-schema/v1.0.0/schema.json",
        "basics": {
            "name": snap.contributor.name,
            "url": link_target(&snap.contributor.url).unwrap_or_default(),
            "summary": render_cv_prose(snap, opts).trim(),
            "profiles": [
                {
                    "network": "GitHub",
                    "username": snap.contributor.handle,
                    "url": format!("https://github.com/{}", snap.contributor.handle),
                }
            ]
        },
        "projects": projects,
        "meta": {
            "lastModified": snap.updated_utc,
            "meerkat": {
                "schema_version": snap.schema_version,
                "orcid": snap.contributor.orcid,
                "totals": snap.totals,
            }
        }
    });

    format!("{payload:#}\n")
}

pub fn render_cv_html(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let cv = Selection::new(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let mut out = String::new();
    out.push_str(
        r#"<section class="meerkat-contributions" aria-labelledby="mk-contrib-heading">
<style>
  .meerkat-contributions {
    --mk-bg: #ffffff;
    --mk-surface: #f8fafc;
    --mk-border: #e2e8f0;
    --mk-text: #0f172a;
    --mk-muted: #475569;
    --mk-accent: #0f766e;
    --mk-accent-soft: #ccfbf1;
    --mk-gold: #b45309;
    --mk-gold-soft: #fef3c7;
    font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    color: var(--mk-text);
    background: var(--mk-bg);
    border: 1px solid var(--mk-border);
    border-radius: 12px;
    padding: 1.25rem 1.5rem;
    font-variant-numeric: tabular-nums;
  }
  @media (prefers-color-scheme: dark) {
    .meerkat-contributions {
      --mk-bg: #0f172a;
      --mk-surface: #1e293b;
      --mk-border: #334155;
      --mk-text: #f8fafc;
      --mk-muted: #94a3b8;
      --mk-accent: #2dd4bf;
      --mk-accent-soft: #134e4a;
      --mk-gold: #fbbf24;
      --mk-gold-soft: #451a03;
    }
  }
  .mk-head { display: flex; justify-content: space-between; align-items: baseline; flex-wrap: wrap; gap: 0.5rem; margin-bottom: 0.75rem; }
  .mk-head h2 { margin: 0; font-size: 1.2rem; color: inherit; }
  .mk-date { font-size: 0.8rem; color: var(--mk-muted); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  .mk-kpis { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.75rem; margin: 0.75rem 0 1rem; }
  .mk-kpi { background: var(--mk-surface); border: 1px solid var(--mk-border); border-radius: 8px; padding: 0.65rem 0.85rem; }
  .mk-kpi strong { display: block; font-size: 1.35rem; line-height: 1.15; }
  .mk-kpi span { font-size: 0.78rem; color: var(--mk-muted); }
  .mk-table-wrap { overflow-x: auto; }
  .mk-table { width: 100%; border-collapse: collapse; font-size: 0.9rem; color: inherit; background: none; }
  .mk-table th, .mk-table td { padding: 0.55rem 0.65rem; border-bottom: 1px solid var(--mk-border); text-align: left; }
  .mk-table th.num, .mk-table td.num { text-align: right; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  .mk-table a { color: var(--mk-accent); text-decoration: none; font-weight: 600; }
  .mk-table a:hover { text-decoration: underline; }
  .mk-badge { display: inline-block; font-size: 0.75rem; font-weight: 600; padding: 0.12rem 0.5rem; border-radius: 999px; background: var(--mk-accent-soft); color: var(--mk-accent); }
  .mk-badge.rank { background: var(--mk-gold-soft); color: var(--mk-gold); margin-left: 0.25rem; }
  .mk-note { margin: 0.85rem 0 0; font-size: 0.78rem; color: var(--mk-muted); line-height: 1.45; }
  .mk-note code { color: inherit; background: none; }
  @media print {
    .meerkat-contributions { border: none; padding: 0; }
    .mk-table a { color: inherit; text-decoration: none; }
  }
</style>
"#,
    );

    out.push_str(&format!(
        r#"<div class="mk-head"><h2 id="mk-contrib-heading">Contributions to Other Projects</h2><span class="mk-date">Verified {} UTC · @{}</span></div>
<div class="mk-kpis">
  <div class="mk-kpi"><strong>{}</strong><span>Merged PRs authored</span></div>
  <div class="mk-kpi"><strong>{}</strong><span>Others' PRs reviewed</span></div>
  <div class="mk-kpi"><strong>{}</strong><span>Upstream projects</span></div>
  <div class="mk-kpi"><strong>{}</strong><span>Maintainer roles</span></div>
</div>
<div class="mk-table-wrap">
<table class="mk-table">
  <thead><tr><th>Project</th><th>Role</th><th class="num">Merged PRs</th><th class="num">Reviews (Others)</th><th class="num">Project Stars</th><th>Scope / Ecosystem Reach</th></tr></thead>
  <tbody>
"#,
        html(date_only),
        html(&snap.contributor.handle),
        format_commas(cv.merged_prs),
        format_commas(cv.reviewed_prs),
        cv.project_count,
        cv.maintainer_count,
    ));

    for c in &cv.rows {
        let rank_html = c
            .rank_label()
            .map(|r| format!(r#"<span class="mk-badge rank">{}</span>"#, html(&r)))
            .unwrap_or_default();
        out.push_str(&format!(
            r#"    <tr><td>{}</td><td><span class="mk-badge">{}</span>{rank_html}</td><td class="num">{}</td><td class="num">{}</td><td class="num">{}</td><td>{}</td></tr>
"#,
            html_link(&html(&c.name), &c.repo_url),
            html(&c.display_role()),
            html_link(&format_commas(c.merged_prs), &c.merged_prs_url),
            html_link(&format_commas(c.reviewed_prs), &c.reviewed_prs_url),
            format_commas(c.stars),
            html(&format_reach_notes(c)),
        ));
    }

    out.push_str(&format!(
        r#"  </tbody>
</table>
</div>
<p class="mk-note">Counts reflect merged pull requests authored by @{h} and peer reviews on others' pull requests (<code>reviewed-by:{h} -author:{h}</code>). Project stars and package downloads indicate upstream project reach (downloads include repeat installs and CI) and are never added to owned-project totals.</p>
</section>
"#,
        h = html(&snap.contributor.handle),
    ));

    out
}

pub fn render_cv(snap: &ContributionsSnapshot, fmt: CvFormat, opts: &CvRenderOptions) -> String {
    match fmt {
        CvFormat::Latex => render_cv_latex(snap, opts),
        CvFormat::Typst => render_cv_typst(snap, opts),
        CvFormat::Org => render_cv_org(snap, opts),
        CvFormat::Markdown => render_cv_markdown(snap, opts),
        CvFormat::JsonResume => render_cv_json_resume(snap, opts),
        CvFormat::Html => render_cv_html(snap, opts),
        CvFormat::Prose => render_cv_prose(snap, opts),
    }
}

impl CvOutputsConfig {
    /// Every configured file with the format it receives.
    pub(crate) fn targets(&self) -> impl Iterator<Item = (CvFormat, &PathBuf)> {
        [
            (CvFormat::Latex, &self.latex),
            (CvFormat::Typst, &self.typst),
            (CvFormat::Org, &self.org),
            (CvFormat::Markdown, &self.markdown),
            (CvFormat::JsonResume, &self.json_resume),
            (CvFormat::Html, &self.html),
            (CvFormat::Prose, &self.prose),
        ]
        .into_iter()
        .filter_map(|(format, path)| Some((format, path.as_ref()?)))
    }
}

/// Write every configured CV file, all of them below `root_dir`.
pub fn write_cv_outputs(
    snap: &ContributionsSnapshot,
    cv: &CvOutputsConfig,
    root_dir: &Path,
) -> Result<()> {
    let opts = CvRenderOptions {
        max_items: cv.max_items,
        min_merged_prs: cv.min_prs,
        include_header: true,
    };
    for (format, path) in cv.targets() {
        let file = inside(root_dir, path)?;
        atomic_write(&file, render_cv(snap, format, &opts).as_bytes())
            .with_context(|| format!("writing CV output {}", file.display()))?;
    }
    Ok(())
}

/// Build a lightweight `ContributionsSnapshot` directly from parts (used by rollup & tests).
pub fn build_contributions_snapshot(
    title: String,
    description: String,
    updated_utc: String,
    contributor: ContributorProfile,
    contributions: Vec<UpstreamContribution>,
    totals: ContributionsTotals,
) -> ContributionsSnapshot {
    ContributionsSnapshot {
        schema_version: 2,
        updated_utc,
        title,
        description,
        contributor,
        contributions,
        totals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn cv_files_are_written_below_the_given_directory_only() {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("project");
        fs::create_dir(&root).unwrap();
        let snap = ContributionsSnapshot::default();

        let own = CvOutputsConfig {
            org: Some("cv/contributions.org".into()),
            ..Default::default()
        };
        write_cv_outputs(&snap, &own, &root).unwrap();
        assert!(root.join("cv/contributions.org").is_file());

        for path in [dir.path().join("prose.txt"), "../prose.txt".into()] {
            let cv = CvOutputsConfig {
                prose: Some(path),
                ..Default::default()
            };
            assert!(write_cv_outputs(&snap, &cv, &root).is_err(), "{cv:?}");
            assert!(!dir.path().join("prose.txt").exists());
        }
    }

    #[test]
    fn headline_numbers_cover_the_projects_that_pass_the_filter() {
        let project = |name: &str, merged_prs: u64, reviewed_prs: u64| UpstreamContribution {
            name: name.into(),
            role: "maintainer".into(),
            merged_prs,
            reviewed_prs,
            ..Default::default()
        };
        let contributions = vec![
            project("small", 10, 1),
            project("medium", 20, 2),
            project("large", 1000, 4),
        ];
        let snap = ContributionsSnapshot {
            totals: compute_contributions_totals(&contributions),
            contributions,
            ..Default::default()
        };
        let render = |format, min_merged_prs, max_items| {
            let opts = CvRenderOptions {
                max_items,
                min_merged_prs,
                include_header: true,
            };
            render_cv(&snap, format, &opts)
        };

        let prose = render(CvFormat::Prose, 50, None);
        assert!(
            prose.starts_with("Maintain large (1,000 merged PRs, 4 reviews). Across 1 tracked")
        );
        assert!(prose.contains(" 1,000 merged pull requests authored and 4 pull requests by"));

        // The shown projects are the largest ones, and the total still covers the others.
        let latex = render(CvFormat::Latex, 0, Some(1));
        assert!(latex.contains(r"\textbf{Total (3 projects; top 1 shown)} & --- & \textbf{1,030}"));
        assert!(latex.contains("large & Maintainer") && !latex.contains("small"));
        let latex = render(CvFormat::Latex, 50, None);
        assert!(latex.contains(r"\textbf{Total (1 projects)} & --- & \textbf{1,000}"));

        let typst = render(CvFormat::Typst, 20, Some(1));
        assert!(typst.contains(
            "  project_count: 2,\n  shown_count: 1,\n  merged_prs: 1020,\n  reviewed_prs: 6,\n"
        ));
        for (format, headline) in [
            (
                CvFormat::Org,
                "*1,020 merged pull requests* authored and *6 peer reviews* of other contributors' \
                 pull requests across *2 upstream open-source projects (top 1 listed below)*",
            ),
            (
                CvFormat::Markdown,
                "across **2 upstream open-source projects (top 1 listed below)**",
            ),
            (
                CvFormat::Html,
                "<strong>2</strong><span>Upstream projects</span></div>\n  \
                 <div class=\"mk-kpi\"><strong>2</strong><span>Maintainer roles</span>",
            ),
        ] {
            let text = render(format, 20, Some(1));
            assert!(text.contains(headline), "{format:?}: {text}");
        }
    }

    #[test]
    fn a_resume_project_starts_only_when_the_year_is_known() {
        let project = |since: &str, merged_prs| UpstreamContribution {
            since: since.into(),
            merged_prs,
            ..Default::default()
        };
        let snap = ContributionsSnapshot {
            contributions: vec![project("2021", 2), project("", 1)],
            ..Default::default()
        };
        let text = render_cv(&snap, CvFormat::JsonResume, &CvRenderOptions::default());
        let resume: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(resume["projects"][0]["startDate"], "2021");
        assert_eq!(resume["projects"][1].get("startDate"), None);
    }

    /// The component sits in a page with rules of its own for headings, tables and code. In the
    /// dark those would put dark text on the dark surface.
    #[test]
    fn the_html_component_brings_its_own_text_colors() {
        let snap = ContributionsSnapshot::default();
        let page = render_cv(&snap, CvFormat::Html, &CvRenderOptions::default());
        for element in [".mk-head h2 {", ".mk-table {", ".mk-note code {"] {
            let rule = page.split_once(element).unwrap().1;
            let rule = rule.split_once('}').unwrap().0;
            assert!(rule.contains("color: inherit"), "{element} {rule}");
        }
    }

    #[test]
    fn headline_numbers_do_not_wrap_around() {
        let project = UpstreamContribution {
            merged_prs: u64::MAX,
            reviewed_prs: u64::MAX,
            ..Default::default()
        };
        let snap = ContributionsSnapshot {
            contributions: vec![project.clone(), project],
            ..Default::default()
        };
        let prose = render_cv(&snap, CvFormat::Prose, &CvRenderOptions::default());
        assert!(prose.contains(" 18,446,744,073,709,551,615 merged pull requests authored"));
    }

    #[test]
    fn values_do_not_become_code_in_any_format() {
        let snap = ContributionsSnapshot {
            updated_utc: "2026\n\\write18{x}".into(),
            contributor: ContributorProfile {
                handle: "octo`=\ncat".into(),
                url: "javascript:alert(1)".into(),
                ..Default::default()
            },
            contributions: vec![UpstreamContribution {
                name: "A\"]|<b>\n#let x = 1".into(),
                role: "lead | one\ntwo".into(),
                repo_url: "https://example.org/a}b\n\\write18{x}".into(),
                merged_prs: 1234,
                merged_prs_url: "javascript:alert(1)".into(),
                reviewed_prs: 5,
                reviewed_prs_url: "https://example.org/pulls?q=is%3Apr&p=1#top".into(),
                highlights: vec!["first\n# second".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let expected: [(CvFormat, &[&str]); 7] = [
            (
                CvFormat::Latex,
                &[
                    r"% Generated by TurtleTech-ehf/meerkat on 2026 \write18{x} UTC (zero",
                    r#"\meerkatHref{https://example.org/a\%7Db\%20\%5Cwrite18\%7Bx\%7D}{A"]|<b> \#let x = 1} & Lead | one two & 1,234 & \meerkatHref{https://example.org/pulls?q=is\%3Apr\&p=1\#top}{5} & 0 &  \\"#,
                    r"\emph{Highlight:} first \# second",
                ],
            ),
            (
                CvFormat::Typst,
                &[
                    r"// Generated by TurtleTech-ehf/meerkat on 2026 \write18{x} UTC (zero",
                    r#"  updated: "2026 \\writ","#,
                    r#"    name: "A\"]|<b> #let x = 1","#,
                    r#"    repo_url: "https://example.org/a%7Db%20%5Cwrite18%7Bx%7D","#,
                    r#"    merged_prs_url: "","#,
                ],
            ),
            (
                CvFormat::Org,
                &[
                    r"(verified =2026 \writ= UTC via GitHub ~@octo%60= cat~).",
                    r#"| [[https://example.org/a%7Db%20%5Cwrite18%7Bx%7D][~A"%5D%7C<b> #let x = 1~]] | Lead \vert{} one two | 1,234 | [[https://example.org/pulls?q=is%3Apr&p=1#top][5]] | 0 |  |"#,
                ],
            ),
            (
                CvFormat::Markdown,
                &[
                    r"(verified 2026 \\writ UTC via GitHub `@octo%60= cat`).",
                    r#"| [A"\]\|&lt;b&gt; #let x &#61; 1](https://example.org/a%7Db%20%5Cwrite18%7Bx%7D) | Lead \| one two | 1,234 | [5](https://example.org/pulls?q=is%3Apr&p=1#top) | 0 |  |"#,
                    r#"- **A"\]\|&lt;b&gt; #let x &#61; 1**: first # second"#,
                ],
            ),
            (
                CvFormat::JsonResume,
                &[
                    r#""url": """#,
                    r#""url": "https://example.org/a%7Db%20%5Cwrite18%7Bx%7D""#,
                ],
            ),
            (
                CvFormat::Html,
                &[
                    r#"<td><a href="https://example.org/a%7Db%20%5Cwrite18%7Bx%7D" rel="noopener">A&quot;]|&lt;b&gt; #let x = 1</a></td>"#,
                    r#"<td class="num">1,234</td><td class="num"><a href="https://example.org/pulls?q=is%3Apr&amp;p=1#top" rel="noopener">5</a></td>"#,
                ],
            ),
            (
                CvFormat::Prose,
                &[r#"A"]|<b> #let x = 1 (1,234 merged PRs, 5 reviews)"#],
            ),
        ];
        for (format, parts) in expected {
            let text = render_cv(&snap, format, &CvRenderOptions::default());
            for part in parts {
                assert!(text.contains(part), "{format:?}: {part}\n{text}");
            }
            assert!(!text.contains("javascript:"), "{format:?}: {text}");
        }
    }
}
