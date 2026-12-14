"""Upstream / external open-source contribution collector and multi-format CV renderer."""

from __future__ import annotations

import datetime as dt
import json
import os
from html import escape
from pathlib import Path
from typing import Any
from urllib.parse import quote_plus

from meerkat.collectors import (
    collect_conda_forge,
    collect_cran,
    collect_crate,
    collect_npm,
    collect_pypi,
)
from meerkat.config import (
    ContributionsConfig,
    ContributionSpec,
    ContributorProfileSpec,
    CvOutputsConfig,
)
from meerkat.http import JsonFetcher, fetch_json
from meerkat.svg import render_contributions_svg


def _github_headers() -> dict[str, str]:
    headers = {"Accept": "application/vnd.github+json"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    return headers


def github_merged_prs_url(repo: str, handle: str) -> str:
    q = quote_plus(f"is:pr is:merged author:{handle}")
    return f"https://github.com/{repo}/pulls?q={q}"


def github_reviewed_prs_url(repo: str, handle: str) -> str:
    q = quote_plus(f"is:pr reviewed-by:{handle} -author:{handle}")
    return f"https://github.com/{repo}/pulls?q={q}"


def is_maintainer_role(role: str) -> bool:
    r = role.strip().lower()
    return "maintainer" in r or r in ("core", "lead", "owner")


def display_role(entry: dict[str, Any]) -> str:
    role = str(entry.get("role", "contributor")).strip() or "contributor"
    base = role[0].upper() + role[1:]
    area = str(entry.get("area", "")).strip()
    return f"{base} ({area})" if area else base


def _collect_packages(spec: ContributionSpec, now: str, fetcher: JsonFetcher) -> list[dict[str, Any]]:
    packages: list[dict[str, Any]] = []
    for name in spec.crates:
        info = collect_crate(name, {}, now, fetcher=fetcher)
        packages.append(
            {
                "registry": "crates.io",
                "name": name,
                "url": info.get("url", f"https://crates.io/crates/{name}"),
                "latest_version": str(info.get("latest_version", "n/a")),
                "downloads": int(info.get("downloads", 0)),
                "dependent_packages": int(info.get("dependent_packages", 0)),
                "status": str(info.get("status", "ok")),
            }
        )
    for name in spec.pypi:
        info = collect_pypi(name, {}, now, fetcher=fetcher)
        packages.append(
            {
                "registry": "PyPI",
                "name": name,
                "url": info.get("url", f"https://pypi.org/project/{name}/"),
                "latest_version": str(info.get("latest_version", "n/a")),
                "downloads": int(info.get("downloads", 0)),
                "dependent_packages": 0,
                "status": str(info.get("status", "ok")),
            }
        )
    for name in spec.conda_forge:
        info = collect_conda_forge(name, {}, now, fetcher=fetcher)
        packages.append(
            {
                "registry": "conda-forge",
                "name": name,
                "url": info.get("url", f"https://anaconda.org/conda-forge/{name}"),
                "latest_version": str(info.get("latest_version", "n/a")),
                "downloads": int(info.get("downloads", 0)),
                "dependent_packages": 0,
                "status": str(info.get("status", "ok")),
            }
        )
    for name in spec.npm:
        info = collect_npm(name, {}, now, fetcher=fetcher)
        packages.append(
            {
                "registry": "npm",
                "name": name,
                "url": info.get("url", f"https://www.npmjs.com/package/{name}"),
                "latest_version": str(info.get("latest_version", "n/a")),
                "downloads": int(info.get("last_month", 0)),
                "dependent_packages": 0,
                "status": str(info.get("status", "ok")),
            }
        )
    for name in spec.cran:
        info = collect_cran(name, {}, now, fetcher=fetcher)
        packages.append(
            {
                "registry": "CRAN",
                "name": name,
                "url": info.get("url", f"https://cran.r-project.org/package={name}"),
                "latest_version": str(info.get("latest_version", "n/a")),
                "downloads": int(info.get("last_month", 0)),
                "dependent_packages": 0,
                "status": str(info.get("status", "ok")),
            }
        )
    return packages


def collect_upstream_contributions(
    contributor: ContributorProfileSpec,
    specs: tuple[ContributionSpec, ...],
    fetcher: JsonFetcher = fetch_json,
    previous: dict[str, dict[str, Any]] | None = None,
    now_utc: str | None = None,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    headers = _github_headers()
    handle = contributor.handle
    prev_map = previous or {}
    rows: list[dict[str, Any]] = []

    for spec in specs:
        repo_url = f"https://github.com/{spec.repo}"
        merged_url = github_merged_prs_url(spec.repo, handle)
        reviewed_url = github_reviewed_prs_url(spec.repo, handle)

        repo_data = fetcher(f"https://api.github.com/repos/{spec.repo}", headers, 20)
        q_merged = quote_plus(f"repo:{spec.repo} is:pr is:merged author:{handle}")
        merged_data = fetcher(
            f"https://api.github.com/search/issues?q={q_merged}&per_page=1&sort=updated&order=desc",
            headers,
            20,
        )
        q_rev = quote_plus(f"repo:{spec.repo} is:pr reviewed-by:{handle} -author:{handle}")
        rev_data = fetcher(
            f"https://api.github.com/search/issues?q={q_rev}&per_page=1",
            headers,
            20,
        )

        any_live = (
            isinstance(repo_data, dict)
            or isinstance(merged_data, dict)
            or isinstance(rev_data, dict)
        )

        if not any_live:
            cached = prev_map.get(spec.repo.lower()) or prev_map.get(spec.slug.lower())
            if isinstance(cached, dict):
                copy = dict(cached)
                copy["name"] = spec.name
                copy["role"] = spec.role
                copy["area"] = spec.area
                copy["note"] = spec.note
                copy["since"] = spec.since
                copy["highlights"] = list(spec.highlights)
                copy["merged_prs_url"] = merged_url
                copy["reviewed_prs_url"] = reviewed_url
                copy["status"] = "cached"
                rows.append(copy)
                continue
            rows.append(
                {
                    "name": spec.name,
                    "slug": spec.slug,
                    "repo": spec.repo,
                    "forge": spec.forge,
                    "repo_url": repo_url,
                    "role": spec.role,
                    "area": spec.area,
                    "note": spec.note,
                    "since": spec.since,
                    "highlights": list(spec.highlights),
                    "merged_prs": 0,
                    "reviewed_prs": 0,
                    "commits": 0,
                    "contributor_rank": 0,
                    "total_contributors": 0,
                    "stars": 0,
                    "forks": 0,
                    "primary_language": "",
                    "ecosystem_downloads": 0,
                    "packages": [],
                    "merged_prs_url": merged_url,
                    "reviewed_prs_url": reviewed_url,
                    "latest_merged_utc": "",
                    "status": "error",
                    "fetched_at": now,
                }
            )
            continue

        stars = int(repo_data.get("stargazers_count", 0)) if isinstance(repo_data, dict) else 0
        forks = int(repo_data.get("forks_count", 0)) if isinstance(repo_data, dict) else 0
        primary_language = (
            str(repo_data.get("language") or "") if isinstance(repo_data, dict) else ""
        )
        merged_prs = (
            int(merged_data.get("total_count", 0)) if isinstance(merged_data, dict) else 0
        )
        reviewed_prs = (
            int(rev_data.get("total_count", 0)) if isinstance(rev_data, dict) else 0
        )
        latest_merged_utc = ""
        if isinstance(merged_data, dict):
            items = merged_data.get("items", [])
            if isinstance(items, list) and items and isinstance(items[0], dict):
                latest_merged_utc = str(
                    items[0].get("closed_at") or items[0].get("updated_at") or ""
                )

        commits = 0
        rank = 0
        total_contributors = 0
        if spec.track_rank:
            contribs = fetcher(
                f"https://api.github.com/repos/{spec.repo}/contributors?per_page=100",
                headers,
                20,
            )
            if isinstance(contribs, list):
                total_contributors = len(contribs)
                for idx, entry in enumerate(contribs, start=1):
                    if (
                        isinstance(entry, dict)
                        and str(entry.get("login", "")).lower() == handle.lower()
                    ):
                        rank = idx
                        commits = int(entry.get("contributions", 0))
                        break

        packages = _collect_packages(spec, now=now, fetcher=fetcher)
        eco_downloads = sum(int(p.get("downloads", 0)) for p in packages)

        rows.append(
            {
                "name": spec.name,
                "slug": spec.slug,
                "repo": spec.repo,
                "forge": spec.forge,
                "repo_url": repo_url,
                "role": spec.role,
                "area": spec.area,
                "note": spec.note,
                "since": spec.since,
                "highlights": list(spec.highlights),
                "merged_prs": merged_prs,
                "reviewed_prs": reviewed_prs,
                "commits": commits,
                "contributor_rank": rank,
                "total_contributors": total_contributors,
                "stars": stars,
                "forks": forks,
                "primary_language": primary_language,
                "ecosystem_downloads": eco_downloads,
                "packages": packages,
                "merged_prs_url": merged_url,
                "reviewed_prs_url": reviewed_url,
                "latest_merged_utc": latest_merged_utc,
                "status": "ok",
                "fetched_at": now,
            }
        )

    rows.sort(
        key=lambda r: (
            -int(r["merged_prs"]),
            -int(r["reviewed_prs"]),
            -int(r["stars"]),
            str(r["name"]).casefold(),
        )
    )

    totals = {
        "project_count": len(rows),
        "ok_count": sum(1 for r in rows if r["status"] in ("ok", "cached")),
        "merged_prs": sum(int(r["merged_prs"]) for r in rows),
        "reviewed_prs": sum(int(r["reviewed_prs"]) for r in rows),
        "commits": sum(int(r["commits"]) for r in rows),
        "upstream_stars": sum(int(r["stars"]) for r in rows),
        "upstream_ecosystem_downloads": sum(int(r["ecosystem_downloads"]) for r in rows),
        "maintainer_count": sum(1 for r in rows if is_maintainer_role(str(r["role"]))),
    }
    return rows, totals


def _filter_rows(
    snapshot: dict[str, Any], max_items: int | None = None, min_prs: int = 0
) -> list[dict[str, Any]]:
    rows = [
        c
        for c in snapshot.get("contributions", [])
        if c.get("status") != "error" and int(c.get("merged_prs", 0)) >= min_prs
    ]
    if max_items is not None:
        rows = rows[:max_items]
    return rows


def _tex_escape(s: str) -> str:
    return (
        s.replace("\\", "\\textbackslash{}")
        .replace("&", "\\&")
        .replace("%", "\\%")
        .replace("$", "\\$")
        .replace("#", "\\#")
        .replace("_", "\\_")
        .replace("{", "\\{")
        .replace("}", "\\}")
    )


def _reach_note(c: dict[str, Any]) -> str:
    bits: list[str] = []
    rank = int(c.get("contributor_rank", 0))
    if rank > 0:
        bits.append(f"#{rank} committer")
    for p in c.get("packages", []):
        dl = int(p.get("downloads", 0))
        if dl > 0:
            bits.append(f"{dl:,} {p['registry']} downloads ({p['name']})")
    if not bits and c.get("note"):
        bits.append(str(c["note"]))
    return "; ".join(bits)


def render_cv(
    snapshot: dict[str, Any],
    fmt: str,
    max_items: int | None = None,
    min_prs: int = 0,
) -> str:
    """Render a ContributionsSnapshot in any CV/resume format."""
    rows = _filter_rows(snapshot, max_items=max_items, min_prs=min_prs)
    tot = snapshot.get("totals", {})
    prof = snapshot.get("contributor", {})
    updated = str(snapshot.get("updated_utc", ""))[:10]
    handle = str(prof.get("handle", ""))
    name = str(prof.get("name", "")) or handle

    if fmt == "prose":
        maint = [
            f"{c['name']}'s {c['area']} ({c['merged_prs']} merged PRs, {c['reviewed_prs']} reviews)"
            if c.get("area")
            else f"{c['name']} ({c['merged_prs']} merged PRs, {c['reviewed_prs']} reviews)"
            for c in rows
            if is_maintainer_role(str(c.get("role", "")))
            and "co-" not in str(c.get("role", "")).lower()
        ]
        comaint = [
            f"{c['name']} ({c['merged_prs']} merged PRs, {c['reviewed_prs']} reviews)"
            for c in rows
            if "co-maintainer" in str(c.get("role", "")).lower()
        ]
        contrib: list[str] = []
        for c in rows:
            if not is_maintainer_role(str(c.get("role", ""))):
                bits = [f"{int(c['merged_prs']):,} merged PRs"]
                if int(c.get("reviewed_prs", 0)) > 0:
                    bits.append(f"{int(c['reviewed_prs']):,} reviews")
                if 0 < int(c.get("contributor_rank", 0)) <= 5:
                    bits.append(f"#{int(c['contributor_rank'])} committer")
                if int(c.get("ecosystem_downloads", 0)) >= 10_000:
                    reg = (c.get("packages") or [{}])[0].get("registry", "registry")
                    bits.append(f"{int(c['ecosystem_downloads']):,} {reg} downloads")
                contrib.append(f"{c['name']} ({', '.join(bits)})")
        clauses: list[str] = []
        if maint:
            clauses.append("Maintain " + ", ".join(maint))
        if comaint:
            clauses.append("co-maintain " + ", ".join(comaint))
        if contrib:
            clauses.append("contribute to " + ", ".join(contrib))
        body = "; ".join(clauses) + "." if clauses else ""
        return (
            f"{body} Across {len(rows)} upstream projects (verified {updated} UTC): "
            f"{int(tot.get('merged_prs', 0)):,} merged pull requests authored and "
            f"{int(tot.get('reviewed_prs', 0)):,} peer reviews of other contributors' pull requests.\n"
        ).strip() + "\n"

    if fmt == "latex":
        lines = [
            f"% Generated by meerkat render-cv --format latex ({updated} UTC)",
            f"% Contributor: {name} (@{handle})",
            "\\begin{tabular}{llrrrl}",
            "\\hline",
            "\\textbf{Project} & \\textbf{Role} & \\textbf{Merged PRs} & \\textbf{Reviews} & \\textbf{Stars} & \\textbf{Reach} \\\\",
            "\\hline",
        ]
        for c in rows:
            lines.append(
                f"\\href{{{c['repo_url']}}}{{{_tex_escape(str(c['name']))}}} & "
                f"{_tex_escape(display_role(c))} & "
                f"\\href{{{c['merged_prs_url']}}}{{{int(c['merged_prs']):,}}} & "
                f"\\href{{{c['reviewed_prs_url']}}}{{{int(c['reviewed_prs']):,}}} & "
                f"{int(c['stars']):,} & {_tex_escape(_reach_note(c))} \\\\"
            )
        lines.extend(
            [
                "\\hline",
                f"\\textbf{{Total ({len(rows)} projects)}} & & "
                f"\\textbf{{{int(tot.get('merged_prs', 0)):,}}} & "
                f"\\textbf{{{int(tot.get('reviewed_prs', 0)):,}}} & & \\\\",
                "\\hline",
                "\\end{tabular}",
                "",
            ]
        )
        return "\n".join(lines)

    if fmt == "typst":
        lines = [
            f"// Generated by meerkat render-cv --format typst ({updated} UTC)",
            "#let contributions-data = (",
        ]
        for c in rows:
            lines.append(
                f'  (name: "{c["name"]}", repo: "{c["repo"]}", url: "{c["repo_url"]}", '
                f'role: "{display_role(c)}", merged_prs: {int(c["merged_prs"])}, '
                f'reviewed_prs: {int(c["reviewed_prs"])}, stars: {int(c["stars"])}, '
                f'rank: {int(c.get("contributor_rank", 0))}, '
                f'reach: "{_reach_note(c)}"),'
            )
        lines.extend(
            [
                ")",
                "",
                "#let contributions-table(data: contributions-data) = table(",
                "  columns: (auto, auto, auto, auto, auto, 1fr),",
                "  [*Project*], [*Role*], [*Merged PRs*], [*Reviews*], [*Stars*], [*Reach*],",
                "  ..data.map(r => (link(r.url, r.name), r.role, str(r.merged_prs), str(r.reviewed_prs), str(r.stars), r.reach)).flatten()",
                ")",
                "",
            ]
        )
        return "\n".join(lines)

    if fmt == "org":
        lines = [
            f"* {snapshot.get('title', 'Contributions to Other Projects')}",
            "",
            f"Verified GitHub activity for ={handle}= as of *{updated} UTC*: "
            f"*{int(tot.get('merged_prs', 0)):,} merged PRs* authored and "
            f"*{int(tot.get('reviewed_prs', 0)):,} peer reviews* of others' PRs across {len(rows)} upstream projects.",
            "",
            "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
            "|---------+------+------------+------------------+---------------+---------------|",
        ]
        for c in rows:
            lines.append(
                f"| [[{c['repo_url']}][{c['name']}]] | {display_role(c)} | "
                f"[[{c['merged_prs_url']}][{int(c['merged_prs']):,}]] | "
                f"[[{c['reviewed_prs_url']}][{int(c['reviewed_prs']):,}]] | "
                f"{int(c['stars']):,} | {_reach_note(c)} |"
            )
        lines.append("")
        return "\n".join(lines)

    if fmt == "markdown":
        lines = [
            f"## {snapshot.get('title', 'Contributions to Other Projects')}",
            "",
            f"Verified GitHub activity for `@{handle}` as of **{updated} UTC**: "
            f"**{int(tot.get('merged_prs', 0)):,} merged PRs** authored and "
            f"**{int(tot.get('reviewed_prs', 0)):,} peer reviews** of others' PRs across {len(rows)} upstream projects.",
            "",
            "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
            "|---|---|---:|---:|---:|---|",
        ]
        for c in rows:
            lines.append(
                f"| [{c['name']}]({c['repo_url']}) | {display_role(c)} | "
                f"[{int(c['merged_prs']):,}]({c['merged_prs_url']}) | "
                f"[{int(c['reviewed_prs']):,}]({c['reviewed_prs_url']}) | "
                f"{int(c['stars']):,} | {_reach_note(c)} |"
            )
        lines.extend(
            [
                "",
                "_Self-reviews are excluded (`reviewed-by: -author:`). Project stars and package downloads reflect upstream reach (downloads include repeat installs and CI)._",
                "",
            ]
        )
        return "\n".join(lines)

    if fmt == "json-resume":
        projects = []
        for c in rows:
            hl = [
                f"{int(c['merged_prs']):,} merged PRs authored ({c['merged_prs_url']})",
                f"{int(c['reviewed_prs']):,} peer reviews of others' PRs ({c['reviewed_prs_url']})",
                f"Upstream repository reach: {int(c['stars']):,} GitHub stars",
            ]
            if int(c.get("contributor_rank", 0)) > 0:
                hl.append(f"#{int(c['contributor_rank'])} committer ({int(c.get('commits', 0)):,} commits)")
            for p in c.get("packages", []):
                if int(p.get("downloads", 0)) > 0:
                    hl.append(f"{int(p['downloads']):,} {p['registry']} downloads ({p['name']})")
            projects.append(
                {
                    "name": c["name"],
                    "description": c.get("note") or f"Upstream open-source contributions to {c['repo']}",
                    "highlights": hl,
                    "roles": [display_role(c)],
                    "url": c["repo_url"],
                    "type": "open-source",
                }
            )
        return json.dumps(
            {
                "$schema": "https://raw.githubusercontent.com/jsonresume/resume-schema/v1.0.0/schema.json",
                "basics": {
                    "name": name,
                    "url": prof.get("url", ""),
                    "profiles": [
                        {
                            "network": "GitHub",
                            "username": handle,
                            "url": f"https://github.com/{handle}",
                        }
                    ],
                },
                "projects": projects,
            },
            indent=2,
        ) + "\n"

    if fmt == "html":
        rows_html = []
        for c in rows:
            rows_html.append(
                "<tr>"
                f'<td><a href="{escape(c["repo_url"])}">{escape(str(c["name"]))}</a></td>'
                f"<td>{escape(display_role(c))}</td>"
                f'<td class="num"><a href="{escape(c["merged_prs_url"])}">{int(c["merged_prs"]):,}</a></td>'
                f'<td class="num"><a href="{escape(c["reviewed_prs_url"])}">{int(c["reviewed_prs"]):,}</a></td>'
                f'<td class="num">{int(c["stars"]):,}</td>'
                f"<td>{escape(_reach_note(c))}</td>"
                "</tr>"
            )
        return (
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">"
            f"<title>{escape(str(snapshot.get('title', 'Contributions')))} — {escape(name)}</title>"
            "<style>"
            "body{font-family:system-ui,-apple-system,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;color:#0f172a}"
            "table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}"
            "th,td{padding:.55rem .65rem;border-bottom:1px solid #e2e8f0;text-align:left}"
            ".num{text-align:right;font-family:ui-monospace,monospace}"
            "@media print{body{margin:0;color:#000}a{color:#000;text-decoration:none}}"
            "</style></head><body>"
            f"<h1>{escape(str(snapshot.get('title', 'Contributions to Other Projects')))}</h1>"
            f"<p>Verified GitHub activity for <strong>@{escape(handle)}</strong> ({escape(updated)} UTC): "
            f"<strong>{int(tot.get('merged_prs', 0)):,} merged PRs</strong> authored and "
            f"<strong>{int(tot.get('reviewed_prs', 0)):,} peer reviews</strong>.</p>"
            "<table><thead><tr><th>Project</th><th>Role</th><th class=\"num\">Merged PRs</th>"
            "<th class=\"num\">Reviews</th><th class=\"num\">Stars</th><th>Reach</th></tr></thead>"
            f"<tbody>{''.join(rows_html)}</tbody></table>"
            "<p><small>Self-reviews excluded. Upstream project stars &amp; package downloads reflect upstream reach (downloads include repeat installs &amp; CI).</small></p>"
            "</body></html>\n"
        )

    raise ValueError(
        f"unsupported CV format {fmt!r} (expected latex, typst, org, markdown, json-resume, html, or prose)"
    )


def write_cv_outputs(snapshot: dict[str, Any], root_dir: Path, cv_cfg: CvOutputsConfig) -> None:
    targets = [
        ("latex", cv_cfg.latex),
        ("typst", cv_cfg.typst),
        ("org", cv_cfg.org),
        ("markdown", cv_cfg.markdown),
        ("json-resume", cv_cfg.json_resume),
        ("html", cv_cfg.html),
        ("prose", cv_cfg.prose),
    ]
    for fmt, rel in targets:
        if rel is None:
            continue
        abs_path = root_dir / rel
        abs_path.parent.mkdir(parents=True, exist_ok=True)
        abs_path.write_text(
            render_cv(snapshot, fmt, max_items=cv_cfg.max_items, min_prs=cv_cfg.min_prs),
            encoding="utf-8",
        )


def contributions_from_rollup(rollup: dict[str, Any]) -> dict[str, Any]:
    """Extract a standalone ContributionsSnapshot dict from a PortfolioRollup dict."""
    if not rollup.get("contributions"):
        raise ValueError("rollup snapshot contains no upstream contributions")
    return {
        "schema_version": 2,
        "updated_utc": rollup.get("updated_utc", ""),
        "title": "Contributions to Other Projects",
        "description": rollup.get("rollup", {}).get("description", ""),
        "contributor": rollup.get("contributor", {}),
        "contributions": rollup.get("contributions", []),
        "totals": rollup.get("contributions_totals", {}),
    }


def run_contributions(
    cfg: ContributionsConfig,
    fetcher: JsonFetcher = fetch_json,
    now_utc: str | None = None,
) -> dict[str, Any]:
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    json_abs = cfg.root_dir / cfg.json_path
    prev_map: dict[str, dict[str, Any]] = {}
    if json_abs.is_file():
        try:
            old = json.loads(json_abs.read_text(encoding="utf-8"))
            for item in old.get("contributions", []):
                if isinstance(item, dict) and item.get("repo"):
                    prev_map[str(item["repo"]).lower()] = item
        except Exception:
            prev_map = {}

    rows, totals = collect_upstream_contributions(
        contributor=cfg.contributor,
        specs=cfg.contributions,
        fetcher=fetcher,
        previous=prev_map,
        now_utc=now,
    )
    snapshot: dict[str, Any] = {
        "schema_version": 2,
        "updated_utc": now,
        "title": cfg.title,
        "description": cfg.description,
        "contributor": {
            "handle": cfg.contributor.handle,
            "name": cfg.contributor.name,
            "orcid": cfg.contributor.orcid,
            "url": cfg.contributor.url,
            "summary": cfg.contributor.summary,
        },
        "contributions": rows,
        "totals": totals,
    }

    json_abs.parent.mkdir(parents=True, exist_ok=True)
    json_abs.write_text(json.dumps(snapshot, indent=2) + "\n", encoding="utf-8")

    if cfg.svg_path is not None:
        svg_abs = cfg.root_dir / cfg.svg_path
        svg_abs.parent.mkdir(parents=True, exist_ok=True)
        svg_abs.write_text(render_contributions_svg(snapshot), encoding="utf-8")

    if cfg.page_path is not None and cfg.format != "json":
        from meerkat.render import render_contributions_page

        page_abs = cfg.root_dir / cfg.page_path
        page_abs.parent.mkdir(parents=True, exist_ok=True)
        page_abs.write_text(render_contributions_page(cfg, snapshot), encoding="utf-8")

    if cfg.cv is not None:
        write_cv_outputs(snapshot, cfg.root_dir, cfg.cv)

    return snapshot
