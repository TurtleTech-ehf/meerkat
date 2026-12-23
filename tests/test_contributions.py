"""Tests for upstream/external open-source contributions, CV renderers, and rollup integration."""

from __future__ import annotations

import json
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest
from replies import BEFORE, NOW, Replies

from meerkat.cli import main
from meerkat.config import (
    ContributionSpec,
    ContributorProfileSpec,
    CvOutputsConfig,
    DiscoveryConfig,
    load_contributions_config,
    load_rollup_config,
)
from meerkat.contributions import (
    REPOSITORIES_PER_YEAR,
    collect_upstream_contributions,
    contribution_rows,
    github_merged_prs_url,
    render_cv,
    run_contributions,
    write_cv_outputs,
)
from meerkat.rollup import run_rollup

WIDGETS = ContributionSpec(name="Widgets", slug="widgets", repo="acme/widgets")


def _published(repo: str, **fields: Any) -> dict[str, Any]:
    """The row an earlier run published for a repository."""
    row = {
        "slug": repo,
        "repo": repo,
        "merged_prs": 9,
        "reviewed_prs": 4,
        "stars": 30,
        "status": "ok",
        "fetched_at": BEFORE,
    }
    return row | fields


def _collect(
    replies: Replies,
    *earlier: dict[str, Any],
    specs: tuple[ContributionSpec, ...] = (WIDGETS,),
    discovery: DiscoveryConfig | None = None,
) -> list[dict[str, Any]]:
    rows, _ = collect_upstream_contributions(
        contributor=ContributorProfileSpec(handle="octocat"),
        specs=specs,
        fetcher=replies,
        previous=contribution_rows({"contributions": list(earlier)}),
        now_utc=NOW,
        discovery=discovery,
        poster=replies.post,
    )
    return rows


def _pick(row: dict[str, Any], *keys: str) -> tuple[Any, ...]:
    return tuple(row[key] for key in keys)


def _mock_fetcher_factory(fail: bool = False):
    def fetcher(url: str, headers: dict[str, str] | None = None, timeout: int = 20) -> Any:
        if fail:
            return None
        if url.endswith("/repos/numpy/numpy"):
            return {"stargazers_count": 33648, "forks_count": 11200, "language": "Python"}
        if url.endswith("/repos/airspeed-velocity/asv"):
            return {"stargazers_count": 1022, "forks_count": 265, "language": "Python"}
        if url.endswith("/repos/metatensor/dlpk"):
            return {"stargazers_count": 2, "forks_count": 1, "language": "Rust"}
        if "/search/issues?" in url and "numpy" in url and "is%3Amerged" in url:
            return {"total_count": 88, "items": [{"closed_at": "2026-12-01T00:00:00Z"}]}
        if "/search/issues?" in url and "numpy" in url and "reviewed-by" in url:
            assert "-author%3AHaoZeke" in url
            return {"total_count": 86, "items": []}
        if "/search/issues?" in url and "asv" in url and "is%3Amerged" in url:
            return {"total_count": 85, "items": [{"closed_at": "2026-11-18T00:00:00Z"}]}
        if "/search/issues?" in url and "asv" in url and "reviewed-by" in url:
            return {"total_count": 43, "items": []}
        if "/search/issues?" in url and "dlpk" in url and "is%3Amerged" in url:
            return {"total_count": 10, "items": [{"closed_at": "2026-11-05T00:00:00Z"}]}
        if "/search/issues?" in url and "dlpk" in url and "reviewed-by" in url:
            return {"total_count": 9, "items": []}
        if "/repos/metatensor/dlpk/contributors" in url:
            return [
                {"login": "Luthaf", "contributions": 42},
                {"login": "HaoZeke", "contributions": 18},
            ]
        if "/contributors" in url:
            return [{"login": "someone", "contributions": 100}]
        if "crates.io/api/v1/crates/dlpk" in url:
            return {
                "crate": {
                    "downloads": 607151,
                    "recent_downloads": 50000,
                    "max_stable_version": "0.1.3",
                },
                "versions": [{"num": "0.1.3"}],
            }
        if "stats.json" in url:
            return {
                "updated_utc": "2026-12-14T00:00:00Z",
                "totals": {"all_downloads": 1200, "citations": 15},
                "github": {"stars": 42, "url": "https://github.com/org/ownproj"},
                "scholarly": {"works": [{"doi": "10.1234/own", "own": True, "citations": 15}]},
            }
        return None

    return fetcher


def test_contributions_end_to_end_cached_fallback_and_cv_formats(tmp_path: Path) -> None:
    manifest = tmp_path / "contributions.toml"
    manifest.write_text(
        """schema_version = 2

[meta]
title = "Contributions to Other Projects"

[contributor]
handle = "HaoZeke"
name = "Rohit Goswami"
orcid = "0000-0002-2393-8056"
url = "https://rgoswami.me"

[[contributions]]
name = "NumPy"
repo = "numpy/numpy"
role = "maintainer"
area = "f2py"

[[contributions]]
name = "Airspeed Velocity"
repo = "airspeed-velocity/asv"
role = "co-maintainer"

[[contributions]]
name = "dlpk"
repo = "metatensor/dlpk"
role = "contributor"
crates = ["dlpk"]

[output]
format = "myst"
json = "out/contributions.json"
svg = "out/contributions.svg"
page = "out/contributions.md"

[cv]
latex = "out/cv.tex"
typst = "out/cv.typ"
org = "out/cv.org"
markdown = "out/cv.md"
json_resume = "out/resume.json"
html = "out/cv.html"
prose = "out/cv.txt"
""",
        encoding="utf-8",
    )

    cfg = load_contributions_config(manifest)
    snap = run_contributions(cfg, fetcher=_mock_fetcher_factory(fail=False), now_utc="2026-12-14T03:00:00Z")

    assert snap["totals"]["merged_prs"] == 183
    assert snap["totals"]["reviewed_prs"] == 138
    assert snap["totals"]["upstream_stars"] == 34672
    assert snap["totals"]["upstream_ecosystem_downloads"] == 607151
    assert snap["totals"]["maintainer_count"] == 2

    dlpk = next(c for c in snap["contributions"] if c["slug"] == "dlpk")
    assert dlpk["contributor_rank"] == 2
    assert dlpk["commits"] == 18
    assert dlpk["ecosystem_downloads"] == 607151
    assert "-author%3AHaoZeke" in dlpk["reviewed_prs_url"]

    # Check all 7 CV files + SVG + page were written
    for rel in ("cv.tex", "cv.typ", "cv.org", "cv.md", "resume.json", "cv.html", "cv.txt", "contributions.svg", "contributions.md"):
        assert (tmp_path / "out" / rel).is_file()

    assert "\\begin{tabular}" in (tmp_path / "out/cv.tex").read_text(encoding="utf-8")
    assert "#let contributions-data" in (tmp_path / "out/cv.typ").read_text(encoding="utf-8")
    assert "607,151" in (tmp_path / "out/cv.txt").read_text(encoding="utf-8")
    assert "#2 committer" in (tmp_path / "out/cv.txt").read_text(encoding="utf-8")
    resume = json.loads((tmp_path / "out/resume.json").read_text(encoding="utf-8"))
    assert len(resume["projects"]) == 3

    # Verify offline cached fallback preserves previous counts
    cached_snap = run_contributions(cfg, fetcher=_mock_fetcher_factory(fail=True), now_utc="2026-12-15T03:00:00Z")
    assert cached_snap["totals"]["merged_prs"] == 183
    assert all(c["status"] == "cached" for c in cached_snap["contributions"])

    # Verify CLI render-cv on the snapshot
    cv_out = tmp_path / "cli_cv.md"
    rc = main(["render-cv", "--in", str(tmp_path / "out/contributions.json"), "--format", "markdown", "--out", str(cv_out)])
    assert rc == 0
    assert "NumPy" in cv_out.read_text(encoding="utf-8")


def test_rollup_embeds_upstream_without_polluting_owned_totals(tmp_path: Path) -> None:
    manifest = tmp_path / "rollup.toml"
    manifest.write_text(
        """schema_version = 2

[rollup]
title = "Software Portfolio"
scope = "personal"

[contributor]
handle = "HaoZeke"
name = "Rohit Goswami"

[[projects]]
name = "OwnProj"
slug = "ownproj"
stats_json_url = "https://example.org/ownproj/stats.json"

[[contributions]]
name = "NumPy"
repo = "numpy/numpy"
role = "maintainer"
area = "f2py"

[[contributions]]
name = "dlpk"
repo = "metatensor/dlpk"
role = "contributor"
crates = ["dlpk"]

[output]
format = "hugo"
json = "out/rollup.json"
svg = "out/rollup.svg"
contributions_svg = "out/upstream.svg"
page = "out/stats.md"
""",
        encoding="utf-8",
    )

    cfg = load_rollup_config(manifest)
    rollup = run_rollup(cfg, fetcher=_mock_fetcher_factory(fail=False), now_utc="2026-12-14T03:00:00Z")

    # Owned totals MUST NOT include NumPy's 33,648 stars or dlpk's 607,151 downloads
    assert rollup["totals"]["all_downloads"] == 1200
    assert rollup["totals"]["stars"] == 42
    assert rollup["contributions_totals"]["merged_prs"] == 98
    assert rollup["contributions_totals"]["reviewed_prs"] == 95
    assert rollup["contributions_totals"]["upstream_stars"] == 33650
    assert rollup["contributions_totals"]["upstream_ecosystem_downloads"] == 607151

    page_text = (tmp_path / "out/stats.md").read_text(encoding="utf-8")
    assert "## Contributions to Other Projects" in page_text
    assert "strictly separate from owned-project totals" in page_text
    assert (tmp_path / "out/upstream.svg").is_file()

    # render-cv should also accept rollup.json directly
    rc = main(["render-cv", "--in", str(tmp_path / "out/rollup.json"), "--format", "prose"])
    assert rc == 0


def test_render_cv_invalid_format_raises() -> None:
    with pytest.raises(ValueError, match="unsupported CV format"):
        render_cv({"contributions": [], "totals": {}, "contributor": {}}, "docx")


def test_cv_headlines_cover_the_projects_that_pass_the_filter() -> None:
    def project(name: str, merged_prs: int, reviewed_prs: int, **fields: Any) -> dict[str, Any]:
        no_links = dict.fromkeys(("repo_url", "merged_prs_url", "reviewed_prs_url"), "")
        counts = {"merged_prs": merged_prs, "reviewed_prs": reviewed_prs, "stars": 0}
        return {"name": name, "repo": name, "role": "maintainer"} | no_links | counts | fields

    snapshot = {
        "contributions": [
            project("small", 10, 1),
            project("medium", 20, 2),
            project("large", 1000, 4),
            project("unread", 5000, 9, status="error"),
        ],
        "totals": {"project_count": 4, "merged_prs": 6030, "reviewed_prs": 16},
    }

    prose = render_cv(snapshot, "prose", min_prs=50)
    assert "Across 1 upstream projects" in prose
    assert ": 1,000 merged pull requests authored and 4 peer reviews of" in prose
    # The shown projects are the largest ones, and the total still covers the others.
    latex = render_cv(snapshot, "latex", max_items=1)
    assert r"\textbf{Total (3 projects; top 1 shown)} & & \textbf{1,030} & \textbf{7} & & \\" in latex
    assert "large & Maintainer" in latex and "small" not in latex
    assert r"\textbf{Total (1 projects)} & & \textbf{1,000} &" in render_cv(snapshot, "latex", min_prs=50)

    for fmt, headline in (
        ("org", "*1,020 merged PRs* authored and *6 peer reviews* of others' PRs across 2 upstream projects (top 1 listed below)."),
        ("markdown", "across 2 upstream projects (top 1 listed below)."),
        ("html", "<strong>6 peer reviews</strong> across 2 upstream projects."),
    ):
        text = render_cv(snapshot, fmt, max_items=1, min_prs=20)
        assert headline in text, text


def test_values_do_not_become_code_in_any_format() -> None:
    row = {
        "name": 'A"]|<b>\n#let x = 1',
        "repo": "acme/a_b",
        "role": "lead | one\ntwo",
        "stars": 0,
        "merged_prs": 1234,
        "reviewed_prs": 5,
        "repo_url": "https://example.org/a}b\n\\write18{x}",
        "merged_prs_url": "javascript:alert(1)",
        "reviewed_prs_url": "https://example.org/pulls?q=is%3Apr&p=1#top",
    }
    snapshot = {
        "title": "Work\n#+include: x",
        "updated_utc": "2026\n\\write18{x}",
        "contributor": {"handle": "octo`=\ncat", "url": "javascript:alert(1)"},
        "contributions": [row],
    }
    expected = {
        "latex": (
            r"% Generated by meerkat render-cv --format latex (2026 \writ UTC)",
            "% Contributor: octo`= cat (@octo`= cat)",
            r'\href{https://example.org/a\%7Db\%20\%5Cwrite18\%7Bx\%7D}{A"]|<b> \#let x = 1} & Lead | one two & 1,234 & \href{https://example.org/pulls?q=is\%3Apr\&p=1\#top}{5} & 0 &  \\',
        ),
        "typst": (
            r"// Generated by meerkat render-cv --format typst (2026 \writ UTC)",
            r'  (name: "A\"]|<b> #let x = 1", repo: "acme/a_b", url: "https://example.org/a%7Db%20%5Cwrite18%7Bx%7D", role: "Lead | one two", merged_prs: 1234, reviewed_prs: 5, stars: 0, rank: 0, reach: ""),',
        ),
        "org": (
            "* Work #+include: x",
            r'| [[https://example.org/a%7Db%20%5Cwrite18%7Bx%7D][~A"%5D%7C<b> #let x = 1~]] | Lead \vert{} one two | 1,234 | [[https://example.org/pulls?q=is%3Apr&p=1#top][5]] | 0 |  |',
        ),
        "markdown": (
            "## Work #+include: x",
            r'| [A"\]\|&lt;b&gt; #let x &#61; 1](https://example.org/a%7Db%20%5Cwrite18%7Bx%7D) | Lead \| one two | 1,234 | [5](https://example.org/pulls?q=is%3Apr&p=1#top) | 0 |  |',
        ),
        "json-resume": (
            '    "url": "",',
            '        "1,234 merged PRs authored",',
            '        "5 peer reviews of others\' PRs (https://example.org/pulls?q=is%3Apr&p=1#top)",',
            '      "url": "https://example.org/a%7Db%20%5Cwrite18%7Bx%7D",',
        ),
    }
    texts = {fmt: render_cv(snapshot, fmt) for fmt in (*expected, "html", "prose")}
    for fmt, lines in expected.items():
        for line in lines:
            assert line in texts[fmt].split("\n"), texts[fmt]
    assert r"activity for ~@octo%60= cat~ as of *=2026 \writ= UTC*: " in texts["org"]
    assert r"activity for `@octo%60= cat` as of **2026 \\writ UTC**: " in texts["markdown"]
    assert (
        '<td><a href="https://example.org/a%7Db%20%5Cwrite18%7Bx%7D">A&quot;]|&lt;b&gt; #let x = 1</a></td>'
        '<td>Lead | one two</td><td class="num">1,234</td>'
        '<td class="num"><a href="https://example.org/pulls?q=is%3Apr&amp;p=1#top">5</a></td>'
    ) in texts["html"]
    assert 'A"]|<b> #let x = 1 (1,234 merged PRs, 5 reviews). Across' in texts["prose"]
    for text in texts.values():
        assert "javascript:" not in text


def test_graphql_multi_year_discovery_and_batched_verification(tmp_path: Path) -> None:
    manifest = tmp_path / "contributions.toml"
    manifest.write_text(
        """schema_version = 2

[meta]
title = "Upstream Contributions"

[contributor]
handle = "HaoZeke"
name = "Rohit Goswami"

[discovery]
auto_discover = true
since_year = 2024
min_prs = 1
min_reviews = 1
max_repos = 50
track_rank_limit = 5
exclude_owners = ["OwnOrg"]
exclude_repos = ["ignored/repo"]

[[contributions]]
name = "NumPy"
repo = "numpy/numpy"
role = "maintainer"
area = "f2py"

[output]
format = "json"
json = "out/contributions.json"
svg = "out/contributions.svg"

[cv]
latex = "out/cv.tex"
prose = "out/cv.txt"
max_items = 2
""",
        encoding="utf-8",
    )

    def mock_poster(
        url: str,
        body: dict[str, Any],
        headers: dict[str, str] | None = None,
        timeout: int = 30,
    ) -> Any:
        assert url == "https://api.github.com/graphql"
        q = body["query"]
        if "contributionsCollection" in q:
            year = body["variables"]["from"][:4]
            if year == "2024":
                return {
                    "data": {
                        "user": {
                            "contributionsCollection": {
                                "pullRequestContributionsByRepository": [
                                    {"repository": {"nameWithOwner": "scipy/scipy", "isPrivate": False, "owner": {"login": "scipy"}}},
                                    {"repository": {"nameWithOwner": "OwnOrg/secret", "isPrivate": False, "owner": {"login": "OwnOrg"}}},
                                    {"repository": {"nameWithOwner": "ext/private-repo", "isPrivate": True, "owner": {"login": "ext"}}},
                                    {"repository": {"nameWithOwner": "pytorch/pytorch", "isPrivate": False, "owner": {"login": "pytorch"}}},
                                ],
                                "pullRequestReviewContributionsByRepository": [
                                    {"repository": {"nameWithOwner": "swcarpentry/r-novice-inflammation", "isPrivate": False, "owner": {"login": "swcarpentry"}}},
                                ],
                            }
                        }
                    }
                }
            if year == "2025":
                return {
                    "data": {
                        "user": {
                            "contributionsCollection": {
                                "pullRequestContributionsByRepository": [
                                    {"repository": {"nameWithOwner": "ERGO-Code/HiGHS", "isPrivate": False, "owner": {"login": "ERGO-Code"}}},
                                    {"repository": {"nameWithOwner": "scipy/HiGHS", "isPrivate": False, "owner": {"login": "scipy"}}},
                                    {"repository": {"nameWithOwner": "ignored/repo", "isPrivate": False, "owner": {"login": "ignored"}}},
                                ],
                                "pullRequestReviewContributionsByRepository": [],
                            }
                        }
                    }
                }
            return {
                "data": {
                    "user": {
                        "contributionsCollection": {
                            "pullRequestContributionsByRepository": [],
                            "pullRequestReviewContributionsByRepository": [],
                        }
                    }
                }
            }

        # Batched GraphQL search response
        stats = {
            "numpy/numpy": (33649, 11200, "Python", 88, 86, "2026-12-01T00:00:00Z"),
            "scipy/scipy": (15303, 5000, "Python", 7, 1, "2025-05-01T00:00:00Z"),
            "ERGO-Code/HiGHS": (1993, 220, "C++", 16, 2, "2025-08-01T00:00:00Z"),
            "scipy/HiGHS": (1, 0, "C++", 5, 0, "2025-07-01T00:00:00Z"),
            "swcarpentry/r-novice-inflammation": (175, 400, "R", 0, 26, ""),
            # Unmerged PRs only -> must be filtered out!
            "pytorch/pytorch": (90000, 24000, "Python", 0, 0, ""),
        }
        data: dict[str, Any] = {}
        for line in q.splitlines():
            s = line.strip()
            if s.startswith("m") and ": search(query:" in s:
                alias = s.split(":", 1)[0]
                idx = alias[1:]
                for slug, (stars, forks, lang, m, v, latest) in stats.items():
                    if f"repo:{slug} " in s:
                        data[f"r{idx}"] = {
                            "url": f"https://github.com/{slug}",
                            "stargazerCount": stars,
                            "forkCount": forks,
                            "primaryLanguage": {"name": lang},
                        }
                        data[f"m{idx}"] = {
                            "issueCount": m,
                            "nodes": [{"mergedAt": latest}] if latest else [],
                        }
                        data[f"v{idx}"] = {"issueCount": v}
                        break
        return {"data": data}

    cfg = load_contributions_config(manifest)
    snap = run_contributions(
        cfg,
        fetcher=_mock_fetcher_factory(fail=False),
        poster=mock_poster,
        now_utc="2026-12-14T03:00:00Z",
    )

    repos = [c["repo"] for c in snap["contributions"]]
    assert "numpy/numpy" in repos
    assert "ERGO-Code/HiGHS" in repos
    assert "scipy/HiGHS" in repos
    assert "scipy/scipy" in repos
    # Review-only repo kept!
    assert "swcarpentry/r-novice-inflammation" in repos
    # 0-merged / 0-reviewed repo, owned org, private repo, excluded repo dropped!
    assert "pytorch/pytorch" not in repos
    assert "OwnOrg/secret" not in repos
    assert "ext/private-repo" not in repos
    assert "ignored/repo" not in repos

    # Duplicate short names (HiGHS) get unique slugs & disambiguated names
    slugs = [c["slug"] for c in snap["contributions"]]
    assert len(slugs) == len(set(slugs))
    highs_names = {c["name"] for c in snap["contributions"] if c["repo"].endswith("/HiGHS")}
    assert highs_names == {"ERGO-Code/HiGHS", "scipy/HiGHS"}

    # Verified totals across all 5 kept repos
    assert snap["totals"]["project_count"] == 5
    assert snap["totals"]["merged_prs"] == 88 + 16 + 7 + 5 + 0
    assert snap["totals"]["reviewed_prs"] == 86 + 2 + 1 + 0 + 26

    # CV max_items=2 caps table rows while preserving full 5-project totals in summary
    tex = (tmp_path / "out/cv.tex").read_text(encoding="utf-8")
    assert "5 projects; top 2 shown" in tex
    assert "116" in tex
    prose = (tmp_path / "out/cv.txt").read_text(encoding="utf-8")
    assert "Across 5 upstream projects" in prose


def test_a_graphql_reply_counts_only_when_every_part_arrived() -> None:
    complete = {
        "r0": {"url": "https://github.com/acme/widgets", "stargazerCount": 31, "forkCount": 2},
        "m0": {"issueCount": 10, "nodes": [{"mergedAt": "2026-12-14T00:00:00Z"}]},
        "v0": {"issueCount": 5},
    }

    def numbers(reply: dict[str, Any], *earlier: dict[str, Any]) -> tuple[Any, ...]:
        (row,) = _collect(Replies(("r0: repository", reply)), *earlier)
        return _pick(row, "status", "merged_prs", "reviewed_prs", "stars")

    before = _published("acme/widgets")
    elsewhere = [{"message": "not found", "path": ["r1"]}]
    for reply in ({"data": complete}, {"data": complete, "errors": elsewhere}):
        assert numbers(reply, before) == ("ok", 10, 5, 31), reply
    failed = [{"message": "timeout", "path": ["v0", "issueCount"]}]
    cut_short = [{"message": "resource limits exceeded"}]
    for reply in (
        {"data": complete | {"r0": None}},
        {"data": complete | {"m0": None}},
        {"data": complete | {"v0": None}},
        {"data": complete | {"m0": {"nodes": []}}},
        {"data": complete, "errors": failed},
        {"data": complete, "errors": cut_short},
    ):
        assert numbers(reply, before) == ("cached", 9, 4, 30), reply
        assert numbers(reply) == ("error", 0, 0, 0), reply


def test_a_search_that_lost_every_match_does_not_replace_the_numbers() -> None:
    def batch(merged: int) -> tuple[str, Any]:
        parts = {
            "r0": {"stargazerCount": 31, "forkCount": 2},
            "m0": {"issueCount": merged},
            "v0": {"issueCount": 0},
        }
        return "r0: repository", {"data": parts}

    def rest(merged: int) -> list[tuple[str, Any]]:
        return [
            ("is%3Amerged", {"total_count": merged}),
            ("reviewed-by", {"total_count": 0}),
            ("/repos/acme/widgets", {"stargazers_count": 31}),
        ]

    def numbers(earlier: list[dict[str, Any]], *routes: tuple[str, Any]) -> tuple[Any, ...]:
        (row,) = _collect(Replies(*routes), *earlier)
        return _pick(row, "status", "merged_prs", "reviewed_prs")

    before = [_published("acme/widgets")]
    assert numbers(before, batch(0)) == ("cached", 9, 4)
    assert numbers(before, *rest(0)) == ("cached", 9, 4)
    assert numbers(before, batch(0), *rest(0)) == ("cached", 9, 4)
    # The other lookup still finds them, and a count that only went down is one
    assert numbers(before, batch(0), *rest(8)) == ("ok", 8, 0)
    assert numbers(before, batch(3)) == ("ok", 3, 0)
    # Without any numbers before, zero is an answer
    assert numbers([], batch(0)) == ("ok", 0, 0)


def test_the_numbers_of_one_person_are_not_kept_for_another() -> None:
    document = {
        "contributor": {"handle": "OctoCat"},
        "contributions": [_published("acme/widgets")],
    }
    assert list(contribution_rows(document, "octocat")) == ["acme/widgets"]
    assert contribution_rows(document, "hubot") == {}


def test_a_renamed_repository_is_counted_under_its_current_name() -> None:
    found_nothing = {
        "r0": {"nameWithOwner": "gadgets/widgets", "stargazerCount": 31, "forkCount": 2},
        "m0": {"issueCount": 0},
        "v0": {"issueCount": 0},
    }
    batch = ("r0: repository", {"data": found_nothing})
    rest = (
        ("q=repo%3Agadgets%2Fwidgets+is%3Apr+is%3Amerged", {"total_count": 10}),
        ("q=repo%3Agadgets%2Fwidgets+is%3Apr+reviewed-by", {"total_count": 5}),
        ("/repos/acme/widgets/contributors", []),
        ("/repos/acme/widgets", {"full_name": "gadgets/widgets", "stargazers_count": 31}),
    )

    def numbers(*routes: tuple[str, Any]) -> tuple[Any, ...]:
        (row,) = _collect(Replies(*routes), _published("acme/widgets"))
        return _pick(row, "repo", "status", "merged_prs", "reviewed_prs", "stars")

    assert numbers(batch, *rest) == ("acme/widgets", "ok", 10, 5, 31)
    assert numbers(*rest) == ("acme/widgets", "ok", 10, 5, 31)
    assert numbers(batch) == ("acme/widgets", "cached", 9, 4, 30)


def test_a_renamed_project_is_listed_once() -> None:
    discovery = DiscoveryConfig(enabled=True, since_year=2026)

    def listed(repo: str | None, *routes: tuple[str, Any]) -> list[tuple[Any, ...]]:
        specs = (replace(WIDGETS, repo=repo),) if repo else ()
        before = _published("acme/widgets")
        rows = _collect(Replies(*routes), before, specs=specs, discovery=discovery)
        return [_pick(row, "repo", "merged_prs") for row in rows]

    # The error leaves the discovery incomplete, so published projects are kept.
    kinds = {
        "pullRequestContributionsByRepository": [
            {"repository": {"nameWithOwner": "gadgets/widgets", "isPrivate": False}},
        ],
        "pullRequestReviewContributionsByRepository": [],
    }
    discovered = {
        "data": {"user": {"contributionsCollection": kinds}},
        "errors": [{"message": "resource limits exceeded"}],
    }
    current = {"nameWithOwner": "gadgets/widgets", "stargazerCount": 31, "forkCount": 2}
    totals = {"m0": {"issueCount": 10}, "v0": {"issueCount": 5}}
    totals |= {"m1": {"issueCount": 10}, "v1": {"issueCount": 5}}
    graphql = (
        ("contributionsCollection", discovered),
        ("r0: repository", {"data": {"r0": current, "r1": current} | totals}),
    )
    assert listed("acme/widgets", *graphql) == [("acme/widgets", 9)]
    assert listed("gadgets/widgets", *graphql) == [("gadgets/widgets", 10)]
    assert listed(None, *graphql) == [("gadgets/widgets", 10)]

    found = {"repository_url": "https://api.github.com/repos/gadgets/widgets"}
    rest = (
        ("-user%3Aoctocat", {"total_count": 1, "items": [found]}),
        ("q=repo%3Agadgets%2Fwidgets+is%3Apr+is%3Amerged", {"total_count": 10}),
        ("/repos/acme/widgets", {"full_name": "gadgets/widgets", "stargazers_count": 31}),
    )
    assert listed("acme/widgets", *rest) == [("acme/widgets", 10)]


def test_a_search_that_gave_up_early_does_not_lower_a_count() -> None:
    def collect(merged: dict[str, Any]) -> dict[str, Any]:
        replies = Replies(
            ("is%3Amerged+author%3Aoctocat", merged),
            ("reviewed-by%3Aoctocat", {"total_count": 5}),
            ("/repos/acme/widgets/contributors", []),
            ("/repos/acme/widgets", {"stargazers_count": 31}),
        )
        (row,) = _collect(replies, _published("acme/widgets"))
        return row

    shown = ("status", "merged_prs", "reviewed_prs", "stars", "fetched_at")
    row = collect({"total_count": 2, "incomplete_results": True})
    assert _pick(row, *shown) == ("cached", 9, 5, 31, BEFORE)
    row = collect({"total_count": 10, "incomplete_results": False})
    assert _pick(row, *shown) == ("ok", 10, 5, 31, NOW)


def test_a_row_takes_over_only_what_belongs_to_it() -> None:
    (row,) = _collect(Replies(), _published("elsewhere/widgets", slug="widgets"))
    assert _pick(row, "status", "merged_prs", "stars") == ("error", 0, 0)

    dropped = {"registry": "crates.io", "name": "no-longer-configured", "downloads": 7}
    before = _published("acme/widgets", packages=[dropped], ecosystem_downloads=7)
    (row,) = _collect(Replies(), before)
    assert _pick(row, "merged_prs", "stars", "packages", "ecosystem_downloads") == (9, 30, [], 0)


def test_a_repository_of_the_same_name_on_another_forge_is_another_project() -> None:
    crates = ("widgets",)
    lab = replace(WIDGETS, forge="gitlab", url="https://gitlab.com/acme/widgets", crates=crates)
    published = {"registry": "crates.io", "name": "widgets", "downloads": 90, "status": "ok"}
    on_lab = _published("acme/widgets", forge="gitlab", merged_prs=0, packages=[published])
    on_github = _published("acme/widgets")

    for earlier in ((on_lab, on_github), (on_github, on_lab)):
        rows = {row["forge"]: row for row in _collect(Replies(), *earlier, specs=(WIDGETS, lab))}
        assert _pick(rows["github"], "merged_prs", "ecosystem_downloads") == (9, 0)
        assert _pick(rows["gitlab"], "merged_prs", "ecosystem_downloads") == (0, 90)
    (row,) = _collect(Replies(), on_github, specs=(lab,))
    assert _pick(row, "status", "merged_prs") == ("error", 0)


def test_a_package_row_follows_its_registry_and_survives_an_outage() -> None:
    spec = replace(WIDGETS, crates=("widgets",), npm=("widgets",), cran=("widgets",))
    before = _published(
        "acme/widgets",
        packages=[
            {"registry": registry, "name": "widgets", "downloads": 90, "status": "ok"}
            for registry in ("crates.io", "npm", "CRAN")
        ],
    )

    def packages(*routes: tuple[str, Any]) -> list[tuple[Any, ...]]:
        (row,) = _collect(Replies(*routes), before, specs=(spec,))
        assert row["ecosystem_downloads"] == sum(p["downloads"] for p in row["packages"])
        return [_pick(p, "registry", "downloads", "status") for p in row["packages"]]

    assert packages() == [
        ("crates.io", 90, "cached"),
        ("npm", 90, "cached"),
        ("CRAN", 90, "cached"),
    ]
    # npm and CRAN report the last month, which can go down.
    assert packages(
        ("crates.io/api", {"crate": {"downloads": 95}}),
        ("api.npmjs.org/downloads", {"downloads": 40}),
        ("cranlogs.r-pkg.org/downloads", [{"downloads": 30}]),
    ) == [("crates.io", 95, "ok"), ("npm", 40, "ok"), ("CRAN", 30, "ok")]


def test_a_project_on_another_forge_is_not_looked_up_on_github(tmp_path: Path) -> None:
    manifest = tmp_path / "contributions.toml"
    manifest.write_text(
        """schema_version = 2

[contributor]
handle = "octocat"

[[contributions]]
repo = "acme/widgets"
forge = "GitLab"
url = "https://gitlab.com/acme/widgets"
crates = ["widgets"]

[output]
format = "json"
""",
        encoding="utf-8",
    )
    specs = load_contributions_config(manifest).contributions
    replies = Replies(
        ("crates.io/api", {"crate": {"downloads": 95}}),
        ("", {"stargazers_count": 31, "total_count": 5}),
    )
    (row,) = _collect(replies, specs=specs)
    assert [url for url in replies.asked if "github" in url] == []
    assert _pick(row, "status", "merged_prs", "stars", "ecosystem_downloads") == ("ok", 0, 0, 95)
    links = _pick(row, "repo_url", "merged_prs_url", "reviewed_prs_url")
    assert links == ("https://gitlab.com/acme/widgets", "", "")

    (row,) = _collect(Replies(), specs=specs)
    assert row["status"] == "error"


def test_a_project_without_anything_to_look_up_is_skipped() -> None:
    spec = replace(WIDGETS, forge="gitlab")
    (row,) = _collect(Replies(), specs=(spec,))
    assert row["status"] == "skipped"
    (row,) = _collect(Replies(), row, specs=(spec,))
    assert row["status"] == "skipped"

    (row,) = _collect(Replies(), specs=(replace(spec, crates=("widgets",)),))
    assert row["status"] == "error"
    (row,) = _collect(Replies(), {**row, "status": "ok"}, specs=(spec,))
    assert row["status"] == "cached"


def test_the_committer_rank_is_read_past_the_first_page() -> None:
    before = _published("acme/widgets", contributor_rank=101, commits=60)

    def rank(*routes: tuple[str, Any]) -> tuple[Any, ...]:
        (row,) = _collect(Replies(*routes), before)
        return _pick(row, "contributor_rank", "commits", "total_contributors")

    page = "contributors?per_page=100&page="
    first = (page + "1", [{"login": f"dev{n}", "contributions": 900 - n} for n in range(100)])
    second = [
        {"login": "maintainer", "contributions": 80},
        {"login": "OctoCat", "contributions": 64},
    ]
    assert rank(first, (page + "2", second)) == (102, 64, 102)
    assert rank(first) == (101, 60, 0)
    assert rank(first, (page + "2", [])) == (0, 60, 100)


def test_github_is_not_asked_about_a_repository_that_is_not_owner_name() -> None:
    for repo in ("../user", "acme/../../user", "acme/widgets is:private"):
        replies = Replies()
        (row,) = _collect(replies, specs=(replace(WIDGETS, repo=repo),))
        assert (row["status"], replies.asked) == ("error", []), repo
    replies = Replies()
    _collect(replies)
    assert replies.asked

    link = github_merged_prs_url("acme/widgets?tab=1#x", "octo&cat")
    assert link == (
        "https://github.com/acme/widgets%3Ftab%3D1%23x/pulls"
        "?q=is%3Apr+is%3Amerged+author%3Aocto%26cat"
    )


def test_only_public_repositories_are_discovered() -> None:
    discovery = DiscoveryConfig(enabled=True, since_year=2026)

    def entry(repo: str, private: Any) -> dict[str, Any]:
        return {"repository": {"nameWithOwner": repo, "isPrivate": private}}

    kinds = {
        "pullRequestContributionsByRepository": [
            entry("acme/public", False),
            entry("acme/private", True),
            entry("acme/unknown", None),
        ],
        "pullRequestReviewContributionsByRepository": [],
    }
    replies = Replies(
        ("contributionsCollection", {"data": {"user": {"contributionsCollection": kinds}}}),
        ("https://api.github.com/", {"total_count": 5, "stargazers_count": 31}),
    )
    rows = _collect(replies, specs=(), discovery=discovery)
    assert [row["repo"] for row in rows] == ["acme/public"]

    replies = Replies()
    assert _collect(replies, specs=(), discovery=discovery) == []
    (search,) = [request for request in replies.asked if "/search/issues" in request]
    assert "+is%3Apublic&" in search


def test_a_project_stays_published_until_a_run_can_look_for_it() -> None:
    discovery = DiscoveryConfig(
        enabled=True, since_year=2026, exclude_repos=("acme/excluded",)
    )
    before = (
        _published("acme/merges"),
        _published("acme/reviews", merged_prs=0),
        _published("acme/excluded"),
        _published("octocat/own"),
    )

    public = ("https://api.github.com/repos/acme/", {"private": False})

    def kept(*routes: tuple[str, Any]) -> list[str]:
        replies = Replies(*routes, public)
        rows = _collect(replies, *before, specs=(), discovery=discovery)
        assert {_pick(row, "status", "reviewed_prs", "fetched_at") for row in rows} <= {
            ("cached", 4, BEFORE)
        }
        looked_up = [request for request in replies.asked if "/repos/" in request]
        assert looked_up == [f"https://api.github.com/repos/{row['repo']}" for row in rows]
        return [row["repo"] for row in rows]

    assert kept() == ["acme/merges", "acme/reviews"]

    def graphql(merged: Any, reviews: Any) -> tuple[str, Any]:
        kinds = {
            "pullRequestContributionsByRepository": merged,
            "pullRequestReviewContributionsByRepository": reviews,
        }
        return "contributionsCollection", {"data": {"user": {"contributionsCollection": kinds}}}

    # Some other project, so that the reply is not an empty one
    other = [{"repository": {"isPrivate": True}}]
    assert kept(graphql(other, other)) == []
    assert kept(graphql([{}] * REPOSITORIES_PER_YEAR, other)) == ["acme/merges"]
    assert kept(graphql(other, None)) == ["acme/reviews"]
    # Without any contribution at all the reply says nothing about the published projects
    assert kept(graphql([], [])) == ["acme/merges", "acme/reviews"]
    assert kept(graphql([], other)) == ["acme/merges"]
    assert kept(graphql(other, [])) == ["acme/reviews"]
    route, reply = graphql(other, other)
    reply["errors"] = [{"message": "resource limits exceeded"}]
    assert kept((route, reply)) == ["acme/merges", "acme/reviews"]

    def search(reply: dict[str, Any]) -> tuple[str, Any]:
        return "-user%3Aoctocat", reply

    assert kept(search({"total_count": 1, "items": [{}]})) == ["acme/reviews"]
    for unfinished in (
        {"total_count": 0, "items": []},
        {"total_count": 400, "items": []},
        {"total_count": 0, "items": [], "incomplete_results": True},
    ):
        assert kept(search(unfinished)) == ["acme/merges", "acme/reviews"], unfinished


def _batch(*private: Any) -> tuple[str, Any]:
    """A GraphQL lookup that says of each repository in turn whether it is private."""
    parts: dict[str, Any] = {}
    for i, flag in enumerate(private):
        parts[f"r{i}"] = {"isPrivate": flag, "stargazerCount": 31, "forkCount": 2}
        parts[f"m{i}"] = parts[f"v{i}"] = {"issueCount": 5}
    return "r0: repository", {"data": parts}


def test_a_published_name_stays_only_while_github_calls_it_public() -> None:
    discovery = DiscoveryConfig(enabled=True, since_year=2026)
    before = (_published("acme/private"), _published("acme/public"))

    def listed(*routes: tuple[str, Any]) -> list[str]:
        rows = _collect(Replies(*routes), *before, specs=(), discovery=discovery)
        return [row["repo"] for row in rows]

    # No answer, and answers that do not mention the visibility, confirm nothing.
    assert listed() == []
    assert listed(("/repos/acme/", {"stargazers_count": 31})) == []
    assert listed(_batch(None, None)) == []

    rest = [
        ("/repos/acme/private", {"private": True, "stargazers_count": 31}),
        ("/repos/acme/public", {"private": False}),
    ]
    assert listed(*rest) == ["acme/public"]
    assert listed(_batch(True, False)) == ["acme/public"]
    # A failed part of a lookup does not count, and the other lookup answers for it.
    failed = _batch(False, False)
    failed[1]["errors"] = [{"message": "timeout", "path": ["r0"]}]
    assert listed(failed, *rest) == ["acme/public"]


@pytest.mark.parametrize("lookup", ["graphql", "rest"])
def test_a_project_that_turned_private_since_it_was_found_is_not_listed(lookup: str) -> None:
    seen = {"repository": {"nameWithOwner": "acme/widgets", "isPrivate": False}}
    kinds = {
        "pullRequestContributionsByRepository": [seen],
        "pullRequestReviewContributionsByRepository": [],
    }
    answer = (
        _batch(True)
        if lookup == "graphql"
        else (
            "https://api.github.com/",
            {"private": True, "stargazers_count": 31, "total_count": 5},
        )
    )
    replies = Replies(
        ("contributionsCollection", {"data": {"user": {"contributionsCollection": kinds}}}), answer
    )
    discovery = DiscoveryConfig(enabled=True, since_year=2026)
    assert _collect(replies, _published("acme/widgets"), specs=(), discovery=discovery) == []


@pytest.mark.parametrize("command", ["contributions", "rollup"])
def test_a_withdrawn_name_leaves_every_file(tmp_path: Path, command: str) -> None:
    outputs = {
        "latex": "cv.tex",
        "typst": "cv.typ",
        "org": "cv.org",
        "markdown": "cv.md",
        "json_resume": "cv.json",
        "html": "cv.html",
        "prose": "cv.txt",
    }
    projects = '[[projects]]\nname = "Own"\nstats_json_url = "https://own.example/stats.json"\n'
    chart = "contributions_svg" if command == "rollup" else "svg"
    (tmp_path / "manifest.toml").write_text(
        "schema_version = 2\n[rollup]\ntitle = 'Projects'\n"
        '[contributor]\nhandle = "octocat"\n[discovery]\nauto_discover = true\nsince_year = 2026\n'
        + (projects if command == "rollup" else "")
        + f'[output]\nformat = "myst"\njson = "all.json"\npage = "all.md"\n{chart} = "all.svg"\n[cv]\n'
        + "".join(f'{key} = "{name}"\n' for key, name in outputs.items()),
        encoding="utf-8",
    )
    published = _published(
        "acme/private-name",
        name="private-name",
        repo_url="https://github.com/acme/private-name",
    )
    document = {"updated_utc": BEFORE, "contributions": [published], "projects": []}
    (tmp_path / "all.json").write_text(json.dumps(document), encoding="utf-8")
    # What the Rust client wrote next to it: packed, without the zero bytes of the message.
    packed = b"\x00\x02" + b"".join(
        b"\xff" + part.ljust(8, b"x") + b"\x00"
        for part in (b"https://", b"github.c", b"om/acme/", b"private-", b"name-old")
    )
    for name in (*outputs.values(), "all.md", "all.svg"):
        (tmp_path / name).write_text("private-name", encoding="utf-8")
    (tmp_path / "all.capnp.bin").write_bytes(packed)

    if command == "rollup":
        run_rollup(load_rollup_config(tmp_path / "manifest.toml"), fetcher=Replies(), now_utc=NOW)
    else:
        cfg = load_contributions_config(tmp_path / "manifest.toml")
        run_contributions(cfg, fetcher=Replies(), now_utc=NOW)

    written = {path.name for path in tmp_path.iterdir()} - {"manifest.toml"}
    assert written == {*outputs.values(), "all.json", "all.md", "all.svg"}
    for name in written:
        assert "private-name" not in (tmp_path / name).read_text(encoding="utf-8"), name


def test_an_interrupted_write_keeps_the_published_snapshot(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    manifest = tmp_path / "contributions.toml"
    manifest.write_text(
        """schema_version = 2

[contributor]
handle = "octocat"

[[contributions]]
repo = "acme/widgets"

[output]
format = "json"
json = "contributions.json"
""",
        encoding="utf-8",
    )
    cfg = load_contributions_config(manifest)
    run_contributions(cfg, fetcher=Replies(), now_utc=BEFORE)
    published = (tmp_path / "contributions.json").read_bytes()

    def crash(*_: Any) -> None:
        raise OSError("disk full")

    monkeypatch.setattr("os.replace", crash)
    with pytest.raises(OSError, match="disk full"):
        run_contributions(cfg, fetcher=Replies(), now_utc=NOW)
    assert (tmp_path / "contributions.json").read_bytes() == published
    assert sorted(p.name for p in tmp_path.iterdir()) == ["contributions.json", "contributions.toml"]


def test_cv_files_are_written_below_the_given_directory_only(tmp_path: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    snapshot = {"contributor": {"handle": "octocat"}, "contributions": [], "totals": {}}

    write_cv_outputs(snapshot, root, CvOutputsConfig(org=Path("cv/contributions.org")))
    assert (root / "cv" / "contributions.org").is_file()

    for path in (tmp_path / "prose.txt", Path("../prose.txt")):
        with pytest.raises(ValueError, match="is not a relative path"):
            write_cv_outputs(snapshot, root, CvOutputsConfig(prose=path))
    assert not (tmp_path / "prose.txt").exists()
