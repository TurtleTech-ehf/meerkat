//! Clean inline-styled dark-slate SVG charts:
//! - Adoption download channels bar chart
//! - Scoped portfolio rollup chart
//! - `tokei` language composition stacked bar + SLOC chart

use crate::coverage::day;
use crate::markup::html;
use crate::model::{
    CodebaseMetrics, CollectorStatus, ContributionsSnapshot, PortfolioRollup, StatsSnapshot,
    UpstreamContribution,
};

pub fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// One bar of a chart.
struct Bar {
    label: String,
    value: u64,
    color: &'static str,
    status: CollectorStatus,
}

impl Bar {
    fn of(label: String, value: u64, color: &'static str, status: CollectorStatus) -> Self {
        Self {
            label,
            value,
            color,
            status,
        }
    }

    /// A count that nobody gave is no zero, and one of an earlier run is marked.
    fn count(&self) -> String {
        match self.status {
            CollectorStatus::Error => "n/a".into(),
            CollectorStatus::Cached => format!("{} (*)", format_commas(self.value)),
            _ => format_commas(self.value),
        }
    }
}

fn bar_chart_svg(
    title: &str,
    subtitle: &str,
    footer: &str,
    aria_label: &str,
    rows: &[Bar],
) -> String {
    let max_val = rows.iter().map(|row| row.value).max().unwrap_or(1).max(1);
    let width = 760usize;
    let bar_x = 215usize;
    let bar_max_w = 435.0f64;
    let row_h = 44usize;
    let top = 64usize;
    let height = top + rows.len() * row_h + 40;

    let mut lines = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{}">"#,
            html(aria_label)
        ),
        "  <style>".into(),
        "    .bg { fill: #0f172a; rx: 12px; }".into(),
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }".into(),
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }".into(),
        "    .lbl { font: 500 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }".into(),
        "    .val { font: 600 13px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }".into(),
        "    .track { fill: #1e293b; }".into(),
        "  </style>".into(),
        format!(r#"  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />"#),
        format!(r#"  <text class="title" x="24" y="32">{}</text>"#, html(title)),
        format!(r#"  <text class="sub" x="24" y="50">{}</text>"#, html(subtitle)),
    ];

    for (idx, row) in rows.iter().enumerate() {
        let (label, color) = (&row.label, row.color);
        let y = top + idx * row_h;
        let w = if row.value > 0 {
            ((row.value as f64 / max_val as f64) * bar_max_w * 1000.0).round() / 1000.0
        } else {
            0.0
        };
        lines.push(format!(
            r#"  <text class="lbl" x="24" y="{}">{}</text>"#,
            y + 22,
            html(label)
        ));
        lines.push(format!(
            r#"  <rect class="track" x="{bar_x}" y="{}" width="{}" height="20" rx="5" />"#,
            y + 7,
            bar_max_w as usize
        ));
        lines.push(format!(
            r#"  <rect x="{bar_x}" y="{}" width="{w}" height="20" rx="5" fill="{color}" />"#,
            y + 7
        ));
        lines.push(format!(
            r#"  <text class="val" x="{}" text-anchor="end" y="{}">{}</text>"#,
            width - 24,
            y + 22,
            row.count()
        ));
    }

    lines.push(format!(
        r#"  <text class="sub" x="24" y="{}">{}</text>"#,
        height - 14,
        html(footer)
    ));
    lines.push("</svg>".into());
    lines.join("\n") + "\n"
}

pub fn render_project_svg(stats: &StatsSnapshot) -> String {
    let proj_name = &stats.project.name;
    let mut rows: Vec<Bar> = Vec::new();
    let mut sources: Vec<&str> = Vec::new();

    for (pkg, info) in &stats.pypi {
        rows.push(Bar::of(
            format!("PyPI: {pkg}"),
            info.downloads,
            "#0ea5e9",
            info.status,
        ));
        if !sources.contains(&"pypistats.org (non-mirror)") {
            sources.push("pypistats.org (non-mirror)");
        }
    }
    for (pkg, info) in &stats.conda_forge {
        rows.push(Bar::of(
            format!("conda-forge: {pkg}"),
            info.downloads,
            "#14b8a6",
            info.status,
        ));
        if !sources.contains(&"Anaconda/conda-forge") {
            sources.push("Anaconda/conda-forge");
        }
    }
    for (pkg, info) in &stats.crates {
        rows.push(Bar::of(
            format!("crates.io: {pkg}"),
            info.downloads,
            "#6366f1",
            info.status,
        ));
        if !sources.contains(&"crates.io") {
            sources.push("crates.io");
        }
    }
    for (pkg, info) in &stats.npm {
        rows.push(Bar::of(
            format!("npm (30d): {pkg}"),
            info.last_month,
            "#8b5cf6",
            info.status,
        ));
        if !sources.contains(&"npm") {
            sources.push("npm");
        }
    }
    for (pkg, info) in &stats.cran {
        rows.push(Bar::of(
            format!("CRAN (30d): {pkg}"),
            info.last_month,
            "#ec4899",
            info.status,
        ));
        if !sources.contains(&"cranlogs") {
            sources.push("cranlogs");
        }
    }
    if let Some(ref gh) = stats.github
        && gh.release_downloads > 0
    {
        rows.push(Bar::of(
            "GitHub Releases".into(),
            gh.release_downloads,
            "#10b981",
            gh.status,
        ));
        sources.push("GitHub Releases API");
    }
    if stats.scholarly.zenodo_downloads > 0 {
        rows.push(Bar::of(
            "Zenodo Archive".into(),
            stats.scholarly.zenodo_downloads,
            "#f59e0b",
            stats.scholarly.status,
        ));
        sources.push("Zenodo API");
    }

    rows.sort_by_key(|a| std::cmp::Reverse(a.value));
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let total_dl = stats.totals.all_downloads;
    let footer = if sources.is_empty() {
        "Public aggregate registry metrics | Zero runtime telemetry.".to_string()
    } else {
        format!("Sources: {} | Zero runtime telemetry.", sources.join(", "))
    };

    let kept = rows.iter().any(|row| row.status == CollectorStatus::Cached);
    let kept_note = if kept {
        " | (*) from an earlier run"
    } else {
        ""
    };

    bar_chart_svg(
        &format!("{proj_name} Cumulative Downloads by Channel"),
        &format!(
            "Updated {updated} UTC | Total tracked downloads: {}{kept_note}",
            format_commas(total_dl)
        ),
        &footer,
        &format!("{proj_name} cumulative downloads by distribution channel"),
        &rows,
    )
}

/// How a portfolio names the projects that did not report but still have figures.
pub(crate) fn kept_note(rollup: &PortfolioRollup) -> String {
    let kept = rollup
        .projects
        .iter()
        .filter(|p| p.status == CollectorStatus::Cached)
        .count();
    match kept {
        0 => String::new(),
        kept => format!(", {kept} more from an earlier report"),
    }
}

pub fn render_rollup_svg(rollup: &PortfolioRollup) -> String {
    let title = &rollup.rollup.title;
    let reported = rollup
        .projects
        .iter()
        .filter(|p| p.status == CollectorStatus::Ok)
        .count();
    let mut rows: Vec<Bar> = rollup
        .projects
        .iter()
        .filter(|p| p.has_figures())
        .map(|p| Bar::of(p.name.clone(), p.all_downloads, "#5eead4", p.status))
        .collect();
    rows.sort_by_key(|a| std::cmp::Reverse(a.value));

    let updated = rollup.updated_utc.get(..10).unwrap_or(&rollup.updated_utc);
    let total_dl = rollup.totals.all_downloads;
    let coverage = format!(
        "{reported} of {} projects reporting{}",
        rollup.projects.len(),
        kept_note(rollup)
    );
    let legend = if kept_note(rollup).is_empty() {
        ""
    } else {
        " (*) from an earlier report."
    };
    let summary = if rows.is_empty() {
        "No reports available".to_string()
    } else {
        format!("{} downloads", format_commas(total_dl))
    };
    let details: Vec<String> = rows
        .iter()
        .map(|row| format!("{} {}", row.label, format_commas(row.value)))
        .collect();

    bar_chart_svg(
        title,
        &format!("{summary}   /   {coverage}   /   {updated} UTC"),
        &format!(
            "Downloads by project. Each bar is relative to the largest reported count.{legend}"
        ),
        &format!("{title}. {summary}. {coverage}. {}", details.join(", ")),
        &rows,
    )
}

fn lang_color(name: &str, idx: usize) -> &'static str {
    match name {
        "Rust" => "#f97316",
        "Python" => "#38bdf8",
        "TypeScript" => "#60a5fa",
        "JavaScript" => "#facc15",
        "C++" | "C++ Header" => "#ec4899",
        "C" | "C Header" => "#94a3b8",
        "Fortran" | "Fortran Modern" | "Fortran Legacy" => "#a855f7",
        "Svelte" => "#fb7185",
        "Org" | "Markdown" | "reStructuredText" => "#14b8a6",
        "Cap'n Proto" => "#22d3ee",
        "Shell" | "BASH" => "#4ade80",
        "TOML" | "YAML" | "JSON" => "#c084fc",
        _ => {
            const PALETTE: [&str; 8] = [
                "#0ea5e9", "#14b8a6", "#f59e0b", "#10b981", "#6366f1", "#8b5cf6", "#ec4899",
                "#38bdf8",
            ];
            PALETTE[idx % PALETTE.len()]
        }
    }
}

/// Render a stacked horizontal language bar + top-language SLOC breakdown SVG from `tokei`.
pub fn render_codebase_svg(proj_name: &str, cb: &CodebaseMetrics) -> String {
    let top: Vec<(String, u64, &str)> = cb
        .languages
        .iter()
        .filter(|l| l.code > 0)
        .take(8)
        .enumerate()
        .map(|(i, l)| (l.name.clone(), l.code, lang_color(&l.name, i)))
        .collect();

    let total_code = cb.total_code.max(1);
    let width = 760usize;
    let bar_x = 24usize;
    let bar_w = (width - 48) as f64;
    let stacked_y = 66usize;
    let rows_top = 104usize;
    let row_h = 34usize;
    let height = rows_top + top.len() * row_h + 44;

    let mut lines = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{} codebase language breakdown">"#,
            html(proj_name)
        ),
        "  <style>".into(),
        "    .bg { fill: #0f172a; rx: 12px; }".into(),
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }".into(),
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }".into(),
        "    .lbl { font: 500 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }".into(),
        "    .val { font: 600 12px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }".into(),
        "    .track { fill: #1e293b; }".into(),
        "  </style>".into(),
        format!(r#"  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />"#),
        format!(
            r#"  <text class="title" x="24" y="32">{} Codebase Composition (tokei)</text>"#,
            html(proj_name)
        ),
        format!(
            r#"  <text class="sub" x="24" y="50">{} source lines of code across {} files ({} comments, {} blanks)</text>"#,
            format_commas(cb.total_code),
            format_commas(cb.total_files as u64),
            format_commas(cb.total_comments),
            format_commas(cb.total_blanks)
        ),
        format!(
            r#"  <clipPath id="stack-clip"><rect x="{bar_x}" y="{stacked_y}" width="{}" height="18" rx="6" /></clipPath>"#,
            bar_w as usize
        ),
        format!(
            r#"  <rect class="track" x="{bar_x}" y="{stacked_y}" width="{}" height="18" rx="6" />"#,
            bar_w as usize
        ),
        r#"  <g clip-path="url(#stack-clip)">"#.into(),
    ];

    let mut cur_x = bar_x as f64;
    for (_, code, color) in &top {
        let seg_w = (*code as f64 / total_code as f64) * bar_w;
        if seg_w > 0.5 {
            lines.push(format!(
                r#"    <rect x="{cur_x:.2}" y="{stacked_y}" width="{seg_w:.2}" height="18" fill="{color}" />"#
            ));
            cur_x += seg_w;
        }
    }
    lines.push("  </g>".into());

    let max_lang = top.iter().map(|(_, c, _)| *c).max().unwrap_or(1).max(1);
    for (idx, (name, code, color)) in top.iter().enumerate() {
        let y = rows_top + idx * row_h;
        let pct = (*code as f64 / total_code as f64) * 100.0;
        let w = (*code as f64 / max_lang as f64) * 380.0;
        lines.push(format!(
            r#"  <circle cx="30" cy="{}" r="5" fill="{color}" />"#,
            y + 14
        ));
        lines.push(format!(
            r#"  <text class="lbl" x="44" y="{}">{}</text>"#,
            y + 18,
            html(name)
        ));
        lines.push(format!(
            r#"  <rect class="track" x="215" y="{}" width="380" height="14" rx="4" />"#,
            y + 7
        ));
        lines.push(format!(
            r#"  <rect x="215" y="{}" width="{w:.2}" height="14" rx="4" fill="{color}" />"#,
            y + 7
        ));
        lines.push(format!(
            r#"  <text class="val" x="{}" text-anchor="end" y="{}">{} SLOC ({pct:.1}%)</text>"#,
            width - 24,
            y + 18,
            format_commas(*code)
        ));
    }

    lines.push(format!(
        r#"  <text class="sub" x="24" y="{}">Computed natively by meerkat + tokei | Encoded in stats.capnp.bin &amp; stats.json</text>"#,
        height - 14
    ));
    lines.push("</svg>".into());
    lines.join("\n") + "\n"
}

/// Render a FAIRSECO-style pure SVG radial polygon chart of citing research
/// fields from OpenAlex (`citing_fields`).
pub fn render_field_radar_svg(proj_name: &str, fields: &[crate::model::CitationField]) -> String {
    let top: Vec<_> = fields.iter().filter(|f| f.count > 0).take(8).collect();
    let width = 680usize;
    let height = 380usize;
    let cx = 340.0f64;
    let cy = 205.0f64;
    let radius = 115.0f64;
    let max_val = top.iter().map(|f| f.count).max().unwrap_or(1).max(1) as f64;
    let n = top.len().max(3);

    let mut lines = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" role="img" aria-label="{} citing research fields radar">"#,
            html(proj_name)
        ),
        "  <style>".into(),
        "    .bg { fill: #0f172a; }".into(),
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }".into(),
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }".into(),
        "    .lbl { font: 500 11.5px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }".into(),
        "    .ring { fill: none; stroke: #334155; stroke-width: 1; }".into(),
        "    .axis { stroke: #334155; stroke-width: 1; stroke-dasharray: 2,3; }".into(),
        "    .poly { fill: rgba(56, 189, 248, 0.28); stroke: #38bdf8; stroke-width: 2.2; }".into(),
        "  </style>".into(),
        format!(r#"  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />"#),
        format!(
            r#"  <text class="title" x="24" y="32">{} Interdisciplinary Citation Radar (OpenAlex)</text>"#,
            html(proj_name)
        ),
        format!(
            r#"  <text class="sub" x="24" y="50">Top {} citing research fields across tracked DOIs (FAIRSECO style)</text>"#,
            top.len()
        ),
    ];

    for frac in [0.25, 0.5, 0.75, 1.0] {
        lines.push(format!(
            r#"  <circle class="ring" cx="{cx:.1}" cy="{cy:.1}" r="{:.1}" />"#,
            radius * frac
        ));
    }

    if top.len() >= 3 {
        let mut pts = Vec::with_capacity(n);
        for (i, item) in top.iter().enumerate() {
            let angle = -std::f64::consts::FRAC_PI_2
                + (2.0 * std::f64::consts::PI * (i as f64) / (top.len() as f64));
            let ax = cx + radius * angle.cos();
            let ay = cy + radius * angle.sin();
            lines.push(format!(
                r#"  <line class="axis" x1="{cx:.1}" y1="{cy:.1}" x2="{ax:.1}" y2="{ay:.1}" />"#
            ));
            let r = radius * ((item.count as f64) / max_val).clamp(0.12, 1.0);
            let px = cx + r * angle.cos();
            let py = cy + r * angle.sin();
            pts.push(format!("{px:.1},{py:.1}"));

            let lx = cx + (radius + 20.0) * angle.cos();
            let ly = cy + (radius + 20.0) * angle.sin();
            let anchor = if angle.cos().abs() < 0.2 {
                "middle"
            } else if angle.cos() > 0.0 {
                "start"
            } else {
                "end"
            };
            lines.push(format!(
                r#"  <text class="lbl" x="{lx:.1}" y="{ly:.1}" text-anchor="{anchor}">{} ({})</text>"#,
                html(&item.field),
                format_commas(item.count)
            ));
        }
        lines.push(format!(
            r#"  <polygon class="poly" points="{}" />"#,
            pts.join(" ")
        ));
    } else {
        lines.push(format!(
            r#"  <text class="sub" x="{cx:.1}" y="{cy:.1}" text-anchor="middle">Need at least 3 citing research fields to draw radar polygon</text>"#
        ));
    }

    lines.push(format!(
        r#"  <text class="sub" x="24" y="{}">Source: OpenAlex citing-work primary fields | Generated by meerkat</text>"#,
        height - 14
    ));
    lines.push("</svg>".into());
    lines.join("\n") + "\n"
}

/// Render a grouped dual-bar SVG chart of upstream open-source contributions
/// showing Merged PRs (cyan) and Peer Reviews of others' PRs (amber), along
/// with project star / committer-rank / ecosystem-download reach tags.
/// Caps visual rows to the top 15 projects while reporting full verified totals.
pub fn render_contributions_svg(snap: &ContributionsSnapshot) -> String {
    const MAX_SVG_ROWS: usize = 15;
    // Without an answer there are no numbers yet, and zeros would be wrong
    let measured: Vec<&UpstreamContribution> = snap
        .contributions
        .iter()
        .filter(|c| c.status != CollectorStatus::Error)
        .collect();
    let total_projects = measured.len();
    let rows = &measured[..total_projects.min(MAX_SVG_ROWS)];
    let max_val = rows
        .iter()
        .map(|c| c.merged_prs.max(c.reviewed_prs))
        .max()
        .unwrap_or(1)
        .max(1);

    let width = 820usize;
    let bar_x = 225usize;
    let bar_max_w = 340.0f64;
    let row_h = 54usize;
    let top = 86usize;
    let height = top + rows.len().max(1) * row_h + 44;
    let updated = snap.updated_utc.get(..10).unwrap_or(&snap.updated_utc);
    let title = if snap.title.is_empty() {
        "Contributions to Other Projects".to_string()
    } else {
        snap.title.clone()
    };
    let shown_note = if total_projects > rows.len() {
        format!(" (top {} shown)", rows.len())
    } else {
        String::new()
    };

    let mut lines = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{}">"#,
            html(&format!(
                "{title}: {} merged PRs, {} peer reviews across {} projects",
                format_commas(snap.totals.merged_prs),
                format_commas(snap.totals.reviewed_prs),
                total_projects
            ))
        ),
        "  <style>".into(),
        "    .bg { fill: #0f172a; }".into(),
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }".into(),
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }".into(),
        "    .lbl { font: 600 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f1f5f9; }".into(),
        "    .role { font: 400 11px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }".into(),
        "    .val { font: 600 12px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }".into(),
        "    .meta { font: 500 11.5px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #cbd5e1; }".into(),
        "    .track { fill: #1e293b; }".into(),
        "  </style>".into(),
        format!(r#"  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />"#),
        format!(r#"  <text class="title" x="24" y="32">{}</text>"#, html(&title)),
        format!(
            r#"  <text class="sub" x="24" y="50">{} merged PRs · {} others' PRs reviewed · {} upstream projects{shown_note} · @{} · {updated} UTC</text>"#,
            format_commas(snap.totals.merged_prs),
            format_commas(snap.totals.reviewed_prs),
            total_projects,
            html(&snap.contributor.handle),
        ),
        // Legend
        r##"  <rect x="24" y="62" width="12" height="10" rx="2" fill="#38bdf8" />"##.into(),
        r#"  <text class="role" x="42" y="71">Merged PRs authored</text>"#.into(),
        r##"  <rect x="180" y="62" width="12" height="10" rx="2" fill="#f59e0b" />"##.into(),
        r#"  <text class="role" x="198" y="71">Others' PRs reviewed</text>"#.into(),
    ];

    for (idx, c) in rows.iter().enumerate() {
        let y = top + idx * row_h;
        let w_merged = if c.merged_prs > 0 {
            ((c.merged_prs as f64 / max_val as f64) * bar_max_w * 100.0).round() / 100.0
        } else {
            0.0
        };
        let w_rev = if c.reviewed_prs > 0 {
            ((c.reviewed_prs as f64 / max_val as f64) * bar_max_w * 100.0).round() / 100.0
        } else {
            0.0
        };
        lines.push(format!(
            r#"  <text class="lbl" x="24" y="{}">{}</text>"#,
            y + 16,
            html(&c.name)
        ));
        let mut sub_tag = c.display_role();
        if let Some(rk) = c.rank_label() {
            sub_tag.push_str(&format!(" · {rk}"));
        }
        if c.status == CollectorStatus::Cached {
            sub_tag.push_str(&format!(" · as of {}", day(&c.fetched_at)));
        }
        lines.push(format!(
            r#"  <text class="role" x="24" y="{}">{}</text>"#,
            y + 33,
            html(&sub_tag)
        ));

        // Merged PRs bar
        lines.push(format!(
            r#"  <rect class="track" x="{bar_x}" y="{}" width="{}" height="12" rx="4" />"#,
            y + 5,
            bar_max_w as usize
        ));
        lines.push(format!(
            r##"  <rect x="{bar_x}" y="{}" width="{w_merged}" height="12" rx="4" fill="#38bdf8" />"##,
            y + 5
        ));
        lines.push(format!(
            r#"  <text class="val" x="{}" y="{}">{} PRs</text>"#,
            bar_x + bar_max_w as usize + 10,
            y + 15,
            format_commas(c.merged_prs)
        ));

        // Reviewed PRs bar
        lines.push(format!(
            r#"  <rect class="track" x="{bar_x}" y="{}" width="{}" height="12" rx="4" />"#,
            y + 23,
            bar_max_w as usize
        ));
        lines.push(format!(
            r##"  <rect x="{bar_x}" y="{}" width="{w_rev}" height="12" rx="4" fill="#f59e0b" />"##,
            y + 23
        ));
        lines.push(format!(
            r#"  <text class="val" x="{}" y="{}">{} rev</text>"#,
            bar_x + bar_max_w as usize + 10,
            y + 33,
            format_commas(c.reviewed_prs)
        ));

        // Right-aligned upstream project reach (stars + top registry downloads)
        let mut reach_parts = vec![format!("★ {}", format_commas(c.stars))];
        if c.ecosystem_downloads > 0 {
            reach_parts.push(format!("{} dl", format_commas(c.ecosystem_downloads)));
        }
        lines.push(format!(
            r#"  <text class="meta" x="{}" text-anchor="end" y="{}">{}</text>"#,
            width - 24,
            y + 24,
            html(&reach_parts.join(" · "))
        ));
    }

    lines.push(format!(
        r#"  <text class="sub" x="24" y="{}">Public GitHub &amp; registry aggregates (stars/downloads reflect upstream reach; downloads include repeat installs) | meerkat</text>"#,
        height - 14
    ));
    lines.push("</svg>".into());
    lines.join("\n") + "\n"
}
