"""Scoped portfolio rollups aggregating live per-project stats.json snapshots."""

from __future__ import annotations

import datetime as dt
import json
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

from meerkat.collectors import _table, _tables
from meerkat.config import RollupConfig, RollupProjectRef
from meerkat.contributions import (
    collect_upstream_contributions,
    contribution_rows,
    contributions_from_rollup,
    write_cv_outputs,
)
from meerkat.coverage import Gaps
from meerkat.files import atomic_write_text, drop_outdated_names, read_json_object
from meerkat.http import JsonFetcher, allow_redirects_to, fetch_json
from meerkat.render import render_rollup_page
from meerkat.svg import has_figures, render_contributions_svg, render_rollup_svg


def _is_owned_maintainer_role(role: str) -> bool:
    r = role.strip().lower()
    return any(
        tok in r for tok in ("creator", "maintainer", "lead", "owner", "author")
    ) or r == "core"


def _counter(section: dict[str, Any], key: str) -> int:
    """A counter of a report. One that is left out counts as zero."""
    value = section.get(key, 0)
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise ValueError(f"{key} is {value!r}")
    return value


def _reported_figures(payload: Any) -> dict[str, Any]:
    """The columns of a portfolio row that come from the project's own report.

    An error page or a stub can be valid JSON too, so a report has to carry a figure section.
    """
    report = _table(payload)
    totals, github, scholarly, antics = (
        _table(report.get(key)) for key in ("totals", "github", "scholarly", "antics")
    )
    if not (totals or github or scholarly or antics):
        raise ValueError("no figures in it")

    works = [work for work in _tables(scholarly.get("works")) if work.get("own", True)]
    if not scholarly.get("works") and scholarly.get("doi"):
        # Legacy rsx-rs stats.json compatibility
        works = [scholarly]
    by_doi: dict[str, int] = {}
    for work in works:
        doi = str(work.get("doi") or "").strip().lower()
        if doi:
            counts = ("citations", "crossref_citations", "openalex_citations")
            by_doi[doi] = max(by_doi.get(doi, 0), *(_counter(work, key) for key in counts))

    figures: dict[str, Any] = {
        "status": "ok",
        "docs_url": str(_table(report.get("project")).get("docs_url") or ""),
        "repo_url": str(github.get("url") or ""),
        "all_downloads": _counter(totals, "all_downloads"),
        "stars": _counter(github, "stars"),
        "citations": sum(by_doi.values()) if by_doi else _counter(totals, "citations"),
        "antics_visitor_days": _counter(antics, "visitor_days"),
        "antics_pageviews": _counter(antics, "pageviews"),
        "antics_dashboard_url": str(antics.get("dashboard_url") or ""),
        "updated_utc": str(report.get("updated_utc") or ""),
    }
    if by_doi:
        figures["citations_by_doi"] = by_doi
    return figures


def _last_figures(row: dict[str, Any]) -> dict[str, Any]:
    """The same columns of a published row. ``updated_utc`` keeps naming their report."""
    texts = ("docs_url", "repo_url", "antics_dashboard_url", "updated_utc")
    counters = ("all_downloads", "stars", "citations", "antics_visitor_days", "antics_pageviews")
    figures: dict[str, Any] = {
        "status": "cached",
        **{key: str(row.get(key) or "") for key in texts},
        **{key: _counter(row, key) for key in counters},
    }
    if by_doi := _table(row.get("citations_by_doi")):
        figures["citations_by_doi"] = {doi: _counter(by_doi, doi) for doi in by_doi}
    return figures


def _read_figures(
    slug: str, read: Callable[[Any], dict[str, Any]], document: Any
) -> dict[str, Any] | None:
    """Read a document that is there, and name the project when it cannot be used."""
    if document is None:
        return None
    try:
        return read(document)
    except ValueError as exc:
        print(f"[warn] ignoring a report of {slug}: {exc}", file=sys.stderr)
        return None


def _repository(url: str) -> str | None:
    """Host, owner and name of the repository behind an address, all in lowercase."""
    parts = urlsplit(url.strip().lower())
    host = parts.netloc.removeprefix("www.")
    path = [part for part in parts.path.split("/") if part]
    if host == "github.com":
        path = path[:2]
    elif "-" in path:
        # Other forges nest groups, and put their own pages behind a dash.
        path = path[: path.index("-")]
    if not host or len(path) < 2:
        return None
    return f"{host}/{'/'.join(path).removesuffix('.git')}"


def _last_row(
    pref: RollupProjectRef, projects: tuple[RollupProjectRef, ...], rows: list[dict[str, Any]]
) -> dict[str, Any] | None:
    """The row an earlier run published for a project.

    Slugs are short names that two projects can share, so they decide nothing here. The address of
    the report does, or the repository when it holds this project alone.
    """
    for row in rows:
        if row.get("stats_json_url") == pref.stats_json_url:
            return row
    repo = _repository(pref.repo_url)
    if repo is None:
        return None
    candidates = [row for row in rows if _repository(str(row.get("repo_url") or "")) == repo]
    projects_there = [p for p in projects if _repository(p.repo_url) == repo]
    if len(candidates) != 1 or len(projects_there) != 1:
        return None
    taken = {p.stats_json_url for p in projects}
    return None if candidates[0].get("stats_json_url") in taken else candidates[0]


def _local_report(
    pref: RollupProjectRef, projects: tuple[RollupProjectRef, ...], local_map: dict[str, Any]
) -> Any | None:
    """The local report of a project.

    It is listed by its repository, or by its slug when no other project has that slug.
    """
    repo = _repository(pref.repo_url)
    if repo in local_map:
        return local_map[repo]
    same_slug = sum(p.slug == pref.slug for p in projects)
    return local_map.get(pref.slug) if same_slug == 1 else None


def _project_row(
    pref: RollupProjectRef,
    fetcher: JsonFetcher,
    local_report: Any | None,
    last_row: dict[str, Any] | None,
) -> dict[str, Any]:
    """One row per configured project: this run's report, or the figures of its last one."""
    figures = _read_figures(pref.slug, _reported_figures, fetcher(pref.stats_json_url, None, 20))
    if figures is None and local_report is not None:
        local = read_json_object(Path(local_report))
        figures = _read_figures(pref.slug, _reported_figures, local)
    if figures is None:
        figures = _read_figures(pref.slug, _last_figures, last_row)
    described = {
        "docs_url": pref.docs_url,
        "repo_url": pref.repo_url,
        "role": pref.role,
        "area": pref.area,
        "since": pref.since,
        "note": pref.note,
    }
    return {
        "name": pref.name,
        "slug": pref.slug,
        "category": pref.category,
        "status": "error",
        "stats_json_url": pref.stats_json_url,
        "docs_url": "",
        "repo_url": "",
        "all_downloads": 0,
        "stars": 0,
        "citations": 0,
        "antics_visitor_days": 0,
        "antics_pageviews": 0,
        "antics_dashboard_url": "",
        "updated_utc": "",
        **(figures or {}),
        **{key: value for key, value in described.items() if value},
    }


def _rollup_totals(rows: list[dict[str, Any]]) -> dict[str, Any]:
    by_doi: dict[str, int] = {}
    for row in rows:
        for doi, count in row.get("citations_by_doi", {}).items():
            by_doi[doi] = max(by_doi.get(doi, 0), count)
    # A project that names no DOI has nothing to share, so its own total counts as it is
    without_doi = sum(row["citations"] for row in rows if "citations_by_doi" not in row)
    totals: dict[str, Any] = {
        "project_count": len(rows),
        "ok_count": sum(1 for row in rows if row["status"] == "ok"),
        "all_downloads": sum(row["all_downloads"] for row in rows),
        "stars": sum(row["stars"] for row in rows),
        "unique_doi_count": len(by_doi),
        "citations": sum(by_doi.values()) + without_doi,
        "antics_visitor_days": sum(row["antics_visitor_days"] for row in rows),
        "antics_pageviews": sum(row["antics_pageviews"] for row in rows),
    }
    maintainer_count = sum(1 for row in rows if _is_owned_maintainer_role(row.get("role", "")))
    if maintainer_count > 0:
        totals["maintainer_count"] = maintainer_count
    return totals


def run_rollup(
    cfg: RollupConfig,
    fetcher: JsonFetcher = fetch_json,
    now_utc: str | None = None,
    local_map: dict[str, Any] | None = None,
    gaps: Gaps | None = None,
) -> dict[str, Any]:
    gaps = Gaps() if gaps is None else gaps
    # A report can move with its site, whose address the manifest names
    allow_redirects_to(url for p in cfg.projects for url in (p.stats_json_url, p.docs_url))
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    json_abs = cfg.root_dir / cfg.json_path

    # Projects and contributions that do not answer in this run keep their last figures
    previous = read_json_object(json_abs)
    last_rows = [row for row in _tables(_table(previous).get("projects")) if has_figures(row)]
    rows = [
        _project_row(
            pref,
            fetcher,
            _local_report(pref, cfg.projects, local_map or {}),
            _last_row(pref, cfg.projects, last_rows),
        )
        for pref in cfg.projects
    ]
    for row in rows:
        gaps.add(row["name"], row, stamp="updated_utc")
    rollup: dict[str, Any] = {
        "schema_version": 2,
        "updated_utc": now,
        "rollup": {
            "title": cfg.title,
            "scope": cfg.scope,
            "description": cfg.description,
        },
        "projects": rows,
        "totals": _rollup_totals(rows),
    }

    if cfg.contributor is not None and (cfg.contributions or cfg.discovery.enabled):
        c_rows, c_totals = collect_upstream_contributions(
            contributor=cfg.contributor,
            specs=cfg.contributions,
            discovery=cfg.discovery,
            fetcher=fetcher,
            previous=contribution_rows(previous, cfg.contributor.handle),
            now_utc=now,
            gaps=gaps,
        )
        rollup["contributor"] = {
            "handle": cfg.contributor.handle,
            "name": cfg.contributor.name,
            "orcid": cfg.contributor.orcid,
            "url": cfg.contributor.url,
            "summary": cfg.contributor.summary,
        }
        rollup["contributions"] = c_rows
        rollup["contributions_totals"] = c_totals

    document = json.dumps(rollup, indent=2) + "\n"
    atomic_write_text(json_abs, document)
    if cfg.capnp_path is not None:
        drop_outdated_names(cfg.root_dir / cfg.capnp_path, document)

    if cfg.svg_path is not None:
        atomic_write_text(cfg.root_dir / cfg.svg_path, render_rollup_svg(rollup))

    # Without any project left these files are written too, or they would keep the old names
    c_snap = contributions_from_rollup(rollup)
    if cfg.contributions_svg_path is not None:
        atomic_write_text(
            cfg.root_dir / cfg.contributions_svg_path, render_contributions_svg(c_snap)
        )
    if cfg.cv is not None:
        write_cv_outputs(c_snap, cfg.root_dir, cfg.cv)

    if cfg.format != "json":
        atomic_write_text(cfg.root_dir / cfg.page_path, render_rollup_page(cfg, rollup))

    return rollup
