//! Clean inline-styled dark-slate SVG charts:
//! - Adoption download channels bar chart
//! - Scoped portfolio rollup chart
//! - `tokei` language composition stacked bar + SLOC chart

use crate::model::{CodebaseMetrics, CollectorStatus, PortfolioRollup, StatsSnapshot};

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

pub fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn bar_chart_svg(
    title: &str,
    subtitle: &str,
    footer: &str,
    aria_label: &str,
    rows: &[(String, u64, &str)],
) -> String {
    let max_val = rows.iter().map(|(_, v, _)| *v).max().unwrap_or(1).max(1);
    let width = 760usize;
    let bar_x = 215usize;
    let bar_max_w = 435.0f64;
    let row_h = 44usize;
    let top = 64usize;
    let height = top + rows.len() * row_h + 40;

    let mut lines = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{}">"#,
            xml_escape(aria_label)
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
        format!(r#"  <text class="title" x="24" y="32">{}</text>"#, xml_escape(title)),
        format!(r#"  <text class="sub" x="24" y="50">{}</text>"#, xml_escape(subtitle)),
    ];

    for (idx, (label, val, color)) in rows.iter().enumerate() {
        let y = top + idx * row_h;
        let w = if *val > 0 {
            ((*val as f64 / max_val as f64) * bar_max_w * 1000.0).round() / 1000.0
        } else {
            0.0
        };
        lines.push(format!(
            r#"  <text class="lbl" x="24" y="{}">{}</text>"#,
            y + 22,
            xml_escape(label)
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
            format_commas(*val)
        ));
    }

    lines.push(format!(
        r#"  <text class="sub" x="24" y="{}">{}</text>"#,
        height - 14,
        xml_escape(footer)
    ));
    lines.push("</svg>".into());
    lines.join("\n") + "\n"
}

pub fn render_project_svg(stats: &StatsSnapshot) -> String {
    let proj_name = &stats.project.name;
    let mut rows: Vec<(String, u64, &str)> = Vec::new();
    let mut sources: Vec<&str> = Vec::new();

    for (pkg, info) in &stats.pypi {
        rows.push((format!("PyPI: {pkg}"), info.downloads, "#0ea5e9"));
        if !sources.contains(&"pypistats.org (non-mirror)") {
            sources.push("pypistats.org (non-mirror)");
        }
    }
    for (pkg, info) in &stats.conda_forge {
        rows.push((format!("conda-forge: {pkg}"), info.downloads, "#14b8a6"));
        if !sources.contains(&"Anaconda/conda-forge") {
            sources.push("Anaconda/conda-forge");
        }
    }
    for (pkg, info) in &stats.crates {
        rows.push((format!("crates.io: {pkg}"), info.downloads, "#6366f1"));
        if !sources.contains(&"crates.io") {
            sources.push("crates.io");
        }
    }
    for (pkg, info) in &stats.npm {
        rows.push((format!("npm (30d): {pkg}"), info.last_month, "#8b5cf6"));
        if !sources.contains(&"npm") {
            sources.push("npm");
        }
    }
    for (pkg, info) in &stats.cran {
        rows.push((format!("CRAN (30d): {pkg}"), info.last_month, "#ec4899"));
        if !sources.contains(&"cranlogs") {
            sources.push("cranlogs");
        }
    }
    if let Some(ref gh) = stats.github {
        if gh.release_downloads > 0 {
            rows.push(("GitHub Releases".into(), gh.release_downloads, "#10b981"));
            sources.push("GitHub Releases API");
        }
    }
    if stats.scholarly.zenodo_downloads > 0 {
        rows.push(("Zenodo Archive".into(), stats.scholarly.zenodo_downloads, "#f59e0b"));
        sources.push("Zenodo API");
    }

    rows.sort_by(|a, b| b.1.cmp(&a.1));
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let total_dl = stats.totals.all_downloads;
    let footer = if sources.is_empty() {
        "Public aggregate registry metrics | Zero runtime telemetry.".to_string()
    } else {
        format!("Sources: {} | Zero runtime telemetry.", sources.join(", "))
    };

    bar_chart_svg(
        &format!("{proj_name} Cumulative Downloads by Channel"),
        &format!("Updated {updated} UTC | Total tracked downloads: {}", format_commas(total_dl)),
        &footer,
        &format!("{proj_name} cumulative downloads by distribution channel"),
        &rows,
    )
}

pub fn render_rollup_svg(rollup: &PortfolioRollup) -> String {
    let title = &rollup.rollup.title;
    let mut rows: Vec<(String, u64, &str)> = rollup
        .projects
        .iter()
        .filter(|p| p.status == CollectorStatus::Ok)
        .map(|p| (p.name.clone(), p.all_downloads, "#5eead4"))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));

    let updated = rollup.updated_utc.get(..10).unwrap_or(&rollup.updated_utc);
    let total_dl = rollup.totals.all_downloads;
    let coverage = format!("{} of {} projects reporting", rows.len(), rollup.projects.len());
    let summary = if rows.is_empty() {
        "No reports available".to_string()
    } else {
        format!("{} downloads", format_commas(total_dl))
    };
    let details: Vec<String> = rows
        .iter()
        .map(|(n, v, _)| format!("{n} {}", format_commas(*v)))
        .collect();

    bar_chart_svg(
        title,
        &format!("{summary}   /   {coverage}   /   {updated} UTC"),
        "Downloads by project. Each bar is relative to the largest reported count.",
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
            xml_escape(proj_name)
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
            xml_escape(proj_name)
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
            xml_escape(name)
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
