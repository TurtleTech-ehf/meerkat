"""Tests for scoped rollups and unique-DOI citation deduplication."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from meerkat.config import load_rollup_config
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

