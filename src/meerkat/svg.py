"""Clean inline-styled horizontal bar chart SVG renderer."""

from __future__ import annotations

from typing import Any, NamedTuple

from meerkat.coverage import day
from meerkat.markup import html

CHANNEL_COLORS = (
    "#0ea5e9",  # PyPI / sky
    "#14b8a6",  # conda-forge / teal
    "#f59e0b",  # Zenodo / amber
    "#10b981",  # GitHub Releases / emerald
    "#6366f1",  # crates.io / indigo
    "#8b5cf6",  # npm / CRAN / violet
    "#ec4899",  # extra / pink
)


class _Bar(NamedTuple):
    label: str
    value: int
    color: str
    status: str

    def count(self) -> str:
        """A count that nobody gave is no zero, and one of an earlier run is marked."""
        if self.status == "error":
            return "n/a"
        return f"{self.value:,} (*)" if self.status == "cached" else f"{self.value:,}"


def _bar_chart_svg(
    title: str,
    subtitle: str,
    footer: str,
    aria_label: str,
    rows: list[_Bar],
) -> str:
    max_val = max((bar.value for bar in rows), default=1)
    max_val = max(max_val, 1)

    width = 760
    bar_x = 215
    bar_max_w = 435
    row_h = 44
    top = 64
    height = top + len(rows) * row_h + 40

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" '
        f'width="{width}" height="{height}" role="img" aria-label="{html(aria_label)}">',
        "  <style>",
        "    .bg { fill: #0f172a; rx: 12px; }",
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }",
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }",
        "    .lbl { font: 500 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }",
        "    .val { font: 600 13px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }",
        "    .track { fill: #1e293b; }",
        "  </style>",
        f'  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />',
        f'  <text class="title" x="24" y="32">{html(title)}</text>',
        f'  <text class="sub" x="24" y="50">{html(subtitle)}</text>',
    ]

    for idx, bar in enumerate(rows):
        label, val, color, _ = bar
        y = top + idx * row_h
        w = round((val / max_val) * bar_max_w, 3) if val > 0 else 0
        lines.append(f'  <text class="lbl" x="24" y="{y + 22}">{html(label)}</text>')
        lines.append(
            f'  <rect class="track" x="{bar_x}" y="{y + 7}" width="{bar_max_w}" height="20" rx="5" />'
        )
        lines.append(
            f'  <rect x="{bar_x}" y="{y + 7}" width="{w}" height="20" rx="5" fill="{color}" />'
        )
        lines.append(
            f'  <text class="val" x="{width - 24}" text-anchor="end" y="{y + 22}">{bar.count()}</text>'
        )

    lines.append(f'  <text class="sub" x="24" y="{height - 14}">{html(footer)}</text>')
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def render_project_svg(stats: dict[str, Any]) -> str:
    proj_name = stats["project"]["name"]
    rows: list[_Bar] = []
    sources: list[str] = []

    for pkg, info in stats.get("pypi", {}).items():
        rows.append(_Bar(f"PyPI: {pkg}", int(info.get("downloads", 0)), "#0ea5e9", info.get("status", "ok")))
        if "pypistats.org" not in sources:
            sources.append("pypistats.org (non-mirror)")

    for pkg, info in stats.get("conda_forge", {}).items():
        rows.append(_Bar(f"conda-forge: {pkg}", int(info.get("downloads", 0)), "#14b8a6", info.get("status", "ok")))
        if "Anaconda/conda-forge" not in sources:
            sources.append("Anaconda/conda-forge")

    for pkg, info in stats.get("crates", {}).items():
        rows.append(_Bar(f"crates.io: {pkg}", int(info.get("downloads", 0)), "#6366f1", info.get("status", "ok")))
        if "crates.io" not in sources:
            sources.append("crates.io")

    for pkg, info in stats.get("npm", {}).items():
        rows.append(_Bar(f"npm (30d): {pkg}", int(info.get("last_month", 0)), "#8b5cf6", info.get("status", "ok")))
        if "npm" not in sources:
            sources.append("npm")

    for pkg, info in stats.get("cran", {}).items():
        rows.append(_Bar(f"CRAN (30d): {pkg}", int(info.get("last_month", 0)), "#ec4899", info.get("status", "ok")))
        if "cranlogs" not in sources:
            sources.append("cranlogs")

    gh = stats.get("github", {})
    if gh and int(gh.get("release_downloads", 0)) > 0:
        count = int(gh["release_downloads"])
        rows.append(_Bar("GitHub Releases", count, "#10b981", gh.get("status", "ok")))
        sources.append("GitHub Releases API")

    sch = stats.get("scholarly", {})
    if sch and int(sch.get("zenodo_downloads", 0)) > 0:
        count = int(sch["zenodo_downloads"])
        rows.append(_Bar("Zenodo Archive", count, "#f59e0b", sch.get("status", "ok")))
        sources.append("Zenodo API")

    rows.sort(key=lambda bar: bar.value, reverse=True)
    updated = stats.get("updated_utc", "")[:10]
    total_dl = int(stats.get("totals", {}).get("all_downloads", 0))
    footer = (
        f"Sources: {', '.join(sources)} | Zero runtime telemetry."
        if sources
        else "Public aggregate registry metrics | Zero runtime telemetry."
    )
    kept = " | (*) from an earlier run" if any(bar.status == "cached" for bar in rows) else ""
    return _bar_chart_svg(
        title=f"{proj_name} Cumulative Downloads by Channel",
        subtitle=f"Updated {updated} UTC | Total tracked downloads: {total_dl:,}{kept}",
        footer=footer,
        aria_label=f"{proj_name} cumulative downloads by distribution channel",
        rows=rows,
    )


def has_figures(row: dict[str, Any]) -> bool:
    """Whether a portfolio row shows the figures of a report, from this run or an earlier one."""
    return row.get("status", "ok") in ("ok", "cached")


def kept_note(projects: list[dict[str, Any]]) -> str:
    """How a portfolio names the projects that did not report but still have figures."""
    kept = sum(1 for row in projects if row.get("status") == "cached")
    return f", {kept} more from an earlier report" if kept else ""


def render_rollup_svg(rollup: dict[str, Any]) -> str:
    title = rollup["rollup"]["title"]
    projects = rollup.get("projects", [])
    reported = sum(1 for proj in projects if proj.get("status", "ok") == "ok")
    rows = [
        _Bar(
            proj["name"], int(proj.get("all_downloads", 0)), "#5eead4", proj.get("status", "ok")
        )
        for proj in projects
        if has_figures(proj)
    ]
    rows.sort(key=lambda bar: bar.value, reverse=True)
    updated = rollup.get("updated_utc", "")[:10]
    total_dl = int(rollup.get("totals", {}).get("all_downloads", 0))
    coverage = f"{reported} of {len(projects)} projects reporting{kept_note(projects)}"
    summary = f"{total_dl:,} downloads" if rows else "No reports available"
    details = ", ".join(f"{bar.label} {bar.value:,}" for bar in rows)
    return _bar_chart_svg(
        title=title,
        subtitle=f"{summary}   /   {coverage}   /   {updated} UTC",
        footer="Downloads by project. Each bar is relative to the largest reported count."
        + (" (*) from an earlier report." if kept_note(projects) else ""),
        aria_label=f"{title}. {summary}. {coverage}. {details}",
        rows=rows,
    )


def render_contributions_svg(snapshot: dict[str, Any]) -> str:
    """Render grouped horizontal dual-bar chart for upstream merged PRs & peer reviews."""
    all_rows = [c for c in snapshot.get("contributions", []) if c.get("status") != "error"]
    max_svg_rows = 15
    rows = all_rows[:max_svg_rows]
    tot = snapshot.get("totals", {})
    prof = snapshot.get("contributor", {})
    title = snapshot.get("title") or "Contributions to Other Projects"
    updated = str(snapshot.get("updated_utc", ""))[:10]

    max_val = max(
        (max(int(c.get("merged_prs", 0)), int(c.get("reviewed_prs", 0))) for c in rows),
        default=1,
    )
    max_val = max(max_val, 1)

    width = 820
    bar_x = 240
    bar_max_w = 430
    row_h = 56
    top = 86
    height = top + max(len(rows), 1) * row_h + 44

    shown_note = f" (top {len(rows)} of {len(all_rows)} shown)" if len(all_rows) > len(rows) else ""
    subtitle = (
        f"@{prof.get('handle', '')} | {int(tot.get('merged_prs', 0)):,} merged PRs authored | "
        f"{int(tot.get('reviewed_prs', 0)):,} peer reviews (others' PRs){shown_note} | {updated} UTC"
    )
    aria = f"{title} for {prof.get('name', prof.get('handle', ''))}: {subtitle}"

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" '
        f'width="{width}" height="{height}" role="img" aria-label="{html(aria)}">',
        "  <style>",
        "    .bg { fill: #0f172a; rx: 12px; }",
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }",
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }",
        "    .lbl { font: 600 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }",
        "    .meta { font: 400 11px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }",
        "    .val { font: 600 12px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }",
        "    .track { fill: #1e293b; }",
        "  </style>",
        f'  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />',
        f'  <text class="title" x="24" y="30">{html(title)}</text>',
        f'  <text class="sub" x="24" y="48">{html(subtitle)}</text>',
        '  <rect x="24" y="59" width="12" height="10" rx="2" fill="#0ea5e9" />',
        '  <text class="sub" x="42" y="68">Merged PRs authored</text>',
        '  <rect x="195" y="59" width="12" height="10" rx="2" fill="#f59e0b" />',
        '  <text class="sub" x="213" y="68">Others\' PRs reviewed</text>',
    ]

    for idx, c in enumerate(rows):
        y = top + idx * row_h
        merged = int(c.get("merged_prs", 0))
        reviewed = int(c.get("reviewed_prs", 0))
        w_pr = round((merged / max_val) * bar_max_w, 2) if merged > 0 else 0
        w_rev = round((reviewed / max_val) * bar_max_w, 2) if reviewed > 0 else 0
        role = str(c.get("role", "contributor"))
        area = str(c.get("area", ""))
        meta_bits = [f"{role} ({area})" if area else role]
        stars = int(c.get("stars", 0))
        if stars > 0:
            meta_bits.append(f"{stars:,} stars")
        rank = int(c.get("contributor_rank", 0))
        if rank > 0:
            meta_bits.append(f"#{rank} committer")
        eco = int(c.get("ecosystem_downloads", 0))
        if eco > 0:
            meta_bits.append(f"{eco:,} pkg dl")
        if c.get("status") == "cached":
            meta_bits.append(f"as of {day(c.get('fetched_at'))}")

        lines.append(f'  <text class="lbl" x="24" y="{y + 18}">{html(str(c["name"]))}</text>')
        lines.append(f'  <text class="meta" x="24" y="{y + 34}">{html(" · ".join(meta_bits))}</text>')
        lines.append(f'  <rect class="track" x="{bar_x}" y="{y + 6}" width="{bar_max_w}" height="14" rx="4" />')
        lines.append(f'  <rect x="{bar_x}" y="{y + 6}" width="{w_pr}" height="14" rx="4" fill="#0ea5e9" />')
        lines.append(f'  <text class="val" x="{width - 24}" text-anchor="end" y="{y + 17}">{merged:,} PRs</text>')
        lines.append(f'  <rect class="track" x="{bar_x}" y="{y + 24}" width="{bar_max_w}" height="14" rx="4" />')
        lines.append(f'  <rect x="{bar_x}" y="{y + 24}" width="{w_rev}" height="14" rx="4" fill="#f59e0b" />')
        lines.append(f'  <text class="val" x="{width - 24}" text-anchor="end" y="{y + 35}">{reviewed:,} rev</text>')

    lines.append(
        f'  <text class="sub" x="24" y="{height - 14}">'
        "Verified via GitHub Search API (self-reviews excluded). Project stars &amp; package downloads reflect upstream reach."
        "</text>"
    )
    lines.append("</svg>")
    return "\n".join(lines) + "\n"
