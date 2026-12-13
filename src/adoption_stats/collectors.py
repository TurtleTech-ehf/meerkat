"""Public aggregate API collectors (zero runtime telemetry)."""

from __future__ import annotations

import os
from typing import Any

from adoption_stats.config import AnticsConfig, DoiSpec, ZenodoSpec
from adoption_stats.http import JsonFetcher, fetch_json


def _ok(data: dict[str, Any], now: str, ok: bool) -> dict[str, Any]:
    out = dict(data)
    out["status"] = "ok" if ok else ("cached" if data else "error")
    out["fetched_at"] = now if ok else data.get("fetched_at", now)
    return out


def collect_crate(
    name: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    data = fetcher(f"https://crates.io/api/v1/crates/{name}", None, 20)
    if not isinstance(data, dict) or "crate" not in data:
        out = dict(prev)
        out.setdefault("name", name)
        out.setdefault("url", f"https://crates.io/crates/{name}")
        out.setdefault("latest_version", "n/a")
        out.setdefault("downloads", 0)
        out.setdefault("recent_downloads", 0)
        out.setdefault("versions", 0)
        return _ok(out, now, False)
    c = data["crate"]
    return _ok(
        {
            "name": name,
            "latest_version": c.get("max_stable_version")
            or c.get("newest_version")
            or prev.get("latest_version", "n/a"),
            "downloads": int(c.get("downloads", 0)),
            "recent_downloads": int(c.get("recent_downloads") or 0),
            "versions": len(data.get("versions", [])),
            "url": f"https://crates.io/crates/{name}",
        },
        now,
        True,
    )


def collect_pypi(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    meta = fetcher(f"https://pypi.org/pypi/{pkg}/json", None, 20)
    recent = fetcher(f"https://pypistats.org/api/packages/{pkg}/recent", None, 20)
    overall = fetcher(
        f"https://pypistats.org/api/packages/{pkg}/overall?mirrors=false", None, 20
    )

    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://pypi.org/project/{pkg}/"
    any_ok = False
    if isinstance(meta, dict) and "info" in meta:
        any_ok = True
        out["latest_version"] = meta["info"].get("version", out.get("latest_version", "n/a"))
        out["releases"] = len(meta.get("releases", {}))
    if isinstance(recent, dict) and "data" in recent:
        any_ok = True
        out["last_day"] = int(recent["data"].get("last_day", 0))
        out["last_week"] = int(recent["data"].get("last_week", 0))
        out["last_month"] = int(recent["data"].get("last_month", 0))
    if isinstance(overall, dict) and isinstance(overall.get("data"), list):
        any_ok = True
        out["downloads"] = sum(
            int(row.get("downloads", 0))
            for row in overall["data"]
            if row.get("category") == "without_mirrors"
        )

    out.setdefault("latest_version", "n/a")
    out.setdefault("releases", 0)
    out.setdefault("downloads", 0)
    out.setdefault("last_month", 0)
    out.setdefault("last_week", 0)
    out.setdefault("last_day", 0)
    return _ok(out, now, any_ok)


def collect_conda_forge(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    data = fetcher(f"https://api.anaconda.org/package/conda-forge/{pkg}", None, 20)
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://anaconda.org/conda-forge/{pkg}"
    if isinstance(data, dict) and ("files" in data or "latest_version" in data):
        files = data.get("files") if isinstance(data.get("files"), list) else []
        ndownloads = sum(int(f.get("ndownloads", 0)) for f in files if isinstance(f, dict))
        if ndownloads == 0 and "ndownloads" in data:
            ndownloads = int(data.get("ndownloads", 0))
        out["downloads"] = ndownloads
        out["latest_version"] = str(data.get("latest_version") or out.get("latest_version", "n/a"))
        versions = data.get("versions") if isinstance(data.get("versions"), list) else []
        out["versions"] = len(versions)
        platforms = sorted(
            {
                str(f.get("attrs", {}).get("subdir", ""))
                for f in files
                if isinstance(f, dict) and isinstance(f.get("attrs"), dict) and f["attrs"].get("subdir")
            }
        )
        out["platforms"] = platforms
        return _ok(out, now, True)

    out.setdefault("downloads", 0)
    out.setdefault("latest_version", "n/a")
    out.setdefault("versions", 0)
    out.setdefault("platforms", [])
    return _ok(out, now, False)


def collect_npm(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    meta = fetcher(f"https://registry.npmjs.org/{pkg}/latest", None, 20)
    dl = fetcher(f"https://api.npmjs.org/downloads/point/last-month/{pkg}", None, 20)
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://www.npmjs.com/package/{pkg}"
    any_ok = False
    if isinstance(meta, dict) and "version" in meta:
        any_ok = True
        out["latest_version"] = str(meta["version"])
    if isinstance(dl, dict) and "downloads" in dl:
        any_ok = True
        out["last_month"] = int(dl["downloads"])
        out["downloads"] = max(int(out.get("downloads", 0)), int(dl["downloads"]))
    out.setdefault("latest_version", "n/a")
    out.setdefault("last_month", 0)
    out.setdefault("downloads", 0)
    return _ok(out, now, any_ok)


def collect_cran(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    month = fetcher(f"https://cranlogs.r-pkg.org/downloads/total/last-month/{pkg}", None, 20)
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://cran.r-project.org/package={pkg}"
    any_ok = False
    if isinstance(month, list) and month and isinstance(month[0], dict):
        any_ok = True
        out["last_month"] = int(month[0].get("downloads", 0))
        out["downloads"] = max(int(out.get("downloads", 0)), out["last_month"])
    out.setdefault("latest_version", "n/a")
    out.setdefault("last_month", 0)
    out.setdefault("downloads", 0)
    return _ok(out, now, any_ok)


def collect_github(
    repo: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    headers: dict[str, str] = {}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"

    meta = fetcher(f"https://api.github.com/repos/{repo}", headers or None, 20)
    releases = fetcher(
        f"https://api.github.com/repos/{repo}/releases?per_page=100", headers or None, 20
    )
    contributors = fetcher(
        f"https://api.github.com/repos/{repo}/contributors?per_page=100", headers or None, 20
    )

    out = dict(prev)
    out["repo"] = repo
    out["url"] = f"https://github.com/{repo}"
    any_ok = False
    if isinstance(meta, dict) and "stargazers_count" in meta:
        any_ok = True
        out["stars"] = int(meta.get("stargazers_count", 0))
        out["forks"] = int(meta.get("forks_count", 0))
        out["watchers"] = int(meta.get("subscribers_count", 0))
        out["open_issues"] = int(meta.get("open_issues_count", 0))
    if isinstance(releases, list):
        any_ok = True
        out["release_count"] = len(releases)
        out["latest_tag"] = releases[0].get("tag_name", "n/a") if releases else "n/a"
        out["release_downloads"] = sum(
            int(asset.get("download_count", 0))
            for rel in releases
            if isinstance(rel, dict)
            for asset in rel.get("assets", [])
            if isinstance(asset, dict)
        )
    if isinstance(contributors, list):
        any_ok = True
        out["contributors"] = len(contributors)

    for key in (
        "stars",
        "forks",
        "watchers",
        "open_issues",
        "release_count",
        "release_downloads",
        "contributors",
    ):
        out.setdefault(key, 0)
    out.setdefault("latest_tag", "n/a")
    return _ok(out, now, any_ok)


def collect_scholarly(
    dois: tuple[DoiSpec, ...],
    zenodo_specs: tuple[ZenodoSpec, ...],
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    prev_works = {
        w["doi"]: w
        for w in prev.get("works", [])
        if isinstance(w, dict) and isinstance(w.get("doi"), str)
    }
    prev_zenodo = {
        str(z["record_id"]): z
        for z in prev.get("zenodo", [])
        if isinstance(z, dict) and z.get("record_id") is not None
    }

    works: list[dict[str, Any]] = []
    any_ok = False
    for spec in dois:
        p = prev_works.get(spec.doi, {})
        crossref = fetcher(f"https://api.crossref.org/works/{spec.doi}", None, 20)
        openalex = fetcher(f"https://api.openalex.org/works/https://doi.org/{spec.doi}", None, 20)
        entry = {
            "doi": spec.doi,
            "label": spec.label,
            "kind": spec.kind,
            "own": spec.own,
            "crossref_citations": int(p.get("crossref_citations", 0)),
            "openalex_citations": int(p.get("openalex_citations", 0)),
        }
        w_ok = False
        if isinstance(crossref, dict) and isinstance(crossref.get("message"), dict):
            w_ok = True
            entry["crossref_citations"] = int(
                crossref["message"].get("is-referenced-by-count", 0)
            )
        if isinstance(openalex, dict) and "cited_by_count" in openalex:
            w_ok = True
            entry["openalex_citations"] = int(openalex.get("cited_by_count", 0))
        entry["citations"] = max(entry["crossref_citations"], entry["openalex_citations"])
        any_ok = any_ok or w_ok
        works.append(_ok(entry, now, w_ok))

    zenodo_rows: list[dict[str, Any]] = []
    for zspec in zenodo_specs:
        pz = prev_zenodo.get(zspec.record_id, {})
        zdata = fetcher(f"https://zenodo.org/api/records/{zspec.record_id}", None, 20)
        zrow = {
            "record_id": zspec.record_id,
            "doi": f"10.5281/zenodo.{zspec.record_id}",
            "label": zspec.label,
            "note": zspec.note,
            "unique_downloads": int(pz.get("unique_downloads", 0)),
            "unique_views": int(pz.get("unique_views", 0)),
        }
        z_ok = False
        if isinstance(zdata, dict) and isinstance(zdata.get("stats"), dict):
            z_ok = True
            s = zdata["stats"]
            zrow["unique_downloads"] = int(s.get("unique_downloads") or s.get("downloads") or 0)
            zrow["unique_views"] = int(s.get("unique_views") or s.get("views") or 0)
        any_ok = any_ok or z_ok
        zenodo_rows.append(_ok(zrow, now, z_ok))

    total_citations = sum(w["citations"] for w in works if w.get("own", True))
    total_zenodo_downloads = sum(z["unique_downloads"] for z in zenodo_rows)
    total_zenodo_views = sum(z["unique_views"] for z in zenodo_rows)

    return _ok(
        {
            "works": works,
            "zenodo": zenodo_rows,
            "total_citations": total_citations,
            "zenodo_downloads": total_zenodo_downloads,
            "zenodo_views": total_zenodo_views,
        },
        now,
        any_ok or (not dois and not zenodo_specs),
    )


def _normalize_breakdown(rows: Any, limit: int = 5) -> list[dict[str, Any]]:
    if not isinstance(rows, list):
        return []
    out: list[dict[str, Any]] = []
    for row in rows[:limit]:
        if not isinstance(row, dict):
            continue
        label = str(
            row.get("dimension")
            or row.get("label")
            or row.get("name")
            or row.get("path")
            or row.get("key")
            or ""
        )
        visitors = int(
            row.get("visitor_days")
            or row.get("visitors")
            or row.get("count")
            or row.get("views")
            or 0
        )
        pageviews = int(row.get("pageviews") or row.get("views") or visitors)
        if label:
            out.append({"label": label, "visitors": visitors, "pageviews": pageviews})
    return out


def collect_antics(
    cfg: AnticsConfig,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    """Fetch weekly public snapshot from Antics /api/d/{token} or /share/{token}/overview."""
    out = dict(prev)
    out["mode"] = cfg.mode
    out["period"] = cfg.period
    out["embed"] = cfg.embed
    if cfg.domain:
        out["domain"] = cfg.domain

    if not cfg.share_token:
        out.setdefault("dashboard_url", cfg.dashboard_url or cfg.dashboard_base)
        out.setdefault("visitor_days", 0)
        out.setdefault("pageviews", 0)
        out.setdefault("top_pages", [])
        out.setdefault("top_sources", [])
        out.setdefault("top_countries", [])
        return _ok(out, now, True)

    if cfg.mode == "dashboard":
        api_url = f"{cfg.api_base}/api/d/{cfg.share_token}?period={cfg.period}"
        default_dash_url = f"{cfg.api_base}/d/{cfg.share_token}"
    else:
        api_url = f"{cfg.api_base}/share/{cfg.share_token}/overview?period={cfg.period}"
        default_dash_url = f"{cfg.dashboard_base}/share/{cfg.share_token}"

    out["dashboard_url"] = cfg.dashboard_url or default_dash_url
    if cfg.widget_url:
        out["widget_url"] = cfg.widget_url

    data = fetcher(api_url, None, 20)
    if not isinstance(data, dict):
        out.setdefault("visitor_days", 0)
        out.setdefault("pageviews", 0)
        out.setdefault("top_pages", [])
        out.setdefault("top_sources", [])
        out.setdefault("top_countries", [])
        return _ok(out, now, False)

    if cfg.mode == "dashboard":
        # PublicBody from src/api/dashboards.rs (/api/d/{token})
        traffic = data.get("traffic") if isinstance(data.get("traffic"), dict) else {}
        out["title"] = str(data.get("title") or out.get("title", ""))
        out["start"] = str(data.get("start") or "")
        out["end"] = str(data.get("end") or "")
        out["visitor_days"] = int(traffic.get("visitors", 0))
        out["pageviews"] = int(traffic.get("pageviews", 0))
        out["top_pages"] = _normalize_breakdown(data.get("pages"))
        out["top_sources"] = _normalize_breakdown(data.get("sources"))
        out["top_countries"] = _normalize_breakdown(data.get("countries"))
    else:
        # PublicOverviewResponse from src/dashboard/shared.rs (/share/{token}/overview)
        ov = data.get("overview") if isinstance(data.get("overview"), dict) else {}
        summary = ov.get("summary") if isinstance(ov.get("summary"), dict) else {}
        out["domain"] = str(data.get("domain") or out.get("domain", ""))
        out["title"] = str(data.get("title") or out.get("title", ""))
        out["visitor_days"] = int(
            summary.get("visitor_days") or summary.get("unique_visitors") or 0
        )
        out["pageviews"] = int(summary.get("total_pageviews", 0))
        out["top_pages"] = _normalize_breakdown(ov.get("top_pages"))
        out["top_sources"] = _normalize_breakdown(ov.get("top_sources"))
        out["top_countries"] = _normalize_breakdown(ov.get("top_countries"))

    return _ok(out, now, True)
