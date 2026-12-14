"""Scoped portfolio rollups aggregating live per-project stats.json snapshots."""

from __future__ import annotations

import datetime as dt
import json
from typing import Any

from meerkat.config import RollupConfig
from meerkat.contributions import (
    collect_upstream_contributions,
    contributions_from_rollup,
    write_cv_outputs,
)
from meerkat.http import JsonFetcher, fetch_json
from meerkat.render import render_rollup_page
from meerkat.svg import render_contributions_svg, render_rollup_svg


def _is_owned_maintainer_role(role: str) -> bool:
    r = role.strip().lower()
    return any(
        tok in r for tok in ("creator", "maintainer", "lead", "owner", "author")
    ) or r == "core"


def _extract_project_summary(
    name: str,
    slug: str,
    stats_url: str,
    docs_url: str,
    repo_url: str,
    category: str,
    payload: dict[str, Any] | None,
    *,
    role: str = "",
    area: str = "",
    since: str = "",
    note: str = "",
) -> tuple[dict[str, Any], dict[str, int]]:
    """Extract normalized project metrics + unique own-DOI citation map."""
    own_doi_cites: dict[str, int] = {}
    role_fields = {
        k: v for k, v in (("role", role), ("area", area), ("since", since), ("note", note)) if v
    }
    if not isinstance(payload, dict) or not any(
        isinstance(payload.get(key), dict) and payload[key]
        for key in ("totals", "github", "scholarly", "antics")
    ):
        return (
            {
                "name": name,
                "slug": slug,
                "category": category,
                "status": "error",
                "stats_json_url": stats_url,
                "docs_url": docs_url,
                "repo_url": repo_url,
                "all_downloads": 0,
                "stars": 0,
                "citations": 0,
                "antics_visitor_days": 0,
                "antics_pageviews": 0,
                "antics_dashboard_url": "",
                "updated_utc": "",
                **role_fields,
            },
            own_doi_cites,
        )

    totals = payload.get("totals", {}) if isinstance(payload.get("totals"), dict) else {}
    github = payload.get("github", {}) if isinstance(payload.get("github"), dict) else {}
    sch = payload.get("scholarly", {}) if isinstance(payload.get("scholarly"), dict) else {}
    antics = payload.get("antics", {}) if isinstance(payload.get("antics"), dict) else {}
    proj = payload.get("project", {}) if isinstance(payload.get("project"), dict) else {}

    works = sch.get("works", [])
    if isinstance(works, list) and works:
        for w in works:
            if isinstance(w, dict) and w.get("own", True) and w.get("doi"):
                doi = str(w["doi"]).strip().lower()
                cites = int(
                    w.get("citations")
                    or max(
                        int(w.get("crossref_citations", 0)),
                        int(w.get("openalex_citations", 0)),
                    )
                )
                own_doi_cites[doi] = max(own_doi_cites.get(doi, 0), cites)
        proj_cites = sum(own_doi_cites.values())
    elif sch.get("doi"):
        # Legacy rsx-rs stats.json compatibility
        doi = str(sch["doi"]).strip().lower()
        cites = max(
            int(sch.get("crossref_citations", 0)),
            int(sch.get("openalex_citations", 0)),
        )
        own_doi_cites[doi] = cites
        proj_cites = cites
    else:
        proj_cites = int(totals.get("citations", 0))

    resolved_docs = docs_url or str(proj.get("docs_url", ""))
    resolved_repo = repo_url or str(github.get("url", ""))
    return (
        {
            "name": name,
            "slug": slug,
            "category": category,
            "status": "ok",
            "stats_json_url": stats_url,
            "docs_url": resolved_docs,
            "repo_url": resolved_repo,
            "all_downloads": int(totals.get("all_downloads", 0)),
            "stars": int(github.get("stars", 0)),
            "citations": proj_cites,
            "antics_visitor_days": int(antics.get("visitor_days", 0)),
            "antics_pageviews": int(antics.get("pageviews", 0)),
            "antics_dashboard_url": str(antics.get("dashboard_url", "")),
            "updated_utc": str(payload.get("updated_utc", "")),
            **role_fields,
        },
        own_doi_cites,
    )


def run_rollup(
    cfg: RollupConfig,
    fetcher: JsonFetcher = fetch_json,
    now_utc: str | None = None,
    local_map: dict[str, Any] | None = None,
) -> dict[str, Any]:
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    rows: list[dict[str, Any]] = []
    dedup_doi_cites: dict[str, int] = {}

    for pref in cfg.projects:
        payload = fetcher(pref.stats_json_url, None, 20)
        if not isinstance(payload, dict) and local_map and pref.slug in local_map:
            from pathlib import Path

            lp = Path(local_map[pref.slug])
            if lp.is_file():
                payload = json.loads(lp.read_text(encoding="utf-8"))
        row, own_cites = _extract_project_summary(
            name=pref.name,
            slug=pref.slug,
            stats_url=pref.stats_json_url,
            docs_url=pref.docs_url,
            repo_url=pref.repo_url,
            category=pref.category,
            payload=payload if isinstance(payload, dict) else None,
            role=pref.role,
            area=pref.area,
            since=pref.since,
            note=pref.note,
        )
        rows.append(row)
        for doi, count in own_cites.items():
            dedup_doi_cites[doi] = max(dedup_doi_cites.get(doi, 0), count)

    maintainer_count = sum(1 for r in rows if _is_owned_maintainer_role(str(r.get("role", ""))))
    totals_dict: dict[str, Any] = {
        "project_count": len(rows),
        "ok_count": sum(1 for r in rows if r["status"] == "ok"),
        "all_downloads": sum(int(r["all_downloads"]) for r in rows),
        "stars": sum(int(r["stars"]) for r in rows),
        "unique_doi_count": len(dedup_doi_cites),
        "citations": sum(dedup_doi_cites.values()),
        "antics_visitor_days": sum(int(r["antics_visitor_days"]) for r in rows),
        "antics_pageviews": sum(int(r["antics_pageviews"]) for r in rows),
    }
    if maintainer_count > 0:
        totals_dict["maintainer_count"] = maintainer_count
    rollup: dict[str, Any] = {
        "schema_version": 2,
        "updated_utc": now,
        "rollup": {
            "title": cfg.title,
            "scope": cfg.scope,
            "description": cfg.description,
        },
        "projects": rows,
        "totals": totals_dict,
    }

    json_abs = cfg.root_dir / cfg.json_path
    prev_contribs: dict[str, dict[str, Any]] = {}
    if json_abs.is_file():
        try:
            old_rollup = json.loads(json_abs.read_text(encoding="utf-8"))
            for item in old_rollup.get("contributions", []):
                if isinstance(item, dict) and item.get("repo"):
                    prev_contribs[str(item["repo"]).lower()] = item
        except Exception:
            prev_contribs = {}

    if cfg.contributor is not None and (cfg.contributions or cfg.discovery.enabled):
        c_rows, c_totals = collect_upstream_contributions(
            contributor=cfg.contributor,
            specs=cfg.contributions,
            discovery=cfg.discovery,
            fetcher=fetcher,
            previous=prev_contribs,
            now_utc=now,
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

    json_abs.parent.mkdir(parents=True, exist_ok=True)
    json_abs.write_text(json.dumps(rollup, indent=2) + "\n", encoding="utf-8")

    if cfg.svg_path is not None:
        svg_abs = cfg.root_dir / cfg.svg_path
        svg_abs.parent.mkdir(parents=True, exist_ok=True)
        svg_abs.write_text(render_rollup_svg(rollup), encoding="utf-8")

    if rollup.get("contributions"):
        c_snap = contributions_from_rollup(rollup)
        if cfg.contributions_svg_path is not None:
            c_svg_abs = cfg.root_dir / cfg.contributions_svg_path
            c_svg_abs.parent.mkdir(parents=True, exist_ok=True)
            c_svg_abs.write_text(render_contributions_svg(c_snap), encoding="utf-8")
        if cfg.cv is not None:
            write_cv_outputs(c_snap, cfg.root_dir, cfg.cv)

    if cfg.format != "json":
        page_abs = cfg.root_dir / cfg.page_path
        page_abs.parent.mkdir(parents=True, exist_ok=True)
        page_abs.write_text(render_rollup_page(cfg, rollup), encoding="utf-8")

    return rollup
