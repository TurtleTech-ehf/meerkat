//! Native docs renderers: Sphinx Org-mode, MyST Markdown, MkDocs/Hugo Markdown,
//! Rollup pages, and Citing pages (with universal `.. list-table::` default and
//! `tokei` codebase + Git health sections).

use crate::config::{ContributionsConfig, ProjectConfig, RollupConfig};
use crate::coverage::{day, shown, snapshot_gaps};
use crate::cv::{CvFormat, CvRenderOptions, contributions_from_rollup, render_cv};
use crate::markup::{Markup, html, link_target, one_line, rst_code, rst_text, yaml_string};
use crate::model::{
    AnticsMetrics, CitationManifest, CodebaseMetrics, CollectorStatus, ContributionsSnapshot,
    FairnessReport, GitHealthMetrics, GitHubMetrics, PackageMetrics, PortfolioRollup,
    ScholarlyMetrics, StatsSnapshot, SustainabilityMetrics,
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

impl ChannelRow {
    fn line(&self, page: Markup) -> String {
        let channel = page
            .link(&self.channel, &self.url)
            .unwrap_or_else(|| page.cell(&self.channel));
        format!(
            "| {channel} | {} | {} | {} | {} |",
            page.code(&self.artifact),
            page.code(&self.latest),
            page.cell(&self.downloads),
            page.cell(&self.notes)
        )
    }
}

const NO_ANSWER: &str = "no answer so far";

fn package_count(info: &PackageMetrics, count: String) -> String {
    shown(info.status, &info.fetched_at, count)
}

fn package_notes(info: &PackageMetrics, notes: String) -> String {
    if info.status == CollectorStatus::Error {
        NO_ANSWER.into()
    } else {
        notes
    }
}

/// Stars and forks of the project for the summary. `bar` separates the two.
fn community(gh: &GitHubMetrics, bar: &str) -> String {
    let counts = format!(
        "{} stars {bar} {} forks",
        format_commas(gh.stars),
        format_commas(gh.forks)
    );
    shown(gh.status, &gh.fetched_at, counts)
}

/// What the totals of a page lack, when a source did not answer.
fn gap_note(page: Markup, cfg: &ProjectConfig, stats: &StatsSnapshot) -> Vec<String> {
    let gaps = snapshot_gaps(cfg, stats);
    if gaps.is_empty() {
        return Vec::new();
    }
    let list = |kept: bool| -> Vec<String> {
        gaps.iter()
            .filter(|gap| gap.kept_from.is_some() == kept)
            .map(|gap| match &gap.kept_from {
                Some(day) => format!("{} ({})", page.text(&gap.source), page.text(day)),
                None => page.text(&gap.source),
            })
            .collect()
    };
    let mut note = format!(
        "Not every source answered on {} UTC.",
        page.text(day(&stats.updated_utc))
    );
    for (names, meaning) in [
        (list(true), "Kept from an earlier run"),
        (
            list(false),
            "Without complete figures so far, so the totals are too low",
        ),
    ] {
        if !names.is_empty() {
            note.push_str(&format!(" {meaning}: {}.", names.join(", ")));
        }
    }
    vec![note, String::new()]
}

fn channel_rows(stats: &StatsSnapshot, page: Markup) -> Vec<ChannelRow> {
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
            downloads: package_count(info, format_commas(info.downloads)),
            notes: package_notes(info, notes),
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
            downloads: package_count(info, format_commas(info.downloads)),
            notes: package_notes(info, notes),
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
            format!("{} versions ({})", info.versions, page.text(&plats))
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
            downloads: package_count(info, format_commas(info.downloads)),
            notes: package_notes(info, notes),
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
            downloads: package_count(info, format!("{} (30d)", format_commas(info.last_month))),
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
            downloads: package_count(info, format!("{} (30d)", format_commas(info.last_month))),
            notes: "CRAN logs".into(),
        });
    }
    if let Some(ref gh) = stats.github {
        rows.push(ChannelRow {
            channel: "GitHub Releases".into(),
            url: format!("{}/releases", gh.url),
            artifact: "Release assets & installers".into(),
            latest: gh.latest_tag.clone(),
            downloads: shown(
                gh.status,
                &gh.fetched_at,
                format_commas(gh.release_downloads),
            ),
            notes: if gh.status == CollectorStatus::Error {
                NO_ANSWER.into()
            } else {
                format!("{} tagged releases", gh.release_count)
            },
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

/// Table rows of the publications and archives.
fn scholarly_rows(scholarly: &ScholarlyMetrics, page: Markup) -> Vec<String> {
    let works = scholarly.works.iter().map(|w| {
        let counts = format!(
            "{} (Crossref) / {} (OpenAlex)",
            format_commas(w.crossref_citations),
            format_commas(w.openalex_citations)
        );
        format!(
            "| {} | {} | {} | {} |",
            page.cell(&w.label),
            page.doi(&format!("doi:{}", w.doi), &w.doi),
            shown(w.status, &w.fetched_at, counts),
            page.cell(&w.kind)
        )
    });
    let archives = scholarly.zenodo.iter().map(|z| {
        let views = if z.status == CollectorStatus::Error {
            z.note.clone()
        } else {
            format!("{} unique views {}", format_commas(z.unique_views), z.note)
        };
        let downloads = format!("{} unique downloads", format_commas(z.unique_downloads));
        format!(
            "| {} | {} | {} | {} |",
            page.cell(&z.label),
            page.doi(&format!("doi:{}", z.doi), &z.doi),
            shown(z.status, &z.fetched_at, downloads),
            page.cell(&views)
        )
    });
    works.chain(archives).collect()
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
        let history = if g.total_commits == 0 {
            String::new()
        } else {
            format!(
                "*{}* commits ({} in the last 90d, {} in 365d), *{}* authors, *{}* tags (latest {}), ",
                format_commas(g.total_commits),
                format_commas(g.commits_90d as u64),
                format_commas(g.commits_365d as u64),
                g.author_count,
                g.tag_count,
                Markup::Org.code(&g.latest_tag),
            )
        };
        lines.push(String::new());
        lines.push(format!(
            "Repository health: {history}*{}* CI workflow(s){}.",
            g.workflow_count,
            if g.license.is_empty() {
                String::new()
            } else {
                format!(", license {}", Markup::Org.code(&g.license))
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
        let history = if g.total_commits == 0 {
            String::new()
        } else {
            format!(
                "**{}** commits ({} in 90d, {} in 365d), **{}** authors, **{}** tags (latest {}), ",
                format_commas(g.total_commits),
                format_commas(g.commits_90d as u64),
                format_commas(g.commits_365d as u64),
                g.author_count,
                g.tag_count,
                Markup::Markdown.code(&g.latest_tag),
            )
        };
        lines.push(String::new());
        lines.push(format!(
            "Repository health: {history}**{}** CI workflow(s){}.",
            g.workflow_count,
            if g.license.is_empty() {
                String::new()
            } else {
                format!(", license {}", Markup::Markdown.code(&g.license))
            }
        ));
    }
    lines.join("\n")
}

/// The rows about the history and the dependencies, which both page formats write alike.
fn sustainability_rows(s: &SustainabilityMetrics) -> Vec<String> {
    let (bus_factor, contributors) = if s.bus_factor == 0 {
        ("n/a".into(), "n/a".into())
    } else {
        (
            s.bus_factor.to_string(),
            format!("{} / {}", s.new_contributors_90d, s.new_contributors_365d),
        )
    };
    let mut rows = vec![
        format!("| CHAOSS Bus Factor (50% commit share) | {bus_factor} | Local git log |"),
        format!("| New Contributors (90d / 365d) | {contributors} | Local git log |"),
    ];
    if s.total_deps > 0 {
        let age = format!(
            "{:.2} libyears ({}/{} outdated)",
            s.libyears, s.outdated_deps, s.total_deps
        );
        rows.push(format!(
            "| Dependency Freshness (Libyears) | {} | Cargo.lock + crates.io index |",
            shown(s.status, &s.fetched_at, age)
        ));
    }
    rows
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
        ]);
        lines.extend(sustainability_rows(s));
        if s.openssf_score >= 0.0 {
            lines.push(format!(
                "| OpenSSF Scorecard | {:.1} / 10 ({}) | api.securityscorecards.dev |",
                s.openssf_score,
                Markup::Org.text(&s.openssf_date)
            ));
        }
        if let Some(g) = gh
            && !g.swhid.is_empty()
        {
            lines.push(format!(
                "| Software Heritage Archive | {} | archive.softwareheritage.org |",
                Markup::Org.code(&g.swhid)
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
                "| {} ({}) | {st} | {} |",
                Markup::Org.cell(&c.id),
                Markup::Org.cell(&c.label),
                Markup::Org.cell(&c.detail)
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
        ]);
        lines.extend(sustainability_rows(s));
        if s.openssf_score >= 0.0 {
            lines.push(format!(
                "| OpenSSF Scorecard | {:.1} / 10 ({}) | api.securityscorecards.dev |",
                s.openssf_score,
                Markup::Markdown.text(&s.openssf_date)
            ));
        }
        if let Some(g) = gh
            && !g.swhid.is_empty()
        {
            lines.push(format!(
                "| Software Heritage Archive | {} | archive.softwareheritage.org |",
                Markup::Markdown.code(&g.swhid)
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
                "| {} ({}) | {st} | {} |",
                Markup::Markdown.cell(&c.id),
                Markup::Markdown.cell(&c.label),
                Markup::Markdown.cell(&c.detail)
            ));
        }
    }
    lines.join("\n")
}

/// The live widget of the dashboard: a page without scripts, whose password form keeps an unlock
/// cookie. The frame allows no more than that.
fn widget_lines(antics: &AnticsMetrics) -> Option<Vec<String>> {
    if !antics.embed {
        return None;
    }
    let src = html(&link_target(&antics.widget_url)?);
    Some(vec![
        "<details>".into(),
        "<summary>Show live Antics zero-JS traffic widget</summary>".into(),
        format!(
            r#"<iframe src="{src}" title="Antics public traffic widget" width="320" height="140" style="border:0" loading="lazy" referrerpolicy="no-referrer" sandbox="allow-forms allow-same-origin"></iframe>"#
        ),
        "</details>".into(),
    ])
}

/// The period of the traffic numbers, with their day when a later run did not renew them.
fn antics_period(page: Markup, antics: &AnticsMetrics) -> String {
    let period = page.text(&antics.period);
    if antics.status == CollectorStatus::Cached {
        format!("{period}, as of {}", page.text(day(&antics.fetched_at)))
    } else {
        period
    }
}

fn render_antics_org(cfg: &ProjectConfig, antics: &AnticsMetrics) -> String {
    let page = Markup::Org;
    let domain = if !antics.domain.is_empty() {
        antics.domain.as_str()
    } else {
        cfg.docs_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
    };
    let domain = page.code(domain);
    let mut lines = vec!["* Documentation Traffic".to_string(), String::new()];
    if let Some(dashboard) = page.link("Antics public dashboard", &antics.dashboard_url) {
        lines.push(format!(
            "Documentation pages on {domain} use cookieless, privacy-respecting [[https://antics.turtletech.us/][Antics]] analytics."
        ));
        lines.push(format!(
            "View the live read-only public dashboard: {dashboard}."
        ));
    } else {
        lines.push(format!(
            "Documentation pages on {domain} use cookieless, privacy-respecting [[https://antics.turtletech.us/][Antics]] analytics (aggregate counts only; no cookies)."
        ));
    }
    if antics.visitor_days > 0 || antics.pageviews > 0 {
        lines.extend([
            String::new(),
            format!(
                "| Metric ({} snapshot) | Count |",
                antics_period(page, antics)
            ),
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
                "| {} | {} | {} |",
                page.code(&r.label),
                format_commas(r.visitors),
                format_commas(r.pageviews)
            ));
        }
    }
    if let Some(widget) = widget_lines(antics) {
        lines.extend([String::new(), "#+begin_export html".into()]);
        lines.extend(widget);
        lines.push("#+end_export".into());
    }
    lines.join("\n")
}

fn render_antics_md(cfg: &ProjectConfig, antics: &AnticsMetrics) -> String {
    let page = Markup::Markdown;
    let domain = if !antics.domain.is_empty() {
        antics.domain.as_str()
    } else {
        cfg.docs_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
    };
    let domain = page.code(domain);
    let mut lines = vec!["## Documentation Traffic".to_string(), String::new()];
    if let Some(dashboard) = page.link("Antics public dashboard", &antics.dashboard_url) {
        lines.push(format!(
            "Documentation pages on {domain} use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics. View the live read-only public dashboard: {dashboard}."
        ));
    } else {
        lines.push(format!(
            "Documentation pages on {domain} use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics (aggregate counts only; no cookies)."
        ));
    }
    if antics.visitor_days > 0 || antics.pageviews > 0 {
        lines.extend([
            String::new(),
            format!(
                "| Metric ({} snapshot) | Count |",
                antics_period(page, antics)
            ),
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
                "| {} | {} | {} |",
                page.code(&r.label),
                format_commas(r.visitors),
                format_commas(r.pageviews)
            ));
        }
    }
    if let Some(widget) = widget_lines(antics) {
        lines.push(String::new());
        lines.extend(widget);
    }
    lines.join("\n")
}

fn render_project_org(cfg: &ProjectConfig, stats: &StatsSnapshot) -> String {
    let page = Markup::Org;
    let out = &cfg.output;
    let tot = &stats.totals;
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let ch_label = channel_summary_label(stats);

    let privacy = if !out.privacy_note.is_empty() {
        one_line(&out.privacy_note)
    } else {
        format!(
            "{} binaries and libraries contain **zero** runtime telemetry and never phone home. All figures below come exclusively from public package registries, GitHub Releases, open bibliographic indexes, and cookieless Antics documentation aggregates.",
            rst_code(&cfg.name)
        )
    };

    let mut lines = vec![
        "#+OPTIONS: author:nil".into(),
        format!("#+TITLE: {}", one_line(&out.title)),
    ];
    if !out.author.is_empty() {
        lines.push(format!("#+AUTHOR: {}", one_line(&out.author)));
    }
    lines.push(String::new());

    let json_link = page
        .link("stats.json", &out.stats_json_url)
        .unwrap_or_else(|| page.code("stats.json"));
    let capnp_part = out
        .capnp_path
        .as_ref()
        .and_then(|_| page.link("stats.capnp.bin", &out.stats_capnp_url))
        .map(|link| format!(" / {link}"))
        .unwrap_or_default();

    lines.extend([
        format!(
            "Public, aggregate adoption and distribution metrics for {} are refreshed automatically each week from public registry and scholarly APIs.",
            page.code(&cfg.name)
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
                format!("      **{}**", community(gh, "|")),
                String::new(),
                format!(
                    "      {} releases ({})",
                    gh.release_count,
                    rst_text(&gh.latest_tag)
                ),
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
                format!("     - **{}**", community(gh, "|")),
                format!(
                    "     - {} releases ({})",
                    gh.release_count,
                    rst_text(&gh.latest_tag)
                ),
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
        format!(".. figure:: {}", one_line(&out.svg_doc_path)),
        format!(
            "   :alt: Bar chart of {} cumulative downloads by distribution channel",
            one_line(&cfg.name)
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
    ]);
    lines.extend(gap_note(page, cfg, stats));
    lines.extend([
        "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |".into(),
        "|---------+--------------------+--------+-----------------+----------------|".into(),
    ]);

    lines.extend(channel_rows(stats, page).iter().map(|row| row.line(page)));

    if !stats.scholarly.works.is_empty() || !stats.scholarly.zenodo.is_empty() {
        lines.extend([
            String::new(),
            "* Scholarly Impact & Reproducibility Archives".into(),
            String::new(),
            "| Source | Identifier | Citations / Downloads | Views / Notes |".into(),
            "|--------+------------+-----------------------+---------------|".into(),
        ]);
        lines.extend(scholarly_rows(&stats.scholarly, page));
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
            "This page and {} are regenerated automatically each week by {} using =TurtleTech-ehf/meerkat=.",
            page.code(&out.json_path.display().to_string()),
            page.code(&out.workflow_path)
        ),
        format!("Last updated: *{}*.", stats.updated_utc),
        String::new(),
    ]);

    lines.join("\n")
}

fn render_project_md(cfg: &ProjectConfig, stats: &StatsSnapshot) -> String {
    let page = Markup::Markdown;
    let out = &cfg.output;
    let tot = &stats.totals;
    let updated = stats.updated_utc.get(..10).unwrap_or(&stats.updated_utc);
    let ch_label = channel_summary_label(stats);

    let privacy = if !out.privacy_note.is_empty() {
        one_line(&out.privacy_note)
    } else {
        format!(
            "{} binaries and libraries contain **zero** runtime telemetry and never phone home. All figures below come exclusively from public package registries, GitHub Releases, open bibliographic indexes, and cookieless Antics documentation aggregates.",
            page.code(&cfg.name)
        )
    };
    let json_link = page
        .link("stats.json", &out.stats_json_url)
        .unwrap_or_else(|| page.code("stats.json"));
    let capnp_part = out
        .capnp_path
        .as_ref()
        .and_then(|_| page.link("stats.capnp.bin", &out.stats_capnp_url))
        .map(|link| format!(" / {link}"))
        .unwrap_or_default();

    let mut lines = Vec::new();
    if out.format == "hugo" {
        lines.extend([
            "---".into(),
            format!("title: {}", yaml_string(&out.title)),
            format!("date: {}", yaml_string(&stats.updated_utc)),
            "---".into(),
            String::new(),
        ]);
    } else {
        lines.extend([format!("# {}", one_line(&out.title)), String::new()]);
    }

    lines.extend([
        format!(
            "Public, aggregate adoption and distribution metrics for {}, refreshed automatically each week from public registry and scholarly APIs. Machine-readable snapshot (including longitudinal history): {json_link}{capnp_part}.",
            page.code(&cfg.name)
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
                "| **GitHub Community** | **{}** | {} releases ({}) |",
                community(gh, "\\|"),
                gh.release_count,
                page.text(&gh.latest_tag)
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
            format!("```{{figure}} {}", one_line(&out.svg_doc_path)),
            format!(
                ":alt: Bar chart of {} cumulative downloads by distribution channel",
                one_line(&cfg.name)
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
        lines.extend([format!("> **Privacy guarantee**: {privacy}"), String::new()]);
        if let Some(chart) = page.link(
            &format!("{} cumulative downloads", cfg.name),
            &out.svg_doc_path,
        ) {
            lines.extend([format!("!{chart}"), String::new()]);
        }
    }

    lines.extend(["## Package Registries & Releases".into(), String::new()]);
    lines.extend(gap_note(page, cfg, stats));
    lines.extend([
        "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |".into(),
        "|---|---|---|---:|---|".into(),
    ]);
    lines.extend(channel_rows(stats, page).iter().map(|row| row.line(page)));

    if !stats.scholarly.works.is_empty() || !stats.scholarly.zenodo.is_empty() {
        lines.extend([
            String::new(),
            "## Scholarly Impact & Reproducibility Archives".into(),
            String::new(),
            "| Source | Identifier | Citations / Downloads | Views / Notes |".into(),
            "|---|---|---|---|".into(),
        ]);
        lines.extend(scholarly_rows(&stats.scholarly, page));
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
            "This page and {} are regenerated automatically each week by {} using `TurtleTech-ehf/meerkat`. Last updated: **{}**.",
            page.code(&out.json_path.display().to_string()),
            page.code(&out.workflow_path),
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
    let (page, heading, subheading, bold) = if org {
        (Markup::Org, "*", "**", "*")
    } else {
        (Markup::Markdown, "##", "###", "**")
    };

    let mut lines = if org {
        vec![
            "#+OPTIONS: author:nil".into(),
            format!("#+TITLE: {}", one_line(&cfg.title)),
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
            format!("title: {}", yaml_string(&cfg.title)),
            format!("date: {}", yaml_string(updated)),
            format!("description: {}", yaml_string(desc)),
            "---".into(),
            String::new(),
        ]
    } else {
        vec![format!("# {}", one_line(&cfg.title)), String::new()]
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
                    format!(" ({})", page.text(&row.primary_language))
                };
                counts.push_str(&format!(" / {} SLOC{lang}", format_commas(row.total_code)));
            }
            if row.antics_pageviews > 0 {
                counts.push_str(&format!(
                    " / {} documentation views in 30 days",
                    format_commas(row.antics_pageviews)
                ));
            }
            lines.push(format!("{subheading} {}", one_line(&row.name)));
            lines.push(String::new());
            if let Some(role_label) = row.display_role() {
                let mut meta_bits = vec![format!("{bold}{}{bold}", one_line(&role_label))];
                if !row.since.is_empty() {
                    meta_bits.push(format!("since {}", one_line(&row.since)));
                }
                if !row.note.is_empty() {
                    meta_bits.push(one_line(&row.note));
                }
                lines.push(meta_bits.join(" — "));
                lines.push(String::new());
            }
            lines.extend([counts, String::new()]);
            if row.status == CollectorStatus::Cached {
                let report = match row.updated_utc.get(..10) {
                    Some(date) => format!("the report of {} UTC", page.text(date)),
                    None => "an earlier report".into(),
                };
                lines.extend([format!("Figures kept from {report}."), String::new()]);
            }

            let mut targets: Vec<String> = [
                ("Documentation", &row.docs_url),
                ("Repository", &row.repo_url),
                ("Report (JSON)", &row.stats_json_url),
                ("Report (Cap'n Proto)", &row.stats_capnp_url),
            ]
            .into_iter()
            .filter_map(|(label, url)| page.link(label, url))
            .collect();
            if row.antics_pageviews > 0 {
                targets.extend(page.link("Antics", &row.antics_dashboard_url));
            }
            if !targets.is_empty() {
                lines.extend([targets.join(" / "), String::new()]);
            }
        }
    }

    if !missing.is_empty() {
        lines.extend([format!("{heading} Report unavailable"), String::new()]);
        for row in missing {
            let mut entry = format!("- {}", one_line(&row.name));
            for (label, url) in [
                ("Documentation", &row.docs_url),
                ("Repository", &row.repo_url),
            ] {
                if let Some(link) = page.link(label, url) {
                    entry.push_str(&format!(" / {link}"));
                }
            }
            lines.push(entry);
        }
        lines.push(String::new());
    }

    if !rollup.contributions.is_empty() {
        let csnap = contributions_from_rollup(rollup);
        let opts = CvRenderOptions {
            include_header: true,
            ..Default::default()
        };
        lines.extend(unmeasured_note(page, &csnap));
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

/// The projects that no table shows, because GitHub never answered for them.
fn unmeasured_note(page: Markup, snap: &ContributionsSnapshot) -> Vec<String> {
    let names: Vec<String> = snap
        .contributions
        .iter()
        .filter(|row| row.status == CollectorStatus::Error)
        .map(|row| page.text(&row.name))
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    let note = format!(
        "Without figures so far, and not listed: {}.",
        names.join(", ")
    );
    vec![note, String::new()]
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
            format!("#+TITLE: {}", one_line(&cfg.title)),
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
            format!("title: {}", yaml_string(&cfg.title)),
            format!("date: {}", yaml_string(updated)),
            format!("description: {}", yaml_string(desc)),
            "---".into(),
            String::new(),
        ]
    } else {
        vec![format!("# {}", one_line(&cfg.title)), String::new()]
    };

    if !cfg.description.is_empty() {
        lines.extend([cfg.description.clone(), String::new()]);
    }

    let opts = CvRenderOptions {
        include_header: false,
        ..Default::default()
    };
    let page = if org { Markup::Org } else { Markup::Markdown };
    lines.extend(unmeasured_note(page, snap));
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

    let (page, heading, bold, rule) = if fmt == "org" {
        let rule = "|--------+------------+-----------+-----|";
        (Markup::Org, "*", "*", rule)
    } else {
        (Markup::Markdown, "##", "**", "|---|---|---|---|")
    };
    let title = one_line(&cfg.software);
    let mut lines = match page {
        Markup::Org => vec![
            "#+OPTIONS: author:nil".into(),
            format!("#+TITLE: Citing {title}"),
        ],
        Markup::Markdown => vec![format!("# Citing {title}")],
    };
    let software = page.code(&cfg.software);
    lines.extend([
        String::new(),
        format!(
            "If you use {software} in published research, please cite the base software reference together with any specific methods invoked in your runs."
        ),
        String::new(),
        format!(
            "At runtime, {software} automatically lists the exact references for methods used during execution and can export BibTeX ({}). To suppress runtime citation reminders in batch scripts, pass {} or set {} (or {}).",
            page.code(&cfg.bibtex_filename),
            page.code("--no-cite"),
            page.code(&format!("{}=1", cfg.env_disable)),
            page.code("NO_CITE=1")
        ),
        String::new(),
        format!("{heading} Base Citation"),
        String::new(),
    ]);
    for e in base_show {
        let doi = if e.doi.is_empty() {
            String::new()
        } else {
            format!(" ({})", page.doi(&format!("doi:{}", e.doi), &e.doi))
        };
        lines.extend([
            format!(
                "- {bold}{}{bold}: {}{doi}",
                one_line(&e.label),
                one_line(&e.citation)
            ),
            String::new(),
            page.code_block("bibtex", &e.bibtex),
            String::new(),
        ]);
    }
    if !methods.is_empty() {
        lines.extend([
            format!("{heading} Method-Specific Citations"),
            String::new(),
            "| Method | When Cited | Reference | DOI |".into(),
            rule.into(),
        ]);
        for e in methods {
            let trigger = if e.trigger.is_empty() {
                "Method invoked"
            } else {
                &e.trigger
            };
            let doi = if e.doi.is_empty() {
                "n/a".into()
            } else {
                page.doi(&e.doi, &e.doi)
            };
            lines.push(format!(
                "| {} | {} | {} | {doi} |",
                page.cell(&e.label),
                page.cell(trigger),
                page.cell(&e.citation)
            ));
        }
        let registry: Vec<&str> = cfg.entries.iter().map(|e| e.bibtex.trim_end()).collect();
        lines.extend([
            String::new(),
            format!("{heading} Full BibTeX Registry"),
            String::new(),
            page.code_block("bibtex", &registry.join("\n\n")),
        ]);
    }
    lines.join("\n").trim_end().to_string() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{load_project_config, load_rollup_config};
    use crate::model::{
        AnticsBreakdownRow, CitationEntry, EcosystemNote, GitHubMetrics, PackageMetrics,
        RollupProject, ScholarlyWork, ZenodoRecord,
    };
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn manifest(dir: &tempfile::TempDir, text: &str) -> PathBuf {
        let path = dir.path().join("manifest.toml");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn project(format: &str) -> ProjectConfig {
        let dir = tempfile::tempdir().unwrap();
        let text = format!("[project]\nname = \"Demo\"\n[output]\nformat = \"{format}\"\n");
        load_project_config(&manifest(&dir, &text)).unwrap()
    }

    fn package(info: PackageMetrics) -> BTreeMap<String, PackageMetrics> {
        BTreeMap::from([("demo".to_string(), info)])
    }

    #[track_caller]
    fn assert_lines(page: &str, lines: &[&str]) {
        for line in lines {
            assert!(
                page.lines().any(|l| l == *line),
                "no line {line:?} in\n{page}"
            );
        }
    }

    #[test]
    fn registry_values_stay_in_their_cells() {
        let stats = StatsSnapshot {
            crates: package(PackageMetrics {
                url: "javascript:alert(1)".into(),
                latest_version: "1|0` = \n* x".into(),
                ..Default::default()
            }),
            conda_forge: package(PackageMetrics {
                platforms: vec!["linux_64".into(), "<b>|x".into()],
                ..Default::default()
            }),
            ecosystems: vec![EcosystemNote {
                channel: "R | *Bioc*".into(),
                downloads_label: "n/a".into(),
                notes: "by\nus | *all*".into(),
                ..Default::default()
            }],
            scholarly: ScholarlyMetrics {
                works: vec![ScholarlyWork {
                    doi: "10.1000/a_b(1)<c>]]".into(),
                    label: "Paper | *2026*".into(),
                    kind: "paper".into(),
                    ..Default::default()
                }],
                zenodo: vec![ZenodoRecord {
                    doi: "10.5281/zenodo.1".into(),
                    label: "Archive".into(),
                    note: "(all | any)".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };

        assert_lines(
            &render_project_page(&project("org"), &stats),
            &[
                "| crates.io | =demo= | ~1%7C0%60 = * x~ | 0 | 0 (90d), 0 versions |",
                "| [[https://anaconda.org/conda-forge/demo][conda-forge]] | =demo= |  | 0 | 0 versions (=linux_64, <b>%7Cx=) |",
                r"| R \vert{} *Bioc* |  |  | n/a | by us \vert{} *all* |",
                r"| Paper \vert{} *2026* | [[https://doi.org/10.1000/a_b%281%29%3Cc%3E%5D%5D][=doi:10.1000/a_b(1)<c>%5D%5D=]] | 0 (Crossref) / 0 (OpenAlex) | paper |",
                r"| Archive | [[https://doi.org/10.5281/zenodo.1][doi:10.5281/zenodo.1]] | 0 unique downloads | 0 unique views (all \vert{} any) |",
            ],
        );
        for format in ["myst", "hugo", "mkdocs"] {
            assert_lines(
                &render_project_page(&project(format), &stats),
                &[
                    "| crates.io | `demo` | `1%7C0%60 = * x` | 0 | 0 (90d), 0 versions |",
                    r"| [conda-forge](https://anaconda.org/conda-forge/demo) | `demo` |  | 0 | 0 versions (linux\_64, &lt;b&gt;\|x) |",
                    r"| R \| *Bioc* |  |  | n/a | by us \| *all* |",
                    r"| Paper \| *2026* | [doi:10.1000/a\_b(1)&lt;c&gt;\]\]](https://doi.org/10.1000/a_b%281%29%3Cc%3E%5D%5D) | 0 (Crossref) / 0 (OpenAlex) | paper |",
                    r"| Archive | [doi:10.5281/zenodo.1](https://doi.org/10.5281/zenodo.1) | 0 unique downloads | 0 unique views (all \| any) |",
                ],
            );
        }
    }

    #[test]
    fn a_figure_that_was_not_measured_is_not_shown_as_zero() {
        let page = |format: &str, sustainability: SustainabilityMetrics, commits: u64| {
            let stats = StatsSnapshot {
                codebase: Some(CodebaseMetrics::default()),
                git_health: Some(GitHealthMetrics {
                    total_commits: commits,
                    author_count: 3,
                    latest_tag: "v1.0.0".into(),
                    tag_count: 4,
                    workflow_count: 2,
                    ..Default::default()
                }),
                sustainability: Some(sustainability),
                ..Default::default()
            };
            render_project_page(&project(format), &stats)
        };
        let nothing = SustainabilityMetrics {
            openssf_score: -1.0,
            libyears: -1.0,
            total_deps: 11,
            status: CollectorStatus::Error,
            ..Default::default()
        };
        let kept = SustainabilityMetrics {
            bus_factor: 1,
            new_contributors_365d: 2,
            libyears: 0.34,
            outdated_deps: 1,
            total_deps: 11,
            status: CollectorStatus::Cached,
            fetched_at: "2026-12-08T06:00:00Z".into(),
            ..Default::default()
        };
        for (format, health, whole_health) in [
            (
                "org",
                "Repository health: *2* CI workflow(s).",
                "Repository health: *120* commits (0 in the last 90d, 0 in 365d), *3* authors, *4* tags (latest =v1.0.0=), *2* CI workflow(s).",
            ),
            (
                "myst",
                "Repository health: **2** CI workflow(s).",
                "Repository health: **120** commits (0 in 90d, 0 in 365d), **3** authors, **4** tags (latest `v1.0.0`), **2** CI workflow(s).",
            ),
        ] {
            assert_lines(
                &page(format, nothing.clone(), 0),
                &[
                    health,
                    "| CHAOSS Bus Factor (50% commit share) | n/a | Local git log |",
                    "| New Contributors (90d / 365d) | n/a | Local git log |",
                    "| Dependency Freshness (Libyears) | n/a | Cargo.lock + crates.io index |",
                ],
            );
            assert_lines(
                &page(format, kept.clone(), 120),
                &[
                    whole_health,
                    "| CHAOSS Bus Factor (50% commit share) | 1 | Local git log |",
                    "| New Contributors (90d / 365d) | 0 / 2 | Local git log |",
                    "| Dependency Freshness (Libyears) | 0.34 libyears (1/11 outdated) (as of 2026-12-08) | Cargo.lock + crates.io index |",
                ],
            );
        }
    }

    #[test]
    fn a_value_does_not_leave_its_block() {
        let raw = "\n#+end_export\n.. raw:: html\n\n   <b>";
        let mut cfg = project("org");
        cfg.output.privacy_note = format!("None.{raw}");
        cfg.output.svg_doc_path = format!("chart.svg{raw}");
        let stats = StatsSnapshot {
            github: Some(GitHubMetrics {
                latest_tag: format!("v1|{raw}"),
                ..Default::default()
            }),
            ..Default::default()
        };
        for sphinx_design in [false, true] {
            cfg.output.sphinx_design = sphinx_design;
            let page = render_project_page(&cfg, &stats);
            assert_lines(
                &page,
                &[
                    "   **Privacy guarantee**: None. #+end_export .. raw:: html <b>",
                    ".. figure:: chart.svg #+end_export .. raw:: html <b>",
                ],
            );
            assert!(page.contains(r" 0 releases (v1\| #+end\_export .. raw\:\: html \<b\>)"));
            assert_eq!(page.matches("\n#+end_export").count(), 1, "{page}");
        }

        cfg.output.format = "myst".into();
        cfg.output.privacy_note = "None.\n:::\n<b>".into();
        cfg.output.svg_doc_path = "chart.svg\n```\n<b>".into();
        assert_lines(
            &render_project_page(&cfg, &stats),
            &[
                "**Privacy guarantee**: None. ::: <b>",
                "```{figure} chart.svg ``` <b>",
            ],
        );

        cfg.output.format = "hugo".into();
        cfg.output.title = "A \"b\"\n---\u{301}".into();
        let page = render_project_page(&cfg, &stats);
        assert!(
            page.starts_with("---\ntitle: \"A \\\"b\\\"\\n---\u{301}\"\ndate: "),
            "{page}"
        );
        assert_lines(
            &page,
            &["![Demo cumulative downloads](chart.svg%20%60%60%60%20%3Cb%3E)"],
        );
        cfg.output.svg_doc_path = "javascript:alert(1)".into();
        assert!(!render_project_page(&cfg, &stats).contains("!["));
    }

    #[test]
    fn traffic_numbers_carry_no_markup() {
        let antics = AnticsMetrics {
            embed: true,
            domain: "docs`|=".into(),
            period: "30d|[[x]]".into(),
            pageviews: 3,
            dashboard_url: "javascript:alert(1)".into(),
            widget_url: "https://antics.example.org/d/t/widget?a=1&b=\"><script>".into(),
            top_pages: vec![AnticsBreakdownRow {
                label: "/a|b = \n@@html:<script>@@".into(),
                visitors: 1,
                pageviews: 2,
            }],
            ..Default::default()
        };
        let frame = r#"<iframe src="https://antics.example.org/d/t/widget?a=1&amp;b=%22%3E%3Cscript%3E" title="Antics public traffic widget" width="320" height="140" style="border:0" loading="lazy" referrerpolicy="no-referrer" sandbox="allow-forms allow-same-origin"></iframe>"#;
        let org = render_antics_org(&project("org"), &antics);
        assert_lines(
            &org,
            &[
                "| Metric (=30d%7C[[x]]= snapshot) | Count |",
                "| ~/a%7Cb = @@html:<script>@@~ | 1 | 2 |",
                frame,
            ],
        );
        assert!(org.contains("Documentation pages on ~docs%60%7C=~ use"));
        let md = render_antics_md(&project("myst"), &antics);
        assert_lines(
            &md,
            &[
                r"| Metric (30d\|\[\[x\]\] snapshot) | Count |",
                "| `/a%7Cb = @@html:<script>@@` | 1 | 2 |",
                frame,
            ],
        );
        assert!(md.contains("Documentation pages on `docs%60%7C=` use"));

        let antics = AnticsMetrics {
            widget_url: "javascript:alert(1)".into(),
            ..antics
        };
        for page in [
            org,
            md,
            render_antics_org(&project("org"), &antics),
            render_antics_md(&project("myst"), &antics),
        ] {
            assert!(!page.contains("javascript:"), "{page}");
        }
        assert_eq!(widget_lines(&antics), None);
    }

    #[test]
    fn a_portfolio_page_links_to_web_pages_only() {
        let dir = tempfile::tempdir().unwrap();
        let text = "[rollup]\n[[projects]]\nname = \"Demo\"\nstats_json_url = \"stats.json\"\n";
        let mut cfg = load_rollup_config(&manifest(&dir, text)).unwrap();
        let row = RollupProject {
            name: "Demo\n* x".into(),
            docs_url: "javascript:alert(1)".into(),
            repo_url: "https://example.org/a b".into(),
            ..Default::default()
        };
        let rollup = PortfolioRollup {
            projects: vec![
                RollupProject {
                    note: "All\nof *it*".into(),
                    role: "creator".into(),
                    status: CollectorStatus::Cached,
                    updated_utc: "2026-[[x]]".into(),
                    total_code: 5,
                    primary_language: "C_[x](y)".into(),
                    ..row.clone()
                },
                RollupProject {
                    status: CollectorStatus::Error,
                    ..row
                },
            ],
            ..Default::default()
        };

        cfg.format = "org".into();
        let page = render_rollup_page(&cfg, &rollup);
        assert_lines(
            &page,
            &[
                "** Demo * x",
                "*Creator* — All of *it*",
                "0 downloads / 0 citations / 0 GitHub stars / 5 SLOC (=C_[x](y)=)",
                "Figures kept from the report of =2026-[[x]]= UTC.",
                "[[https://example.org/a%20b][Repository]]",
                "- Demo * x / [[https://example.org/a%20b][Repository]]",
            ],
        );
        cfg.format = "myst".into();
        assert_lines(
            &render_rollup_page(&cfg, &rollup),
            &[
                "### Demo * x",
                "**Creator** — All of *it*",
                r"0 downloads / 0 citations / 0 GitHub stars / 5 SLOC (C\_\[x\](y))",
                r"Figures kept from the report of 2026-\[\[x\]\] UTC.",
                "[Repository](https://example.org/a%20b)",
                "- Demo * x / [Repository](https://example.org/a%20b)",
            ],
        );
    }

    #[test]
    fn citations_stay_in_their_cells_and_blocks() {
        let entry = CitationEntry {
            label: "Demo | 1".into(),
            citation: "A | B,\n*J. X*".into(),
            doi: "10.1000/a_b".into(),
            bibtex: "@misc{a,\n* b\n```\n}\n".into(),
            ..Default::default()
        };
        let manifest = CitationManifest {
            software: "Demo".into(),
            env_disable: "DEMO_NO_CITE".into(),
            bibtex_filename: "demo_citations.bib".into(),
            entries: vec![
                CitationEntry {
                    always: true,
                    ..entry.clone()
                },
                entry,
            ],
            ..Default::default()
        };

        let org = render_citing_page(&manifest, "org");
        let link = r"[[https://doi.org/10.1000/a_b][10.1000/a\under{}b]]";
        assert_lines(
            &org,
            &[
                "#+TITLE: Citing Demo",
                r"- *Demo | 1*: A | B, *J. X* ([[https://doi.org/10.1000/a_b][doi:10.1000/a\under{}b]])",
                &format!(r"| Demo \vert{{}} 1 | Method invoked | A \vert{{}} B, *J. X* | {link} |"),
            ],
        );
        assert!(org.contains("set ~DEMO_NO_CITE=1~ (or ~NO_CITE=1~)."));
        assert!(org.ends_with(
            "#+begin_src bibtex\n@misc{a,\n,* b\n```\n}\n\n@misc{a,\n,* b\n```\n}\n#+end_src\n"
        ));

        let md = render_citing_page(&manifest, "myst");
        let link = r"[10.1000/a\_b](https://doi.org/10.1000/a_b)";
        assert_lines(
            &md,
            &[
                "# Citing Demo",
                r"- **Demo | 1**: A | B, *J. X* ([doi:10.1000/a\_b](https://doi.org/10.1000/a_b))",
                &format!(r"| Demo \| 1 | Method invoked | A \| B, *J. X* | {link} |"),
            ],
        );
        assert!(md.contains("set `DEMO_NO_CITE=1` (or `NO_CITE=1`)."));
        assert!(md.ends_with("````bibtex\n@misc{a,\n* b\n```\n}\n\n@misc{a,\n* b\n```\n}\n````\n"));
    }
}
