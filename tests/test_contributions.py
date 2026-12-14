"""Tests for upstream/external open-source contributions, CV renderers, and rollup integration."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from meerkat.cli import main
from meerkat.config import load_contributions_config, load_rollup_config
from meerkat.contributions import render_cv, run_contributions
from meerkat.rollup import run_rollup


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
