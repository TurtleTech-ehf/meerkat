//! Native docs renderers: Sphinx Org-mode, MyST Markdown, MkDocs/Hugo Markdown,
//! Rollup pages, and Citing pages (with universal `.. list-table::` default and
//! `tokei` codebase + Git health sections).

use crate::config::{ContributionsConfig, ProjectConfig, RollupConfig};
use crate::cv::{CvFormat, CvRenderOptions, contributions_from_rollup, render_cv};
use crate::model::{
    AnticsMetrics, CitationManifest, CodebaseMetrics, CollectorStatus, ContributionsSnapshot,
    FairnessReport, GitHealthMetrics, PortfolioRollup, StatsSnapshot, SustainabilityMetrics,
};
use crate::svg::{format_commas, kept_note};

struct ChannelRow {
    channel: String,
    url: String,
    artifact: String,
    latest: String,
    downloads: String,
    notes: String,
}

fn channel_rows(stats: &StatsSnapshot) -> Vec<ChannelRow> {
    let mut rows = Vec::new();
    for (name, info) in &stats.crates {
        let mut notes = format!(
            "{} (90d), {} versions",
            format_commas(info.recent_downloads),
            info.versions
        );
        if info.dependent_packages > 0 {
            notes.push_str(&format!(
                ", {} dependents",
                format_commas(info.dependent_packages)
            ));
        }
        rows.push(ChannelRow {
            channel: "crates.io".into(),
            url: if info.url.is_empty() {
                format!("https://crates.io/crates/{name}")
            } else {
                info.url.clone()
            },
            artifact: name.clone(),
            latest: info.latest_version.clone(),
            downloads: format_commas(info.downloads),
            notes,
        });
    }
    for (name, info) in &stats.pypi {
        let mut notes = format!(
            "{} (30d), {} releases",
            format_commas(info.last_month),
            info.releases
        );
        if info.dependent_packages > 0 {
            notes.push_str(&format!(
                ", {} dependents",
                format_commas(info.dependent_packages)
            ));
        }
        rows.push(ChannelRow {
            channel: "PyPI".into(),
            url: if info.url.is_empty() {
                format!("https://pypi.org/project/{name}/")
            } else {
                info.url.clone()
            },
            artifact: name.clone(),
            latest: info.latest_version.clone(),
            downloads: format_commas(info.downloads),
            notes,
        });
    }
    for (name, info) in &stats.conda_forge {
        let plats = info
            .platforms
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let notes = if plats.is_empty() {
            format!("{} versions", info.versions)
        } else {
            format!("{} versions ({plats})", info.versions)
        };
        rows.push(ChannelRow {
            channel: "conda-forge".into(),
            url: if info.url.is_empty() {
                format!("https://anaconda.org/conda-forge/{name}")
            } else {
                info.url.clone()
            },
            artifact: name.clone(),
            latest: info.latest_version.clone(),
            downloads: format_commas(info.downloads),
            notes,
        });
    }
    for (name, info) in &stats.npm {
        rows.push(ChannelRow {
            channel: "npm".into(),
            url: if info.url.is_empty() {
                format!("https://www.npmjs.com/package/{name}")
            } else {
                info.url.clone()
            },
            artifact: name.clone(),
            latest: info.latest_version.clone(),
            downloads: format!("{} (30d)", format_commas(info.last_month)),
            notes: "npm registry".into(),
        });
    }
    for (name, info) in &stats.cran {
        rows.push(ChannelRow {
            channel: "CRAN".into(),
            url: if info.url.is_empty() {
                format!("https://cran.r-project.org/package={name}")
            } else {
                info.url.clone()
            },
            artifact: name.clone(),
            latest: info.latest_version.clone(),
            downloads: format!("{} (30d)", format_commas(info.last_month)),
            notes: "CRAN logs".into(),
        });
    }
    if let Some(ref gh) = stats.github {
        rows.push(ChannelRow {
            channel: "GitHub Releases".into(),
            url: format!("{}/releases", gh.url),
            artifact: "Release assets & installers".into(),
            latest: gh.latest_tag.clone(),
            downloads: format_commas(gh.release_downloads),
            notes: format!("{} tagged releases", gh.release_count),
        });
    }
    for eco in &stats.ecosystems {
        rows.push(ChannelRow {
            channel: eco.channel.clone(),
            url: eco.url.clone(),
            artifact: eco.artifact.clone(),
            latest: eco.latest.clone(),
            downloads: eco.downloads_label.clone(),
            notes: eco.notes.clone(),
        });
    }
    rows
}

fn channel_summary_label(stats: &StatsSnapshot) -> String {
    let mut parts = Vec::new();
    if !stats.crates.is_empty() {
        parts.push("crates.io");
    }
    if !stats.pypi.is_empty() {
        parts.push("PyPI");
    }
    if !stats.conda_forge.is_empty() {
        parts.push("conda-forge");
    }
    if !stats.npm.is_empty() {
        parts.push("npm");
    }
    if !stats.cran.is_empty() {
        parts.push("CRAN");
    }
    if stats.github.is_some() {
        parts.push("GitHub");
    }
    if !stats.scholarly.zenodo.is_empty() {
        parts.push("Zenodo");
    }
    if parts.is_empty() {
        "Public registries".into()
    } else {
        parts.join(" + ")
    }
}

fn render_codebase_org(cb: &CodebaseMetrics, gh: Option<&GitHealthMetrics>) -> String {
    let mut lines = vec![
        "* Codebase Composition (tokei)".to_string(),
        String::new(),
        format!(
            "Measured natively with =tokei=: *{}* source lines of code across *{}* files ({} comments, {} blanks).",
            format_commas(cb.total_code),
            format_commas(cb.total_files as u64),
            format_commas(cb.total_comments),
            format_commas(cb.total_blanks)
        ),
        String::new(),
        "| Language | Files | Code | Comments | Blanks | Share |".into(),
        "|----------+-------+------+----------+--------+-------|".into(),
    ];
    let total_code = cb.total_code.max(1) as f64;
    for l in cb.languages.iter().filter(|l| l.code > 0).take(10) {
        let pct = (l.code as f64 / total_code) * 100.0;
        lines.push(format!(
            "| {} | {} | {} | {} | {} | {:.1}% |",
            l.name,
            format_commas(l.files as u64),
            format_commas(l.code),
            format_commas(l.comments),
            format_commas(l.blanks),
            pct
        ));
    }
    if let Some(g) = gh {
        lines.push(String::new());
        lines.push(format!(
            "Repository health: *{}* commits ({} in the last 90d, {} in 365d), *{}* authors, *{}* tags (latest ={}=), *{}* CI workflow(s){}.",
            format_commas(g.total_commits),
            format_commas(g.commits_90d as u64),
            format_commas(g.commits_365d as u64),
            g.author_count,
            g.tag_count,
            g.latest_tag,
            g.workflow_count,
            if g.license.is_empty() {
                String::new()
            } else {
                format!(", license ={}= ", g.license)
            }
        ));
    }
    lines.join("\n")
}

fn render_codebase_md(cb: &CodebaseMetrics, gh: Option<&GitHealthMetrics>) -> String {
    let mut lines = vec![
        "## Codebase Composition (tokei)".to_string(),
        String::new(),
        format!(
            "Measured natively with `tokei`: **{}** source lines of code across **{}** files ({} comments, {} blanks).",
            format_commas(cb.total_code),
            format_commas(cb.total_files as u64),
            format_commas(cb.total_comments),
            format_commas(cb.total_blanks)
        ),
        String::new(),
        "| Language | Files | Code | Comments | Blanks | Share |".into(),
        "|---|---:|---:|---:|---:|---:|".into(),
    ];
    let total_code = cb.total_code.max(1) as f64;
    for l in cb.languages.iter().filter(|l| l.code > 0).take(10) {
        let pct = (l.code as f64 / total_code) * 100.0;
        lines.push(format!(
            "| {} | {} | {} | {} | {} | {:.1}% |",
            l.name,
            format_commas(l.files as u64),
            format_commas(l.code),
            format_commas(l.comments),
            format_commas(l.blanks),
            pct
        ));
    }
    if let Some(g) = gh {
        lines.push(String::new());
        lines.push(format!(
            "Repository health: **{}** commits ({} in 90d, {} in 365d), **{}** authors, **{}** tags (latest `{}`), **{}** CI workflow(s){}.",
            format_commas(g.total_commits),
            format_commas(g.commits_90d as u64),
            format_commas(g.commits_365d as u64),
            g.author_count,
            g.tag_count,
            g.latest_tag,
            g.workflow_count,
            if g.license.is_empty() {
                String::new()
            } else {
                format!(", license `{}`", g.license)
            }
        ));
    }
    lines.join("\n")
}

fn render_sustainability_fair_org(
    sust: Option<&SustainabilityMetrics>,
    fair: Option<&FairnessReport>,
    gh: Option<&GitHealthMetrics>,
) -> String {
    let mut lines = Vec::new();
    if let Some(s) = sust {
        lines.extend([
            "* CHAOSS Sustainability & Security".into(),
            String::new(),
            "| Metric | Value | Source |".into(),
            "|--------+-------+--------|".into(),
            format!(
                "| CHAOSS Bus Factor (50% commit share) | {} | Local git log |",
                s.bus_factor
            ),
            format!(
                "| New Contributors (90d / 365d) | {} / {} | Local git log |",
                s.new_contributors_90d, s.new_contributors_365d
            ),
        ]);
        if s.openssf_score >= 0.0 {
            lines.push(format!(
                "| OpenSSF Scorecard | {:.1} / 10 ({}) | api.securityscorecards.dev |",
                s.openssf_score, s.openssf_date
            ));
        }
        if s.total_deps > 0 {
            lines.push(format!(
                "| Dependency Freshness (Libyears) | {:.2} libyears ({}/{} outdated) | Cargo.lock + ecosyste.ms |",
                s.libyears, s.outdated_deps, s.total_deps
            ));
        }
        if let Some(g) = gh
            && !g.swhid.is_empty()
        {
            lines.push(format!(
                "| Software Heritage Archive | ={}= | archive.softwareheritage.org |",
                g.swhid
            ));
        }
    }
    if let Some(f) = fair {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend([
            format!("* FAIR4RS Readiness ({}/{})", f.passed_count, f.total_count),
            String::new(),
            "| Check | Status | Detail |".into(),
            "|-------+--------+--------|".into(),
        ]);
        for c in &f.checks {
            let st = if c.passed { "PASS" } else { "MISSING" };
            lines.push(format!(
                "| {} ({}) | {} | {} |",
                c.id, c.label, st, c.detail
            ));
        }
    }
    lines.join("\n")
}

fn render_sustainability_fair_md(
    sust: Option<&SustainabilityMetrics>,
    fair: Option<&FairnessReport>,
    gh: Option<&GitHealthMetrics>,
) -> String {
    let mut lines = Vec::new();
    if let Some(s) = sust {
        lines.extend([
            "## CHAOSS Sustainability & Security".into(),
            String::new(),
            "| Metric | Value | Source |".into(),
            "|---|---|---|".into(),
            format!(
                "| CHAOSS Bus Factor (50% commit share) | {} | Local git log |",
                s.bus_factor
            ),
            format!(
                "| New Contributors (90d / 365d) | {} / {} | Local git log |",
                s.new_contributors_90d, s.new_contributors_365d
            ),
        ]);
        if s.openssf_score >= 0.0 {
            lines.push(format!(
                "| OpenSSF Scorecard | {:.1} / 10 ({}) | api.securityscorecards.dev |",
                s.openssf_score, s.openssf_date
            ));
        }
        if s.total_deps > 0 {
            lines.push(format!(
                "| Dependency Freshness (Libyears) | {:.2} libyears ({}/{} outdated) | Cargo.lock + ecosyste.ms |",
                s.libyears, s.outdated_deps, s.total_deps
            ));
        }
        if let Some(g) = gh
            && !g.swhid.is_empty()
        {
            lines.push(format!(
                "| Software Heritage Archive | `{}` | archive.softwareheritage.org |",
                g.swhid
            ));
        }
    }
    if let Some(f) = fair {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend([
            format!(
                "## FAIR4RS Readiness ({}/{})",
                f.passed_count, f.total_count
            ),
            String::new(),
            "| Check | Status | Detail |".into(),
            "|---|---|---|".into(),
        ]);
        for c in &f.checks {
            let st = if c.passed { "PASS" } else { "MISSING" };
            lines.push(format!(
                "| {} ({}) | {} | {} |",
                c.id, c.label, st, c.detail
            ));
        }
    }
    lines.join("\n")
}

fn render_antics_org(cfg: &ProjectConfig, antics: &AnticsMetrics) -> String {
    let domain = if !antics.domain.is_empty() {
        antics.domain.clone()
    } else {
        cfg.docs_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_string()
    };
    let mut lines = vec!["* Documentation Traffic".to_string(), String::new()];
    if !antics.dashboard_url.is_empty() {
        lines.push(format!(
            "Documentation pages on ={domain}= use cookieless, privacy-respecting [[https://antics.turtletech.us/][Antics]] analytics."
        ));
        lines.push(format!(
            "View the live read-only public dashboard: [[{}][Antics public dashboard]].",
            antics.dashboard_url
        ));
    } else {
        lines.push(format!(
            "Documentation pages on ={domain}= use cookieless, privacy-respecting [[https://antics.turtletech.us/][Antics]] analytics (aggregate counts only; no cookies)."
        ));
    }
    if antics.visitor_days > 0 || antics.pageviews > 0 {
        lines.extend([
            String::new(),
            format!("| Metric ({} snapshot) | Count |", antics.period),
            "|---+---|".into(),
            format!("| Visitor-days | {} |", format_commas(antics.visitor_days)),
            format!("| Pageviews | {} |", format_commas(antics.pageviews)),
        ]);
    }
    if !antics.top_pages.is_empty() {
        lines.extend([
            String::new(),
            "| Top Documentation Pages | Visitor-days | Pageviews |".into(),
            "|---+---+---|".into(),
        ]);
        for r in &antics.top_pages {
            lines.push(format!(
                "| ={}= | {} | {} |",
                r.label,
                format_commas(r.visitors),
                format_commas(r.pageviews)
            ));
        }
    }
    if antics.embed && !antics.widget_url.is_empty() {
        lines.extend([
            String::new(),
            "#+begin_export html".into(),
            "<details>".into(),
            "<summary>Show live Antics zero-JS traffic widget</summary>".into(),
            format!(
                r#"<iframe src="{}" title="Antics public traffic widget" width="320" height="140" style="border:0" loading="lazy" referrerpolicy="no-referrer"></iframe>"#,
                antics.widget_url
            ),
            "</details>".into(),
            "#+end_export".into(),
        ]);
    }
    lines.join("\n")
}

fn render_antics_md(cfg: &ProjectConfig, antics: &AnticsMetrics) -> String {
    let domain = if !antics.domain.is_empty() {
        antics.domain.clone()
    } else {
        cfg.docs_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_string()
    };
    let mut lines = vec!["## Documentation Traffic".to_string(), String::new()];
    if !antics.dashboard_url.is_empty() {
        lines.push(format!(
            "Documentation pages on `{domain}` use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics. View the live read-only public dashboard: [Antics public dashboard]({}).",
            antics.dashboard_url
        ));
    } else {
        lines.push(format!(
            "Documentation pages on `{domain}` use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics (aggregate counts only; no cookies)."
        ));
    }
    if antics.visitor_days > 0 || antics.pageviews > 0 {
        lines.extend([
            String::new(),
            format!("| Metric ({} snapshot) | Count |", antics.period),
            "|---|---:|".into(),
            format!("| Visitor-days | {} |", format_commas(antics.visitor_days)),
            format!("| Pageviews | {} |", format_commas(antics.pageviews)),
        ]);
    }
    if !antics.top_pages.is_empty() {
        lines.extend([
            String::new(),
            "| Top Documentation Pages | Visitor-days | Pageviews |".into(),
            "|---|---:|---:|".into(),
        ]);
        for r in &antics.top_pages {
            lines.push(format!(
                "| `{}` | {} | {} |",
                r.label,
                format_commas(r.visitors),
                format_commas(r.pageviews)
            ));
        }
    }
    if antics.embed && !antics.widget_url.is_empty() {
        lines.extend([
            String::new(),
            "<details>".into(),
            "<summary>Show live Antics zero-JS traffic widget</summary>".into(),
            format!(
                r#"<iframe src="{}" title="Antics public traffic widget" width="320" height="140" style="border:0" loading="lazy" referrerpolicy="no-referrer"></iframe>"#,
                antics.widget_url
            ),
            "</details>".into(),
        ]);
    }
    lines.join("\n")
}

fn render_project_org(cfg: &ProjectConfig, stats: &StatsSnapshot) -> String {
    let out = &cfg.output;
    let tot = &stats.totals;
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let channels = channel_rows(stats);
    let ch_label = channel_summary_label(stats);

    let privacy = if !out.privacy_note.is_empty() {
        out.privacy_note.clone()
    } else {
        format!(
            "``{}`` binaries and libraries contain **zero** runtime telemetry and never phone home. All figures below come exclusively from public package registries, GitHub Releases, open bibliographic indexes, and cookieless Antics documentation aggregates.",
            cfg.name
        )
    };

    let mut lines = vec![
        "#+OPTIONS: author:nil".into(),
        format!("#+TITLE: {}", out.title),
    ];
    if !out.author.is_empty() {
        lines.push(format!("#+AUTHOR: {}", out.author));
    }
    lines.push(String::new());

    let json_link = if !out.stats_json_url.is_empty() {
        format!("[[{}][stats.json]]", out.stats_json_url)
    } else {
        "=stats.json=".into()
    };
    let capnp_part = if out.capnp_path.is_some() && !out.stats_capnp_url.is_empty() {
        format!(" / [[{}][stats.capnp.bin]]", out.stats_capnp_url)
    } else {
        String::new()
    };

    lines.extend([
        format!(
            "Public, aggregate adoption and distribution metrics for ~{}~ are refreshed automatically each week from public registry and scholarly APIs.",
            cfg.name
        ),
        format!(
            "Machine-readable snapshot (including longitudinal history): {json_link}{capnp_part}."
        ),
        String::new(),
        "#+begin_export rst".into(),
        ".. note::".into(),
        String::new(),
        format!("   **Privacy guarantee**: {privacy}"),
        String::new(),
    ]);

    let own_dois = stats.scholarly.works.iter().filter(|w| w.own).count();
    if out.sphinx_design {
        lines.extend([
            ".. grid:: 1 2 4 4".into(),
            "   :gutter: 2".into(),
            String::new(),
            "   .. grid-item-card:: Total Downloads".into(),
            "      :text-align: center".into(),
            String::new(),
            format!("      **{}**", format_commas(tot.all_downloads)),
            String::new(),
            format!("      {ch_label}"),
            String::new(),
        ]);
        if let Some(ref gh) = stats.github {
            lines.extend([
                "   .. grid-item-card:: GitHub Community".into(),
                "      :text-align: center".into(),
                String::new(),
                format!(
                    "      **{} stars | {} forks**",
                    format_commas(gh.stars),
                    format_commas(gh.forks)
                ),
                String::new(),
                format!("      {} releases ({})", gh.release_count, gh.latest_tag),
                String::new(),
            ]);
        }
        lines.extend([
            "   .. grid-item-card:: Scholarly Citations".into(),
            "      :text-align: center".into(),
            String::new(),
            format!("      **{}**", format_commas(tot.citations)),
            String::new(),
            format!("      {own_dois} tracked DOI(s)"),
            String::new(),
        ]);
    } else {
        lines.extend([
            ".. list-table:: Adoption Summary".into(),
            "   :header-rows: 1".into(),
            "   :widths: auto".into(),
            String::new(),
            "   * - Metric".into(),
            "     - Value".into(),
            "     - Scope".into(),
            "   * - **Total Downloads**".into(),
            format!("     - **{}**", format_commas(tot.all_downloads)),
            format!("     - {ch_label}"),
        ]);
        if let Some(ref gh) = stats.github {
            lines.extend([
                "   * - **GitHub Community**".into(),
                format!(
                    "     - **{} stars | {} forks**",
                    format_commas(gh.stars),
                    format_commas(gh.forks)
                ),
                format!("     - {} releases ({})", gh.release_count, gh.latest_tag),
            ]);
        }
        lines.extend([
            "   * - **Scholarly Citations**".into(),
            format!("     - **{}**", format_commas(tot.citations)),
            format!("     - {own_dois} tracked DOI(s)"),
        ]);
        if let Some(ref cb) = stats.codebase {
            lines.extend([
                "   * - **Codebase (tokei)**".into(),
                format!("     - **{} SLOC**", format_commas(cb.total_code)),
                format!(
                    "     - {} files across {} languages",
                    format_commas(cb.total_files as u64),
                    cb.languages.len()
                ),
            ]);
        }
        lines.push(String::new());
    }

    lines.extend([
        format!(".. figure:: {}", out.svg_doc_path),
        format!(
            "   :alt: Bar chart of {} cumulative downloads by distribution channel",
            cfg.name
        ),
        "   :align: center".into(),
        "   :width: 100%".into(),
        String::new(),
        format!(
            "   Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions)."
        ),
        "#+end_export".into(),
        String::new(),
        "* Package Registries & Releases".into(),
        String::new(),
        "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |".into(),
        "|---------+--------------------+--------+-----------------+----------------|".into(),
    ]);

    for row in &channels {
        let ch = if !row.url.is_empty() {
            format!("[[{}][{}]]", row.url, row.channel)
        } else {
            row.channel.clone()
        };
        lines.push(format!(
            "| {ch} | ={}= | ={}= | {} | {} |",
            row.artifact, row.latest, row.downloads, row.notes
        ));
    }

    if !stats.scholarly.works.is_empty() || !stats.scholarly.zenodo.is_empty() {
        lines.extend([
            String::new(),
            "* Scholarly Impact & Reproducibility Archives".into(),
            String::new(),
            "| Source | Identifier | Citations / Downloads | Views / Notes |".into(),
            "|--------+------------+-----------------------+---------------|".into(),
        ]);
        for w in &stats.scholarly.works {
            lines.push(format!(
                "| {} | [[https://doi.org/{}][doi:{}]] | {} (Crossref) / {} (OpenAlex) | {} |",
                w.label,
                w.doi,
                w.doi,
                format_commas(w.crossref_citations),
                format_commas(w.openalex_citations),
                w.kind
            ));
        }
        for z in &stats.scholarly.zenodo {
            let note_suffix = if z.note.is_empty() {
                String::new()
            } else {
                format!(" {}", z.note)
            };
            lines.push(format!(
                "| {} | [[https://doi.org/{}][doi:{}]] | {} unique downloads | {} unique views{} |",
                z.label,
                z.doi,
                z.doi,
                format_commas(z.unique_downloads),
                format_commas(z.unique_views),
                note_suffix
            ));
        }
    }

    if let Some(ref cb) = stats.codebase {
        lines.push(String::new());
        lines.push(render_codebase_org(cb, stats.git_health.as_ref()));
    }

    if stats.sustainability.is_some() || stats.fairness.is_some() {
        lines.push(String::new());
        lines.push(render_sustainability_fair_org(
            stats.sustainability.as_ref(),
            stats.fairness.as_ref(),
            stats.git_health.as_ref(),
        ));
    }

    if let Some(ref ant) = stats.antics {
        lines.push(String::new());
        lines.push(render_antics_org(cfg, ant));
    }

    lines.extend([
        String::new(),
        "* Updating These Statistics".into(),
        String::new(),
        format!(
            "This page and ={}= are regenerated automatically each week by ={}= using =TurtleTech-ehf/meerkat=.",
            out.json_path.display(),
            out.workflow_path
        ),
        format!("Last updated: *{}*.", stats.updated_utc),
        String::new(),
    ]);

    lines.join("\n")
}

fn render_project_md(cfg: &ProjectConfig, stats: &StatsSnapshot) -> String {
    let out = &cfg.output;
    let tot = &stats.totals;
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let channels = channel_rows(stats);
    let ch_label = channel_summary_label(stats);

    let privacy = if !out.privacy_note.is_empty() {
        out.privacy_note.clone()
    } else {
        format!(
            "`{}` binaries and libraries contain **zero** runtime telemetry and never phone home. All figures below come exclusively from public package registries, GitHub Releases, open bibliographic indexes, and cookieless Antics documentation aggregates.",
            cfg.name
        )
    };
    let json_link = if !out.stats_json_url.is_empty() {
        format!("[stats.json]({})", out.stats_json_url)
    } else {
        "`stats.json`".into()
    };
    let capnp_part = if out.capnp_path.is_some() && !out.stats_capnp_url.is_empty() {
        format!(" / [stats.capnp.bin]({})", out.stats_capnp_url)
    } else {
        String::new()
    };

    let mut lines = Vec::new();
    if out.format == "hugo" {
        lines.extend([
            "---".into(),
            format!("title: {:?}", out.title),
            format!("date: {:?}", stats.updated_utc),
            "---".into(),
            String::new(),
        ]);
    } else {
        lines.extend([format!("# {}", out.title), String::new()]);
    }

    lines.extend([
        format!(
            "Public, aggregate adoption and distribution metrics for `{}`, refreshed automatically each week from public registry and scholarly APIs. Machine-readable snapshot (including longitudinal history): {json_link}{capnp_part}.",
            cfg.name
        ),
        String::new(),
    ]);

    let own_dois = stats.scholarly.works.iter().filter(|w| w.own).count();
    if out.format == "myst" {
        lines.extend([
            ":::{note}".into(),
            format!("**Privacy guarantee**: {privacy}"),
            ":::".into(),
            String::new(),
            "| Metric | Value | Scope |".into(),
            "| --- | --- | --- |".into(),
            format!(
                "| **Total Downloads** | **{}** | {ch_label} |",
                format_commas(tot.all_downloads)
            ),
        ]);
        if let Some(ref gh) = stats.github {
            lines.push(format!(
                "| **GitHub Community** | **{} stars \\| {} forks** | {} releases ({}) |",
                format_commas(gh.stars),
                format_commas(gh.forks),
                gh.release_count,
                gh.latest_tag
            ));
        }
        lines.push(format!(
            "| **Scholarly Citations** | **{}** | {own_dois} tracked DOI(s) |",
            format_commas(tot.citations)
        ));
        if let Some(ref cb) = stats.codebase {
            lines.push(format!(
                "| **Codebase (tokei)** | **{} SLOC** | {} files across {} languages |",
                format_commas(cb.total_code),
                format_commas(cb.total_files as u64),
                cb.languages.len()
            ));
        }
        lines.extend([
            String::new(),
            format!("```{{figure}} {}", out.svg_doc_path),
            format!(
                ":alt: Bar chart of {} cumulative downloads by distribution channel",
                cfg.name
            ),
            ":align: center".into(),
            ":width: 100%".into(),
            String::new(),
            format!(
                "Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions)."
            ),
            "```".into(),
            String::new(),
        ]);
    } else {
        lines.extend([
            format!("> **Privacy guarantee**: {privacy}"),
            String::new(),
            format!("![{} cumulative downloads]({})", cfg.name, out.svg_doc_path),
            String::new(),
        ]);
    }

    lines.extend([
        "## Package Registries & Releases".into(),
        String::new(),
        "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |".into(),
        "|---|---|---|---:|---|".into(),
    ]);
    for row in &channels {
        let ch = if !row.url.is_empty() {
            format!("[{}]({})", row.channel, row.url)
        } else {
            row.channel.clone()
        };
        lines.push(format!(
            "| {ch} | `{}` | `{}` | {} | {} |",
            row.artifact, row.latest, row.downloads, row.notes
        ));
    }

    if !stats.scholarly.works.is_empty() || !stats.scholarly.zenodo.is_empty() {
        lines.extend([
            String::new(),
            "## Scholarly Impact & Reproducibility Archives".into(),
            String::new(),
            "| Source | Identifier | Citations / Downloads | Views / Notes |".into(),
            "|---|---|---|---|".into(),
        ]);
        for w in &stats.scholarly.works {
            lines.push(format!(
                "| {} | [doi:{}](https://doi.org/{}) | {} (Crossref) / {} (OpenAlex) | {} |",
                w.label,
                w.doi,
                w.doi,
                format_commas(w.crossref_citations),
                format_commas(w.openalex_citations),
                w.kind
            ));
        }
        for z in &stats.scholarly.zenodo {
            let note_suffix = if z.note.is_empty() {
                String::new()
            } else {
                format!(" {}", z.note)
            };
            lines.push(format!(
                "| {} | [doi:{}](https://doi.org/{}) | {} unique downloads | {} unique views{} |",
                z.label,
                z.doi,
                z.doi,
                format_commas(z.unique_downloads),
                format_commas(z.unique_views),
                note_suffix
            ));
        }
    }

    if let Some(ref cb) = stats.codebase {
        lines.push(String::new());
        lines.push(render_codebase_md(cb, stats.git_health.as_ref()));
    }

    if stats.sustainability.is_some() || stats.fairness.is_some() {
        lines.push(String::new());
        lines.push(render_sustainability_fair_md(
            stats.sustainability.as_ref(),
            stats.fairness.as_ref(),
            stats.git_health.as_ref(),
        ));
    }

    if let Some(ref ant) = stats.antics {
        lines.push(String::new());
        lines.push(render_antics_md(cfg, ant));
    }

    lines.extend([
        String::new(),
        "## Updating These Statistics".into(),
        String::new(),
        format!(
            "This page and `{}` are regenerated automatically each week by `{}` using `TurtleTech-ehf/meerkat`. Last updated: **{}**.",
            out.json_path.display(),
            out.workflow_path,
            stats.updated_utc
        ),
        String::new(),
    ]);

    lines.join("\n")
}

pub fn render_project_page(cfg: &ProjectConfig, stats: &StatsSnapshot) -> String {
    if cfg.output.format == "org" {
        render_project_org(cfg, stats)
    } else {
        render_project_md(cfg, stats)
    }
}

pub fn render_rollup_page(cfg: &RollupConfig, rollup: &PortfolioRollup) -> String {
    let tot = &rollup.totals;
    let updated = &rollup.updated_utc;
    let (mut ranked, missing): (Vec<_>, Vec<_>) =
        rollup.projects.iter().partition(|r| r.has_figures());
    ranked.sort_by(|a, b| {
        b.all_downloads
            .cmp(&a.all_downloads)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let reported = ranked
        .iter()
        .filter(|r| r.status == CollectorStatus::Ok)
        .count();

    let org = cfg.format == "org";
    let (heading, subheading, bold) = if org {
        ("*", "**", "*")
    } else {
        ("##", "###", "**")
    };
    let link = |label: &str, url: &str| -> String {
        if org {
            format!("[[{url}][{label}]]")
        } else {
            format!("[{label}]({url})")
        }
    };

    let mut lines = if org {
        vec![
            "#+OPTIONS: author:nil".into(),
            format!("#+TITLE: {}", cfg.title),
            String::new(),
        ]
    } else if cfg.format == "hugo" {
        let desc = if cfg.description.is_empty() {
            &cfg.title
        } else {
            &cfg.description
        };
        vec![
            "---".into(),
            format!(
                "title: {}",
                serde_json::to_string(&cfg.title).unwrap_or_default()
            ),
            format!(
                "date: {}",
                serde_json::to_string(updated).unwrap_or_default()
            ),
            format!(
                "description: {}",
                serde_json::to_string(desc).unwrap_or_default()
            ),
            "---".into(),
            String::new(),
        ]
    } else {
        vec![format!("# {}", cfg.title), String::new()]
    };

    if !cfg.description.is_empty() {
        lines.extend([cfg.description.clone(), String::new()]);
    }
    let date_only = updated.get(..10).unwrap_or(updated);
    lines.extend([
        format!(
            "{reported} of {} projects reporting on {date_only} UTC{}.",
            rollup.projects.len(),
            kept_note(rollup)
        ),
        String::new(),
    ]);

    if !ranked.is_empty() {
        if tot.antics_pageviews > 0 {
            lines.extend([
                format!(
                    "{} documentation views and {} visitor-days in 30 days across reporting sites.",
                    format_commas(tot.antics_pageviews),
                    format_commas(tot.antics_visitor_days)
                ),
                String::new(),
            ]);
        }
        let sloc_part = if tot.total_code > 0 {
            format!(
                " / {} SLOC across {} files",
                format_commas(tot.total_code),
                format_commas(tot.total_files as u64)
            )
        } else {
            String::new()
        };
        let doi_part = if tot.unique_doi_count > 0 {
            format!(
                " across {} distinct DOIs",
                format_commas(tot.unique_doi_count as u64)
            )
        } else {
            String::new()
        };
        lines.extend([
            format!(
                "{bold}{} downloads{bold}, {} GitHub stars and {} citations{doi_part}{sloc_part}.",
                format_commas(tot.all_downloads),
                format_commas(tot.stars),
                format_commas(tot.citations)
            ),
            String::new(),
            "Projects can share a paper. The portfolio counts the highest reported citation count for each DOI once. Downloads can include repeat installations.".into(),
            String::new(),
            format!("{heading} Projects by downloads"),
            String::new(),
        ]);

        for row in &ranked {
            let mut counts = format!(
                "{} downloads / {} citations / {} GitHub stars",
                format_commas(row.all_downloads),
                format_commas(row.citations),
                format_commas(row.stars)
            );
            if row.total_code > 0 {
                let lang = if row.primary_language.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", row.primary_language)
                };
                counts.push_str(&format!(" / {} SLOC{lang}", format_commas(row.total_code)));
            }
            if row.antics_pageviews > 0 {
                counts.push_str(&format!(
                    " / {} documentation views in 30 days",
                    format_commas(row.antics_pageviews)
                ));
            }
            lines.push(format!("{subheading} {}", row.name));
            lines.push(String::new());
            if let Some(role_label) = row.display_role() {
                let mut meta_bits = vec![format!("{bold}{role_label}{bold}")];
                if !row.since.is_empty() {
                    meta_bits.push(format!("since {}", row.since));
                }
                if !row.note.is_empty() {
                    meta_bits.push(row.note.clone());
                }
                lines.push(meta_bits.join(" — "));
                lines.push(String::new());
            }
            lines.extend([counts, String::new()]);
            if row.status == CollectorStatus::Cached {
                let report = match row.updated_utc.get(..10) {
                    Some(date) => format!("the report of {date} UTC"),
                    None => "an earlier report".into(),
                };
                lines.extend([format!("Figures kept from {report}."), String::new()]);
            }

            let mut targets = Vec::new();
            if !row.docs_url.is_empty() {
                targets.push(link("Documentation", &row.docs_url));
            }
            if !row.repo_url.is_empty() {
                targets.push(link("Repository", &row.repo_url));
            }
            if !row.stats_json_url.is_empty() {
                targets.push(link("Report (JSON)", &row.stats_json_url));
            }
            if !row.stats_capnp_url.is_empty() {
                targets.push(link("Report (Cap'n Proto)", &row.stats_capnp_url));
            }
            if row.antics_pageviews > 0 && !row.antics_dashboard_url.is_empty() {
                targets.push(link("Antics", &row.antics_dashboard_url));
            }
            if !targets.is_empty() {
                lines.extend([targets.join(" / "), String::new()]);
            }
        }
    }

    if !missing.is_empty() {
        lines.extend([format!("{heading} Report unavailable"), String::new()]);
        for row in missing {
            let mut targets = Vec::new();
            if !row.docs_url.is_empty() {
                targets.push(link("Documentation", &row.docs_url));
            }
            if !row.repo_url.is_empty() {
                targets.push(link("Repository", &row.repo_url));
            }
            if targets.is_empty() {
                lines.push(format!("- {}", row.name));
            } else {
                lines.push(format!("- {} / {}", row.name, targets.join(" / ")));
            }
        }
        lines.push(String::new());
    }

    if !rollup.contributions.is_empty() {
        let csnap = contributions_from_rollup(rollup);
        let opts = CvRenderOptions {
            include_header: true,
            ..Default::default()
        };
        let block = if org {
            render_cv(&csnap, CvFormat::Org, &opts)
        } else {
            render_cv(&csnap, CvFormat::Markdown, &opts)
        };
        lines.push(block.trim_end().to_string());
        lines.push(String::new());
    }

    lines.join("\n")
}

pub fn render_contributions_page(
    cfg: &ContributionsConfig,
    snap: &ContributionsSnapshot,
) -> String {
    let org = cfg.format == "org";
    let updated = &snap.updated_utc;
    let mut lines = if org {
        vec![
            "#+OPTIONS: author:nil".into(),
            format!("#+TITLE: {}", cfg.title),
            String::new(),
        ]
    } else if cfg.format == "hugo" {
        let desc = if cfg.description.is_empty() {
            &cfg.title
        } else {
            &cfg.description
        };
        vec![
            "---".into(),
            format!(
                "title: {}",
                serde_json::to_string(&cfg.title).unwrap_or_default()
            ),
            format!(
                "date: {}",
                serde_json::to_string(updated).unwrap_or_default()
            ),
            format!(
                "description: {}",
                serde_json::to_string(desc).unwrap_or_default()
            ),
            "---".into(),
            String::new(),
        ]
    } else {
        vec![format!("# {}", cfg.title), String::new()]
    };

    if !cfg.description.is_empty() {
        lines.extend([cfg.description.clone(), String::new()]);
    }

    let opts = CvRenderOptions {
        include_header: false,
        ..Default::default()
    };
    let body = if org {
        render_cv(snap, CvFormat::Org, &opts)
    } else {
        render_cv(snap, CvFormat::Markdown, &opts)
    };
    lines.push(body.trim_end().to_string());
    lines.push(String::new());
    lines.join("\n")
}

pub fn render_citing_page(cfg: &CitationManifest, fmt: &str) -> String {
    let base: Vec<_> = cfg.entries.iter().filter(|e| e.always).collect();
    let methods: Vec<_> = cfg.entries.iter().filter(|e| !e.always).collect();
    let base_show: Vec<_> = if base.is_empty() {
        cfg.entries.iter().take(1).collect()
    } else {
        base
    };

    if fmt == "org" {
        let mut lines = vec![
            "#+OPTIONS: author:nil".into(),
            format!("#+TITLE: Citing {}", cfg.software),
            String::new(),
            format!(
                "If you use ={}= in published research, please cite the base software reference together with any specific methods invoked in your runs.",
                cfg.software
            ),
            String::new(),
            format!(
                "At runtime, ={}= automatically lists the exact references for methods used during execution and can export BibTeX (={}=). To suppress runtime citation reminders in batch scripts, pass =--no-cite= or set ={}=1= (or =NO_CITE=1=).",
                cfg.software, cfg.bibtex_filename, cfg.env_disable
            ),
            String::new(),
            "* Base Citation".into(),
            String::new(),
        ];
        for e in base_show {
            let doi_link = if e.doi.is_empty() {
                String::new()
            } else {
                format!(" ([[https://doi.org/{}][doi:{}]])", e.doi, e.doi)
            };
            lines.extend([
                format!("- *{}*: {}{doi_link}", e.label, e.citation),
                String::new(),
                "#+begin_src bibtex".into(),
                e.bibtex.clone(),
                "#+end_src".into(),
                String::new(),
            ]);
        }
        if !methods.is_empty() {
            lines.extend([
                "* Method-Specific Citations".into(),
                String::new(),
                "| Method | When Cited | Reference | DOI |".into(),
                "|--------+------------+-----------+-----|".into(),
            ]);
            for e in methods {
                let doi_col = if e.doi.is_empty() {
                    "n/a".into()
                } else {
                    format!("[[https://doi.org/{}][{}]]", e.doi, e.doi)
                };
                let trig = if e.trigger.is_empty() {
                    "Method invoked"
                } else {
                    &e.trigger
                };
                lines.push(format!(
                    "| {} | {trig} | {} | {doi_col} |",
                    e.label, e.citation
                ));
            }
            lines.extend([
                String::new(),
                "* Full BibTeX Registry".into(),
                String::new(),
                "#+begin_src bibtex".into(),
            ]);
            for e in &cfg.entries {
                lines.push(e.bibtex.clone());
                lines.push(String::new());
            }
            lines.push("#+end_src".into());
        }
        return lines.join("\n").trim_end().to_string() + "\n";
    }

    let mut lines = vec![
        format!("# Citing {}", cfg.software),
        String::new(),
        format!(
            "If you use `{}` in published research, please cite the base software reference together with any specific methods invoked in your runs.",
            cfg.software
        ),
        String::new(),
        format!(
            "At runtime, `{}` automatically lists the exact references for methods used during execution and can export BibTeX (`{}`). To suppress runtime citation reminders in batch scripts, pass `--no-cite` or set `{}=1` (or `NO_CITE=1`).",
            cfg.software, cfg.bibtex_filename, cfg.env_disable
        ),
        String::new(),
        "## Base Citation".into(),
        String::new(),
    ];
    for e in base_show {
        let doi_link = if e.doi.is_empty() {
            String::new()
        } else {
            format!(" ([doi:{}](https://doi.org/{}))", e.doi, e.doi)
        };
        lines.extend([
            format!("- **{}**: {}{doi_link}", e.label, e.citation),
            String::new(),
            "```bibtex".into(),
            e.bibtex.clone(),
            "```".into(),
            String::new(),
        ]);
    }
    if !methods.is_empty() {
        lines.extend([
            "## Method-Specific Citations".into(),
            String::new(),
            "| Method | When Cited | Reference | DOI |".into(),
            "|---|---|---|---|".into(),
        ]);
        for e in methods {
            let doi_col = if e.doi.is_empty() {
                "n/a".into()
            } else {
                format!("[{}](https://doi.org/{})", e.doi, e.doi)
            };
            let trig = if e.trigger.is_empty() {
                "Method invoked"
            } else {
                &e.trigger
            };
            lines.push(format!(
                "| {} | {trig} | {} | {doi_col} |",
                e.label, e.citation
            ));
        }
        lines.extend([
            String::new(),
            "## Full BibTeX Registry".into(),
            String::new(),
            "```bibtex".into(),
        ]);
        for e in &cfg.entries {
            lines.push(e.bibtex.clone());
            lines.push(String::new());
        }
        lines.push("```".into());
    }
    lines.join("\n").trim_end().to_string() + "\n"
}
