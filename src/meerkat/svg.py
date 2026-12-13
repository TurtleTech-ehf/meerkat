"""Clean inline-styled horizontal bar chart SVG renderer."""

from __future__ import annotations

from html import escape
from typing import Any

CHANNEL_COLORS = (
    "#0ea5e9",  # PyPI / sky
    "#14b8a6",  # conda-forge / teal
    "#f59e0b",  # Zenodo / amber
    "#10b981",  # GitHub Releases / emerald
    "#6366f1",  # crates.io / indigo
    "#8b5cf6",  # npm / CRAN / violet
    "#ec4899",  # extra / pink
)


def _bar_chart_svg(
    title: str,
    subtitle: str,
    footer: str,
    aria_label: str,
    rows: list[tuple[str, int, str]],
) -> str:
    max_val = max((v for _, v, _ in rows), default=1)
    max_val = max(max_val, 1)

    width = 760
    bar_x = 215
    bar_max_w = 435
    row_h = 44
    top = 64
    height = top + len(rows) * row_h + 40

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" '
        f'width="{width}" height="{height}" role="img" aria-label="{escape(aria_label)}">',
        "  <style>",
        "    .bg { fill: #0f172a; rx: 12px; }",
        "    .title { font: 600 16px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #f8fafc; }",
        "    .sub { font: 400 12px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #94a3b8; }",
        "    .lbl { font: 500 13px ui-sans-serif, system-ui, -apple-system, sans-serif; fill: #e2e8f0; }",
        "    .val { font: 600 13px ui-monospace, SFMono-Regular, Menlo, monospace; fill: #f8fafc; }",
        "    .track { fill: #1e293b; }",
        "  </style>",
        f'  <rect class="bg" x="0" y="0" width="{width}" height="{height}" rx="12" />',
        f'  <text class="title" x="24" y="32">{escape(title)}</text>',
        f'  <text class="sub" x="24" y="50">{escape(subtitle)}</text>',
    ]

    for idx, (label, val, color) in enumerate(rows):
        y = top + idx * row_h
        w = round((val / max_val) * bar_max_w, 3) if val > 0 else 0
        lines.append(f'  <text class="lbl" x="24" y="{y + 22}">{escape(label)}</text>')
        lines.append(
            f'  <rect class="track" x="{bar_x}" y="{y + 7}" width="{bar_max_w}" height="20" rx="5" />'
        )
        lines.append(
            f'  <rect x="{bar_x}" y="{y + 7}" width="{w}" height="20" rx="5" fill="{color}" />'
        )
        lines.append(
            f'  <text class="val" x="{width - 24}" text-anchor="end" y="{y + 22}">{val:,}</text>'
        )

    lines.append(f'  <text class="sub" x="24" y="{height - 14}">{escape(footer)}</text>')
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def render_project_svg(stats: dict[str, Any]) -> str:
    proj_name = stats["project"]["name"]
    rows: list[tuple[str, int, str]] = []
    sources: list[str] = []

    for pkg, info in stats.get("pypi", {}).items():
        rows.append((f"PyPI: {pkg}", int(info.get("downloads", 0)), "#0ea5e9"))
        if "pypistats.org" not in sources:
            sources.append("pypistats.org (non-mirror)")

    for pkg, info in stats.get("conda_forge", {}).items():
        rows.append((f"conda-forge: {pkg}", int(info.get("downloads", 0)), "#14b8a6"))
        if "Anaconda/conda-forge" not in sources:
            sources.append("Anaconda/conda-forge")

    for pkg, info in stats.get("crates", {}).items():
        rows.append((f"crates.io: {pkg}", int(info.get("downloads", 0)), "#6366f1"))
        if "crates.io" not in sources:
            sources.append("crates.io")

    for pkg, info in stats.get("npm", {}).items():
        rows.append((f"npm (30d): {pkg}", int(info.get("last_month", 0)), "#8b5cf6"))
        if "npm" not in sources:
            sources.append("npm")

    for pkg, info in stats.get("cran", {}).items():
        rows.append((f"CRAN (30d): {pkg}", int(info.get("last_month", 0)), "#ec4899"))
        if "cranlogs" not in sources:
            sources.append("cranlogs")

    gh = stats.get("github", {})
    if gh and int(gh.get("release_downloads", 0)) > 0:
        rows.append(("GitHub Releases", int(gh["release_downloads"]), "#10b981"))
        sources.append("GitHub Releases API")

    sch = stats.get("scholarly", {})
    if sch and int(sch.get("zenodo_downloads", 0)) > 0:
        rows.append(("Zenodo Archive", int(sch["zenodo_downloads"]), "#f59e0b"))
        sources.append("Zenodo API")

    rows.sort(key=lambda r: r[1], reverse=True)
    updated = stats.get("updated_utc", "")[:10]
    total_dl = int(stats.get("totals", {}).get("all_downloads", 0))
    footer = (
        f"Sources: {', '.join(sources)} | Zero runtime telemetry."
        if sources
        else "Public aggregate registry metrics | Zero runtime telemetry."
    )
    return _bar_chart_svg(
        title=f"{proj_name} Cumulative Downloads by Channel",
        subtitle=f"Updated {updated} UTC | Total tracked downloads: {total_dl:,}",
        footer=footer,
        aria_label=f"{proj_name} cumulative downloads by distribution channel",
        rows=rows,
    )


def render_rollup_svg(rollup: dict[str, Any]) -> str:
    title = rollup["rollup"]["title"]
    rows: list[tuple[str, int, str]] = []
    projects = rollup.get("projects", [])
    for proj in projects:
        if proj.get("status", "ok") == "ok":
            rows.append((proj["name"], int(proj.get("all_downloads", 0)), "#5eead4"))
    rows.sort(key=lambda r: r[1], reverse=True)
    updated = rollup.get("updated_utc", "")[:10]
    total_dl = int(rollup.get("totals", {}).get("all_downloads", 0))
    coverage = f"{len(rows)} of {len(projects)} projects reporting"
    summary = f"{total_dl:,} downloads" if rows else "No reports available"
    details = ", ".join(f"{name} {value:,}" for name, value, _ in rows)
    return _bar_chart_svg(
        title=title,
        subtitle=f"{summary}   /   {coverage}   /   {updated} UTC",
        footer="Downloads by project. Each bar is relative to the largest reported count.",
        aria_label=f"{title}. {summary}. {coverage}. {details}",
        rows=rows,
    )
