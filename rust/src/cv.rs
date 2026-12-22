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
use crate::fetch::atomic_write;
use crate::model::{
    ContributionsSnapshot, ContributionsTotals, ContributorProfile, PortfolioRollup,
    UpstreamContribution,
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
    let totals = rollup.contributions_totals.clone().unwrap_or_else(|| {
        crate::contributions::compute_contributions_totals(&rollup.contributions)
    });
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

fn filtered_items<'a>(
    snap: &'a ContributionsSnapshot,
    opts: &CvRenderOptions,
) -> Vec<&'a UpstreamContribution> {
    let mut rows: Vec<&UpstreamContribution> = snap
        .contributions
        .iter()
        .filter(|c| c.merged_prs >= opts.min_merged_prs)
        .collect();
    if let Some(limit) = opts.max_items {
        rows.truncate(limit);
    }
    rows
}

fn escape_latex(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\textbackslash{}"),
            '&' => out.push_str(r"\&"),
            '%' => out.push_str(r"\%"),
            '$' => out.push_str(r"\$"),
            '#' => out.push_str(r"\#"),
            '_' => out.push_str(r"\_"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_typst(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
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
    if details.is_empty() {
        target
    } else {
        format!("{target} ({})", details.join(", "))
    }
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
    let rows = filtered_items(snap, opts);
    if rows.is_empty() {
        return "No upstream open-source contributions recorded.\n".into();
    }

    let mut maintainers = Vec::new();
    let mut co_maintainers = Vec::new();
    let mut contributors = Vec::new();

    for c in &rows {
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
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let total_merged: u64 = if rows.len() < full_count && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if rows.len() < full_count && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);

    let second_sentence = format!(
        "Across {} tracked upstream open-source projects (verified {} UTC): {} merged pull requests authored and {} pull requests by other contributors reviewed.",
        full_count,
        date_only,
        format_commas(total_merged),
        format_commas(total_reviewed),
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
    let rows = filtered_items(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let truncated = rows.len() < full_count;
    let total_merged: u64 = if truncated && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if truncated && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };
    let handle = &snap.contributor.handle;

    let mut lines = vec![
        format!(
            "% Generated by TurtleTech-ehf/meerkat on {} UTC (zero-telemetry public GitHub/registry data)",
            snap.updated_utc
        ),
        "% Drop-in CV component: \\input{cv_contributions.tex}".into(),
        "% Optional packages: booktabs, hyperref (graceful fallback if hyperref is absent)".into(),
        r"\providecommand{\meerkatHref}[2]{\ifdefined\href\href{#1}{#2}\else #2\fi}".into(),
        String::new(),
        format!(
            r"\newcommand{{\meerkatContribSummary}}{{{} merged pull requests authored and {} peer reviews of others' pull requests across {} upstream open-source projects (as of {} UTC).}}",
            format_commas(total_merged),
            format_commas(total_reviewed),
            full_count,
            escape_latex(date_only)
        ),
        String::new(),
        r"\newcommand{\meerkatContribTable}{%".into(),
        r"\begin{tabular}{llrrrl}".into(),
        r"\hline".into(),
        r"\textbf{Project} & \textbf{Role} & \textbf{Merged PRs} & \textbf{Reviews} & \textbf{Project Stars} & \textbf{Scope / Reach} \\".into(),
        r"\hline".into(),
    ];

    for c in &rows {
        let proj = if !c.repo_url.is_empty() {
            format!(
                r"\meerkatHref{{{}}}{{{}}}",
                c.repo_url,
                escape_latex(&c.name)
            )
        } else {
            escape_latex(&c.name)
        };
        let merged = if !c.merged_prs_url.is_empty() {
            format!(
                r"\meerkatHref{{{}}}{{{}}}",
                c.merged_prs_url,
                format_commas(c.merged_prs)
            )
        } else {
            format_commas(c.merged_prs)
        };
        let reviewed = if !c.reviewed_prs_url.is_empty() {
            format!(
                r"\meerkatHref{{{}}}{{{}}}",
                c.reviewed_prs_url,
                format_commas(c.reviewed_prs)
            )
        } else {
            format_commas(c.reviewed_prs)
        };
        let reach = escape_latex(&format_reach_notes(c));
        lines.push(format!(
            "{proj} & {} & {merged} & {reviewed} & {} & {reach} \\\\",
            escape_latex(&c.display_role()),
            format_commas(c.stars),
        ));
    }

    let total_label = if truncated {
        format!("Total ({full_count} projects; top {} shown)", rows.len())
    } else {
        format!("Total ({} projects)", rows.len())
    };
    lines.extend([
        r"\hline".into(),
        format!(
            r"\textbf{{{total_label}}} & --- & \textbf{{{}}} & \textbf{{{}}} & --- & \emph{{Public GitHub (@{})}} \\",
            format_commas(total_merged),
            format_commas(total_reviewed),
            escape_latex(handle)
        ),
        r"\hline".into(),
        r"\end{tabular}".into(),
        r"}".into(),
        String::new(),
        r"\newcommand{\meerkatContribItems}{%".into(),
        r"\begin{itemize}".into(),
    ]);

    for c in &rows {
        let proj = if !c.repo_url.is_empty() {
            format!(
                r"\meerkatHref{{{}}}{{\textbf{{{}}}}}",
                c.repo_url,
                escape_latex(&c.name)
            )
        } else {
            format!(r"\textbf{{{}}}", escape_latex(&c.name))
        };
        let mut stats_bits = vec![
            format!("{} merged PRs", format_commas(c.merged_prs)),
            format!("{} reviews of others' PRs", format_commas(c.reviewed_prs)),
            format!("{} stars", format_commas(c.stars)),
        ];
        let reach = format_reach_notes(c);
        if !reach.is_empty() {
            stats_bits.push(escape_latex(&reach));
        }
        lines.push(format!(
            r"  \item {proj} --- {}: {}.",
            escape_latex(&c.display_role()),
            stats_bits.join("; ")
        ));
        for hl in &c.highlights {
            lines.push(format!(r"    \\ \emph{{Highlight:}} {}", escape_latex(hl)));
        }
    }

    lines.extend([
        r"\end{itemize}".into(),
        r"}".into(),
        String::new(),
        format!(
            r"% Note: Project stars and package downloads reflect upstream project reach (downloads include repeat installations), not individual ownership. Verified via GitHub handle @{}.",
            escape_latex(handle)
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_typst(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let rows = filtered_items(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let truncated = rows.len() < full_count;
    let total_merged: u64 = if truncated && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if truncated && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };

    let mut lines = vec![
        format!(
            "// Generated by TurtleTech-ehf/meerkat on {} UTC (zero-telemetry public GitHub/registry data)",
            snap.updated_utc
        ),
        "// Import in any Typst CV: #import \"cv_contributions.typ\": contributions-table, contributions-bullets, contributions-data".into(),
        String::new(),
        "#let contributions-meta = (".into(),
        format!("  updated: \"{}\",", escape_typst(date_only)),
        format!("  handle: \"{}\",", escape_typst(&snap.contributor.handle)),
        format!("  name: \"{}\",", escape_typst(&snap.contributor.name)),
        format!("  orcid: \"{}\",", escape_typst(&snap.contributor.orcid)),
        format!("  project_count: {},", full_count),
        format!("  shown_count: {},", rows.len()),
        format!("  merged_prs: {},", total_merged),
        format!("  reviewed_prs: {},", total_reviewed),
        ")".into(),
        String::new(),
        "#let contributions-data = (".into(),
    ];

    for c in &rows {
        let reach = format_reach_notes(c);
        lines.push("  (".into());
        lines.push(format!("    name: \"{}\",", escape_typst(&c.name)));
        lines.push(format!("    repo: \"{}\",", escape_typst(&c.repo)));
        lines.push(format!("    repo_url: \"{}\",", escape_typst(&c.repo_url)));
        lines.push(format!(
            "    role: \"{}\",",
            escape_typst(&c.display_role())
        ));
        lines.push(format!("    area: \"{}\",", escape_typst(&c.area)));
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
            escape_typst(&c.merged_prs_url)
        ));
        lines.push(format!(
            "    reviewed_prs_url: \"{}\",",
            escape_typst(&c.reviewed_prs_url)
        ));
        lines.push(format!("    reach: \"{}\",", escape_typst(&reach)));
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
    let rows = filtered_items(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let truncated = rows.len() < full_count;
    let total_merged: u64 = if truncated && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if truncated && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };

    let mut lines = Vec::new();
    if opts.include_header {
        lines.extend(["* Contributions to Other Projects".into(), String::new()]);
    }
    let scope_note = if truncated {
        format!(
            "{full_count} upstream open-source projects (top {} listed below)",
            rows.len()
        )
    } else {
        format!("{} upstream open-source projects", rows.len())
    };
    lines.extend([
        format!(
            "*{total_m} merged pull requests* authored and *{total_r} peer reviews* of other contributors' pull requests across *{scope_note}* (verified {date_only} UTC via GitHub =@{}=).",
            snap.contributor.handle,
            total_m = format_commas(total_merged),
            total_r = format_commas(total_reviewed),
        ),
        String::new(),
        "| Project | Role | Merged PRs | Other People's Reviewed | Project Stars | Ecosystem Reach / Notes |".into(),
        "|---------+------+------------+-------------------------+---------------+-------------------------|".into(),
    ]);

    for c in &rows {
        let proj = if !c.repo_url.is_empty() {
            format!("[[{}][{}]]", c.repo_url, c.name)
        } else {
            c.name.clone()
        };
        let merged = if !c.merged_prs_url.is_empty() {
            format!("[[{}][{}]]", c.merged_prs_url, format_commas(c.merged_prs))
        } else {
            format_commas(c.merged_prs)
        };
        let reviewed = if !c.reviewed_prs_url.is_empty() {
            format!(
                "[[{}][{}]]",
                c.reviewed_prs_url,
                format_commas(c.reviewed_prs)
            )
        } else {
            format_commas(c.reviewed_prs)
        };
        lines.push(format!(
            "| {proj} | {} | {merged} | {reviewed} | {} | {} |",
            c.display_role(),
            format_commas(c.stars),
            format_reach_notes(c),
        ));
    }

    lines.extend([
        String::new(),
        format!(
            "/Note: Counts reflect merged pull requests authored by =@{}= and peer reviews of others' pull requests (=reviewed-by:{handle} -author:{handle}=). Project stars and package downloads measure upstream project reach (downloads include repeat installations), not individual ownership./",
            snap.contributor.handle,
            handle = snap.contributor.handle
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_markdown(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let rows = filtered_items(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let truncated = rows.len() < full_count;
    let total_merged: u64 = if truncated && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if truncated && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };

    let mut lines = Vec::new();
    if opts.include_header {
        lines.extend(["## Contributions to Other Projects".into(), String::new()]);
    }
    let scope_note = if truncated {
        format!(
            "{full_count} upstream open-source projects (top {} listed below)",
            rows.len()
        )
    } else {
        format!("{} upstream open-source projects", rows.len())
    };
    lines.extend([
        format!(
            "**{} merged pull requests** authored and **{} peer reviews** of other contributors' pull requests across **{scope_note}** (verified {date_only} UTC via GitHub `@{}`).",
            format_commas(total_merged),
            format_commas(total_reviewed),
            snap.contributor.handle,
        ),
        String::new(),
        "| Project | Role | Merged PRs | Other People's Reviewed | Project Stars | Ecosystem Reach / Notes |".into(),
        "|---|---|---:|---:|---:|---|".into(),
    ]);

    for c in &rows {
        let proj = if !c.repo_url.is_empty() {
            format!("[{}]({})", c.name, c.repo_url)
        } else {
            c.name.clone()
        };
        let merged = if !c.merged_prs_url.is_empty() {
            format!("[{}]({})", format_commas(c.merged_prs), c.merged_prs_url)
        } else {
            format_commas(c.merged_prs)
        };
        let reviewed = if !c.reviewed_prs_url.is_empty() {
            format!(
                "[{}]({})",
                format_commas(c.reviewed_prs),
                c.reviewed_prs_url
            )
        } else {
            format_commas(c.reviewed_prs)
        };
        lines.push(format!(
            "| {proj} | {} | {merged} | {reviewed} | {} | {} |",
            c.display_role(),
            format_commas(c.stars),
            format_reach_notes(c),
        ));
    }

    let has_highlights = rows.iter().any(|c| !c.highlights.is_empty());
    if has_highlights {
        lines.extend([
            String::new(),
            "### Selected Highlights".into(),
            String::new(),
        ]);
        for c in &rows {
            for hl in &c.highlights {
                lines.push(format!("- **{}**: {hl}", c.name));
            }
        }
    }

    lines.extend([
        String::new(),
        format!(
            "*Counts reflect merged pull requests authored by `@{h}` and peer reviews on others' pull requests (`reviewed-by:{h} -author:{h}`). Project stars and registry downloads represent upstream project reach (downloads include repeat installations and CI), kept strictly separate from owned project totals.*",
            h = snap.contributor.handle
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_cv_json_resume(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let rows = filtered_items(snap, opts);
    let projects: Vec<serde_json::Value> = rows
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
                "url": c.repo_url,
                "roles": [c.display_role()],
                "entity": c.repo,
                "type": "open-source",
            });
            if !c.since.is_empty() {
                obj.as_object_mut()
                    .unwrap()
                    .insert("startDate".into(), json!(c.since));
            }
            obj
        })
        .collect();

    let payload = json!({
        "$schema": "https://raw.githubusercontent.com/jsonresume/resume-schema/v1.0.0/schema.json",
        "basics": {
            "name": snap.contributor.name,
            "url": snap.contributor.url,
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

    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into()) + "\n"
}

pub fn render_cv_html(snap: &ContributionsSnapshot, opts: &CvRenderOptions) -> String {
    let rows = filtered_items(snap, opts);
    let date_only = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let full_count = snap.totals.project_count.max(rows.len() as u32) as usize;
    let truncated = rows.len() < full_count;
    let total_merged: u64 = if truncated && snap.totals.merged_prs > 0 {
        snap.totals.merged_prs
    } else {
        rows.iter().map(|c| c.merged_prs).sum()
    };
    let total_reviewed: u64 = if truncated && snap.totals.reviewed_prs > 0 {
        snap.totals.reviewed_prs
    } else {
        rows.iter().map(|c| c.reviewed_prs).sum()
    };
    let maintainer_count = if truncated && snap.totals.maintainer_count > 0 {
        snap.totals.maintainer_count as usize
    } else {
        rows.iter().filter(|c| c.is_maintainer_role()).count()
    };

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
  .mk-head h2 { margin: 0; font-size: 1.2rem; }
  .mk-date { font-size: 0.8rem; color: var(--mk-muted); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  .mk-kpis { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.75rem; margin: 0.75rem 0 1rem; }
  .mk-kpi { background: var(--mk-surface); border: 1px solid var(--mk-border); border-radius: 8px; padding: 0.65rem 0.85rem; }
  .mk-kpi strong { display: block; font-size: 1.35rem; line-height: 1.15; }
  .mk-kpi span { font-size: 0.78rem; color: var(--mk-muted); }
  .mk-table-wrap { overflow-x: auto; }
  .mk-table { width: 100%; border-collapse: collapse; font-size: 0.9rem; }
  .mk-table th, .mk-table td { padding: 0.55rem 0.65rem; border-bottom: 1px solid var(--mk-border); text-align: left; }
  .mk-table th.num, .mk-table td.num { text-align: right; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  .mk-table a { color: var(--mk-accent); text-decoration: none; font-weight: 600; }
  .mk-table a:hover { text-decoration: underline; }
  .mk-badge { display: inline-block; font-size: 0.75rem; font-weight: 600; padding: 0.12rem 0.5rem; border-radius: 999px; background: var(--mk-accent-soft); color: var(--mk-accent); }
  .mk-badge.rank { background: var(--mk-gold-soft); color: var(--mk-gold); margin-left: 0.25rem; }
  .mk-note { margin: 0.85rem 0 0; font-size: 0.78rem; color: var(--mk-muted); line-height: 1.45; }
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
        escape_html(date_only),
        escape_html(&snap.contributor.handle),
        format_commas(total_merged),
        format_commas(total_reviewed),
        full_count,
        maintainer_count,
    ));

    for c in &rows {
        let proj = if !c.repo_url.is_empty() {
            format!(
                r#"<a href="{}" rel="noopener">{}</a>"#,
                escape_html(&c.repo_url),
                escape_html(&c.name)
            )
        } else {
            escape_html(&c.name)
        };
        let merged = if !c.merged_prs_url.is_empty() {
            format!(
                r#"<a href="{}" rel="noopener">{}</a>"#,
                escape_html(&c.merged_prs_url),
                format_commas(c.merged_prs)
            )
        } else {
            format_commas(c.merged_prs)
        };
        let reviewed = if !c.reviewed_prs_url.is_empty() {
            format!(
                r#"<a href="{}" rel="noopener">{}</a>"#,
                escape_html(&c.reviewed_prs_url),
                format_commas(c.reviewed_prs)
            )
        } else {
            format_commas(c.reviewed_prs)
        };
        let rank_html = c
            .rank_label()
            .map(|r| format!(r#"<span class="mk-badge rank">{}</span>"#, escape_html(&r)))
            .unwrap_or_default();
        let reach = escape_html(&format_reach_notes(c));
        out.push_str(&format!(
            r#"    <tr><td>{proj}</td><td><span class="mk-badge">{}</span>{rank_html}</td><td class="num">{merged}</td><td class="num">{reviewed}</td><td class="num">{}</td><td>{reach}</td></tr>
"#,
            escape_html(&c.display_role()),
            format_commas(c.stars),
        ));
    }

    out.push_str(&format!(
        r#"  </tbody>
</table>
</div>
<p class="mk-note">Counts reflect merged pull requests authored by @{h} and peer reviews on others' pull requests (<code>reviewed-by:{h} -author:{h}</code>). Project stars and package downloads indicate upstream project reach (downloads include repeat installs and CI) and are never added to owned-project totals.</p>
</section>
"#,
        h = escape_html(&snap.contributor.handle),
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
}
