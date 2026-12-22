"""Tests for all 8 public collectors, cached fallback, and Antics load-safety guards."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from meerkat.config import ConfigError, load_project_config
from meerkat.fetch import run_fetch


def _make_fixtures() -> dict[str, Any]:
    return {
        "https://crates.io/api/v1/crates/rsxcore": {
            "crate": {
                "max_stable_version": "0.3.1",
                "downloads": 132,
                "recent_downloads": 37,
            },
            "versions": [1, 2, 3, 4, 5],
        },
        "https://pypi.org/pypi/pyrsx/json": {
            "info": {"version": "0.3.1"},
            "releases": {"0.1.0": [], "0.3.1": []},
        },
        "https://pypistats.org/api/packages/pyrsx/recent": {
            "data": {"last_day": 5, "last_week": 22, "last_month": 109}
        },
        "https://pypistats.org/api/packages/pyrsx/overall?mirrors=false": {
            "data": [
                {"category": "without_mirrors", "downloads": 1000},
                {"category": "without_mirrors", "downloads": 458},
                {"category": "with_mirrors", "downloads": 9999},
            ]
        },
        "https://api.anaconda.org/package/conda-forge/eon": {
            "latest_version": "2.9.0",
            "versions": ["2.8.0", "2.9.0"],
            "files": [
                {"ndownloads": 420, "attrs": {"subdir": "linux-64"}},
                {"ndownloads": 180, "attrs": {"subdir": "osx-arm64"}},
            ],
        },
        "https://registry.npmjs.org/sembr/latest": {"version": "1.2.0"},
        "https://api.npmjs.org/downloads/point/last-month/sembr": {"downloads": 77},
        "https://cranlogs.r-pkg.org/downloads/total/last-month/dseams": [{"downloads": 33}],
        "https://api.github.com/repos/TheochemUI/eOn": {
            "stargazers_count": 48,
            "forks_count": 21,
            "subscribers_count": 9,
            "open_issues_count": 6,
        },
        "https://api.github.com/repos/TheochemUI/eOn/releases?per_page=100": [
            {"tag_name": "v2.9.0", "assets": [{"download_count": 150}, {"download_count": 50}]}
        ],
        "https://api.github.com/repos/TheochemUI/eOn/contributors?per_page=100": [
            {"login": "a"},
            {"login": "b"},
        ],
        "https://api.crossref.org/works/10.1088/0965-0393/22/5/055002": {
            "message": {"is-referenced-by-count": 140}
        },
        "https://api.openalex.org/works/https://doi.org/10.1088/0965-0393/22/5/055002": {
            "cited_by_count": 155
        },
        "https://zenodo.org/api/records/20531538": {
            "stats": {"unique_downloads": 1029, "unique_views": 550}
        },
        "https://antics-api.turtletech.us/api/d/dash-tok-1?period=30d": {
            "title": "eOn Docs",
            "start": "2026-11-13",
            "end": "2026-12-13",
            "traffic": {"visitors": 310, "pageviews": 890, "series": []},
            "pages": [
                {"label": "/user_guide/neb.html", "visitors": 88, "pageviews": 210},
                {"label": "/install/index.html", "visitors": 65, "pageviews": 120},
            ],
            "sources": [{"label": "github.com", "visitors": 45, "pageviews": 90}],
        },
        "https://antics-api.turtletech.us/share/share-tok-2/overview?period=30d": {
            "token": "share-tok-2",
            "domain": "rsx.rgoswami.me",
            "title": "rsx-rs",
            "overview": {
                "period": "30d",
                "summary": {"visitor_days": 142, "total_pageviews": 412},
                "top_pages": [{"dimension": "/index.html", "visitor_days": 70, "pageviews": 190}],
                "top_sources": [{"dimension": "github.com", "visitor_days": 40, "pageviews": 80}],
                "top_countries": [{"dimension": "US", "visitor_days": 55, "pageviews": 130}],
            },
        },
    }


def test_full_fetch_and_auto_doi_import(tmp_path: Path) -> None:
    fixtures = _make_fixtures()
    (tmp_path / "citations.toml").write_text(
        """
schema_version = 1

[meta]
software = "eOn"
slug = "eon"

[[entries]]
key = "eon_base"
label = "Chill et al. (2014) -- eOn"
own = true
always = true
doi = "10.1088/0965-0393/22/5/055002"
citation = "Chill et al., MSME 22, 055002 (2014)"
bibtex = "@article{chill2014eon, title={EON}}"

[[entries]]
key = "ci_neb"
label = "CI-NEB"
own = false
always = false
doi = "10.1063/1.1329672"
citation = "Henkelman et al. (2000)"
bibtex = "@article{henkelman2000, title={CI-NEB}}"
""",
        encoding="utf-8",
    )

    cfg_path = tmp_path / ".meerkat.toml"
    cfg_path.write_text(
        """
schema_version = 1

[project]
name = "eOn"
slug = "eon"
docs_url = "https://eondocs.org"
repo = "TheochemUI/eOn"
citations_file = "citations.toml"

[registries]
crates = ["rsxcore"]
pypi = ["pyrsx"]
conda_forge = ["eon"]
npm = ["sembr"]
cran = ["dseams"]

[scholarly]
zenodo_records = [{ record_id = "20531538", label = "Zenodo Concept" }]

[antics]
mode = "dashboard"
share_token = "dash-tok-1"
period = "30d"
embed = false

[output]
format = "myst"
json = "docs/source/_static/stats.json"
svg = "docs/source/fig/adoption_summary.svg"
svg_doc_path = "fig/adoption_summary.svg"
page = "docs/source/stats.md"
""",
        encoding="utf-8",
    )

    cfg = load_project_config(cfg_path)
    # Only own = true DOI is imported into scholarly stats tracking.
    assert [d.doi for d in cfg.dois] == ["10.1088/0965-0393/22/5/055002"]

    stats = run_fetch(
        cfg,
        fetcher=lambda url, _h, _t: fixtures.get(url),
        now_utc="2026-12-13T12:00:00Z",
    )

    assert stats["conda_forge"]["eon"]["downloads"] == 600
    assert stats["conda_forge"]["eon"]["platforms"] == ["linux-64", "osx-arm64"]
    assert stats["pypi"]["pyrsx"]["downloads"] == 1458
    assert stats["crates"]["rsxcore"]["downloads"] == 132
    assert stats["npm"]["sembr"]["last_month"] == 77
    assert stats["cran"]["dseams"]["last_month"] == 33
    assert stats["github"]["release_downloads"] == 200
    assert stats["scholarly"]["total_citations"] == 155
    assert stats["scholarly"]["zenodo_downloads"] == 1029
    assert stats["antics"]["visitor_days"] == 310
    assert stats["antics"]["pageviews"] == 890
    assert stats["antics"]["dashboard_url"] == "https://antics-api.turtletech.us/d/dash-tok-1"
    assert stats["totals"]["all_downloads"] == 132 + 1458 + 600 + 77 + 33 + 200 + 1029
    assert stats["totals"]["npm_downloads"] == 77
    assert stats["totals"]["cran_downloads"] == 33

    # Verify files were written
    written = json.loads((tmp_path / "docs/source/_static/stats.json").read_text(encoding="utf-8"))
    assert written["schema_version"] == 1
    assert len(written["history"]) == 1
    assert "eOn Cumulative Downloads" in (tmp_path / "docs/source/fig/adoption_summary.svg").read_text(
        encoding="utf-8"
    )
    page = (tmp_path / "docs/source/stats.md").read_text(encoding="utf-8")
    assert "Antics public dashboard" in page
    assert "310" in page and "890" in page


def test_partial_failure_retains_cached_values(tmp_path: Path) -> None:
    fixtures = _make_fixtures()
    cfg_path = tmp_path / ".meerkat.toml"
    cfg_path.write_text(
        """
schema_version = 1

[project]
name = "rsx-rs"
slug = "rsx"
docs_url = "https://rsx.rgoswami.me"
repo = "TheochemUI/eOn"

[registries]
crates = ["rsxcore"]
pypi = ["pyrsx"]

[antics]
mode = "share"
share_token = "share-tok-2"
period = "30d"

[output]
format = "org"
""",
        encoding="utf-8",
    )
    cfg = load_project_config(cfg_path)
    run_fetch(cfg, fetcher=lambda u, _h, _t: fixtures.get(u), now_utc="2026-12-12T06:00:00Z")

    # Second run: pypistats & antics fail, crates & github succeed
    def flaky(url: str, _h: Any, _t: int) -> Any:
        if "pypistats" in url or "pypi.org" in url or "antics" in url:
            return None
        return fixtures.get(url)

    stats2 = run_fetch(cfg, fetcher=flaky, now_utc="2026-12-13T06:00:00Z")
    assert stats2["pypi"]["pyrsx"]["downloads"] == 1458
    assert stats2["pypi"]["pyrsx"]["status"] == "cached"
    assert stats2["antics"]["visitor_days"] == 142
    assert stats2["antics"]["status"] == "cached"
    assert stats2["crates"]["rsxcore"]["status"] == "ok"
    assert len(stats2["history"]) == 2


def test_rejects_iframe_embed_on_polling_share_route(tmp_path: Path) -> None:
    cfg_path = tmp_path / ".meerkat.toml"
    cfg_path.write_text(
        """
schema_version = 1

[project]
name = "bad"
slug = "bad"

[antics]
mode = "share"
share_token = "tok"
embed = true
""",
        encoding="utf-8",
    )
    with pytest.raises(ConfigError, match="never iframe /share/"):
        load_project_config(cfg_path)


def test_http_url_validation_and_rejection() -> None:
    from meerkat.http import fetch_json, post_json, validate_remote_url

    assert validate_remote_url("https://crates.io/api/v1/crates/meerkat-stats").startswith("https://")
    assert validate_remote_url("http://127.0.0.1:8080/stats.json").startswith("http://127.0.0.1")
    assert validate_remote_url("http://localhost:3000/test").startswith("http://localhost")

    for bad in [
        "",
        "file:///etc/passwd",
        "ftp://example.org/file",
        "http://example.org/insecure",
        "http://169.254.169.254/latest/meta-data/",
        "https://example.org/a\r\nX-Injected: 1",
        "https://example.org/has space",
        "https://example.org/" + "a" * 9000,
    ]:
        with pytest.raises(ValueError):
            validate_remote_url(bad)
        assert fetch_json(bad) is None
        assert post_json(bad, {"q": 1}) is None
