"""Public aggregate API collectors (zero runtime telemetry)."""

from __future__ import annotations

import os
import sys
from collections.abc import Callable, Iterator
from typing import Any, NamedTuple
from urllib.parse import quote

from meerkat.config import AnticsConfig, DoiSpec, ZenodoSpec
from meerkat.http import (
    JsonFetcher,
    fetch_folded_json,
    fetch_json,
    is_path_segment,
    validate_remote_url,
)


def _ok(data: dict[str, Any], now: str, ok: bool, prev: dict[str, Any]) -> dict[str, Any]:
    """Stamp a row: ``ok`` when measured now, ``cached`` while ``prev`` was, else ``error``."""
    kept = bool(prev) and prev.get("status", "ok") in ("ok", "cached")
    out = dict(data)
    out["status"] = "ok" if ok else ("cached" if kept else "error")
    out["fetched_at"] = now if ok else (prev.get("fetched_at") or now)
    return out


def _counted(prev: dict[str, Any]) -> dict[str, Any]:
    """An earlier package row, when it has a count to keep.

    Older versions also called a row measured when only the name of the package was known.
    """
    return prev if _count(prev.get("downloads")) or _count(prev.get("last_month")) else {}


def _count(value: Any) -> int | None:
    """A counter of a reply, or ``None`` when the reply does not carry it."""
    if isinstance(value, bool) or not isinstance(value, int):
        return None
    return max(value, 0)


def _update(row: dict[str, Any], key: str, value: Any) -> bool:
    """Take over a counter the reply carries. A reply without it keeps the last measured value."""
    fresh = _count(value)
    if fresh is None:
        return False
    row[key] = fresh
    return True


def _table(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _tables(value: Any) -> list[dict[str, Any]]:
    return [row for row in value if isinstance(row, dict)] if isinstance(value, list) else []


def is_github_slug(repo: str) -> bool:
    """Whether ``repo`` names one GitHub repository as ``owner/name``.

    Anything else could lead a request that carries the token to another endpoint of the API.
    """
    owner, slash, name = repo.partition("/")
    return bool(slash) and is_path_segment(owner) and is_path_segment(name)


def collect_crate(
    name: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    data = _table(fetcher(f"https://crates.io/api/v1/crates/{name}", None, 20))
    out = dict(prev)
    out["name"] = name
    out["url"] = f"https://crates.io/crates/{name}"
    crate = data.get("crate")
    ok = False
    if isinstance(crate, dict):
        out["latest_version"] = (
            crate.get("max_stable_version")
            or crate.get("newest_version")
            or out.get("latest_version", "n/a")
        )
        ok = _update(out, "downloads", crate.get("downloads"))
        _update(out, "recent_downloads", crate.get("recent_downloads"))
        if isinstance(data.get("versions"), list):
            out["versions"] = len(data["versions"])

    out.setdefault("latest_version", "n/a")
    for key in ("downloads", "recent_downloads", "versions"):
        out.setdefault(key, 0)
    return _ok(out, now, ok, _counted(prev))


def _release_names(releases: Iterator[Any]) -> dict[str, None]:
    """The releases without their files, of which a package can have many thousands."""
    return {name: None for name, _files in releases}


def collect_pypi(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    url = f"https://pypi.org/pypi/{pkg}/json"
    meta = _table(
        fetch_folded_json(url, "releases", _release_names)
        if fetcher is fetch_json
        else fetcher(url, None, 20)
    )
    recent = _table(fetcher(f"https://pypistats.org/api/packages/{pkg}/recent", None, 20))
    overall = _table(
        fetcher(f"https://pypistats.org/api/packages/{pkg}/overall?mirrors=false", None, 20)
    )

    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://pypi.org/project/{pkg}/"
    if isinstance(meta.get("info"), dict):
        out["latest_version"] = meta["info"].get("version") or out.get("latest_version", "n/a")
        if isinstance(meta.get("releases"), dict):
            out["releases"] = len(meta["releases"])
    months = _table(recent.get("data"))
    for key in ("last_day", "last_week"):
        _update(out, key, months.get(key))
    # The page shows both counts, and neither may be a zero that nobody measured
    has_recent = _update(out, "last_month", months.get("last_month"))
    has_total = False
    if isinstance(overall.get("data"), list):
        daily = [
            _count(row.get("downloads"))
            for row in overall["data"]
            if isinstance(row, dict) and row.get("category") == "without_mirrors"
        ]
        measured = [downloads for downloads in daily if downloads is not None]
        if measured:
            has_total = True
            out["downloads"] = sum(measured)

    out.setdefault("latest_version", "n/a")
    for key in ("releases", "downloads", "last_month", "last_week", "last_day"):
        out.setdefault(key, 0)
    return _ok(out, now, has_recent and has_total, _counted(prev))


def _file_counts(files: Iterator[Any]) -> list[dict[str, Any]]:
    """What the collector needs of each file. A popular package lists many thousands of them."""
    return [
        {
            "ndownloads": _table(file).get("ndownloads"),
            "attrs": {"subdir": _table(_table(file).get("attrs")).get("subdir")},
        }
        for file in files
    ]


def collect_conda_forge(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    url = f"https://api.anaconda.org/package/conda-forge/{pkg}"
    data = _table(
        fetch_folded_json(url, "files", _file_counts)
        if fetcher is fetch_json
        else fetcher(url, None, 20)
    )
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://anaconda.org/conda-forge/{pkg}"
    ok = isinstance(data.get("files"), list) or _count(data.get("ndownloads")) is not None
    if ok:
        listed = isinstance(data.get("files"), list)
        files = [f for f in data["files"] if isinstance(f, dict)] if listed else []
        downloads = sum(_count(f.get("ndownloads")) or 0 for f in files)
        if downloads:
            out["downloads"] = downloads
        else:
            _update(out, "downloads", data.get("ndownloads"))
        out["latest_version"] = str(data.get("latest_version") or out.get("latest_version", "n/a"))
        if isinstance(data.get("versions"), list):
            out["versions"] = len(data["versions"])
        if listed:
            subdirs = {_table(f.get("attrs")).get("subdir") for f in files}
            out["platforms"] = sorted(str(subdir) for subdir in subdirs if subdir)

    out.setdefault("latest_version", "n/a")
    out.setdefault("platforms", [])
    for key in ("downloads", "versions"):
        out.setdefault(key, 0)
    return _ok(out, now, ok, _counted(prev))


def collect_npm(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    meta = _table(fetcher(f"https://registry.npmjs.org/{pkg}/latest", None, 20))
    dl = _table(fetcher(f"https://api.npmjs.org/downloads/point/last-month/{pkg}", None, 20))
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://www.npmjs.com/package/{pkg}"
    if meta.get("version"):
        out["latest_version"] = str(meta["version"])
    ok = _update(out, "last_month", dl.get("downloads"))
    if ok:
        out["downloads"] = max(int(out.get("downloads", 0)), out["last_month"])

    out.setdefault("latest_version", "n/a")
    for key in ("last_month", "downloads"):
        out.setdefault(key, 0)
    return _ok(out, now, ok, _counted(prev))


def collect_cran(
    pkg: str,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher = fetch_json,
) -> dict[str, Any]:
    month = fetcher(f"https://cranlogs.r-pkg.org/downloads/total/last-month/{pkg}", None, 20)
    total = _table(month[0]) if isinstance(month, list) and month else {}
    out = dict(prev)
    out["name"] = pkg
    out["url"] = f"https://cran.r-project.org/package={pkg}"
    ok = _update(out, "last_month", total.get("downloads"))
    if ok:
        out["downloads"] = max(int(out.get("downloads", 0)), out["last_month"])

    out.setdefault("latest_version", "n/a")
    for key in ("last_month", "downloads"):
        out.setdefault(key, 0)
    return _ok(out, now, ok, _counted(prev))


# GitHub lists 100 releases per page, newest first. A run reads at most this many pages.
_RELEASE_PAGES = 10


class _Releases(NamedTuple):
    rows: list[Any]
    # Whether the list was read to its end. A run stops at the limit of pages.
    complete: bool
    # Whether every page that was asked for arrived.
    answered: bool = True


def _read_releases(fetch: Callable[[str], Any | None]) -> _Releases | None:
    """The releases of a repository, newest first.

    ``None`` when not even the first page arrived.
    """
    releases: list[Any] = []
    for page in range(1, _RELEASE_PAGES + 1):
        rows = fetch(f"/releases?per_page=100&page={page}")
        if not isinstance(rows, list):
            return _Releases(releases, False, answered=False) if releases else None
        releases.extend(rows)
        if len(rows) < 100:
            return _Releases(releases, True)
    return _Releases(releases, False)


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

    named = is_github_slug(repo)
    if not named:
        print(
            f"[warn] GitHub is not queried: {repo!r} is not an owner/name repository",
            file=sys.stderr,
        )

    def fetch(path: str) -> Any | None:
        if not named:
            return None
        return fetcher(f"https://api.github.com/repos/{repo}{path}", headers or None, 20)

    meta = _table(fetch(""))
    listed = _read_releases(fetch)
    contributors = fetch("/contributors?per_page=100")

    out = dict(prev)
    out["repo"] = repo
    out["url"] = f"https://github.com/{repo}"
    has_repo = _update(out, "stars", meta.get("stargazers_count"))
    if has_repo:
        _update(out, "forks", meta.get("forks_count"))
        _update(out, "watchers", meta.get("subscribers_count"))
        _update(out, "open_issues", meta.get("open_issues_count"))
    if listed is not None:
        releases, complete, _ = listed
        downloads = sum(
            _count(asset.get("download_count")) or 0
            for rel in releases
            for asset in _table(rel).get("assets") or []
            if isinstance(asset, dict)
        )
        # A list that was not read to its end can raise the last numbers, never lower them
        last = {} if complete else prev
        out["release_count"] = max(len(releases), _count(last.get("release_count")) or 0)
        out["latest_tag"] = (_table(releases[0]).get("tag_name") if releases else None) or "n/a"
        out["release_downloads"] = max(downloads, _count(last.get("release_downloads")) or 0)
    if isinstance(contributors, list):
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
    # GitHub lists no contributors for a very large repository, so they do not decide this.
    measured = has_repo and listed is not None and listed.answered
    return _ok(out, now, measured, prev)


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
    for spec in dois:
        p = prev_works.get(spec.doi, {})
        doi = quote(spec.doi, safe="/")
        crossref = _table(fetcher(f"https://api.crossref.org/works/{doi}", None, 20))
        openalex = _table(
            fetcher(f"https://api.openalex.org/works/https://doi.org/{doi}", None, 20)
        )
        datacite = _table(fetcher(f"https://api.datacite.org/dois/{doi}", None, 20))
        entry = {
            "doi": spec.doi,
            "label": spec.label,
            "kind": spec.kind,
            "own": spec.own,
            "crossref_citations": _count(p.get("crossref_citations")) or 0,
            "openalex_citations": _count(p.get("openalex_citations")) or 0,
            "datacite_citations": _count(p.get("datacite_citations")) or 0,
        }
        referenced = _table(crossref.get("message")).get("is-referenced-by-count")
        w_ok = _update(entry, "crossref_citations", referenced)
        w_ok |= _update(entry, "openalex_citations", openalex.get("cited_by_count"))
        attributes = _table(_table(datacite.get("data")).get("attributes"))
        w_ok |= _update(entry, "datacite_citations", attributes.get("citationCount"))
        entry["citations"] = max(
            entry["crossref_citations"], entry["openalex_citations"], entry["datacite_citations"]
        )
        works.append(_ok(entry, now, w_ok, p))

    zenodo_rows: list[dict[str, Any]] = []
    for zspec in zenodo_specs:
        pz = prev_zenodo.get(zspec.record_id, {})
        zdata = _table(fetcher(f"https://zenodo.org/api/records/{zspec.record_id}", None, 20))
        zrow = {
            "record_id": zspec.record_id,
            "doi": f"10.5281/zenodo.{zspec.record_id}",
            "label": zspec.label,
            "note": zspec.note,
            "unique_downloads": _count(pz.get("unique_downloads")) or 0,
            "unique_views": _count(pz.get("unique_views")) or 0,
        }
        s = _table(zdata.get("stats"))
        z_ok = _update(zrow, "unique_downloads", s.get("unique_downloads", s.get("downloads")))
        z_ok &= _update(zrow, "unique_views", s.get("unique_views", s.get("views")))
        zenodo_rows.append(_ok(zrow, now, z_ok, pz))

    statuses = {row["status"] for row in [*works, *zenodo_rows]}
    kept = prev | {"status": "cached"} if "cached" in statuses else {}
    out = {
        "works": works,
        "zenodo": zenodo_rows,
        "total_citations": sum(w["citations"] for w in works if w["own"]),
        "zenodo_downloads": sum(z["unique_downloads"] for z in zenodo_rows),
        "zenodo_views": sum(z["unique_views"] for z in zenodo_rows),
    }
    # Only the Rust client asks which fields of science cite a project
    if citing_fields := _tables(prev.get("citing_fields")):
        out["citing_fields"] = citing_fields
    return _ok(out, now, not statuses or "ok" in statuses, kept)


def _normalize_breakdown(rows: Any, limit: int = 5) -> list[dict[str, Any]]:
    if not isinstance(rows, list):
        return []

    def first(row: dict[str, Any], *keys: str) -> int:
        return next((n for n in (_count(row.get(key)) for key in keys) if n), 0)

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
        visitors = first(row, "visitor_days", "visitors", "count", "views")
        pageviews = first(row, "pageviews", "views") or visitors
        if label:
            out.append({"label": label, "visitors": visitors, "pageviews": pageviews})
    return out


def _antics_api_url(cfg: AnticsConfig) -> str | None:
    """The aggregate endpoint of a shared dashboard.

    ``None`` when a configured part could lead the request elsewhere: the token is one path
    segment and the period one query value.
    """
    if not is_path_segment(cfg.share_token) or "?" in cfg.api_base or "#" in cfg.api_base:
        return None
    try:
        validate_remote_url(cfg.api_base)
    except ValueError:
        return None
    period = quote(cfg.period, safe="")
    if cfg.mode == "dashboard":
        return f"{cfg.api_base}/api/d/{cfg.share_token}?period={period}"
    return f"{cfg.api_base}/share/{cfg.share_token}/overview?period={period}"


def _read_antics_reply(mode: str, data: dict[str, Any], out: dict[str, Any]) -> bool:
    """Read the parts of a dashboard that its owner shares.

    A part the reply leaves out is no longer shared and leaves the snapshot. A reply without
    any part is no measurement and changes nothing.
    """
    if mode == "dashboard":
        traffic = _table(data.get("traffic"))
        visitors = traffic.get("visitors")
        pageviews = traffic.get("pageviews")
        panels = [data.get(key) for key in ("pages", "sources", "countries")]
    else:
        overview = _table(data.get("overview"))
        summary = _table(overview.get("summary"))
        visitors = summary.get("visitor_days", summary.get("unique_visitors"))
        pageviews = summary.get("total_pageviews")
        panels = [overview.get(key) for key in ("top_pages", "top_sources", "top_countries")]
    measured = _update(out, "visitor_days", visitors)
    measured |= _update(out, "pageviews", pageviews)
    if not measured:
        if not any(isinstance(panel, list) for panel in panels):
            return False
        out["visitor_days"] = out["pageviews"] = 0

    out["title"] = str(data.get("title") or out.get("title", ""))
    if mode == "dashboard":
        out["start"] = str(data.get("start") or "")
        out["end"] = str(data.get("end") or "")
    else:
        out["domain"] = str(data.get("domain") or out.get("domain", ""))
    for key, panel in zip(("top_pages", "top_sources", "top_countries"), panels):
        out[key] = _normalize_breakdown(panel)
    return True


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
    if cfg.widget_url:
        out["widget_url"] = cfg.widget_url
    else:
        # Only the manifest names a widget, so removing it there withdraws its address
        out.pop("widget_url", None)
    if cfg.dashboard_url:
        out["dashboard_url"] = cfg.dashboard_url
    for key in ("visitor_days", "pageviews"):
        out.setdefault(key, 0)
    for key in ("top_pages", "top_sources", "top_countries"):
        out.setdefault(key, [])

    if not cfg.share_token:
        out.setdefault("dashboard_url", cfg.dashboard_base)
        out["status"] = "cached" if out["visitor_days"] or out["pageviews"] else "skipped"
        out.setdefault("fetched_at", now)
        return out

    api_url = _antics_api_url(cfg)
    if api_url is None:
        print(
            "[warn] Antics is not queried: api_base or share_token is not usable in a URL",
            file=sys.stderr,
        )
    if not cfg.dashboard_url and api_url is not None:
        out["dashboard_url"] = (
            f"{cfg.api_base}/d/{cfg.share_token}"
            if cfg.mode == "dashboard"
            else f"{cfg.dashboard_base}/share/{cfg.share_token}"
        )

    data = _table(fetcher(api_url, None, 20)) if api_url is not None else {}
    fresh = _read_antics_reply(cfg.mode, data, out)
    return _ok(out, now, fresh, prev)
