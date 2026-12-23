"""Native docs renderers: Sphinx Org-mode, MyST Markdown, Hugo Markdown, and Citing pages."""

from __future__ import annotations

from typing import Any

from meerkat.config import CitationsConfig, ContributionsConfig, ProjectConfig, RollupConfig
from meerkat.contributions import table_row
from meerkat.coverage import NO_ANSWER, day, shown, snapshot_gaps
from meerkat.markup import Markup, html, link_target, one_line, rst_code, rst_text, yaml_string
from meerkat.svg import has_figures, kept_note


def _notes(row: dict[str, Any], notes: str) -> str:
    return NO_ANSWER if row.get("status") == "error" else notes


def _community(gh: dict[str, Any], bar: str = "|") -> str:
    """Stars and forks of the project for the summary. ``bar`` separates the two."""
    stars, forks = (int(gh.get(key, 0)) for key in ("stars", "forks"))
    return shown(gh, f"{stars:,} stars {bar} {forks:,} forks")


def _gap_note(page: Markup, cfg: ProjectConfig, stats: dict[str, Any]) -> list[str]:
    """What the totals of a page lack, when a source did not answer."""
    polled = cfg.antics is not None and bool(cfg.antics.share_token)
    found = snapshot_gaps(stats, antics_polled=polled).found
    if not found:
        return []
    kept = [f"{page.text(source)} ({page.text(since)})" for source, since in found if since]
    never = [page.text(source) for source, since in found if not since]
    note = f"Not every source answered on {page.text(day(stats['updated_utc']))} UTC."
    if kept:
        note += f" Kept from an earlier run: {', '.join(kept)}."
    if never:
        note += f" Without complete figures so far, so the totals are too low: {', '.join(never)}."
    return [note, ""]


def _channel_rows(stats: dict[str, Any], page: Markup) -> list[dict[str, str]]:
    rows: list[dict[str, str]] = []
    for name, info in stats.get("crates", {}).items():
        rows.append(
            {
                "channel": "crates.io",
                "url": info.get("url", f"https://crates.io/crates/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": shown(info, f"{int(info.get('downloads', 0)):,}"),
                "notes": _notes(info, f"{int(info.get('recent_downloads', 0)):,} (90d), {int(info.get('versions', 0))} versions"),
            }
        )
    for name, info in stats.get("pypi", {}).items():
        rows.append(
            {
                "channel": "PyPI",
                "url": info.get("url", f"https://pypi.org/project/{name}/"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": shown(info, f"{int(info.get('downloads', 0)):,}"),
                "notes": _notes(info, f"{int(info.get('last_month', 0)):,} (30d), {int(info.get('releases', 0))} releases"),
            }
        )
    for name, info in stats.get("conda_forge", {}).items():
        plats = ", ".join(info.get("platforms", [])[:4])
        note = f"{int(info.get('versions', 0))} versions"
        if plats:
            note = f"{note} ({page.text(plats)})"
        rows.append(
            {
                "channel": "conda-forge",
                "url": info.get("url", f"https://anaconda.org/conda-forge/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": shown(info, f"{int(info.get('downloads', 0)):,}"),
                "notes": _notes(info, note),
            }
        )
    for name, info in stats.get("npm", {}).items():
        rows.append(
            {
                "channel": "npm",
                "url": info.get("url", f"https://www.npmjs.com/package/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": shown(info, f"{int(info.get('last_month', 0)):,} (30d)"),
                "notes": _notes(info, "npm registry"),
            }
        )
    for name, info in stats.get("cran", {}).items():
        rows.append(
            {
                "channel": "CRAN",
                "url": info.get("url", f"https://cran.r-project.org/package={name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": shown(info, f"{int(info.get('last_month', 0)):,} (30d)"),
                "notes": _notes(info, "CRAN logs"),
            }
        )
    gh = stats.get("github", {})
    if gh:
        rows.append(
            {
                "channel": "GitHub Releases",
                "url": f"{gh.get('url', '')}/releases",
                "artifact": "Release assets & installers",
                "latest": str(gh.get("latest_tag", "n/a")),
                "downloads": shown(gh, f"{int(gh.get('release_downloads', 0)):,}"),
                "notes": _notes(gh, f"{int(gh.get('release_count', 0))} tagged releases"),
            }
        )
    for eco in stats.get("ecosystems", []):
        rows.append(
            {
                "channel": eco.get("channel", ""),
                "url": eco.get("url", ""),
                "artifact": eco.get("artifact", ""),
                "latest": eco.get("latest", "n/a"),
                "downloads": eco.get("downloads_label", "n/a"),
                "notes": eco.get("notes", ""),
            }
        )
    return rows


def _channel_line(row: dict[str, str], page: Markup) -> str:
    channel = page.link(row["channel"], row["url"]) or page.cell(row["channel"])
    return (
        f"| {channel} | {page.code(row['artifact'])} | {page.code(row['latest'])} | "
        f"{page.cell(row['downloads'])} | {page.cell(row['notes'])} |"
    )


def _scholarly_lines(scholarly: dict[str, Any], page: Markup) -> list[str]:
    """Table rows of the publications and archives."""
    lines: list[str] = []
    for w in scholarly.get("works", []):
        counts = (
            f"{int(w['crossref_citations']):,} (Crossref) / "
            f"{int(w['openalex_citations']):,} (OpenAlex)"
        )
        lines.append(
            f"| {page.cell(w['label'])} | {page.doi('doi:' + w['doi'], w['doi'])} | "
            f"{shown(w, counts)} | "
            f"{page.cell(w.get('kind', 'paper'))} |"
        )
    for z in scholarly.get("zenodo", []):
        views = str(z.get("note", ""))
        if z.get("status") != "error":
            views = f"{int(z['unique_views']):,} unique views {views}"
        downloads = shown(z, f"{int(z['unique_downloads']):,} unique downloads")
        lines.append(
            f"| {page.cell(z['label'])} | {page.doi('doi:' + z['doi'], z['doi'])} | "
            f"{downloads} | {page.cell(views)} |"
        )
    return lines


def _channel_summary_label(stats: dict[str, Any]) -> str:
    parts: list[str] = []
    if stats.get("crates"):
        parts.append("crates.io")
    if stats.get("pypi"):
        parts.append("PyPI")
    if stats.get("conda_forge"):
        parts.append("conda-forge")
    if stats.get("npm"):
        parts.append("npm")
    if stats.get("cran"):
        parts.append("CRAN")
    if stats.get("github"):
        parts.append("GitHub")
    if stats.get("scholarly", {}).get("zenodo"):
        parts.append("Zenodo")
    return " + ".join(parts) if parts else "Public registries"


def _widget_lines(antics: dict[str, Any]) -> list[str]:
    """The live widget of the dashboard, when the manifest embeds one.

    It is a page without scripts, whose password form keeps an unlock cookie. The frame allows no
    more than that.
    """
    target = link_target(antics.get("widget_url", "")) if antics.get("embed") else None
    if target is None:
        return []
    return [
        "<details>",
        "<summary>Show live Antics zero-JS traffic widget</summary>",
        f'<iframe src="{html(target)}" title="Antics public traffic widget" '
        'width="320" height="140" style="border:0" loading="lazy" '
        'referrerpolicy="no-referrer" sandbox="allow-forms allow-same-origin"></iframe>',
        "</details>",
    ]


def _render_antics(cfg: ProjectConfig, antics: dict[str, Any], page: Markup) -> str:
    org = page is Markup.ORG
    domain = antics.get("domain") or cfg.docs_url.replace("https://", "").replace("http://", "")
    vdays = int(antics.get("visitor_days", 0))
    pviews = int(antics.get("pageviews", 0))
    period = page.text(antics.get("period", "30d"))
    if antics.get("status") == "cached":
        period = f"{period}, as of {page.text(day(antics.get('fetched_at')))}"

    intro = (
        f"Documentation pages on {page.code(domain)} use cookieless, privacy-respecting "
        f"{page.link('Antics', 'https://antics.turtletech.us/')} analytics"
    )
    lines = ["* Documentation Traffic" if org else "## Documentation Traffic", ""]
    if dashboard := page.link("Antics public dashboard", antics.get("dashboard_url", "")):
        lines.append(f"{intro}. View the live read-only public dashboard: {dashboard}.")
    else:
        lines.append(f"{intro} (aggregate counts only; no cookies).")

    if vdays > 0 or pviews > 0:
        lines.extend(
            [
                "",
                f"| Metric ({period} snapshot) | Count |",
                "|---+---|" if org else "|---|---:|",
                f"| Visitor-days | {vdays:,} |",
                f"| Pageviews | {pviews:,} |",
            ]
        )

    top_pages = antics.get("top_pages", [])
    if top_pages:
        lines.extend(
            [
                "",
                "| Top Documentation Pages | Visitor-days | Pageviews |",
                "|---+---+---|" if org else "|---|---:|---:|",
            ]
        )
        for row in top_pages:
            lines.append(
                f"| {page.code(row['label'])} | {int(row['visitors']):,} | {int(row['pageviews']):,} |"
            )

    if widget := _widget_lines(antics):
        if org:
            widget = ["#+begin_export html", *widget, "#+end_export"]
        lines.extend(["", *widget])

    return "\n".join(lines)


def _render_project_org(cfg: ProjectConfig, stats: dict[str, Any]) -> str:
    page = Markup.ORG
    out = cfg.output
    tot = stats["totals"]
    gh = stats.get("github", {})
    sch = stats.get("scholarly", {})
    antics = stats.get("antics", {})
    updated = stats["updated_utc"][:10]
    period = rst_text(antics.get("period", "30d"))
    latest_tag = rst_text(str(gh.get("latest_tag", "n/a")))
    channels = _channel_rows(stats, page)
    channel_label = _channel_summary_label(stats)

    privacy = one_line(out.privacy_note) or (
        f"{rst_code(cfg.name)} binaries and libraries contain **zero** runtime telemetry "
        "and never phone home. All figures below come exclusively from public "
        "package registries, GitHub Releases, open bibliographic indexes, and "
        "cookieless Antics documentation aggregates."
    )

    lines: list[str] = ["#+OPTIONS: author:nil", f"#+TITLE: {one_line(out.title)}"]
    if out.author:
        lines.append(f"#+AUTHOR: {one_line(out.author)}")
    lines.append("")
    json_link = page.link("stats.json", out.stats_json_url) or page.code("stats.json")
    lines.extend(
        [
            f"Public, aggregate adoption and distribution metrics for {page.code(cfg.name)} are refreshed automatically each week from public registry and scholarly APIs.",
            f"Machine-readable snapshot (including longitudinal history): {json_link}.",
            "",
            "#+begin_export rst",
            ".. note::",
            "",
            f"   **Privacy guarantee**: {privacy}",
            "",
        ]
    )

    if out.sphinx_design:
        lines.extend(
            [
                ".. grid:: 1 2 4 4",
                "   :gutter: 2",
                "",
                "   .. grid-item-card:: Total Downloads",
                "      :text-align: center",
                "",
                f"      **{int(tot['all_downloads']):,}**",
                "",
                f"      {channel_label}",
                "",
            ]
        )

        if gh:
            lines.extend(
                [
                    "   .. grid-item-card:: GitHub Community",
                    "      :text-align: center",
                    "",
                    f"      **{_community(gh)}**",
                    "",
                    f"      {int(gh.get('release_count', 0))} releases ({latest_tag})",
                    "",
                ]
            )

        lines.extend(
            [
                "   .. grid-item-card:: Scholarly Citations",
                "      :text-align: center",
                "",
                f"      **{int(tot.get('citations', 0)):,}**",
                "",
                f"      {len([w for w in sch.get('works', []) if w.get('own', True)])} tracked DOI(s)",
                "",
            ]
        )

        if antics and (int(antics.get("pageviews", 0)) > 0 or int(antics.get("visitor_days", 0)) > 0):
            lines.extend(
                [
                    f"   .. grid-item-card:: Docs Traffic ({period})",
                    "      :text-align: center",
                    "",
                    f"      **{int(antics.get('pageviews', 0)):,} views**",
                    "",
                    f"      {int(antics.get('visitor_days', 0)):,} visitor-days (Antics)",
                    "",
                ]
            )
        else:
            lines.extend(
                [
                    "   .. grid-item-card:: Distribution Channels",
                    "      :text-align: center",
                    "",
                    f"      **{len(channels)} channels**",
                    "",
                    f"      {channel_label}",
                    "",
                ]
            )
    else:
        lines.extend(
            [
                ".. list-table:: Adoption Summary",
                "   :header-rows: 1",
                "   :widths: auto",
                "",
                "   * - Metric",
                "     - Value",
                "     - Scope",
                "   * - **Total Downloads**",
                f"     - **{int(tot['all_downloads']):,}**",
                f"     - {channel_label}",
            ]
        )
        if gh:
            lines.extend(
                [
                    "   * - **GitHub Community**",
                    f"     - **{_community(gh)}**",
                    f"     - {int(gh.get('release_count', 0))} releases ({latest_tag})",
                ]
            )
        lines.extend(
            [
                "   * - **Scholarly Citations**",
                f"     - **{int(tot.get('citations', 0)):,}**",
                f"     - {len([w for w in sch.get('works', []) if w.get('own', True)])} tracked DOI(s)",
            ]
        )
        if antics and (int(antics.get("pageviews", 0)) > 0 or int(antics.get("visitor_days", 0)) > 0):
            lines.extend(
                [
                    f"   * - **Docs Traffic ({period})**",
                    f"     - **{int(antics.get('pageviews', 0)):,} views**",
                    f"     - {int(antics.get('visitor_days', 0)):,} visitor-days (Antics)",
                ]
            )
        else:
            lines.extend(
                [
                    "   * - **Distribution Channels**",
                    f"     - **{len(channels)} channels**",
                    f"     - {channel_label}",
                ]
            )
        lines.append("")

    lines.extend(
        [
            f".. figure:: {one_line(out.svg_doc_path)}",
            f"   :alt: Bar chart of {one_line(cfg.name)} cumulative downloads by distribution channel",
            "   :align: center",
            "   :width: 100%",
            "",
            f"   Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions).",
            "#+end_export",
            "",
            "* Package Registries & Releases",
            "",
            *_gap_note(page, cfg, stats),
            "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |",
            "|---------+--------------------+--------+-----------------+----------------|",
        ]
    )

    lines.extend(_channel_line(row, page) for row in channels)

    if sch.get("works") or sch.get("zenodo"):
        lines.extend(
            [
                "",
                "* Scholarly Impact & Reproducibility Archives",
                "",
                "| Source | Identifier | Citations / Downloads | Views / Notes |",
                "|--------+------------+-----------------------+---------------|",
                *_scholarly_lines(sch, page),
            ]
        )

    if antics:
        lines.extend(["", _render_antics(cfg, antics, page)])

    lines.extend(
        [
            "",
            "* Updating These Statistics",
            "",
            f"This page and {page.code(out.json_path.as_posix())} are regenerated automatically each week by {page.code(out.workflow_path)} using =TurtleTech-ehf/meerkat=.",
            f"Last updated: *{stats['updated_utc']}*.",
            "",
        ]
    )
    return "\n".join(lines)


def _render_project_myst(cfg: ProjectConfig, stats: dict[str, Any]) -> str:
    page = Markup.MARKDOWN
    out = cfg.output
    tot = stats["totals"]
    gh = stats.get("github", {})
    sch = stats.get("scholarly", {})
    antics = stats.get("antics", {})
    updated = stats["updated_utc"][:10]
    period = page.text(antics.get("period", "30d"))
    latest_tag = page.text(str(gh.get("latest_tag", "n/a")))
    channels = _channel_rows(stats, page)
    channel_label = _channel_summary_label(stats)

    privacy = one_line(out.privacy_note) or (
        f"{page.code(cfg.name)} binaries and libraries contain **zero** runtime telemetry "
        "and never phone home. All figures below come exclusively from public "
        "package registries, GitHub Releases, open bibliographic indexes, and "
        "cookieless Antics documentation aggregates."
    )
    json_link = page.link("stats.json", out.stats_json_url) or page.code("stats.json")

    lines: list[str] = []
    if out.format == "hugo":
        lines.extend(
            [
                "---",
                f"title: {yaml_string(out.title)}",
                f"date: {yaml_string(stats['updated_utc'])}",
                "---",
                "",
            ]
        )
    else:
        lines.extend([f"# {one_line(out.title)}", ""])

    lines.extend(
        [
            f"Public, aggregate adoption and distribution metrics for {page.code(cfg.name)}, refreshed "
            f"automatically each week from public registry and scholarly APIs. "
            f"Machine-readable snapshot (including longitudinal history): {json_link}.",
            "",
        ]
    )

    if out.format == "myst":
        lines.extend(
            [
                ":::{note}",
                f"**Privacy guarantee**: {privacy}",
                ":::",
                "",
            ]
        )
        if out.sphinx_design:
            lines.extend(
                [
                    "::::{grid} 1 2 4 4",
                    ":gutter: 2",
                    "",
                    ":::{grid-item-card} Total Downloads",
                    ":text-align: center",
                    f"**{int(tot['all_downloads']):,}**",
                    "",
                    channel_label,
                    ":::",
                    "",
                ]
            )
            if gh:
                lines.extend(
                    [
                        ":::{grid-item-card} GitHub Community",
                        ":text-align: center",
                        f"**{_community(gh)}**",
                        "",
                        f"{int(gh.get('release_count', 0))} releases ({latest_tag})",
                        ":::",
                        "",
                    ]
                )
            lines.extend(
                [
                    ":::{grid-item-card} Scholarly Citations",
                    ":text-align: center",
                    f"**{int(tot.get('citations', 0)):,}**",
                    "",
                    f"{len([w for w in sch.get('works', []) if w.get('own', True)])} tracked DOI(s)",
                    ":::",
                    "",
                ]
            )
            if antics and (int(antics.get("pageviews", 0)) > 0 or int(antics.get("visitor_days", 0)) > 0):
                lines.extend(
                    [
                        f":::{{grid-item-card}} Docs Traffic ({period})",
                        ":text-align: center",
                        f"**{int(antics.get('pageviews', 0)):,} views**",
                        "",
                        f"{int(antics.get('visitor_days', 0)):,} visitor-days (Antics)",
                        ":::",
                        "",
                    ]
                )
            else:
                lines.extend(
                    [
                        ":::{grid-item-card} Distribution Channels",
                        ":text-align: center",
                        f"**{len(channels)} channels**",
                        "",
                        channel_label,
                        ":::",
                        "",
                    ]
                )
            lines.extend(["::::", ""])
        else:
            lines.extend(
                [
                    "| Metric | Value | Scope |",
                    "| --- | --- | --- |",
                    f"| **Total Downloads** | **{int(tot['all_downloads']):,}** | {channel_label} |",
                ]
            )
            if gh:
                community = _community(gh, "\\|")
                lines.append(
                    f"| **GitHub Community** | **{community}** | "
                    f"{int(gh.get('release_count', 0))} releases ({latest_tag}) |"
                )
            lines.append(
                f"| **Scholarly Citations** | **{int(tot.get('citations', 0)):,}** | "
                f"{len([w for w in sch.get('works', []) if w.get('own', True)])} tracked DOI(s) |"
            )
            if antics and (int(antics.get("pageviews", 0)) > 0 or int(antics.get("visitor_days", 0)) > 0):
                lines.append(
                    f"| **Docs Traffic ({period})** | "
                    f"**{int(antics.get('pageviews', 0)):,} views** | "
                    f"{int(antics.get('visitor_days', 0)):,} visitor-days (Antics) |"
                )
            else:
                lines.append(
                    f"| **Distribution Channels** | **{len(channels)} channels** | {channel_label} |"
                )
            lines.append("")
        lines.extend(
            [
                f"```{{figure}} {one_line(out.svg_doc_path)}",
                f":alt: Bar chart of {one_line(cfg.name)} cumulative downloads by distribution channel",
                ":align: center",
                ":width: 100%",
                "",
                f"Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions).",
                "```",
                "",
            ]
        )
    else:
        lines.extend([f"> **Privacy guarantee**: {privacy}", ""])
        if chart := page.link(f"{cfg.name} cumulative downloads", out.svg_doc_path):
            lines.extend([f"!{chart}", ""])

    lines.extend(
        [
            "## Package Registries & Releases",
            "",
            *_gap_note(page, cfg, stats),
            "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |",
            "|---|---|---|---:|---|",
        ]
    )
    lines.extend(_channel_line(row, page) for row in channels)

    if sch.get("works") or sch.get("zenodo"):
        lines.extend(
            [
                "",
                "## Scholarly Impact & Reproducibility Archives",
                "",
                "| Source | Identifier | Citations / Downloads | Views / Notes |",
                "|---|---|---|---|",
                *_scholarly_lines(sch, page),
            ]
        )

    if antics:
        lines.extend(["", _render_antics(cfg, antics, page)])

    lines.extend(
        [
            "",
            "## Updating These Statistics",
            "",
            f"This page and {page.code(out.json_path.as_posix())} are regenerated automatically "
            f"each week by {page.code(out.workflow_path)} using `TurtleTech-ehf/meerkat`. "
            f"Last updated: **{stats['updated_utc']}**.",
            "",
        ]
    )
    return "\n".join(lines)


def render_project_page(cfg: ProjectConfig, stats: dict[str, Any]) -> str:
    if cfg.output.format == "org":
        return _render_project_org(cfg, stats)
    return _render_project_myst(cfg, stats)


def render_rollup_page(cfg: RollupConfig, rollup: dict[str, Any]) -> str:
    """Rank projects by their last report and list those that never had one apart."""
    tot = rollup["totals"]
    updated = rollup["updated_utc"]
    rows = rollup["projects"]
    ranked = sorted(
        filter(has_figures, rows),
        key=lambda row: (-row["all_downloads"], row["name"].casefold()),
    )
    missing = [row for row in rows if not has_figures(row)]
    reported = sum(1 for row in rows if row["status"] == "ok")
    org = cfg.format == "org"
    page = Markup.ORG if org else Markup.MARKDOWN
    heading, subheading = ("*", "**") if org else ("##", "###")
    bold = "*" if org else "**"

    def links(row: dict[str, Any]) -> str:
        targets = [("Documentation", "docs_url"), ("Repository", "repo_url")]
        if has_figures(row):
            targets.append(("Report (JSON)", "stats_json_url"))
            if row["antics_pageviews"] > 0:
                targets.append(("Antics", "antics_dashboard_url"))
        found = (page.link(label, row.get(key) or "") for label, key in targets)
        return " / ".join(link for link in found if link)

    lines = _page_start(cfg, updated)
    lines.extend([
        f"{reported} of {len(rows)} projects reporting on {updated[:10]} UTC{kept_note(rows)}.",
        "",
    ])
    if ranked:
        if tot["antics_pageviews"] > 0:
            lines.extend([
                f"{tot['antics_pageviews']:,} documentation views and "
                f"{tot['antics_visitor_days']:,} visitor-days in 30 days across reporting sites.",
                "",
            ])
        dois = tot["unique_doi_count"]
        doi_part = f" across {dois:,} distinct DOIs" if dois else ""
        lines.extend([
            f"{bold}{tot['all_downloads']:,} downloads{bold}, {tot['stars']:,} GitHub stars "
            f"and {tot['citations']:,} citations{doi_part}.",
            "",
            "Projects can share a paper. The portfolio counts the highest reported citation "
            "count for each DOI once. Downloads can include repeat installations.",
            "",
            f"{heading} Projects by downloads",
            "",
        ])
        for row in ranked:
            traffic = row["antics_pageviews"]
            counts = (
                f"{row['all_downloads']:,} downloads / {row['citations']:,} citations / "
                f"{row['stars']:,} GitHub stars"
            )
            if traffic > 0:
                counts += f" / {traffic:,} documentation views in 30 days"
            lines.extend([f"{subheading} {one_line(row['name'])}", ""])
            role = str(row.get("role", "")).strip()
            if role:
                role_disp = role[0].upper() + role[1:]
                area = str(row.get("area", "")).strip()
                if area:
                    role_disp = f"{role_disp} ({area})"
                meta_bits = [f"{bold}{one_line(role_disp)}{bold}"]
                if row.get("since"):
                    meta_bits.append(f"since {one_line(str(row['since']))}")
                if row.get("note"):
                    meta_bits.append(one_line(str(row["note"])))
                lines.extend([" — ".join(meta_bits), ""])
            lines.extend([counts, ""])
            if row["status"] == "cached":
                date = page.text(row["updated_utc"][:10])
                report = f"the report of {date} UTC" if date else "an earlier report"
                lines.extend([f"Figures kept from {report}.", ""])
            if targets := links(row):
                lines.extend([targets, ""])
    if missing:
        lines.extend([f"{heading} Report unavailable", ""])
        for row in missing:
            targets = links(row)
            lines.append(f"- {one_line(row['name'])}" + (f" / {targets}" if targets else ""))
        lines.append("")

    contribs = rollup.get("contributions") or []
    if contribs:
        ctot = rollup.get("contributions_totals", {})
        cprof = rollup.get("contributor", {})
        lines.extend(_render_contributions_section(contribs, ctot, cprof, updated, page))
    return "\n".join(lines)


def _page_start(cfg: RollupConfig | ContributionsConfig, updated: str) -> list[str]:
    """The title of a page in the format of its site, and the description below it."""
    if cfg.format == "org":
        lines = ["#+OPTIONS: author:nil", f"#+TITLE: {one_line(cfg.title)}", ""]
    elif cfg.format == "hugo":
        lines = [
            "---",
            f"title: {yaml_string(cfg.title)}",
            f"date: {yaml_string(updated)}",
            f"description: {yaml_string(cfg.description or cfg.title)}",
            "---",
            "",
        ]
    else:
        lines = [f"# {one_line(cfg.title)}", ""]
    if cfg.description:
        lines.extend([cfg.description, ""])
    return lines


def _render_contributions_section(
    contribs: list[dict[str, Any]],
    ctot: dict[str, Any],
    cprof: dict[str, Any],
    updated: str,
    page: Markup,
) -> list[str]:
    org = page is Markup.ORG
    heading, bold = ("*", "*") if org else ("##", "**")
    handle = page.code(f"@{cprof.get('handle', '')}")
    lines = [
        f"{heading} Contributions to Other Projects",
        "",
        f"Verified public GitHub contributions by {handle} as of {updated[:10]} UTC: "
        f"{bold}{int(ctot.get('merged_prs', 0)):,} merged PRs{bold} authored and "
        f"{bold}{int(ctot.get('reviewed_prs', 0)):,} peer reviews{bold} of other contributors' PRs "
        f"across {sum(c.get('status') != 'error' for c in contribs)} upstream projects. Upstream repository stars and package downloads "
        "reflect upstream project reach and are kept strictly separate from owned-project totals above.",
        "",
    ]
    if org:
        lines.extend(
            [
                "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
                "|---------+------+------------+------------------+---------------+---------------|",
            ]
        )
    else:
        lines.extend(
            [
                "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
                "|---|---|---:|---:|---:|---|",
            ]
        )
    for c in contribs:
        if c.get("status") == "error":
            continue
        reach_bits: list[str] = []
        rank = int(c.get("contributor_rank", 0))
        if rank > 0:
            reach_bits.append(f"#{rank} committer")
        for p in c.get("packages", []):
            if int(p.get("downloads", 0)) > 0:
                reach_bits.append(f"{int(p['downloads']):,} {p['registry']} dl ({p['name']})")
        if not reach_bits and c.get("note"):
            reach_bits.append(str(c["note"]))
        if c.get("status") == "cached":
            reach_bits.append(f"as of {day(c.get('fetched_at'))}")
        lines.append(table_row(page, c, "; ".join(reach_bits)))
    if unmeasured := [page.text(c["name"]) for c in contribs if c.get("status") == "error"]:
        lines.extend(["", f"Without figures so far, and not listed: {', '.join(unmeasured)}."])
    lines.extend(
        [
            "",
            f"Self-reviews are excluded ({page.code('reviewed-by: -author:')}). Package downloads can include repeat installations and CI.",
            "",
        ]
    )
    return lines


def render_contributions_page(cfg: ContributionsConfig, snapshot: dict[str, Any]) -> str:
    """Render a standalone Contributions to Other Projects page."""
    updated = str(snapshot.get("updated_utc", ""))
    lines = _page_start(cfg, updated)
    lines.extend(
        _render_contributions_section(
            snapshot.get("contributions", []),
            snapshot.get("totals", {}),
            snapshot.get("contributor", {}),
            updated,
            Markup.ORG if cfg.format == "org" else Markup.MARKDOWN,
        )
    )
    return "\n".join(lines)


def render_citing_page(cfg: CitationsConfig, fmt: str = "org") -> str:
    """Render a synced 'How to Cite' documentation page from citations.toml."""
    base_entries = [e for e in cfg.entries if e.always] or cfg.entries[:1]
    method_entries = [e for e in cfg.entries if not e.always]
    org = fmt == "org"
    page = Markup.ORG if org else Markup.MARKDOWN
    heading, bold = ("*", "*") if org else ("##", "**")
    title = f"Citing {one_line(cfg.software)}"
    software = page.code(cfg.software)

    lines = ["#+OPTIONS: author:nil", f"#+TITLE: {title}"] if org else [f"# {title}"]
    lines.extend(
        [
            "",
            f"If you use {software} in published research, please cite the base "
            "software reference together with any specific methods invoked in your runs.",
            "",
            f"At runtime, {software} automatically lists the exact references for "
            f"methods used during execution and can export BibTeX ({page.code(cfg.bibtex_filename)}). "
            "To suppress runtime citation reminders in batch scripts, pass "
            f"{page.code('--no-cite')} or set {page.code(f'{cfg.env_disable}=1')} "
            f"(or {page.code('NO_CITE=1')}).",
            "",
            f"{heading} Base Citation",
            "",
        ]
    )
    for e in base_entries:
        doi = f" ({page.doi(f'doi:{e.doi}', e.doi)})" if e.doi else ""
        lines.extend(
            [
                f"- {bold}{one_line(e.label)}{bold}: {one_line(e.citation)}{doi}",
                "",
                page.code_block("bibtex", e.bibtex),
                "",
            ]
        )
    if method_entries:
        lines.extend(
            [
                f"{heading} Method-Specific Citations",
                "",
                "| Method | When Cited | Reference | DOI |",
                "|--------+------------+-----------+-----|" if org else "|---|---|---|---|",
            ]
        )
        for e in method_entries:
            trigger = page.cell(e.trigger or "Method invoked")
            doi = page.doi(e.doi, e.doi) if e.doi else "n/a"
            lines.append(f"| {page.cell(e.label)} | {trigger} | {page.cell(e.citation)} | {doi} |")
        registry = "\n\n".join(e.bibtex.rstrip() for e in cfg.entries)
        lines.extend(
            ["", f"{heading} Full BibTeX Registry", "", page.code_block("bibtex", registry)]
        )
    return "\n".join(lines).rstrip() + "\n"
