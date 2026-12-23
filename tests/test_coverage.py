"""What a run publishes and reports when a source does not answer."""

from __future__ import annotations

import io
import json
from pathlib import Path
from typing import Any

import pytest

from meerkat import http as client
from meerkat.cli import main
from meerkat.contributions import render_cv
from meerkat.svg import render_contributions_svg

MANIFEST = """[project]
name = "demo"
repo = "acme/demo"

[registries]
crates = ["kept"]
pypi = ["half"]
conda_forge = ["never"]
npm = ["fresh"]

[scholarly]
dois = ["10.1000/silent"]
zenodo_records = ["42"]

[output]
format = "FORMAT"
json = "stats.json"
svg = "chart.svg"
page = "page.txt"
"""
KEPT = {
    "name": "kept",
    "latest_version": "1.0.0",
    "downloads": 900,
    "recent_downloads": 40,
    "versions": 3,
    "status": "ok",
    "fetched_at": "2020-01-02T03:04:05Z",
}


@pytest.fixture
def web(monkeypatch: pytest.MonkeyPatch) -> dict[str, Any]:
    """The answers of all services by a part of their address. The others are out of reach."""
    answers: dict[str, Any] = {}

    def opened(request: Any, _timeout: int) -> io.BytesIO:
        for part, answer in answers.items():
            if part in request.full_url:
                return io.BytesIO(json.dumps(answer).encode())
        raise OSError("out of reach")

    monkeypatch.setattr(client, "_open", opened)
    monkeypatch.setattr("time.sleep", lambda _seconds: None)
    for name in ("GITHUB_TOKEN", "GH_TOKEN"):
        monkeypatch.delenv(name, raising=False)
    return answers


@pytest.mark.parametrize("fmt", ["org", "myst"])
def test_a_source_that_does_not_answer_is_no_zero(
    tmp_path: Path, web: dict[str, Any], capsys: pytest.CaptureFixture[str], fmt: str
) -> None:
    manifest = tmp_path / "meerkat.toml"
    manifest.write_text(MANIFEST.replace("FORMAT", fmt), encoding="utf-8")
    earlier = {"updated_utc": KEPT["fetched_at"], "crates": {"kept": KEPT}}
    (tmp_path / "stats.json").write_text(json.dumps(earlier), encoding="utf-8")
    web["registry.npmjs.org"] = {"version": "2.0.0"}
    web["api.npmjs.org"] = {"downloads": 70}
    # The package is known, but the service that counts its downloads is away.
    web["pypi.org/pypi/half"] = {"info": {"version": "0.3.0"}, "releases": {"0.3.0": []}}
    # The releases are known, but nothing else about the repository is.
    web["/repos/acme/demo/releases"] = [{"tag_name": "v1", "assets": [{"download_count": 5}]}]

    assert main(["fetch", "--config", str(manifest)]) == 3

    stats = json.loads((tmp_path / "stats.json").read_text(encoding="utf-8"))
    rows = {"kept": stats["crates"]["kept"], "half": stats["pypi"]["half"]}
    rows |= {"never": stats["conda_forge"]["never"], "fresh": stats["npm"]["fresh"]}
    rows |= {"github": stats["github"], "work": stats["scholarly"]["works"][0]}
    assert {name: row["status"] for name, row in rows.items()} == {
        "kept": "cached",
        "half": "error",
        "never": "error",
        "fresh": "ok",
        "github": "error",
        "work": "error",
    }
    assert (rows["kept"]["downloads"], rows["kept"]["fetched_at"]) == (900, KEPT["fetched_at"])

    page = (tmp_path / "page.txt").read_text(encoding="utf-8")
    tag = "=v1=" if fmt == "org" else "`v1`"
    assert "| 900 (as of 2020-01-02) | 40 (90d), 3 versions |" in page
    assert "| 70 (30d) |" in page
    assert page.count("| n/a | no answer so far |") == 3
    assert f"| {tag} | n/a | no answer so far |" in page
    assert "**n/a**" in page and "0 stars" not in page
    assert "(Crossref)" not in page and "unique downloads" not in page
    assert "Kept from an earlier run: crates.io kept (2020-01-02)." in page
    assert "Without complete figures so far, so the totals are too low: PyPI half, conda-forge never, " in page

    chart = (tmp_path / "chart.svg").read_text(encoding="utf-8")
    assert ">900 (*)</text>" in chart and "(*) from an earlier run" in chart
    assert chart.count(">n/a</text>") == 3

    said = capsys.readouterr().err
    assert "this run is incomplete" in said
    for line in ("crates.io kept (kept from 2020-01-02)", "PyPI half (no figures so far)"):
        assert line in said
    assert "npm fresh" not in said


def test_the_log_names_no_repository_that_may_be_private(
    web: dict[str, Any], capsys: pytest.CaptureFixture[str]
) -> None:
    assert web == {}
    assert client.fetch_json("https://api.github.com/repos/acme/secret-name") is None
    assert client.fetch_json("https://demo.example/stats.json") is None
    said = capsys.readouterr().err
    assert "https://api.github.com/" in said and "secret-name" not in said
    assert "https://demo.example/stats.json" in said


def test_a_run_with_every_answer_succeeds(tmp_path: Path, web: dict[str, Any]) -> None:
    manifest = tmp_path / "meerkat.toml"
    manifest.write_text(
        '[project]\nname = "demo"\n[registries]\ncrates = ["kept"]\n[output]\njson = "stats.json"\n',
        encoding="utf-8",
    )
    web["crates.io"] = {"crate": {"downloads": 0, "max_stable_version": "1.0.0"}}
    assert main(["fetch", "--config", str(manifest)]) == 0
    web.clear()
    # Nobody has downloaded it yet. That was measured, but there is no count to keep.
    assert main(["fetch", "--config", str(manifest)]) == 1


def test_a_count_of_an_older_version_that_was_never_measured_is_not_kept(
    tmp_path: Path, web: dict[str, Any]
) -> None:
    """Older versions called a package measured as soon as its name was known."""
    manifest = tmp_path / "meerkat.toml"
    manifest.write_text(
        '[project]\nname = "demo"\n[registries]\npypi = ["half"]\nnpm = ["fresh"]\n'
        '[output]\njson = "stats.json"\npage = "page.txt"\n',
        encoding="utf-8",
    )
    earlier = {"pypi": {"half": KEPT | {"name": "half", "downloads": 0, "status": "cached"}}}
    (tmp_path / "stats.json").write_text(json.dumps(earlier), encoding="utf-8")
    web["npmjs.org"] = {"version": "2.0.0", "downloads": 70}
    assert main(["fetch", "--config", str(manifest)]) == 3
    assert "| n/a | no answer so far |" in (tmp_path / "page.txt").read_text(encoding="utf-8")


def test_contributions_and_rollups_report_what_did_not_answer(
    tmp_path: Path, web: dict[str, Any], capsys: pytest.CaptureFixture[str]
) -> None:
    contributor = '[contributor]\nhandle = "octocat"\n'
    projects = '[[contributions]]\nrepo = "acme/kept"\n[[contributions]]\nrepo = "acme/never"\n'
    (tmp_path / "contributions.toml").write_text(
        contributor + projects + '[output]\njson = "all.json"\npage = "all.md"\n', encoding="utf-8"
    )
    kept = {
        "name": "kept",
        "repo": "acme/kept",
        "merged_prs": 9,
        "reviewed_prs": 4,
        "stars": 30,
        "status": "ok",
        "fetched_at": KEPT["fetched_at"],
    }
    (tmp_path / "all.json").write_text(json.dumps({"contributions": [kept]}), encoding="utf-8")
    assert main(["contributions", "--manifest", str(tmp_path / "contributions.toml")]) == 3
    said = capsys.readouterr().err
    assert "kept (kept from 2020-01-02)" in said and "never (no figures so far)" in said
    page = (tmp_path / "all.md").read_text(encoding="utf-8")
    assert "as of 2020-01-02 |" in page
    assert "Without figures so far, and not listed: never." in page
    assert "across 1 upstream projects" in page

    snapshot = json.loads((tmp_path / "all.json").read_text(encoding="utf-8"))
    for fmt in ("latex", "typst", "org", "markdown", "json-resume", "html", "prose"):
        text = render_cv(snapshot, fmt)
        assert "as of 2020-01-02" in text and "never" not in text, fmt
    assert "as of 2020-01-02" in render_contributions_svg(snapshot)

    # A search that failed is reported although no project shows it.
    (tmp_path / "found.toml").write_text(
        contributor + "[discovery]\nauto_discover = true\n[output]\njson = 'found.json'\n",
        encoding="utf-8",
    )
    assert main(["contributions", "--manifest", str(tmp_path / "found.toml")]) == 3
    assert "the search for projects on GitHub" in capsys.readouterr().err
    web["/search/issues"] = {"total_count": 0, "items": []}
    assert main(["contributions", "--manifest", str(tmp_path / "found.toml")]) == 0

    (tmp_path / "rollup.toml").write_text(
        '[rollup]\ntitle = "All"\n[[projects]]\nname = "Demo"\n'
        'stats_json_url = "https://demo.example/stats.json"\n[output]\njson = "rollup.json"\n',
        encoding="utf-8",
    )
    assert main(["rollup", "--manifest", str(tmp_path / "rollup.toml")]) == 3
    assert "Demo (no figures so far)" in capsys.readouterr().err
    web["demo.example"] = {"totals": {"all_downloads": 5}}
    assert main(["rollup", "--manifest", str(tmp_path / "rollup.toml")]) == 0
