"""Orchestrate per-repository adoption-stats fetch, history, and artifact generation."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
from typing import Any

from adoption_stats.collectors import (
    collect_antics,
    collect_conda_forge,
    collect_cran,
    collect_crate,
    collect_github,
    collect_npm,
    collect_pypi,
    collect_scholarly,
)
from adoption_stats.config import ProjectConfig
from adoption_stats.http import JsonFetcher, fetch_json
from adoption_stats.render import render_project_page
from adoption_stats.svg import render_project_svg


def _load_previous(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except (json.JSONDecodeError, OSError):
        return {}


def _migrate_prev_map(prev: dict[str, Any], key: str) -> dict[str, dict[str, Any]]:
    """Support both legacy rsx-rs single-dict pypi layout and schema v1 name-keyed maps."""
    raw = prev.get(key, {})
    if not isinstance(raw, dict):
        return {}
    if "name" in raw and isinstance(raw["name"], str):
        return {raw["name"]: raw}
    out: dict[str, dict[str, Any]] = {}
    for k, v in raw.items():
        if isinstance(v, dict):
            name = str(v.get("name", k))
            out[name] = v
            out[k] = v
    return out


def run_fetch(
    cfg: ProjectConfig,
    fetcher: JsonFetcher = fetch_json,
    now_utc: str | None = None,
) -> dict[str, Any]:
    """Run all configured collectors, update history, and write JSON/SVG/docs outputs."""
    json_abs = cfg.root_dir / cfg.output.json_path
    svg_abs = cfg.root_dir / cfg.output.svg_path
    page_abs = cfg.root_dir / cfg.output.page_path

    prev = _load_previous(json_abs)
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    today = now[:10]

    prev_crates = _migrate_prev_map(prev, "crates")
    prev_pypi = _migrate_prev_map(prev, "pypi")
    prev_conda = _migrate_prev_map(prev, "conda_forge")
    prev_npm = _migrate_prev_map(prev, "npm")
    prev_cran = _migrate_prev_map(prev, "cran")

    crates = {
        name: collect_crate(name, prev_crates.get(name, {}), now, fetcher)
        for name in cfg.crates
    }
    pypi = {
        pkg: collect_pypi(pkg, prev_pypi.get(pkg, {}), now, fetcher) for pkg in cfg.pypi
    }
    conda_forge = {
        pkg: collect_conda_forge(pkg, prev_conda.get(pkg, {}), now, fetcher)
        for pkg in cfg.conda_forge
    }
    npm = {pkg: collect_npm(pkg, prev_npm.get(pkg, {}), now, fetcher) for pkg in cfg.npm}
    cran = {pkg: collect_cran(pkg, prev_cran.get(pkg, {}), now, fetcher) for pkg in cfg.cran}

    github: dict[str, Any] = {}
    if cfg.repo:
        github = collect_github(
            cfg.repo,
            prev.get("github", {}) if isinstance(prev.get("github"), dict) else {},
            now,
            fetcher,
        )

    prev_sch = prev.get("scholarly", {}) if isinstance(prev.get("scholarly"), dict) else {}
    scholarly = collect_scholarly(cfg.dois, cfg.zenodo, prev_sch, now, fetcher)

    antics: dict[str, Any] = {}
    if cfg.antics is not None:
        prev_ant = prev.get("antics", {}) if isinstance(prev.get("antics"), dict) else {}
        antics = collect_antics(cfg.antics, prev_ant, now, fetcher)

    crates_downloads = sum(int(v.get("downloads", 0)) for v in crates.values())
    pypi_downloads = sum(int(v.get("downloads", 0)) for v in pypi.values())
    conda_downloads = sum(int(v.get("downloads", 0)) for v in conda_forge.values())
    npm_downloads = sum(int(v.get("last_month", 0)) for v in npm.values())
    cran_downloads = sum(int(v.get("last_month", 0)) for v in cran.values())
    gh_release_downloads = int(github.get("release_downloads", 0)) if github else 0
    zenodo_downloads = int(scholarly.get("zenodo_downloads", 0))

    all_downloads = (
        crates_downloads
        + pypi_downloads
        + conda_downloads
        + npm_downloads
        + cran_downloads
        + gh_release_downloads
        + zenodo_downloads
    )

    # Check if every single configured collector errored with no cached fallback.
    statuses: list[str] = []
    for mapping in (crates, pypi, conda_forge, npm, cran):
        statuses.extend(str(v.get("status", "ok")) for v in mapping.values())
    if github:
        statuses.append(str(github.get("status", "ok")))
    if cfg.dois or cfg.zenodo:
        statuses.append(str(scholarly.get("status", "ok")))
    if antics and cfg.antics and cfg.antics.share_token:
        statuses.append(str(antics.get("status", "ok")))
    if statuses and all(s == "error" for s in statuses):
        raise RuntimeError("all configured collectors failed with no cached snapshot")

    history = [
        h
        for h in prev.get("history", [])
        if isinstance(h, dict) and h.get("date") != today
    ]
    hist_row: dict[str, Any] = {
        "date": today,
        "all_downloads": all_downloads,
        "crates_downloads": crates_downloads,
        "pypi_downloads": pypi_downloads,
        "conda_forge_downloads": conda_downloads,
        "github_releases": gh_release_downloads,
        "github_stars": int(github.get("stars", 0)) if github else 0,
        "citations": int(scholarly.get("total_citations", 0)),
    }
    if antics:
        hist_row["antics_visitor_days"] = int(antics.get("visitor_days", 0))
        hist_row["antics_pageviews"] = int(antics.get("pageviews", 0))
    history.append(hist_row)
    history = history[-cfg.output.history_limit :]

    stats: dict[str, Any] = {
        "schema_version": 1,
        "updated_utc": now,
        "project": {
            "name": cfg.name,
            "slug": cfg.slug,
            "docs_url": cfg.docs_url,
            "repo": cfg.repo,
        },
        "crates": crates,
        "pypi": pypi,
        "conda_forge": conda_forge,
        "npm": npm,
        "cran": cran,
        "github": github,
        "scholarly": scholarly,
        "antics": antics,
        "ecosystems": [
            {
                "channel": e.channel,
                "artifact": e.artifact,
                "latest": e.latest,
                "downloads_label": e.downloads_label,
                "notes": e.notes,
                "url": e.url,
            }
            for e in cfg.ecosystems
        ],
        "totals": {
            "all_downloads": all_downloads,
            "crates_downloads": crates_downloads,
            "pypi_downloads": pypi_downloads,
            "conda_forge_downloads": conda_downloads,
            "github_release_downloads": gh_release_downloads,
            "zenodo_downloads": zenodo_downloads,
            "citations": int(scholarly.get("total_citations", 0)),
        },
        "history": history,
    }

    json_abs.parent.mkdir(parents=True, exist_ok=True)
    svg_abs.parent.mkdir(parents=True, exist_ok=True)
    page_abs.parent.mkdir(parents=True, exist_ok=True)

    json_abs.write_text(json.dumps(stats, indent=2) + "\n", encoding="utf-8")
    svg_abs.write_text(render_project_svg(stats), encoding="utf-8")
    page_abs.write_text(render_project_page(cfg, stats), encoding="utf-8")
    return stats
