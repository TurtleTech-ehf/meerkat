"""Tests for all 8 public collectors, cached fallback, and Antics load-safety guards."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from replies import BEFORE, NOW, Replies

from meerkat.collectors import (
    collect_antics,
    collect_conda_forge,
    collect_cran,
    collect_crate,
    collect_github,
    collect_npm,
    collect_pypi,
    collect_scholarly,
)
from meerkat.config import AnticsConfig, ConfigError, DoiSpec, ZenodoSpec, load_project_config
from meerkat.fetch import run_fetch


def _busy() -> Replies:
    """A service that answers every request without the numbers it was asked for."""
    return Replies(("", {"data": [], "message": {}, "stats": {}, "overview": {}, "title": "Busy"}))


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
        "https://api.github.com/repos/TheochemUI/eOn/releases?per_page=100&page=1": [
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


@pytest.mark.parametrize(
    "collect", [collect_crate, collect_pypi, collect_conda_forge, collect_npm, collect_cran]
)
def test_a_package_reply_without_counters_keeps_the_measured_row(collect: Any) -> None:
    measured = {
        "name": "widgets",
        "latest_version": "1.0.0",
        "downloads": 900,
        "last_day": 2,
        "last_week": 10,
        "last_month": 40,
        "status": "ok",
        "fetched_at": BEFORE,
    }
    kept = collect("widgets", measured, NOW, _busy())
    assert {key: kept[key] for key in measured} == measured | {"status": "cached"}
    for never_measured in ({}, {"downloads": 0, "status": "error"}):
        assert collect("widgets", never_measured, NOW, _busy())["status"] == "error"


def test_a_run_without_any_measurement_is_an_error(tmp_path: Path) -> None:
    cfg_path = tmp_path / "meerkat.toml"
    cfg_path.write_text(
        '[project]\nname = "widgets"\n\n[registries]\ncrates = ["widgets"]\n', encoding="utf-8"
    )
    cfg = load_project_config(cfg_path)
    with pytest.raises(RuntimeError, match="all configured collectors failed"):
        run_fetch(cfg, fetcher=Replies(), now_utc=NOW)
    assert not (tmp_path / cfg.output.json_path).exists()


def test_a_partial_github_reply_updates_only_what_it_carries() -> None:
    measured = {
        "stars": 40,
        "forks": 7,
        "watchers": 3,
        "open_issues": 5,
        "release_count": 2,
        "latest_tag": "v1.0.0",
        "release_downloads": 120,
        "contributors": 4,
        "status": "ok",
        "fetched_at": BEFORE,
    }
    partial = Replies(
        ("/releases", {"message": "unavailable"}),
        ("/contributors", {"message": "unavailable"}),
        ("/repos/acme/widgets", {"stargazers_count": 41}),
    )
    assert collect_github("acme/widgets", measured, NOW, partial) == measured | {
        "repo": "acme/widgets",
        "url": "https://github.com/acme/widgets",
        "stars": 41,
        # The other numbers are those of the earlier run, and the row says so.
        "status": "cached",
    }


def test_releases_past_the_first_page_count() -> None:
    def releases(tag: str, count: int) -> list[dict[str, Any]]:
        return [{"tag_name": tag, "assets": [{"download_count": 3}]}] * count

    def collect(prev: dict[str, Any], second: Any) -> dict[str, Any]:
        replies = Replies(
            ("/releases?per_page=100&page=1", releases("v2.0.0", 100)),
            ("/releases?per_page=100&page=2", second),
        )
        return collect_github("acme/widgets", prev, NOW, replies)

    everything = collect({}, releases("v1.0.0", 40))
    assert (everything["release_count"], everything["release_downloads"]) == (140, 420)
    assert everything["latest_tag"] == "v2.0.0"

    cut_short = collect(everything, {"message": "unavailable"})
    assert (cut_short["release_count"], cut_short["release_downloads"]) == (140, 420)
    fewer = collect(everything, [])
    assert (fewer["release_count"], fewer["release_downloads"]) == (100, 300)


def test_a_very_long_release_list_never_lowers_the_numbers() -> None:
    replies = Replies(("/releases", [{"assets": [{"download_count": 1}]}] * 100))
    published = {"release_count": 1000, "release_downloads": 5000, "status": "ok"}
    out = collect_github("acme/widgets", published, NOW, replies)
    assert (out["release_count"], out["release_downloads"]) == (1000, 5000)
    assert len(replies.asked) == 12


def test_github_is_only_asked_about_owner_name_repositories() -> None:
    replies = Replies()
    for repo in [
        "widgets",
        "/widgets",
        "../user/emails",
        "acme/..",
        "acme/../../user",
        "acme/widgets/issues",
        "acme/widgets?per_page=1",
        "acme/widgets#",
        "acme%2Fwidgets/issues",
        "acme/wid gets",
        "acme/widgets\n",
        "https://github.com/acme/widgets",
    ]:
        assert collect_github(repo, {}, NOW, replies)["status"] == "error", repo
    assert replies.asked == []

    collect_github("acme-inc/widgets.rs", {}, NOW, replies)
    base = "https://api.github.com/repos/acme-inc/widgets.rs"
    assert replies.asked == [
        base,
        f"{base}/releases?per_page=100&page=1",
        f"{base}/contributors?per_page=100",
    ]


def test_scholarly_status_follows_its_rows() -> None:
    def collect(prev: dict[str, Any], now: str, replies: Replies) -> dict[str, Any]:
        dois = (DoiSpec(doi="10.1000/widgets", label="Widgets"),)
        return collect_scholarly(dois, (ZenodoSpec(record_id="42"),), prev, now, replies)

    first = collect({}, BEFORE, _busy())
    assert first["status"] == "error"

    answered = Replies(
        ("crossref", {"message": {"is-referenced-by-count": 12}}),
        ("zenodo.org", {"stats": {"unique_downloads": 30, "unique_views": 50}}),
    )
    measured = collect(first, BEFORE, answered)
    assert measured["status"] == "ok"

    kept = collect(measured, NOW, _busy())
    assert kept["status"] == "cached"
    assert kept["works"][0]["status"] == "cached"
    assert kept["zenodo"][0]["status"] == "cached"
    assert kept["fetched_at"] == BEFORE
    assert kept["total_citations"] == 12
    assert (kept["zenodo_downloads"], kept["zenodo_views"]) == (30, 50)


def test_a_snapshot_of_the_rust_client_keeps_its_datacite_count_and_fields() -> None:
    dois = (DoiSpec(doi="10.5281/zenodo.42", label="Widgets"),)
    written: dict[str, Any] = {
        "works": [{"doi": "10.5281/zenodo.42", "datacite_citations": 18, "status": "ok"}],
        "citing_fields": [{"field": "Chemistry", "count": 6}],
    }
    crossref = ("crossref", {"message": {"is-referenced-by-count": 11}})
    kept = collect_scholarly(dois, (), written, NOW, Replies(crossref))
    assert kept["works"][0]["datacite_citations"] == 18
    assert kept["total_citations"] == 18
    assert kept["citing_fields"] == written["citing_fields"]

    datacite = ("datacite", {"data": {"attributes": {"citationCount": 21}}})
    fresh = collect_scholarly(dois, (), written, NOW, Replies(crossref, datacite))
    assert fresh["total_citations"] == 21


def test_a_doi_with_reserved_characters_stays_in_the_path() -> None:
    doi = "10.1002/(SICI)1097-461X(1999)75:4<815::AID-QUA43>3.0.CO;2-#"
    replies = Replies()
    collect_scholarly((DoiSpec(doi=doi, label="Widgets"),), (), {}, NOW, replies)
    path = "10.1002/%28SICI%291097-461X%281999%2975%3A4%3C815%3A%3AAID-QUA43%3E3.0.CO%3B2-%23"
    assert replies.asked == [
        f"https://api.crossref.org/works/{path}",
        f"https://api.openalex.org/works/https://doi.org/{path}",
        f"https://api.datacite.org/dois/{path}",
    ]


def test_antics_requests_stay_on_the_configured_route() -> None:
    replies = Replies()
    for cfg in [
        AnticsConfig(share_token=".."),
        AnticsConfig(share_token="../../admin"),
        AnticsConfig(share_token="tok-1?period=1"),
        AnticsConfig(share_token="tok-1#"),
        AnticsConfig(share_token="tok-1", api_base="http://169.254.169.254/latest/meta-data"),
        AnticsConfig(share_token="tok-1", api_base="https://antics-api.turtletech.us/?next="),
        AnticsConfig(share_token="tok-1", api_base="https://antics-api.turtletech.us/x#"),
        AnticsConfig(share_token="tok-1", api_base="https://user@antics-api.turtletech.us"),
    ]:
        out = collect_antics(cfg, {}, NOW, replies)
        assert out["status"] == "error", cfg
        assert "dashboard_url" not in out, cfg
    assert replies.asked == []

    collect_antics(AnticsConfig(share_token="tok-1"), {}, NOW, replies)
    share = AnticsConfig(mode="share", share_token="tok-1", period="30d&admin=1")
    collect_antics(share, {}, NOW, replies)
    assert replies.asked == [
        "https://antics-api.turtletech.us/api/d/tok-1?period=30d",
        "https://antics-api.turtletech.us/share/tok-1/overview?period=30d%26admin%3D1",
    ]


def test_a_dashboard_reply_without_any_part_keeps_the_published_numbers() -> None:
    answered = Replies(
        (
            "/api/d/tok-1",
            {
                "title": "Widgets",
                "start": "2026-11-08",
                "end": "2026-12-08",
                "traffic": {"visitors": 310, "pageviews": 890},
                "pages": [{"label": "/", "visitors": 88, "pageviews": 210}],
            },
        )
    )
    polled = AnticsConfig(share_token="tok-1")
    measured = collect_antics(polled, {}, BEFORE, answered)
    assert measured["status"] == "ok"
    assert (measured["visitor_days"], measured["pageviews"]) == (310, 890)

    cached = measured | {"status": "cached"}
    assert collect_antics(polled, measured, NOW, _busy()) == cached
    assert collect_antics(AnticsConfig(), measured, NOW, _busy()) == cached

    assert collect_antics(polled, {}, NOW, _busy())["status"] == "error"
    assert collect_antics(AnticsConfig(), {}, NOW, _busy())["status"] == "skipped"


def test_a_dashboard_shared_without_its_traffic_shows_the_other_panels() -> None:
    def row(label: str) -> dict[str, Any]:
        return {"label": label, "visitors": 5, "pageviews": 9}

    dates = {"start": "2026-11-15", "end": "2026-12-15"}
    shared = Replies(("/api/d/tok-1", {"title": "Widgets", "pages": [row("/new")]} | dates))
    published = {
        "visitor_days": 310,
        "pageviews": 890,
        "top_pages": [row("/old")],
        "top_sources": [row("github.com")],
        "status": "ok",
        "fetched_at": BEFORE,
    }
    for prev in ({}, published):
        out = collect_antics(AnticsConfig(share_token="tok-1"), prev, NOW, shared)
        assert (out["status"], out["fetched_at"]) == ("ok", NOW)
        assert (out["top_pages"], out["top_sources"]) == ([row("/new")], [])
        assert (out["visitor_days"], out["pageviews"]) == (0, 0)


@pytest.mark.parametrize("token", ["", "tok-1"])
def test_antics_addresses_follow_the_manifest_not_the_last_snapshot(token: str) -> None:
    published = {
        "widget_url": "https://antics.turtletech.us/d/old/widget?sig=1",
        "dashboard_url": "https://antics.turtletech.us/share/old",
        "pageviews": 890,
    }
    current = "https://antics.turtletech.us/share/new"
    cfg = AnticsConfig(share_token=token, dashboard_url=current)
    out = collect_antics(cfg, published, NOW, _busy())
    assert "widget_url" not in out
    assert out["dashboard_url"] == current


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
