"""Tests for scoped rollups and unique-DOI citation deduplication."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from replies import NOW, Replies

from meerkat.config import RollupConfig, load_rollup_config
from meerkat.rollup import run_rollup


def test_rollup_deduplicates_shared_own_dois(tmp_path: Path) -> None:
    manifest = tmp_path / "research-rollup.toml"
    manifest.write_text(
        """
schema_version = 1

[rollup]
title = "Research Software Adoption"
scope = "research.rgoswami.me"
description = "Scientific computing and RSE packages."

[output]
format = "hugo"
json = "data/adoption_rollup.json"
svg = "static/img/adoption_rollup.svg"
page = "content/software/stats.md"

[[projects]]
name = "eOn"
slug = "eon"
stats_json_url = "https://eondocs.org/_static/stats.json"
docs_url = "https://eondocs.org"

[[projects]]
name = "GPRidge"
slug = "gpridge"
stats_json_url = "https://gpridge.rgoswami.me/_static/stats.json"
docs_url = "https://gpridge.rgoswami.me"
""",
        encoding="utf-8",
    )

    shared_doi = "10.1063/5.0251754"
    payloads: dict[str, Any] = {
        "https://eondocs.org/_static/stats.json": {
            "updated_utc": "2026-12-13T06:00:00Z",
            "totals": {"all_downloads": 1200},
            "github": {"stars": 50, "url": "https://github.com/TheochemUI/eOn"},
            "scholarly": {
                "works": [
                    {"doi": "10.1088/0965-0393/22/5/055002", "own": True, "citations": 155},
                    {"doi": shared_doi, "own": True, "citations": 12},
                ]
            },
            "antics": {
                "visitor_days": 300,
                "pageviews": 900,
                "dashboard_url": "https://antics-api.turtletech.us/d/eon",
            },
        },
        "https://gpridge.rgoswami.me/_static/stats.json": {
            "updated_utc": "2026-12-13T06:00:00Z",
            "totals": {"all_downloads": 400},
            "github": {"stars": 25, "url": "https://github.com/TheochemUI/gpr_optim"},
            "scholarly": {
                "works": [
                    {"doi": shared_doi, "own": True, "citations": 14},
                ]
            },
            "antics": {
                "visitor_days": 80,
                "pageviews": 210,
                "dashboard_url": "https://antics-api.turtletech.us/d/gpr",
            },
        },
    }

    cfg = load_rollup_config(manifest)
    res = run_rollup(
        cfg,
        fetcher=lambda u, _h, _t: payloads.get(u),
        now_utc="2026-12-13T07:00:00Z",
    )

    assert res["totals"]["all_downloads"] == 1600
    assert res["totals"]["stars"] == 75
    # Unique DOIs: 155 + max(12, 14) = 169 (not 181!)
    assert res["totals"]["unique_doi_count"] == 2
    assert res["totals"]["citations"] == 169
    assert res["totals"]["antics_visitor_days"] == 380
    assert res["totals"]["antics_pageviews"] == 1110

    written_json = json.loads((tmp_path / "data/adoption_rollup.json").read_text(encoding="utf-8"))
    assert written_json["totals"]["citations"] == 169
    page = (tmp_path / "content/software/stats.md").read_text(encoding="utf-8")
    assert 'title: "Research Software Adoption"' in page
    assert "eOn" in page and "GPRidge" in page
    assert (tmp_path / "static/img/adoption_rollup.svg").exists()


def test_rollup_separates_failed_feeds_from_reported_zeroes(tmp_path: Path) -> None:
    from xml.etree import ElementTree

    manifest = tmp_path / "sites.toml"
    for fmt in ("hugo", "org", "myst"):
        manifest.write_text(
            f"""
[rollup]
title = 'A "small" portfolio'
[output]
format = "{fmt}"
svg = "chart.svg"
page = "page.txt"
[[projects]]
name = "Missing"
stats_json_url = "missing.json"
docs_url = "https://example.org/docs/"
[[projects]]
name = "Empty"
stats_json_url = "empty.json"
[[projects]]
name = "Zero"
stats_json_url = "zero.json"
[[projects]]
name = "Popular"
stats_json_url = "popular.json"
""",
            encoding="utf-8",
        )
        feeds = {
            "zero.json": {"totals": {"all_downloads": 0}},
            "empty.json": {},
            "popular.json": {"totals": {"all_downloads": 300}},
        }
        report = run_rollup(load_rollup_config(manifest), lambda u, _h, _t: feeds.get(u))
        assert report["totals"]["ok_count"] == 2
        page = (tmp_path / "page.txt").read_text(encoding="utf-8")
        assert "2 of 4 projects reporting" in page
        assert page.index("Popular") < page.index("Zero") < page.index("Report unavailable")
        assert "0 downloads / 0 citations / 0 GitHub stars" in page
        unavailable = page.split("Report unavailable")[1]
        assert "Missing" in unavailable and "Empty" in unavailable
        assert "https://example.org/docs/" in unavailable
        assert "missing.json" not in page and "empty.json" not in page
        assert "downloads" not in unavailable
        chart = ElementTree.parse(tmp_path / "chart.svg").getroot()
        assert "2 of 4 projects reporting" in chart.attrib["aria-label"]
        assert "Missing" not in chart.attrib["aria-label"]
        assert [node.text for node in chart.findall(".//*[@class='lbl']")] == ["Popular", "Zero"]
        assert [float(node.attrib["width"]) for node in chart.findall(".//*[@fill]")] == [435, 0]


def test_rollup_owned_project_roles(tmp_path: Path) -> None:
    manifest = tmp_path / "roles.toml"
    manifest.write_text(
        """
schema_version = 2

[rollup]
title = "Stewardship Rollup"

[output]
format = "myst"
json = "out/rollup.json"
page = "out/rollup.md"

[[projects]]
name = "d-SEAMS"
slug = "seams-core"
role = "creator & maintainer"
area = "C++ / Lua"
since = "2019"
note = "Ice structure elucidation engine"
stats_json_url = "https://example.org/seams.json"

[[projects]]
name = "eOn"
slug = "eon"
role = "co-maintainer"
since = "2021"
stats_json_url = "https://example.org/eon.json"
""",
        encoding="utf-8",
    )
    feeds = {
        "https://example.org/seams.json": {"totals": {"all_downloads": 500}, "github": {"stars": 80}},
        "https://example.org/eon.json": {"totals": {"all_downloads": 200}, "github": {"stars": 90}},
    }
    report = run_rollup(load_rollup_config(manifest), lambda u, _h, _t: feeds.get(u))
    assert report["totals"]["maintainer_count"] == 2
    assert report["projects"][0]["role"] == "creator & maintainer"
    assert report["projects"][0]["area"] == "C++ / Lua"
    assert report["projects"][0]["since"] == "2019"
    assert report["projects"][1]["role"] == "co-maintainer"
    page = (tmp_path / "out/rollup.md").read_text(encoding="utf-8")
    assert "Creator & maintainer (C++ / Lua)" in page
    assert "since 2019" in page
    assert "Co-maintainer" in page


def _portfolio(tmp_path: Path, *published: dict[str, Any]) -> RollupConfig:
    """Alpha, Beta and Gamma, with the rows that an earlier run has published."""
    manifest = tmp_path / "rollup.toml"
    manifest.write_text(
        """
[rollup]
title = "Portfolio"

[output]
format = "myst"
json = "rollup.json"
svg = "rollup.svg"
page = "rollup.md"

[[projects]]
name = "Alpha"
stats_json_url = "https://example.org/alpha.json"

[[projects]]
name = "Beta"
stats_json_url = "https://example.org/beta.json"

[[projects]]
name = "Gamma"
stats_json_url = "https://example.org/gamma.json"
""",
        encoding="utf-8",
    )
    (tmp_path / "rollup.json").write_text(json.dumps({"projects": published}), encoding="utf-8")
    return load_rollup_config(manifest)


def _published(slug: str, downloads: int, stars: int, citations: int) -> dict[str, Any]:
    return {
        "name": slug.title(),
        "slug": slug,
        "stats_json_url": f"https://example.org/{slug}.json",
        "status": "ok",
        "all_downloads": downloads,
        "stars": stars,
        "citations": citations,
        "updated_utc": "2026-12-01T00:00:00Z",
    }


def _statuses(report: dict[str, Any]) -> list[str]:
    return [row["status"] for row in report["projects"]]


def _pick(row: dict[str, Any], *keys: str) -> list[Any]:
    return [row[key] for key in keys]


def test_rollup_keeps_the_last_report_of_a_project_that_does_not_answer(tmp_path: Path) -> None:
    cfg = _portfolio(tmp_path, _published("alpha", 1000, 10, 4), _published("beta", 400, 25, 7))
    alpha = {
        "updated_utc": NOW,
        "totals": {"all_downloads": 1100},
        "github": {"stars": 11},
        "scholarly": {"works": [{"doi": "10.1000/shared", "own": True, "citations": 16}]},
    }
    report = run_rollup(cfg, Replies(("alpha.json", alpha)), NOW)
    assert _statuses(report) == ["ok", "cached", "error"]
    beta = report["projects"][1]
    assert _pick(beta, "all_downloads", "stars", "citations") == [400, 25, 7]
    assert beta["updated_utc"] == "2026-12-01T00:00:00Z"
    totals = ("ok_count", "all_downloads", "stars", "citations")
    assert _pick(report["totals"], *totals) == [1, 1500, 36, 23]
    assert json.loads((tmp_path / "rollup.json").read_text(encoding="utf-8")) == report

    coverage = "1 of 3 projects reporting"
    page = (tmp_path / "rollup.md").read_text(encoding="utf-8")
    assert f"{coverage} on {NOW[:10]} UTC, 1 more from an earlier report." in page
    assert "Figures kept from the report of 2026-12-01 UTC." in page
    unavailable = page.split("Report unavailable")[1]
    assert "Gamma" in unavailable and "Beta" not in unavailable
    chart = (tmp_path / "rollup.svg").read_text(encoding="utf-8")
    assert f"{coverage}, 1 more from an earlier report" in chart

    # Beta answers again and shares the paper of Alpha, whose row is a kept one now
    works = [{"doi": "10.1000/SHARED", "citations": 20}]
    reply = {"totals": {"all_downloads": 500}, "scholarly": {"works": works}}
    report = run_rollup(cfg, Replies(("beta.json", reply)), NOW)
    assert _statuses(report) == ["cached", "ok", "error"]
    assert _pick(report["totals"], *totals, "unique_doi_count") == [1, 1600, 11, 20, 1]

    report = run_rollup(cfg, Replies(), NOW)
    assert _statuses(report) == ["cached", "cached", "error"]
    assert _pick(report["totals"], *totals, "unique_doi_count") == [0, 1600, 11, 20, 1]


@pytest.mark.parametrize(
    "reply",
    [
        {},
        {"error": "not found"},
        ["not", "a", "report"],
        {"totals": {"all_downloads": "many"}},
        {"totals": {"all_downloads": None}},
        {"totals": {"all_downloads": -5}},
        {"totals": {"all_downloads": 5}, "github": {"stars": True}},
        {"scholarly": {"works": [{"doi": "10.1000/shared", "citations": [1]}]}},
    ],
)
def test_rollup_takes_only_reports_with_figures(tmp_path: Path, reply: Any) -> None:
    cfg = _portfolio(tmp_path, _published("beta", 400, 25, 7))
    report = run_rollup(cfg, Replies(("beta.json", reply), ("gamma.json", reply)), NOW)
    assert _statuses(report) == ["error", "cached", "error"]
    assert report["totals"]["all_downloads"] == 400


def test_rollup_counts_the_citations_of_a_report_that_names_no_doi(tmp_path: Path) -> None:
    works = [{"label": "Technical report", "own": True, "citations": 50}]
    reply = {"totals": {"citations": 50}, "scholarly": {"works": works}}
    report = run_rollup(_portfolio(tmp_path), Replies(("alpha.json", reply)), NOW)
    assert report["projects"][0]["citations"] == 50
    assert _pick(report["totals"], "citations", "unique_doi_count") == [50, 0]
    page = (tmp_path / "rollup.md").read_text(encoding="utf-8")
    assert "50 citations." in page


def test_rollup_falls_back_to_local_reports(tmp_path: Path) -> None:
    cfg = _portfolio(tmp_path)
    local = {slug: tmp_path / f"{slug}.json" for slug in ("alpha", "beta", "gamma")}
    local["alpha"].write_text('{"totals": {"all_downloads": 300}}', encoding="utf-8")
    local["beta"].write_text('{"totals": ', encoding="utf-8")
    report = run_rollup(cfg, Replies(("alpha.json", {})), NOW, local_map=local)
    assert _statuses(report) == ["ok", "error", "error"]
    assert report["totals"]["all_downloads"] == 300


def test_projects_with_the_same_slug_keep_their_own_figures(tmp_path: Path) -> None:
    def project(name: str, address: str, extra: str = "") -> str:
        return (
            f'[[projects]]\nname = "{name}"\nslug = "widgets"\n{extra}'
            f'stats_json_url = "https://{address}/stats.json"\n'
        )

    def repo(address: str) -> str:
        return f'repo_url = "https://{address}"\n'

    head = '[rollup]\ntitle = "Portfolio"\n[output]\nformat = "json"\njson = "rollup.json"\n'
    manifest = tmp_path / "rollup.toml"

    def run(replies: Replies, *projects: str, local: Any = None) -> list[tuple[str, int]]:
        manifest.write_text(head + "".join(projects), encoding="utf-8")
        report = run_rollup(load_rollup_config(manifest), replies, NOW, local_map=local)
        return [(row["status"], row["all_downloads"]) for row in report["projects"]]

    acme = project("Acme", "acme.example", repo("github.com/acme/widgets"))
    other = project("Other", "other.example", repo("github.com/other/widgets"))
    lab = project("Lab", "lab.example", repo("gitlab.com/acme/widgets"))
    plain = project("Plain", "plain.example")
    names = ("acme", "other", "lab", "plain")
    everybody = Replies(
        *(
            (f"{name}.example", {"totals": {"all_downloads": count}})
            for name, count in zip(names, (1, 20, 300, 4000))
        )
    )
    measured = run(everybody, acme, other, lab, plain)
    assert measured == [("ok", 1), ("ok", 20), ("ok", 300), ("ok", 4000)]
    kept = run(Replies(), plain, lab, other, acme)
    assert kept == [("cached", 4000), ("cached", 300), ("cached", 20), ("cached", 1)]
    # A project that is new under a known slug has no figures yet.
    new = project("New", "new.example", repo("github.com/new/widgets"))
    assert run(Replies(), new, acme) == [("error", 0), ("cached", 1)]
    # The report moved, and the repository tells whose it is.
    moved = project("Acme", "moved.example", repo("www.github.com/Acme/widgets.git"))
    assert run(Replies(), moved, new) == [("cached", 1), ("error", 0)]
    # One repository can hold several projects, and then it tells nothing.
    part = project("Part", "part.example", repo("github.com/acme/widgets"))
    assert run(Replies(), moved, part) == [("cached", 1), ("error", 0)]

    (tmp_path / "local.json").write_text('{"totals": {"all_downloads": 7}}', encoding="utf-8")
    local = {"widgets": tmp_path / "local.json"}
    assert run(Replies(), other, new, local=local) == [("error", 0), ("error", 0)]
    assert run(Replies(), other, local=local) == [("ok", 7)]
    by_repo = {"github.com/new/widgets": tmp_path / "local.json"}
    (tmp_path / "rollup.json").unlink()
    assert run(Replies(), other, new, local=by_repo) == [("error", 0), ("ok", 7)]
