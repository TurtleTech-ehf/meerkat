"""Native docs renderers: Sphinx Org-mode, MyST Markdown, Hugo Markdown, and Citing pages."""

from __future__ import annotations

from typing import Any

from meerkat.config import CitationsConfig, ContributionsConfig, ProjectConfig, RollupConfig
from meerkat.contributions import display_role
from meerkat.svg import has_figures, kept_note


def _channel_rows(stats: dict[str, Any]) -> list[dict[str, str]]:
    rows: list[dict[str, str]] = []
    for name, info in stats.get("crates", {}).items():
        rows.append(
            {
                "channel": "crates.io",
                "url": info.get("url", f"https://crates.io/crates/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": f"{int(info.get('downloads', 0)):,}",
                "notes": f"{int(info.get('recent_downloads', 0)):,} (90d), {int(info.get('versions', 0))} versions",
            }
        )
    for name, info in stats.get("pypi", {}).items():
        rows.append(
            {
                "channel": "PyPI",
                "url": info.get("url", f"https://pypi.org/project/{name}/"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": f"{int(info.get('downloads', 0)):,}",
                "notes": f"{int(info.get('last_month', 0)):,} (30d), {int(info.get('releases', 0))} releases",
            }
        )
    for name, info in stats.get("conda_forge", {}).items():
        plats = ", ".join(info.get("platforms", [])[:4])
        note = f"{int(info.get('versions', 0))} versions"
        if plats:
            note = f"{note} ({plats})"
        rows.append(
            {
                "channel": "conda-forge",
                "url": info.get("url", f"https://anaconda.org/conda-forge/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": f"{int(info.get('downloads', 0)):,}",
                "notes": note,
            }
        )
    for name, info in stats.get("npm", {}).items():
        rows.append(
            {
                "channel": "npm",
                "url": info.get("url", f"https://www.npmjs.com/package/{name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": f"{int(info.get('last_month', 0)):,} (30d)",
                "notes": "npm registry",
            }
        )
    for name, info in stats.get("cran", {}).items():
        rows.append(
            {
                "channel": "CRAN",
                "url": info.get("url", f"https://cran.r-project.org/package={name}"),
                "artifact": name,
                "latest": str(info.get("latest_version", "n/a")),
                "downloads": f"{int(info.get('last_month', 0)):,} (30d)",
                "notes": "CRAN logs",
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
                "downloads": f"{int(gh.get('release_downloads', 0)):,}",
                "notes": f"{int(gh.get('release_count', 0))} tagged releases",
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


def _render_antics_org(cfg: ProjectConfig, antics: dict[str, Any]) -> str:
    domain = antics.get("domain") or cfg.docs_url.replace("https://", "").replace("http://", "")
    dash_url = antics.get("dashboard_url", "")
    period = antics.get("period", "30d")
    vdays = int(antics.get("visitor_days", 0))
    pviews = int(antics.get("pageviews", 0))

    lines = ["* Documentation Traffic", ""]
    if dash_url:
        lines.append(
            f"Documentation pages on ={domain}= use cookieless, privacy-respecting "
            f"[[https://antics.turtletech.us/][Antics]] analytics. "
            f"View the live read-only public dashboard: [[{dash_url}][Antics public dashboard]]."
        )
    else:
        lines.append(
            f"Documentation pages on ={domain}= use cookieless, privacy-respecting "
            "[[https://antics.turtletech.us/][Antics]] analytics (aggregate counts only; no cookies)."
        )

    if vdays > 0 or pviews > 0:
        lines.extend(
            [
                "",
                f"| Metric ({period} snapshot) | Count |",
                "|---+---|",
                f"| Visitor-days | {vdays:,} |",
                f"| Pageviews | {pviews:,} |",
            ]
        )

    top_pages = antics.get("top_pages", [])
    if top_pages:
        lines.extend(["", "| Top Documentation Pages | Visitor-days | Pageviews |", "|---+---+---|"])
        for row in top_pages:
            lines.append(f"| ={row['label']}= | {int(row['visitors']):,} | {int(row['pageviews']):,} |")

    if antics.get("embed") and antics.get("widget_url"):
        widget_url = antics["widget_url"]
        lines.extend(
            [
                "",
                "#+begin_export html",
                "<details>",
                "<summary>Show live Antics zero-JS traffic widget</summary>",
                f'<iframe src="{widget_url}" title="Antics public traffic widget" '
                'width="320" height="140" style="border:0" loading="lazy" '
                'referrerpolicy="no-referrer"></iframe>',
                "</details>",
                "#+end_export",
            ]
        )

    return "\n".join(lines)


def _render_antics_md(cfg: ProjectConfig, antics: dict[str, Any]) -> str:
    domain = antics.get("domain") or cfg.docs_url.replace("https://", "").replace("http://", "")
    dash_url = antics.get("dashboard_url", "")
    period = antics.get("period", "30d")
    vdays = int(antics.get("visitor_days", 0))
    pviews = int(antics.get("pageviews", 0))

    lines = ["## Documentation Traffic", ""]
    if dash_url:
        lines.append(
            f"Documentation pages on `{domain}` use cookieless, privacy-respecting "
            f"[Antics](https://antics.turtletech.us/) analytics. "
            f"View the live read-only public dashboard: [Antics public dashboard]({dash_url})."
        )
    else:
        lines.append(
            f"Documentation pages on `{domain}` use cookieless, privacy-respecting "
            "[Antics](https://antics.turtletech.us/) analytics (aggregate counts only; no cookies)."
        )

    if vdays > 0 or pviews > 0:
        lines.extend(
            [
                "",
                f"| Metric ({period} snapshot) | Count |",
                "|---|---:|",
                f"| Visitor-days | {vdays:,} |",
                f"| Pageviews | {pviews:,} |",
            ]
        )

    top_pages = antics.get("top_pages", [])
    if top_pages:
        lines.extend(["", "| Top Documentation Pages | Visitor-days | Pageviews |", "|---|---:|---:|"])
        for row in top_pages:
            lines.append(f"| `{row['label']}` | {int(row['visitors']):,} | {int(row['pageviews']):,} |")

    if antics.get("embed") and antics.get("widget_url"):
        widget_url = antics["widget_url"]
        lines.extend(
            [
                "",
                "<details>",
                "<summary>Show live Antics zero-JS traffic widget</summary>",
                f'<iframe src="{widget_url}" title="Antics public traffic widget" '
                'width="320" height="140" style="border:0" loading="lazy" '
                'referrerpolicy="no-referrer"></iframe>',
                "</details>",
            ]
        )

    return "\n".join(lines)


def _render_project_org(cfg: ProjectConfig, stats: dict[str, Any]) -> str:
    out = cfg.output
    tot = stats["totals"]
    gh = stats.get("github", {})
    sch = stats.get("scholarly", {})
    antics = stats.get("antics", {})
    updated = stats["updated_utc"][:10]
    channels = _channel_rows(stats)
    channel_label = _channel_summary_label(stats)

    privacy = out.privacy_note or (
        f"``{cfg.name}`` binaries and libraries contain **zero** runtime telemetry "
        "and never phone home. All figures below come exclusively from public "
        "package registries, GitHub Releases, open bibliographic indexes, and "
        "cookieless Antics documentation aggregates."
    )

    lines: list[str] = ["#+OPTIONS: author:nil", f"#+TITLE: {out.title}"]
    if out.author:
        lines.append(f"#+AUTHOR: {out.author}")
    lines.append("")
    json_link = (
        f"[[{out.stats_json_url}][stats.json]]" if out.stats_json_url else "=stats.json="
    )
    lines.extend(
        [
            f"Public, aggregate adoption and distribution metrics for ~{cfg.name}~ are refreshed automatically each week from public registry and scholarly APIs.",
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
                    f"      **{int(gh.get('stars', 0)):,} stars | {int(gh.get('forks', 0)):,} forks**",
                    "",
                    f"      {int(gh.get('release_count', 0))} releases ({gh.get('latest_tag', 'n/a')})",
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
                    f"   .. grid-item-card:: Docs Traffic ({antics.get('period', '30d')})",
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
                    f"     - **{int(gh.get('stars', 0)):,} stars | {int(gh.get('forks', 0)):,} forks**",
                    f"     - {int(gh.get('release_count', 0))} releases ({gh.get('latest_tag', 'n/a')})",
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
                    f"   * - **Docs Traffic ({antics.get('period', '30d')})**",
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
            f".. figure:: {out.svg_doc_path}",
            f"   :alt: Bar chart of {cfg.name} cumulative downloads by distribution channel",
            "   :align: center",
            "   :width: 100%",
            "",
            f"   Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions).",
            "#+end_export",
            "",
            "* Package Registries & Releases",
            "",
            "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |",
            "|---------+--------------------+--------+-----------------+----------------|",
        ]
    )

    for row in channels:
        ch = f"[[{row['url']}][{row['channel']}]]" if row["url"] else row["channel"]
        lines.append(
            f"| {ch} | ={row['artifact']}= | ={row['latest']}= | {row['downloads']} | {row['notes']} |"
        )

    works = sch.get("works", [])
    zenodos = sch.get("zenodo", [])
    if works or zenodos:
        lines.extend(
            [
                "",
                "* Scholarly Impact & Reproducibility Archives",
                "",
                "| Source | Identifier | Citations / Downloads | Views / Notes |",
                "|--------+------------+-----------------------+---------------|",
            ]
        )
        for w in works:
            doi = w["doi"]
            lines.append(
                f"| {w['label']} | [[https://doi.org/{doi}][doi:{doi}]] | "
                f"{int(w['crossref_citations']):,} (Crossref) / {int(w['openalex_citations']):,} (OpenAlex) | "
                f"{w.get('kind', 'paper')} |"
            )
        for z in zenodos:
            doi = z["doi"]
            lines.append(
                f"| {z['label']} | [[https://doi.org/{doi}][doi:{doi}]] | "
                f"{int(z['unique_downloads']):,} unique downloads | "
                f"{int(z['unique_views']):,} unique views {z.get('note', '')} |".replace("  |", " |")
            )

    if antics:
        lines.extend(["", _render_antics_org(cfg, antics)])

    lines.extend(
        [
            "",
            "* Updating These Statistics",
            "",
            f"This page and ={out.json_path.as_posix()}= are regenerated automatically each week by ={out.workflow_path}= using =TurtleTech-ehf/meerkat=.",
            f"Last updated: *{stats['updated_utc']}*.",
            "",
        ]
    )
    return "\n".join(lines)


def _render_project_myst(cfg: ProjectConfig, stats: dict[str, Any]) -> str:
    out = cfg.output
    tot = stats["totals"]
    gh = stats.get("github", {})
    sch = stats.get("scholarly", {})
    antics = stats.get("antics", {})
    updated = stats["updated_utc"][:10]
    channels = _channel_rows(stats)
    channel_label = _channel_summary_label(stats)

    privacy = out.privacy_note or (
        f"`{cfg.name}` binaries and libraries contain **zero** runtime telemetry "
        "and never phone home. All figures below come exclusively from public "
        "package registries, GitHub Releases, open bibliographic indexes, and "
        "cookieless Antics documentation aggregates."
    )
    json_link = f"[stats.json]({out.stats_json_url})" if out.stats_json_url else "`stats.json`"

    lines: list[str] = []
    if out.format == "hugo":
        lines.extend(
            [
                "---",
                f'title: "{out.title}"',
                f'date: "{stats["updated_utc"]}"',
                "---",
                "",
            ]
        )
    else:
        lines.extend([f"# {out.title}", ""])

    lines.extend(
        [
            f"Public, aggregate adoption and distribution metrics for `{cfg.name}`, refreshed "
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
                        f"**{int(gh.get('stars', 0)):,} stars | {int(gh.get('forks', 0)):,} forks**",
                        "",
                        f"{int(gh.get('release_count', 0))} releases ({gh.get('latest_tag', 'n/a')})",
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
                        f":::{{grid-item-card}} Docs Traffic ({antics.get('period', '30d')})",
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
                lines.append(
                    f"| **GitHub Community** | **{int(gh.get('stars', 0)):,} stars \\| {int(gh.get('forks', 0)):,} forks** | "
                    f"{int(gh.get('release_count', 0))} releases ({gh.get('latest_tag', 'n/a')}) |"
                )
            lines.append(
                f"| **Scholarly Citations** | **{int(tot.get('citations', 0)):,}** | "
                f"{len([w for w in sch.get('works', []) if w.get('own', True)])} tracked DOI(s) |"
            )
            if antics and (int(antics.get("pageviews", 0)) > 0 or int(antics.get("visitor_days", 0)) > 0):
                lines.append(
                    f"| **Docs Traffic ({antics.get('period', '30d')})** | "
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
                f"```{{figure}} {out.svg_doc_path}",
                f":alt: Bar chart of {cfg.name} cumulative downloads by distribution channel",
                ":align: center",
                ":width: 100%",
                "",
                f"Cumulative tracked downloads as of {updated} UTC (updated weekly via GitHub Actions).",
                "```",
                "",
            ]
        )
    else:
        lines.extend(
            [
                f"> **Privacy guarantee**: {privacy}",
                "",
                f"![{cfg.name} cumulative downloads]({out.svg_doc_path})",
                "",
            ]
        )

    lines.extend(
        [
            "## Package Registries & Releases",
            "",
            "| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |",
            "|---|---|---|---:|---|",
        ]
    )
    for row in channels:
        ch = f"[{row['channel']}]({row['url']})" if row["url"] else row["channel"]
        lines.append(
            f"| {ch} | `{row['artifact']}` | `{row['latest']}` | {row['downloads']} | {row['notes']} |"
        )

    works = sch.get("works", [])
    zenodos = sch.get("zenodo", [])
    if works or zenodos:
        lines.extend(
            [
                "",
                "## Scholarly Impact & Reproducibility Archives",
                "",
                "| Source | Identifier | Citations / Downloads | Views / Notes |",
                "|---|---|---|---|",
            ]
        )
        for w in works:
            doi = w["doi"]
            lines.append(
                f"| {w['label']} | [doi:{doi}](https://doi.org/{doi}) | "
                f"{int(w['crossref_citations']):,} (Crossref) / {int(w['openalex_citations']):,} (OpenAlex) | "
                f"{w.get('kind', 'paper')} |"
            )
        for z in zenodos:
            doi = z["doi"]
            lines.append(
                f"| {z['label']} | [doi:{doi}](https://doi.org/{doi}) | "
                f"{int(z['unique_downloads']):,} unique downloads | "
                f"{int(z['unique_views']):,} unique views {z.get('note', '')} |".replace("  |", " |")
            )

    if antics:
        lines.extend(["", _render_antics_md(cfg, antics)])

    lines.extend(
        [
            "",
            "## Updating These Statistics",
            "",
            f"This page and `{out.json_path.as_posix()}` are regenerated automatically "
            f"each week by `{out.workflow_path}` using `TurtleTech-ehf/meerkat`. "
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
    import json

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
    heading, subheading = ("*", "**") if org else ("##", "###")
    bold = "*" if org else "**"

    def link(label: str, url: str) -> str:
        return f"[[{url}][{label}]]" if org else f"[{label}]({url})"

    def links(row: dict[str, Any]) -> str:
        targets = [("Documentation", "docs_url"), ("Repository", "repo_url")]
        if has_figures(row):
            targets.append(("Report (JSON)", "stats_json_url"))
            if row["antics_pageviews"] > 0:
                targets.append(("Antics", "antics_dashboard_url"))
        return " / ".join(link(label, row[key]) for label, key in targets if row.get(key))

    if org:
        lines = ["#+OPTIONS: author:nil", f"#+TITLE: {cfg.title}", ""]
    elif cfg.format == "hugo":
        lines = [
            "---",
            f"title: {json.dumps(cfg.title, ensure_ascii=False)}",
            f"date: {json.dumps(updated)}",
            f"description: {json.dumps(cfg.description or cfg.title, ensure_ascii=False)}",
            "---",
            "",
        ]
    else:
        lines = [f"# {cfg.title}", ""]
    if cfg.description:
        lines.extend([cfg.description, ""])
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
            lines.extend([f"{subheading} {row['name']}", ""])
            role = str(row.get("role", "")).strip()
            if role:
                role_disp = role[0].upper() + role[1:]
                area = str(row.get("area", "")).strip()
                if area:
                    role_disp = f"{role_disp} ({area})"
                meta_bits = [f"{bold}{role_disp}{bold}"]
                if row.get("since"):
                    meta_bits.append(f"since {row['since']}")
                if row.get("note"):
                    meta_bits.append(str(row["note"]))
                lines.extend([" — ".join(meta_bits), ""])
            lines.extend([counts, ""])
            if row["status"] == "cached":
                date = row["updated_utc"][:10]
                report = f"the report of {date} UTC" if date else "an earlier report"
                lines.extend([f"Figures kept from {report}.", ""])
            if targets := links(row):
                lines.extend([targets, ""])
    if missing:
        lines.extend([f"{heading} Report unavailable", ""])
        for row in missing:
            targets = links(row)
            lines.append(f"- {row['name']}" + (f" / {targets}" if targets else ""))
        lines.append("")

    contribs = rollup.get("contributions") or []
    if contribs:
        ctot = rollup.get("contributions_totals", {})
        cprof = rollup.get("contributor", {})
        lines.extend(
            _render_contributions_section(
                contribs, ctot, cprof, updated=updated, org=org, heading=heading
            )
        )
    return "\n".join(lines)


def _render_contributions_section(
    contribs: list[dict[str, Any]],
    ctot: dict[str, Any],
    cprof: dict[str, Any],
    updated: str,
    org: bool,
    heading: str,
) -> list[str]:
    bold = "*" if org else "**"
    handle = str(cprof.get("handle", ""))
    lines = [
        f"{heading} Contributions to Other Projects",
        "",
        f"Verified public GitHub contributions by {bold}@{handle}{bold} as of {updated[:10]} UTC: "
        f"{bold}{int(ctot.get('merged_prs', 0)):,} merged PRs{bold} authored and "
        f"{bold}{int(ctot.get('reviewed_prs', 0)):,} peer reviews{bold} of other contributors' PRs "
        f"across {len(contribs)} upstream projects. Upstream repository stars and package downloads "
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
        reach_bits: list[str] = []
        rank = int(c.get("contributor_rank", 0))
        if rank > 0:
            reach_bits.append(f"#{rank} committer")
        for p in c.get("packages", []):
            if int(p.get("downloads", 0)) > 0:
                reach_bits.append(f"{int(p['downloads']):,} {p['registry']} dl ({p['name']})")
        if not reach_bits and c.get("note"):
            reach_bits.append(str(c["note"]))
        reach = "; ".join(reach_bits)
        if org:
            lines.append(
                f"| [[{c['repo_url']}][{c['name']}]] | {display_role(c)} | "
                f"[[{c['merged_prs_url']}][{int(c['merged_prs']):,}]] | "
                f"[[{c['reviewed_prs_url']}][{int(c['reviewed_prs']):,}]] | "
                f"{int(c['stars']):,} | {reach} |"
            )
        else:
            lines.append(
                f"| [{c['name']}]({c['repo_url']}) | {display_role(c)} | "
                f"[{int(c['merged_prs']):,}]({c['merged_prs_url']}) | "
                f"[{int(c['reviewed_prs']):,}]({c['reviewed_prs_url']}) | "
                f"{int(c['stars']):,} | {reach} |"
            )
    lines.extend(
        [
            "",
            "Self-reviews are excluded (`reviewed-by: -author:`). Package downloads can include repeat installations and CI.",
            "",
        ]
    )
    return lines


def render_contributions_page(cfg: ContributionsConfig, snapshot: dict[str, Any]) -> str:
    """Render a standalone Contributions to Other Projects page."""
    import json

    updated = str(snapshot.get("updated_utc", ""))
    org = cfg.format == "org"
    heading = "*" if org else "##"
    if org:
        lines = ["#+OPTIONS: author:nil", f"#+TITLE: {cfg.title}", ""]
    elif cfg.format == "hugo":
        lines = [
            "---",
            f"title: {json.dumps(cfg.title, ensure_ascii=False)}",
            f"date: {json.dumps(updated)}",
            f"description: {json.dumps(cfg.description or cfg.title, ensure_ascii=False)}",
            "---",
            "",
        ]
    else:
        lines = [f"# {cfg.title}", ""]
    if cfg.description:
        lines.extend([cfg.description, ""])
    lines.extend(
        _render_contributions_section(
            snapshot.get("contributions", []),
            snapshot.get("totals", {}),
            snapshot.get("contributor", {}),
            updated=updated,
            org=org,
            heading=heading,
        )
    )
    return "\n".join(lines)


def render_citing_page(cfg: CitationsConfig, fmt: str = "org") -> str:
    """Render a synced 'How to Cite' documentation page from citations.toml."""
    base_entries = [e for e in cfg.entries if e.always]
    method_entries = [e for e in cfg.entries if not e.always]

    if fmt == "org":
        lines = [
            "#+OPTIONS: author:nil",
            f"#+TITLE: Citing {cfg.software}",
            "",
            f"If you use ={cfg.software}= in published research, please cite the base "
            "software reference together with any specific methods invoked in your runs.",
            "",
            f"At runtime, ={cfg.software}= automatically lists the exact references for "
            f"methods used during execution and can export BibTeX (={cfg.bibtex_filename}=). "
            f"To suppress runtime citation reminders in batch scripts, pass =--no-cite= or set "
            f"={cfg.env_disable}=1= (or =NO_CITE=1=).",
            "",
            "* Base Citation",
            "",
        ]
        for e in base_entries or cfg.entries[:1]:
            doi_link = f" ([[https://doi.org/{e.doi}][doi:{e.doi}]])" if e.doi else ""
            lines.extend(
                [
                    f"- *{e.label}*: {e.citation}{doi_link}",
                    "",
                    "#+begin_src bibtex",
                    e.bibtex,
                    "#+end_src",
                    "",
                ]
            )
        if method_entries:
            lines.extend(
                [
                    "* Method-Specific Citations",
                    "",
                    "| Method | When Cited | Reference | DOI |",
                    "|--------+------------+-----------+-----|",
                ]
            )
            for e in method_entries:
                doi_col = f"[[https://doi.org/{e.doi}][{e.doi}]]" if e.doi else "n/a"
                lines.append(f"| {e.label} | {e.trigger or 'Method invoked'} | {e.citation} | {doi_col} |")
            lines.extend(["", "* Full BibTeX Registry", "", "#+begin_src bibtex"])
            for e in cfg.entries:
                lines.append(e.bibtex)
                lines.append("")
            lines.append("#+end_src")
        return "\n".join(lines).rstrip() + "\n"

    # MyST / Markdown
    lines = [
        f"# Citing {cfg.software}",
        "",
        f"If you use `{cfg.software}` in published research, please cite the base "
        "software reference together with any specific methods invoked in your runs.",
        "",
        f"At runtime, `{cfg.software}` automatically lists the exact references for "
        f"methods used during execution and can export BibTeX (`{cfg.bibtex_filename}`). "
        f"To suppress runtime citation reminders in batch scripts, pass `--no-cite` or set "
        f"`{cfg.env_disable}=1` (or `NO_CITE=1`).",
        "",
        "## Base Citation",
        "",
    ]
    for e in base_entries or cfg.entries[:1]:
        doi_link = f" ([doi:{e.doi}](https://doi.org/{e.doi}))" if e.doi else ""
        lines.extend(
            [
                f"- **{e.label}**: {e.citation}{doi_link}",
                "",
                "```bibtex",
                e.bibtex,
                "```",
                "",
            ]
        )
    if method_entries:
        lines.extend(
            [
                "## Method-Specific Citations",
                "",
                "| Method | When Cited | Reference | DOI |",
                "|---|---|---|---|",
            ]
        )
        for e in method_entries:
            doi_col = f"[{e.doi}](https://doi.org/{e.doi})" if e.doi else "n/a"
            lines.append(f"| {e.label} | {e.trigger or 'Method invoked'} | {e.citation} | {doi_col} |")
        lines.extend(["", "## Full BibTeX Registry", "", "```bibtex"])
        for e in cfg.entries:
            lines.append(e.bibtex)
            lines.append("")
        lines.append("```")
    return "\n".join(lines).rstrip() + "\n"
