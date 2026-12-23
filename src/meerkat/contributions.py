"""Upstream / external open-source contribution collector and multi-format CV renderer."""

from __future__ import annotations

import datetime as dt
import json
import os
import sys
from pathlib import Path
from typing import Any, Callable, NamedTuple
from urllib.parse import quote, quote_plus

from meerkat.collectors import (
    _count,
    _ok,
    _table,
    _tables,
    _update,
    collect_conda_forge,
    collect_cran,
    collect_crate,
    collect_npm,
    collect_pypi,
    is_github_slug,
)
from meerkat.config import (
    ContributionsConfig,
    ContributionSpec,
    ContributorProfileSpec,
    CvOutputsConfig,
    DiscoveryConfig,
)
from meerkat.coverage import Gaps, add_contribution_gaps, day
from meerkat.files import atomic_write_text, drop_outdated_names, inside, read_json_object
from meerkat.http import JsonFetcher, JsonPoster, fetch_json, post_json
from meerkat.markup import Markup, html, latex, latex_url, link_target, one_line, typst
from meerkat.svg import render_contributions_svg

GITHUB_GRAPHQL_URL = "https://api.github.com/graphql"
GRAPHQL_BATCH_SIZE = 10
# GitHub links only the first 500 author addresses of a repository to accounts and lists nobody
# past them.
CONTRIBUTOR_PAGES = 5
# GitHub returns at most this many repositories for one kind of contribution in one year.
REPOSITORIES_PER_YEAR = 100

# Registry, manifest key, collector and the counter its rows show.
_REGISTRIES: tuple[tuple[str, str, Callable[..., dict[str, Any]], str], ...] = (
    ("crates.io", "crates", collect_crate, "downloads"),
    ("PyPI", "pypi", collect_pypi, "downloads"),
    ("conda-forge", "conda_forge", collect_conda_forge, "downloads"),
    ("npm", "npm", collect_npm, "last_month"),
    ("CRAN", "cran", collect_cran, "last_month"),
)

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
        }
      }
      pullRequestReviewContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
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
    return f"https://github.com/{quote(repo)}/pulls?q={q}"


def github_reviewed_prs_url(repo: str, handle: str) -> str:
    q = quote_plus(f"is:pr reviewed-by:{handle} -author:{handle}")
    return f"https://github.com/{quote(repo)}/pulls?q={q}"


def is_maintainer_role(role: str) -> bool:
    r = role.strip().lower()
    return "maintainer" in r or r in ("core", "lead", "owner")


def display_role(entry: dict[str, Any]) -> str:
    role = str(entry.get("role", "contributor")).strip() or "contributor"
    base = role[0].upper() + role[1:]
    area = str(entry.get("area", "")).strip()
    return f"{base} ({area})" if area else base


def _linked_fields(row: dict[str, Any]) -> tuple[tuple[str, str], ...]:
    """The name and the counts of a project, each with its address.

    The counts of other forges have none.
    """
    return (
        (str(row["name"]), row["repo_url"]),
        (f"{int(row['merged_prs']):,}", row["merged_prs_url"]),
        (f"{int(row['reviewed_prs']):,}", row["reviewed_prs_url"]),
    )


def table_row(page: Markup, row: dict[str, Any], reach: str) -> str:
    """One project in the contributions table of a page."""
    name, merged, reviewed = (
        page.link(label, url) or page.text(label) for label, url in _linked_fields(row)
    )
    return (
        f"| {name} | {page.cell(display_role(row))} | {merged} | {reviewed} | "
        f"{int(row['stars']):,} | {page.cell(reach)} |"
    )


def _by_activity(row: dict[str, Any]) -> tuple[int, int, int, str]:
    """Sort key: the most merged pull requests first, then reviews, stars and the name."""
    return (
        -int(row["merged_prs"]),
        -int(row["reviewed_prs"]),
        -int(row["stars"]),
        str(row["name"]).casefold(),
    )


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


def _collect_packages(
    spec: ContributionSpec,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher,
) -> list[dict[str, Any]]:
    published = {
        (str(row.get("registry")), str(row.get("name"))): row
        for row in _tables(prev.get("packages"))
    }
    packages: list[dict[str, Any]] = []
    for registry, key, collect, shown in _REGISTRIES:
        for name in getattr(spec, key):
            before = dict(published.get((registry, name), {}))
            if before:
                before["downloads"] = before[shown] = _count(before.get("downloads")) or 0
            info = collect(name, before, now, fetcher=fetcher)
            packages.append(
                {
                    "registry": registry,
                    "name": name,
                    "url": info["url"],
                    "latest_version": str(info["latest_version"]),
                    "downloads": info[shown],
                    "dependent_packages": _count(info.get("dependent_packages")) or 0,
                    "status": info["status"],
                }
            )
    return packages


def _update_contributor_rank(
    row: dict[str, Any],
    handle: str,
    headers: dict[str, str],
    fetcher: JsonFetcher,
) -> None:
    """Look up the committer rank and the commit count of ``handle``.

    The list is sorted by commits and read until the handle shows up. A list that cannot be read
    keeps the last rank.
    """
    if not is_github_slug(row["repo"]):
        return
    listed = 0
    for page in range(1, CONTRIBUTOR_PAGES + 1):
        people = fetcher(
            f"https://api.github.com/repos/{row['repo']}/contributors?per_page=100&page={page}",
            headers,
            20,
        )
        if not isinstance(people, list):
            return
        for above, person in enumerate(people):
            if str(_table(person).get("login") or "").lower() == handle.lower():
                row["contributor_rank"] = listed + above + 1
                row["total_contributors"] = listed + len(people)
                _update(row, "commits", person.get("contributions"))
                return
        listed += len(people)
        if len(people) < 100:
            break
    row["contributor_rank"] = 0
    row["total_contributors"] = listed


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
            )
        )
    return out


class _Discovered(NamedTuple):
    """What a discovery came across, and which kinds of contribution it went through to the end."""

    repos: list[str]
    merged_complete: bool
    reviews_complete: bool
    # A request had no complete answer. Without this an incomplete run went as far as it can.
    failed: bool


def _left_out(
    handle: str, curated_repos: set[str], discovery: DiscoveryConfig
) -> Callable[[str], bool]:
    """What discovery skips: the contributor's own, the curated and the excluded repositories."""
    owners = {handle.lower(), *(owner.lower() for owner in discovery.exclude_owners)}
    repos = curated_repos | {repo.lower() for repo in discovery.exclude_repos}

    def left_out(repo: str) -> bool:
        return repo.lower() in repos or repo.lower().split("/", 1)[0] in owners

    return left_out


def _discover_via_graphql(
    handle: str,
    discovery: DiscoveryConfig,
    left_out: Callable[[str], bool],
    now: str,
    headers: dict[str, str],
    poster: JsonPoster,
) -> _Discovered | None:
    try:
        end_year = int(now[:4])
    except ValueError:
        end_year = dt.datetime.now(dt.timezone.utc).year

    def ask(query: str, variables: dict[str, str]) -> tuple[dict[str, Any], bool]:
        """The user in the reply, and whether the reply is free of errors and so complete."""
        body = {"query": query, "variables": {"login": handle} | variables}
        reply = _table(poster(GITHUB_GRAPHQL_URL, body, headers, 30))
        return _table(_table(reply.get("data")).get("user")), not reply.get("errors")

    if discovery.since_year is not None:
        start_year = max(2008, min(discovery.since_year, end_year))
    else:
        user, _ = ask(_CREATED_AT_QUERY, {})
        created = user.get("createdAt")
        if not isinstance(created, str) or len(created) < 4:
            return None
        try:
            start_year = max(2008, min(int(created[:4]), end_year))
        except ValueError:
            start_year = 2016

    found: dict[str, str] = {}
    complete = {
        "pullRequestContributionsByRepository": True,
        "pullRequestReviewContributionsByRepository": True,
    }
    any_year_ok = False
    failed = False
    seen: set[str] = set()

    for year in range(start_year, end_year + 1):
        span = {"from": f"{year}-01-01T00:00:00Z", "to": f"{year}-12-31T23:59:59Z"}
        user, whole = ask(_CONTRIBUTIONS_COLLECTION_QUERY, span)
        kinds = user.get("contributionsCollection")
        if not isinstance(kinds, dict):
            if not any_year_ok:
                return None
            complete = dict.fromkeys(complete, False)
            failed = True
            continue
        any_year_ok = True
        failed |= not whole

        for key in complete:
            entries = kinds.get(key)
            failed |= not isinstance(entries, list)
            if not whole or not isinstance(entries, list) or len(entries) >= REPOSITORIES_PER_YEAR:
                complete[key] = False
            if entries:
                seen.add(key)
            for entry in _tables(entries):
                repo = _table(entry.get("repository"))
                slug = str(repo.get("nameWithOwner") or "")
                # A token may see private repositories. Publish only what GitHub calls public.
                if repo.get("isPrivate") is False and is_github_slug(slug) and not left_out(slug):
                    found.setdefault(slug.lower(), slug)

    if not any_year_ok:
        return None
    # Contributions of a kind do not disappear all at once. When no year has any, the reply is
    # empty rather than complete, and says nothing about the projects that are published.
    complete = {key: done and key in seen for key, done in complete.items()}
    return _Discovered([found[k] for k in sorted(found)], *complete.values(), failed)


def _discover_via_rest(
    handle: str,
    left_out: Callable[[str], bool],
    headers: dict[str, str],
    fetcher: JsonFetcher,
) -> _Discovered:
    counts: dict[str, int] = {}
    seen = 0
    merged_complete = False
    failed = True
    q = quote_plus(f"is:pr is:merged author:{handle} -user:{handle} is:public")
    for page in range(1, 4):
        data = _table(
            fetcher(
                f"https://api.github.com/search/issues?q={q}&sort=updated&order=desc&per_page=100&page={page}",
                headers,
                20,
            )
        )
        items = data.get("items")
        total = _count(_search_total(data))
        failed = total is None or not isinstance(items, list)
        if not isinstance(items, list):
            break
        seen += len(items)
        merged_complete = bool(total) and seen >= total
        for item in _tables(items):
            repo_api = str(item.get("repository_url") or "")
            slug = repo_api.removeprefix("https://api.github.com/repos/")
            if slug != repo_api and not left_out(slug):
                counts[slug] = counts.get(slug, 0) + 1
        if len(items) < 100:
            break

    ranked = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    # This search covers authored pull requests only.
    return _Discovered(
        [slug for slug, _ in ranked], merged_complete, reviews_complete=False, failed=failed
    )


def _out_of_sight(
    seen: _Discovered,
    left_out: Callable[[str], bool],
    published: dict[str, dict[str, Any]],
) -> list[str]:
    """The published projects that a discovery could not have come across."""
    known = {repo.lower() for repo in seen.repos}
    kept: list[str] = []
    for row in published.values():
        repo = str(row.get("repo") or "")
        complete = seen.merged_complete if _count(row.get("merged_prs")) else seen.reviews_complete
        if not complete and is_github_slug(repo) and repo.lower() not in known and not left_out(repo):
            kept.append(repo)
    return kept


class _Batch(NamedTuple):
    """What one lookup says about many repositories.

    The keys are the names that were asked for, and every name is in lowercase.
    """

    numbers: dict[str, dict[str, Any]]
    # The current names of the repositories that were renamed or transferred.
    moved: dict[str, str]
    # Whether GitHub called a repository private. Without an answer a name is missing here.
    private: dict[str, bool]


def _batch_fetch_github_graphql(
    repos: list[str],
    handle: str,
    headers: dict[str, str],
    poster: JsonPoster,
) -> _Batch:
    """Look up many repositories at once.

    A repository has no numbers unless all of them arrived, so the REST lookup can answer for it.
    """
    out = _Batch({}, {}, {})
    if not repos or not handle:
        return out

    for batch_idx in range(0, len(repos), GRAPHQL_BATCH_SIZE):
        chunk = repos[batch_idx : batch_idx + GRAPHQL_BATCH_SIZE]
        parts: list[str] = []
        valid: list[tuple[int, str]] = []
        for i, slug in enumerate(chunk):
            if not is_github_slug(slug):
                continue
            owner, name = slug.split("/", 1)
            q_merged = json.dumps(
                f"repo:{slug} is:pr is:merged author:{handle} sort:updated-desc"
            )
            q_rev = json.dumps(f"repo:{slug} is:pr reviewed-by:{handle} -author:{handle}")
            parts.append(
                f"  r{i}: repository(owner: {json.dumps(owner)}, name: {json.dumps(name)}) {{\n"
                "    nameWithOwner\n"
                "    isPrivate\n"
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

        paths = [error.get("path") for error in _tables(resp.get("errors"))]
        if not all(isinstance(path, list) and path for path in paths):
            # An error without a path is about the whole reply, as when GitHub cuts a query short.
            continue
        failed = {str(path[0]) for path in paths}
        for i, slug in valid:
            aliases = (f"r{i}", f"m{i}", f"v{i}")
            repo, merged, reviewed = (_table(data.get(alias)) for alias in aliases)
            if isinstance(repo.get("isPrivate"), bool) and aliases[0] not in failed:
                out.private[slug.lower()] = repo["isPrivate"]
            current = str(repo.get("nameWithOwner") or "").lower()
            if is_github_slug(current) and current != slug.lower():
                # A search finds nothing under a former name, unlike the lookup of a repository.
                out.moved[slug.lower()] = current
                continue
            numbers = {
                "stars": _count(repo.get("stargazerCount")),
                "forks": _count(repo.get("forkCount")),
                "merged_prs": _count(merged.get("issueCount")),
                "reviewed_prs": _count(reviewed.get("issueCount")),
            }
            if None in numbers.values() or not failed.isdisjoint(aliases):
                continue
            latest = next(iter(_tables(merged.get("nodes"))), {})
            out.numbers[slug.lower()] = numbers | {
                "repo_url": str(repo.get("url") or f"https://github.com/{slug}"),
                "primary_language": str(_table(repo.get("primaryLanguage")).get("name") or ""),
                "latest_merged_utc": str(latest.get("mergedAt") or latest.get("updatedAt") or ""),
            }

    return out


def _row_from_spec(spec: ContributionSpec, handle: str, prev: dict[str, Any]) -> dict[str, Any]:
    """The previous row under what the manifest says today. Its packages are collected anew."""
    on_github = spec.forge == "github"
    rank = prev if spec.track_rank else {}
    return {
        "name": spec.name,
        "slug": spec.slug,
        "repo": spec.repo,
        "forge": spec.forge,
        "repo_url": spec.url or (f"https://github.com/{spec.repo}" if on_github else ""),
        "role": spec.role,
        "area": spec.area,
        "note": spec.note,
        "since": spec.since,
        "highlights": list(spec.highlights),
        "merged_prs": _count(prev.get("merged_prs")) or 0,
        "reviewed_prs": _count(prev.get("reviewed_prs")) or 0,
        "commits": _count(rank.get("commits")) or 0,
        "contributor_rank": _count(rank.get("contributor_rank")) or 0,
        "total_contributors": _count(rank.get("total_contributors")) or 0,
        "stars": _count(prev.get("stars")) or 0,
        "forks": _count(prev.get("forks")) or 0,
        "primary_language": str(prev.get("primary_language") or ""),
        "ecosystem_downloads": 0,
        "packages": [],
        "merged_prs_url": github_merged_prs_url(spec.repo, handle) if on_github else "",
        "reviewed_prs_url": github_reviewed_prs_url(spec.repo, handle) if on_github else "",
        "latest_merged_utc": str(prev.get("latest_merged_utc") or ""),
    }


def _update_packages(
    row: dict[str, Any],
    spec: ContributionSpec,
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher,
) -> bool:
    """Collect the packages of a row. ``True`` when at least one registry answered."""
    row["packages"] = _collect_packages(spec, prev, now, fetcher)
    row["ecosystem_downloads"] = sum(p["downloads"] for p in row["packages"])
    return any(p["status"] == "ok" for p in row["packages"])


def _search_total(reply: dict[str, Any]) -> Any:
    """The total of a search reply, or ``None`` when GitHub had not seen every match."""
    return None if reply.get("incomplete_results") else reply.get("total_count")


def _is_public(repo: dict[str, Any]) -> bool | None:
    """Whether a reply about a repository says that everybody can read it.

    A token may see private repositories, so an answer alone proves nothing.
    """
    private = repo.get("private")
    return not private if isinstance(private, bool) else None


def _lost_everything(fresh: dict[str, Any], before: dict[str, Any]) -> bool:
    """Whether a search found nothing at all where there was something.

    It may just have no index at the moment, so its numbers do not count.
    """
    keys = ("merged_prs", "reviewed_prs")
    return any(_count(before.get(key)) for key in keys) and not any(fresh[key] for key in keys)


class _Answer(NamedTuple):
    """What the REST lookup says about one repository."""

    # Whether all of its numbers arrived.
    measured: bool
    # The name its forge has for the repository now.
    current: str
    # Whether GitHub called it private.
    private: bool = False


def _read_github(
    row: dict[str, Any],
    handle: str,
    headers: dict[str, str],
    fetcher: JsonFetcher,
) -> _Answer:
    """Read the numbers of a repository through the REST API."""
    current = row["repo"]
    before = {key: row[key] for key in ("merged_prs", "reviewed_prs")}
    if not is_github_slug(current):
        print(
            f"[warn] GitHub is not queried: {current!r} is not an owner/name repository",
            file=sys.stderr,
        )
        return _Answer(False, current)

    repo = _table(fetcher(f"https://api.github.com/repos/{current}", headers, 20))
    has_repo = _update(row, "stars", repo.get("stargazers_count"))
    if has_repo:
        # GitHub answers for a former name too, but the searches below do not.
        full_name = str(repo.get("full_name") or "")
        current = full_name if is_github_slug(full_name) else current
        _update(row, "forks", repo.get("forks_count"))
        row["primary_language"] = str(repo.get("language") or row["primary_language"])

    q_merged = quote_plus(f"repo:{current} is:pr is:merged author:{handle}")
    merged = _table(
        fetcher(
            f"https://api.github.com/search/issues?q={q_merged}&per_page=1&sort=updated&order=desc",
            headers,
            20,
        )
    )
    has_merged = _update(row, "merged_prs", _search_total(merged))
    if has_merged:
        latest = next(iter(_tables(merged.get("items"))), {})
        row["latest_merged_utc"] = str(
            latest.get("closed_at") or latest.get("updated_at") or row["latest_merged_utc"]
        )

    q_rev = quote_plus(f"repo:{current} is:pr reviewed-by:{handle} -author:{handle}")
    reviewed = _table(
        fetcher(f"https://api.github.com/search/issues?q={q_rev}&per_page=1", headers, 20)
    )
    has_reviewed = _update(row, "reviewed_prs", _search_total(reviewed))
    measured = has_repo and has_merged and has_reviewed
    if _lost_everything(row, before):
        # Nobody is left to ask after the searches here.
        row |= before
        measured = False
    return _Answer(measured, current, private=_is_public(repo) is False)


def _collect_single_rest(
    spec: ContributionSpec,
    handle: str,
    headers: dict[str, str],
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher,
) -> tuple[dict[str, Any], _Answer]:
    """The row of a project, and what its forge says about the repository.

    The rows of other forges follow their packages.
    """
    row = _row_from_spec(spec, handle, prev)
    on_github = spec.forge == "github"
    answer = (
        _read_github(row, handle, headers, fetcher) if on_github else _Answer(False, spec.repo)
    )
    answered = _update_packages(row, spec, prev, now, fetcher)
    row = _ok(row, now, answer.measured if on_github else answered, prev)
    if row["status"] == "error" and not on_github and not row["packages"]:
        # Another forge and no packages: nothing was asked, so nothing failed.
        row["status"] = "skipped"
    return row, answer


def _row_from_graphql(
    spec: ContributionSpec,
    handle: str,
    gql: dict[str, Any],
    prev: dict[str, Any],
    now: str,
    fetcher: JsonFetcher,
) -> dict[str, Any]:
    row = _row_from_spec(spec, handle, prev)
    row["repo_url"] = spec.url or gql["repo_url"]
    for key in ("merged_prs", "reviewed_prs", "stars", "forks"):
        row[key] = gql[key]
    for key in ("primary_language", "latest_merged_utc"):
        row[key] = gql[key] or row[key]
    _update_packages(row, spec, prev, now, fetcher)
    return _ok(row, now, True, prev)


def _row_key(forge: str, name: str) -> str:
    """Two forges can have a repository of the same name."""
    return name.lower() if forge == "github" else f"{forge}:{name.lower()}"


def contribution_rows(
    document: dict[str, Any] | None, handle: str = ""
) -> dict[str, dict[str, Any]]:
    """The rows of a published snapshot or rollup, by repository or, without one, by slug.

    There are none when it was published for another person than ``handle``.
    """
    published = str(_table(_table(document).get("contributor")).get("handle") or "")
    if handle and published and published.lower() != handle.lower():
        return {}
    return {
        _row_key(
            str(row.get("forge") or "github"), str(row.get("repo") or row.get("slug") or "")
        ): row
        for row in _tables(_table(document).get("contributions"))
    }


def collect_upstream_contributions(
    contributor: ContributorProfileSpec,
    specs: tuple[ContributionSpec, ...],
    fetcher: JsonFetcher = fetch_json,
    previous: dict[str, dict[str, Any]] | None = None,
    now_utc: str | None = None,
    discovery: DiscoveryConfig | None = None,
    poster: JsonPoster | None = None,
    gaps: Gaps | None = None,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Read the numbers of every project. ``gaps`` takes note of what did not answer."""
    gaps = Gaps() if gaps is None else gaps
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    headers = _github_headers()
    handle = contributor.handle
    earlier = previous or {}
    disc = discovery or DiscoveryConfig()

    def published(spec: ContributionSpec) -> dict[str, Any]:
        # A slug decides only for a row without a repository. Two repositories under one slug are
        # two projects, and one must not inherit the numbers of the other.
        if spec.repo and (row := earlier.get(_row_key(spec.forge, spec.repo))):
            return row
        by_slug = earlier.get(_row_key(spec.forge, spec.slug), {})
        address = by_slug.get("repo_url")
        same_place = not spec.url or not address or address == spec.url
        return by_slug if same_place and not by_slug.get("repo") else {}

    effective_poster: JsonPoster | None = poster
    if effective_poster is None and fetcher is fetch_json and "Authorization" in headers:
        effective_poster = post_json

    curated_repos = {s.repo.lower() for s in specs if s.repo and s.forge == "github"}
    discovered: list[ContributionSpec] = []
    kept: list[ContributionSpec] = []
    if disc.enabled and handle:
        left_out = _left_out(handle, curated_repos, disc)
        seen: _Discovered | None = None
        if effective_poster is not None:
            seen = _discover_via_graphql(handle, disc, left_out, now, headers, effective_poster)
        if seen is None:
            seen = _discover_via_rest(handle, left_out, headers, fetcher)
        if seen.failed:
            gaps.missing("the search for projects on GitHub")
        candidates = [*seen.repos, *_out_of_sight(seen, left_out, earlier)]
        discovered = _build_discovered_specs(candidates, specs)
        discovered, kept = discovered[: len(seen.repos)], discovered[len(seen.repos) :]

    all_gh_repos = [
        s.repo for s in (*specs, *discovered, *kept) if s.forge == "github" and s.repo
    ]
    batch = (
        _batch_fetch_github_graphql(all_gh_repos, handle, headers, effective_poster)
        if effective_poster is not None
        else _Batch({}, {}, {})
    )

    def trusted(spec: ContributionSpec) -> dict[str, Any] | None:
        """The numbers of the lookup. The REST lookup gives a second answer without them."""
        gql = batch.numbers.get(spec.repo.lower())
        return None if gql is None or _lost_everything(gql, published(spec)) else gql

    # The former and current names of the projects below. A project under both has one row.
    listed = set(curated_repos)

    curated_rows: list[dict[str, Any]] = []
    for spec in specs:
        repo = spec.repo.lower()
        gql = trusted(spec) if spec.forge == "github" else None
        if gql is not None:
            row = _row_from_graphql(spec, handle, gql, published(spec), now, fetcher)
        else:
            row, answer = _collect_single_rest(
                spec, handle, headers, published(spec), now, fetcher
            )
            listed |= {answer.current.lower(), batch.moved.get(repo, repo)}
        if spec.forge == "github" and spec.track_rank:
            _update_contributor_rank(row, handle, headers, fetcher)
        curated_rows.append(row)

    discovered_rows: list[dict[str, Any]] = []
    for spec in discovered:
        repo = spec.repo.lower()
        if repo in listed:
            continue
        listed.add(repo)
        if batch.private.get(repo):
            continue
        gql = trusted(spec)
        if gql is not None:
            row = _row_from_graphql(spec, handle, gql, published(spec), now, fetcher)
        else:
            row, answer = _collect_single_rest(
                spec, handle, headers, published(spec), now, fetcher
            )
            if answer.private:
                continue
        discovered_rows.append(row)
    # An earlier version published private names too, and a repository can become private. So a
    # name that this run did not come across stays only when GitHub calls it public now.
    unconfirmed = 0
    for spec in kept:
        private = batch.private.get(spec.repo.lower())
        if private is None:
            reply = _table(fetcher(f"https://api.github.com/repos/{spec.repo}", headers, 20))
            public = _is_public(reply)
        else:
            public = not private
        if not public:
            unconfirmed += public is None
            continue
        repo = batch.moved.get(spec.repo.lower(), spec.repo.lower())
        if repo in listed:
            continue
        listed.add(repo)
        row = _row_from_spec(spec, handle, published(spec))
        discovered_rows.append(_ok(row, now, False, published(spec)))
    if unconfirmed:
        # The log of a public workflow is public as well, so the names stay out of it.
        gaps.missing(f"the visibility of {unconfirmed} published project(s), now taken off")

    discovered_rows = [
        row
        for row in discovered_rows
        if passes_discovery_threshold(row["merged_prs"], row["reviewed_prs"], disc)
    ]
    discovered_rows.sort(key=_by_activity)
    if disc.max_discovered > 0 and len(discovered_rows) > disc.max_discovered:
        discovered_rows = discovered_rows[: disc.max_discovered]

    found = {spec.repo for spec in discovered}
    for row in discovered_rows[: disc.track_rank_limit]:
        if row["repo"] in found:
            _update_contributor_rank(row, handle, headers, fetcher)

    rows = sorted([*curated_rows, *discovered_rows], key=_by_activity)
    add_contribution_gaps(gaps, rows)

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


class _Selection(NamedTuple):
    """The projects of a CV and the numbers of its headline."""

    # The projects to show, those with the most merged pull requests first.
    rows: list[dict[str, Any]]
    # These count every project with enough merged pull requests, shown or not.
    project_count: int
    merged_prs: int
    reviewed_prs: int

    @property
    def truncated(self) -> bool:
        return len(self.rows) < self.project_count

    def scope_note(self) -> str:
        """What the numbers of an Org or Markdown page cover."""
        note = f"{self.project_count} upstream projects"
        return f"{note} (top {len(self.rows)} listed below)" if self.truncated else note


def _select(snapshot: dict[str, Any], max_items: int | None, min_prs: int) -> _Selection:
    passing = [
        row
        for row in snapshot.get("contributions", [])
        if row.get("status") != "error" and int(row["merged_prs"]) >= min_prs
    ]
    passing.sort(key=_by_activity)
    return _Selection(
        rows=passing if max_items is None else passing[:max_items],
        project_count=len(passing),
        merged_prs=sum(int(row["merged_prs"]) for row in passing),
        reviewed_prs=sum(int(row["reviewed_prs"]) for row in passing),
    )


def _latex_link(text: str, url: str) -> str:
    """``text`` as a link to ``url``, or alone when that is no web address."""
    target = latex_url(url)
    return latex(text) if target is None else f"\\href{{{target}}}{{{latex(text)}}}"


def _html_link(text: str, url: str) -> str:
    """``text`` as a link to ``url``, or alone when that is no web address."""
    target = link_target(url)
    return html(text) if target is None else f'<a href="{html(target)}">{html(text)}</a>'


def _kept_from(c: dict[str, Any]) -> list[str]:
    """The day of the numbers of a project that did not answer in the run of the snapshot."""
    return [f"as of {day(c.get('fetched_at'))}"] if c.get("status") == "cached" else []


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
    return "; ".join(bits + _kept_from(c))


def render_cv(
    snapshot: dict[str, Any],
    fmt: str,
    max_items: int | None = None,
    min_prs: int = 0,
) -> str:
    """Render a ContributionsSnapshot in any CV/resume format."""
    cv = _select(snapshot, max_items, min_prs)
    rows = cv.rows
    prof = snapshot.get("contributor", {})
    updated = one_line(str(snapshot.get("updated_utc", ""))[:10])
    handle = str(prof.get("handle", ""))
    name = str(prof.get("name", "")) or handle
    title = str(snapshot.get("title", "Contributions to Other Projects"))

    if fmt == "prose":
        def counts(c: dict[str, Any]) -> str:
            bits = [f"{c['merged_prs']} merged PRs", f"{c['reviewed_prs']} reviews"]
            return ", ".join(bits + _kept_from(c))

        maint = [
            f"{c['name']}'s {c['area']} ({counts(c)})"
            if c.get("area")
            else f"{c['name']} ({counts(c)})"
            for c in rows
            if is_maintainer_role(str(c.get("role", "")))
            and "co-" not in str(c.get("role", "")).lower()
        ]
        comaint = [
            f"{c['name']} ({counts(c)})"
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
                contrib.append(f"{c['name']} ({', '.join(bits + _kept_from(c))})")
        clauses: list[str] = []
        if maint:
            clauses.append("Maintain " + ", ".join(maint))
        if comaint:
            clauses.append("co-maintain " + ", ".join(comaint))
        if contrib:
            clauses.append("contribute to " + ", ".join(contrib))
        body = "; ".join(clauses) + "." if clauses else ""
        summary = (
            f"{body} Across {cv.project_count} upstream projects (verified {updated} UTC): "
            f"{cv.merged_prs:,} merged pull requests authored and "
            f"{cv.reviewed_prs:,} peer reviews of other contributors' pull requests."
        )
        return one_line(summary) + "\n"

    if fmt == "latex":
        lines = [
            f"% Generated by meerkat render-cv --format latex ({updated} UTC)",
            f"% Contributor: {one_line(name)} (@{one_line(handle)})",
            "\\begin{tabular}{llrrrl}",
            "\\hline",
            "\\textbf{Project} & \\textbf{Role} & \\textbf{Merged PRs} & \\textbf{Reviews} & \\textbf{Stars} & \\textbf{Reach} \\\\",
            "\\hline",
        ]
        for c in rows:
            project, merged, reviewed = (_latex_link(*field) for field in _linked_fields(c))
            lines.append(
                f"{project} & {latex(display_role(c))} & {merged} & {reviewed} & "
                f"{int(c['stars']):,} & {latex(_reach_note(c))} \\\\"
            )
        total_lbl = (
            f"Total ({cv.project_count} projects; top {len(rows)} shown)"
            if cv.truncated
            else f"Total ({cv.project_count} projects)"
        )
        lines.extend(
            [
                "\\hline",
                f"\\textbf{{{total_lbl}}} & & "
                f"\\textbf{{{cv.merged_prs:,}}} & \\textbf{{{cv.reviewed_prs:,}}} & & \\\\",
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
            # The table below shows a project without a link when its address is empty.
            url = link_target(c["repo_url"]) or ""
            lines.append(
                f'  (name: "{typst(str(c["name"]))}", repo: "{typst(str(c["repo"]))}", '
                f'url: "{typst(url)}", '
                f'role: "{typst(display_role(c))}", merged_prs: {int(c["merged_prs"])}, '
                f'reviewed_prs: {int(c["reviewed_prs"])}, stars: {int(c["stars"])}, '
                f'rank: {int(c.get("contributor_rank", 0))}, '
                f'reach: "{typst(_reach_note(c))}"),'
            )
        lines.extend(
            [
                ")",
                "",
                "#let contributions-table(data: contributions-data) = table(",
                "  columns: (auto, auto, auto, auto, auto, 1fr),",
                "  [*Project*], [*Role*], [*Merged PRs*], [*Reviews*], [*Stars*], [*Reach*],",
                '  ..data.map(r => (if r.url != "" { link(r.url, r.name) } else { r.name }, r.role, str(r.merged_prs), str(r.reviewed_prs), str(r.stars), r.reach)).flatten()',
                ")",
                "",
            ]
        )
        return "\n".join(lines)

    if fmt == "org":
        page = Markup.ORG
        lines = [
            f"* {one_line(title)}",
            "",
            f"Verified GitHub activity for {page.code(f'@{handle}')} as of *{page.text(updated)} UTC*: "
            f"*{cv.merged_prs:,} merged PRs* authored and "
            f"*{cv.reviewed_prs:,} peer reviews* of others' PRs across {cv.scope_note()}.",
            "",
            "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
            "|---------+------+------------+------------------+---------------+---------------|",
        ]
        lines.extend(table_row(page, c, _reach_note(c)) for c in rows)
        lines.append("")
        return "\n".join(lines)

    if fmt == "markdown":
        page = Markup.MARKDOWN
        lines = [
            f"## {one_line(title)}",
            "",
            f"Verified GitHub activity for {page.code(f'@{handle}')} as of **{page.text(updated)} UTC**: "
            f"**{cv.merged_prs:,} merged PRs** authored and "
            f"**{cv.reviewed_prs:,} peer reviews** of others' PRs across {cv.scope_note()}.",
            "",
            "| Project | Role | Merged PRs | Reviews (Others) | Project Stars | Reach / Notes |",
            "|---|---|---:|---:|---:|---|",
        ]
        lines.extend(table_row(page, c, _reach_note(c)) for c in rows)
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
            merged_url = link_target(c["merged_prs_url"])
            reviewed_url = link_target(c["reviewed_prs_url"])
            hl = [
                f"{int(c['merged_prs']):,} merged PRs authored"
                + (f" ({merged_url})" if merged_url else ""),
                f"{int(c['reviewed_prs']):,} peer reviews of others' PRs"
                + (f" ({reviewed_url})" if reviewed_url else ""),
                f"Upstream repository reach: {int(c['stars']):,} GitHub stars",
            ]
            if int(c.get("contributor_rank", 0)) > 0:
                hl.append(f"#{int(c['contributor_rank'])} committer ({int(c.get('commits', 0)):,} commits)")
            hl.extend(f"Numbers {kept}" for kept in _kept_from(c))
            for p in c.get("packages", []):
                if int(p.get("downloads", 0)) > 0:
                    hl.append(f"{int(p['downloads']):,} {p['registry']} downloads ({p['name']})")
            projects.append(
                {
                    "name": c["name"],
                    "description": c.get("note") or f"Upstream open-source contributions to {c['repo']}",
                    "highlights": hl,
                    "roles": [display_role(c)],
                    "url": link_target(c["repo_url"]) or "",
                    "type": "open-source",
                }
            )
        return json.dumps(
            {
                "$schema": "https://raw.githubusercontent.com/jsonresume/resume-schema/v1.0.0/schema.json",
                "basics": {
                    "name": name,
                    "url": link_target(prof.get("url", "")) or "",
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
            project, merged, reviewed = (_html_link(*field) for field in _linked_fields(c))
            rows_html.append(
                "<tr>"
                f"<td>{project}</td>"
                f"<td>{html(display_role(c))}</td>"
                f'<td class="num">{merged}</td>'
                f'<td class="num">{reviewed}</td>'
                f'<td class="num">{int(c["stars"]):,}</td>'
                f"<td>{html(_reach_note(c))}</td>"
                "</tr>"
            )
        return (
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">"
            f"<title>{html(title)} — {html(name)}</title>"
            "<style>"
            "body{font-family:system-ui,-apple-system,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;color:#0f172a}"
            "table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}"
            "th,td{padding:.55rem .65rem;border-bottom:1px solid #e2e8f0;text-align:left}"
            ".num{text-align:right;font-family:ui-monospace,monospace}"
            "@media print{body{margin:0;color:#000}a{color:#000;text-decoration:none}}"
            "</style></head><body>"
            f"<h1>{html(title)}</h1>"
            f"<p>Verified GitHub activity for <strong>@{html(handle)}</strong> ({html(updated)} UTC): "
            f"<strong>{cv.merged_prs:,} merged PRs</strong> authored and "
            f"<strong>{cv.reviewed_prs:,} peer reviews</strong> across {cv.project_count} upstream projects.</p>"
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
    """Write every configured CV file, all of them below ``root_dir``."""
    for fmt, path in cv_cfg.targets():
        atomic_write_text(
            inside(root_dir, path),
            render_cv(snapshot, fmt, max_items=cv_cfg.max_items, min_prs=cv_cfg.min_prs),
        )


def contributions_from_rollup(rollup: dict[str, Any]) -> dict[str, Any]:
    """Extract a standalone ContributionsSnapshot dict from a PortfolioRollup dict."""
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
    gaps: Gaps | None = None,
) -> dict[str, Any]:
    now = now_utc or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    json_abs = cfg.root_dir / cfg.json_path

    rows, totals = collect_upstream_contributions(
        contributor=cfg.contributor,
        specs=cfg.contributions,
        fetcher=fetcher,
        previous=contribution_rows(read_json_object(json_abs), cfg.contributor.handle),
        now_utc=now,
        discovery=cfg.discovery,
        poster=poster,
        gaps=gaps,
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

    document = json.dumps(snapshot, indent=2) + "\n"
    atomic_write_text(json_abs, document)
    if cfg.capnp_path is not None:
        drop_outdated_names(cfg.root_dir / cfg.capnp_path, document)

    if cfg.svg_path is not None:
        atomic_write_text(cfg.root_dir / cfg.svg_path, render_contributions_svg(snapshot))

    if cfg.page_path is not None and cfg.format != "json":
        from meerkat.render import render_contributions_page

        atomic_write_text(cfg.root_dir / cfg.page_path, render_contributions_page(cfg, snapshot))

    if cfg.cv is not None:
        write_cv_outputs(snapshot, cfg.root_dir, cfg.cv)

    return snapshot
