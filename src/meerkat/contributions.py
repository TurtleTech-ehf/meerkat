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
    DiscoveryConfig,
)
from meerkat.http import JsonFetcher, JsonPoster, fetch_json, post_json
from meerkat.svg import render_contributions_svg

GITHUB_GRAPHQL_URL = "https://api.github.com/graphql"
GRAPHQL_BATCH_SIZE = 10

_CREATED_AT_QUERY = """
query($login: String!) {
  user(login: $login) {
    createdAt
  }
}
"""

_CONTRIBUTIONS_COLLECTION_QUERY = """
query($login: String!, $from: DateTime!, $to: DateTime!) {
  user(login: $login) {
    contributionsCollection(from: $from, to: $to) {
      pullRequestContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
          owner { login }
        }
      }
      pullRequestReviewContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
          owner { login }
        }
      }
    }
  }
}
"""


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


def passes_discovery_threshold(
    merged_prs: int,
    reviewed_prs: int,
    discovery: DiscoveryConfig,
) -> bool:
    ok_merged = discovery.min_merged_prs > 0 and merged_prs >= discovery.min_merged_prs
    ok_reviewed = discovery.min_reviewed_prs > 0 and reviewed_prs >= discovery.min_reviewed_prs
    if discovery.min_merged_prs == 0 and discovery.min_reviewed_prs == 0:
        return merged_prs > 0 or reviewed_prs > 0
    return ok_merged or ok_reviewed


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


def _fetch_contributor_rank(
    repo: str,
    handle: str,
    headers: dict[str, str],
    fetcher: JsonFetcher,
) -> tuple[int, int, int]:
    contribs = fetcher(
        f"https://api.github.com/repos/{repo}/contributors?per_page=100",
        headers,
        20,
    )
    if not isinstance(contribs, list):
        return (0, 0, 0)
    total_contributors = len(contribs)
    for idx, entry in enumerate(contribs, start=1):
        if isinstance(entry, dict) and str(entry.get("login", "")).lower() == handle.lower():
            return (idx, int(entry.get("contributions", 0)), total_contributors)
    return (0, 0, total_contributors)


def _build_discovered_specs(
    candidates: list[str],
    curated_specs: tuple[ContributionSpec, ...],
) -> list[ContributionSpec]:
    short_counts: dict[str, int] = {}
    for spec in curated_specs:
        short_counts[spec.name.lower()] = short_counts.get(spec.name.lower(), 0) + 1
        if "/" in spec.repo:
            short = spec.repo.rsplit("/", 1)[-1].lower()
            short_counts[short] = short_counts.get(short, 0) + 1
    for repo in candidates:
        short = repo.rsplit("/", 1)[-1].lower()
        short_counts[short] = short_counts.get(short, 0) + 1

    out: list[ContributionSpec] = []
    for repo in candidates:
        short = repo.rsplit("/", 1)[-1]
        name = repo if short_counts.get(short.lower(), 0) > 1 else short
        slug = repo.lower().replace("/", "-").replace("_", "-").replace(" ", "-")
        out.append(
            ContributionSpec(
                name=name,
                slug=slug,
                repo=repo,
                forge="github",
                role="contributor",
                track_rank=False,
            )
        )
    return out


def _discover_via_graphql(
    handle: str,
    discovery: DiscoveryConfig,
    curated_repos: set[str],
    excl_owners: set[str],
    excl_repos: set[str],
    now: str,
    headers: dict[str, str],
    poster: JsonPoster,
) -> list[str] | None:
    try:
        end_year = int(now[:4])
    except ValueError:
        end_year = dt.datetime.now(dt.timezone.utc).year

    if discovery.since_year is not None:
        start_year = max(2008, min(discovery.since_year, end_year))
    else:
        resp = poster(
            GITHUB_GRAPHQL_URL,
            {"query": _CREATED_AT_QUERY, "variables": {"login": handle}},
            headers,
            30,
        )
        if not isinstance(resp, dict):
            return None
        created = ((resp.get("data") or {}).get("user") or {}).get("createdAt")
        if not isinstance(created, str) or len(created) < 4:
            return None
        try:
            start_year = max(2008, min(int(created[:4]), end_year))
        except ValueError:
            start_year = 2016

    handle_lc = handle.lower()
    found: dict[str, str] = {}
    any_year_ok = False

    for year in range(start_year, end_year + 1):
        resp = poster(
            GITHUB_GRAPHQL_URL,
            {
                "query": _CONTRIBUTIONS_COLLECTION_QUERY,
                "variables": {
                    "login": handle,
                    "from": f"{year}-01-01T00:00:00Z",
                    "to": f"{year}-12-31T23:59:59Z",
                },
            },
            headers,
            30,
        )
        if not isinstance(resp, dict):
            if not any_year_ok:
                return None
            continue
        cc = ((resp.get("data") or {}).get("user") or {}).get("contributionsCollection")
        if not isinstance(cc, dict):
            if not any_year_ok:
                return None
            continue
        any_year_ok = True

        for key in (
            "pullRequestContributionsByRepository",
            "pullRequestReviewContributionsByRepository",
        ):
            entries = cc.get(key)
            if not isinstance(entries, list):
                continue
            for entry in entries:
                repo = entry.get("repository") if isinstance(entry, dict) else None
                if not isinstance(repo, dict) or repo.get("isPrivate"):
                    continue
                slug = str(repo.get("nameWithOwner") or "").strip()
                if not slug or "/" not in slug:
                    continue
                slug_lc = slug.lower()
                owner_lc = str((repo.get("owner") or {}).get("login") or slug.split("/", 1)[0]).lower()
                if (
                    owner_lc == handle_lc
                    or slug_lc in curated_repos
                    or owner_lc in excl_owners
                    or slug_lc in excl_repos
                ):
                    continue
                found.setdefault(slug_lc, slug)

    if not any_year_ok:
        return None
    return [found[k] for k in sorted(found)]


def _discover_via_rest(
    handle: str,
    curated_repos: set[str],
    excl_owners: set[str],
    excl_repos: set[str],
    headers: dict[str, str],
    fetcher: JsonFetcher,
) -> list[str]:
    counts: dict[str, int] = {}
    handle_lc = handle.lower()
    for page in range(1, 4):
        q = quote_plus(f"is:pr is:merged author:{handle} -user:{handle}")
        data = fetcher(
            f"https://api.github.com/search/issues?q={q}&sort=updated&order=desc&per_page=100&page={page}",
            headers,
            20,
        )
        if not isinstance(data, dict):
            break
        items = data.get("items")
        if not isinstance(items, list) or not items:
            break
        for item in items:
            if not isinstance(item, dict):
                continue
            repo_api = str(item.get("repository_url") or "")
            prefix = "https://api.github.com/repos/"
            if not repo_api.startswith(prefix):
                continue
            slug = repo_api[len(prefix) :]
            slug_lc = slug.lower()
            owner_lc = slug_lc.split("/", 1)[0]
            if (
                owner_lc == handle_lc
                or slug_lc in curated_repos
                or owner_lc in excl_owners
                or slug_lc in excl_repos
            ):
                continue
            counts[slug] = counts.get(slug, 0) + 1
        if len(items) < 100:
            break

    ranked = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    return [slug for slug, _ in ranked]


def _batch_fetch_github_graphql(
    repos: list[str],
    handle: str,
    headers: dict[str, str],
    poster: JsonPoster,
) -> dict[str, dict[str, Any]]:
    out: dict[str, dict[str, Any]] = {}
    if not repos or not handle:
        return out

    for batch_idx in range(0, len(repos), GRAPHQL_BATCH_SIZE):
        chunk = repos[batch_idx : batch_idx + GRAPHQL_BATCH_SIZE]
        parts: list[str] = []
        valid: list[tuple[int, str]] = []
        for i, slug in enumerate(chunk):
            if "/" not in slug:
                continue
            owner, name = slug.split("/", 1)
            q_merged = json.dumps(
                f"repo:{slug} is:pr is:merged author:{handle} sort:updated-desc"
            )
            q_rev = json.dumps(f"repo:{slug} is:pr reviewed-by:{handle} -author:{handle}")
            parts.append(
                f"  r{i}: repository(owner: {json.dumps(owner)}, name: {json.dumps(name)}) {{\n"
                "    url\n"
                "    stargazerCount\n"
                "    forkCount\n"
                "    primaryLanguage { name }\n"
                "  }\n"
                f"  m{i}: search(query: {q_merged}, type: ISSUE, first: 1) {{\n"
                "    issueCount\n"
                "    nodes { ... on PullRequest { mergedAt updatedAt } }\n"
                "  }\n"
                f"  v{i}: search(query: {q_rev}, type: ISSUE, first: 1) {{\n"
                "    issueCount\n"
                "  }"
            )
            valid.append((i, slug))

        if not parts:
            continue
        resp = poster(
            GITHUB_GRAPHQL_URL,
            {"query": "query {\n" + "\n".join(parts) + "\n}"},
            headers,
            30,
        )
        data = resp.get("data") if isinstance(resp, dict) else None
        if not isinstance(data, dict):
            if batch_idx == 0:
                break
            continue

        for i, slug in valid:
            r_obj = data.get(f"r{i}")
            m_obj = data.get(f"m{i}")
            v_obj = data.get(f"v{i}")
            if not any(isinstance(x, dict) for x in (r_obj, m_obj, v_obj)):
                continue
            r_dict = r_obj if isinstance(r_obj, dict) else {}
            m_dict = m_obj if isinstance(m_obj, dict) else {}
            v_dict = v_obj if isinstance(v_obj, dict) else {}
            nodes = m_dict.get("nodes") if isinstance(m_dict.get("nodes"), list) else []
            latest = ""
            if nodes and isinstance(nodes[0], dict):
                latest = str(nodes[0].get("mergedAt") or nodes[0].get("updatedAt") or "")
            lang_obj = r_dict.get("primaryLanguage")
            out[slug.lower()] = {
                "repo_url": str(r_dict.get("url") or f"https://github.com/{slug}"),
                "stars": int(r_dict.get("stargazerCount") or 0),
                "forks": int(r_dict.get("forkCount") or 0),
                "primary_language": str(lang_obj.get("name") or "") if isinstance(lang_obj, dict) else "",
                "merged_prs": int(m_dict.get("issueCount") or 0),
                "reviewed_prs": int(v_dict.get("issueCount") or 0),
                "latest_merged_utc": latest,
            }

    return out


def _collect_single_rest(
    spec: ContributionSpec,
    handle: str,
    headers: dict[str, str],
    prev_map: dict[str, dict[str, Any]],
    now: str,
    fetcher: JsonFetcher,
) -> dict[str, Any]:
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
            return copy
        return {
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

    stars = int(repo_data.get("stargazers_count", 0)) if isinstance(repo_data, dict) else 0
    forks = int(repo_data.get("forks_count", 0)) if isinstance(repo_data, dict) else 0
    primary_language = (
        str(repo_data.get("language") or "") if isinstance(repo_data, dict) else ""
    )
    merged_prs = int(merged_data.get("total_count", 0)) if isinstance(merged_data, dict) else 0
    reviewed_prs = int(rev_data.get("total_count", 0)) if isinstance(rev_data, dict) else 0
    latest_merged_utc = ""
    if isinstance(merged_data, dict):
        items = merged_data.get("items", [])
        if isinstance(items, list) and items and isinstance(items[0], dict):
            latest_merged_utc = str(
                items[0].get("closed_at") or items[0].get("updated_at") or ""
            )

    rank, commits, total_contributors = (
        _fetch_contributor_rank(spec.repo, handle, headers, fetcher)
        if spec.track_rank
        else (0, 0, 0)
    )
    packages = _collect_packages(spec, now=now, fetcher=fetcher)
    eco_downloads = sum(int(p.get("downloads", 0)) for p in packages)

    return {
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


def _row_from_graphql(
    spec: ContributionSpec,
    handle: str,
    gql: dict[str, Any],
    now: str,
    fetcher: JsonFetcher,
) -> dict[str, Any]:
    packages = _collect_packages(spec, now=now, fetcher=fetcher)
    eco_downloads = sum(int(p.get("downloads", 0)) for p in packages)
    return {
        "name": spec.name,
        "slug": spec.slug,
        "repo": spec.repo,
        "forge": spec.forge,
        "repo_url": gql["repo_url"],
        "role": spec.role,
        "area": spec.area,
        "note": spec.note,
        "since": spec.since,
        "highlights": list(spec.highlights),
        "merged_prs": int(gql["merged_prs"]),
        "reviewed_prs": int(gql["reviewed_prs"]),
        "commits": 0,
        "contributor_rank": 0,
        "total_contributors": 0,
        "stars": int(gql["stars"]),
        "forks": int(gql["forks"]),
        "primary_language": str(gql["primary_language"]),
        "ecosystem_downloads": eco_downloads,
        "packages": packages,
        "merged_prs_url": github_merged_prs_url(spec.repo, handle),
        "reviewed_prs_url": github_reviewed_prs_url(spec.repo, handle),
        "latest_merged_utc": str(gql["latest_merged_utc"]),
        "status": "ok",
        "fetched_at": now,
    }


def collect_upstream_contributions(
    contributor: ContributorProfileSpec,
    specs: tuple[ContributionSpec, ...],
    fetcher: JsonFetcher = fetch_json,
    previous: dict[str, dict[str, Any]] | None = None,
    now_utc: str | None = None,
    discovery: DiscoveryConfig | None = None,
    poster: JsonPoster | None = None,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    headers = _github_headers()
    handle = contributor.handle
    prev_map = previous or {}
    disc = discovery or DiscoveryConfig()

    effective_poster: JsonPoster | None = poster
    if effective_poster is None and fetcher is fetch_json and "Authorization" in headers:
        effective_poster = post_json

    curated_repos = {s.repo.lower() for s in specs if s.repo}
    discovered: list[ContributionSpec] = []
    if disc.enabled and handle:
        excl_owners = {o.lower() for o in disc.exclude_owners}
        excl_repos = {r.lower() for r in disc.exclude_repos}
        candidates: list[str] | None = None
        if effective_poster is not None:
            candidates = _discover_via_graphql(
                handle, disc, curated_repos, excl_owners, excl_repos, now, headers, effective_poster
            )
        if candidates is None:
            candidates = _discover_via_rest(
                handle, curated_repos, excl_owners, excl_repos, headers, fetcher
            )
        discovered = _build_discovered_specs(candidates, specs)

    all_gh_repos = [
        s.repo for s in (*specs, *discovered) if s.forge == "github" and s.repo
    ]
    gql_map = (
        _batch_fetch_github_graphql(all_gh_repos, handle, headers, effective_poster)
        if effective_poster is not None
        else {}
    )

    curated_rows: list[dict[str, Any]] = []
    for spec in specs:
        gql = gql_map.get(spec.repo.lower()) if spec.forge == "github" else None
        if gql is not None:
            row = _row_from_graphql(spec, handle, gql, now, fetcher)
            if spec.track_rank:
                rk, cm, tot_c = _fetch_contributor_rank(spec.repo, handle, headers, fetcher)
                row["contributor_rank"] = rk
                row["commits"] = cm
                row["total_contributors"] = tot_c
            curated_rows.append(row)
        else:
            curated_rows.append(
                _collect_single_rest(spec, handle, headers, prev_map, now, fetcher)
            )

    discovered_rows: list[dict[str, Any]] = []
    for spec in discovered:
        gql = gql_map.get(spec.repo.lower())
        if gql is not None:
            row = _row_from_graphql(spec, handle, gql, now, fetcher)
        else:
            row = _collect_single_rest(spec, handle, headers, prev_map, now, fetcher)
        if passes_discovery_threshold(int(row["merged_prs"]), int(row["reviewed_prs"]), disc):
            discovered_rows.append(row)

    discovered_rows.sort(
        key=lambda r: (
            -int(r["merged_prs"]),
            -int(r["reviewed_prs"]),
            -int(r["stars"]),
            str(r["name"]).casefold(),
        )
    )
    if disc.max_discovered > 0 and len(discovered_rows) > disc.max_discovered:
        discovered_rows = discovered_rows[: disc.max_discovered]

    for row in discovered_rows[: disc.track_rank_limit]:
        if int(row["contributor_rank"]) == 0 and int(row["commits"]) == 0 and row["repo"]:
            rk, cm, tot_c = _fetch_contributor_rank(str(row["repo"]), handle, headers, fetcher)
            row["contributor_rank"] = rk
            row["commits"] = cm
            row["total_contributors"] = tot_c

    rows = [*curated_rows, *discovered_rows]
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
    full_count = max(int(tot.get("project_count", 0)), len(rows))
    truncated = len(rows) < full_count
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
            f"{body} Across {full_count} upstream projects (verified {updated} UTC): "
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
        total_lbl = (
            f"Total ({full_count} projects; top {len(rows)} shown)"
            if truncated
            else f"Total ({len(rows)} projects)"
        )
        lines.extend(
            [
                "\\hline",
                f"\\textbf{{{total_lbl}}} & & "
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
        scope_note = (
            f"{full_count} upstream projects (top {len(rows)} listed below)"
            if truncated
            else f"{len(rows)} upstream projects"
        )
        lines = [
            f"* {snapshot.get('title', 'Contributions to Other Projects')}",
            "",
            f"Verified GitHub activity for ={handle}= as of *{updated} UTC*: "
            f"*{int(tot.get('merged_prs', 0)):,} merged PRs* authored and "
            f"*{int(tot.get('reviewed_prs', 0)):,} peer reviews* of others' PRs across {scope_note}.",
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
        scope_note = (
            f"{full_count} upstream projects (top {len(rows)} listed below)"
            if truncated
            else f"{len(rows)} upstream projects"
        )
        lines = [
            f"## {snapshot.get('title', 'Contributions to Other Projects')}",
            "",
            f"Verified GitHub activity for `@{handle}` as of **{updated} UTC**: "
            f"**{int(tot.get('merged_prs', 0)):,} merged PRs** authored and "
            f"**{int(tot.get('reviewed_prs', 0)):,} peer reviews** of others' PRs across {scope_note}.",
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
            f"<strong>{int(tot.get('reviewed_prs', 0)):,} peer reviews</strong> across {full_count} upstream projects.</p>"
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
    poster: JsonPoster | None = None,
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
        discovery=cfg.discovery,
        poster=poster,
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
