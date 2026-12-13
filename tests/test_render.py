"""Tests for Org/MyST renderers and synced 'How to Cite' pages."""

from __future__ import annotations

from pathlib import Path

from adoption_stats.config import load_citations_config, load_project_config
from adoption_stats.fetch import run_fetch
from adoption_stats.render import render_citing_page


def test_render_citing_org_and_myst(tmp_path: Path) -> None:
    cit_path = tmp_path / "citations.toml"
    cit_path.write_text(
        """
schema_version = 1

[meta]
software = "eOn"
slug = "eon"
env_disable = "EON_NO_CITE"
bibtex_filename = "eon_citations.bib"

[[entries]]
key = "eon_base"
label = "eOn"
own = true
always = true
doi = "10.1088/0965-0393/22/5/055002"
citation = "Chill et al., MSME 22, 055002 (2014)"
bibtex = "@article{chill2014eon, title={EON}, year={2014}}"

[[entries]]
key = "ci_neb"
label = "CI-NEB"
own = false
always = false
trigger = "neb.climbing_image = true"
doi = "10.1063/1.1329672"
citation = "Henkelman et al., JCP 113, 9901 (2000)"
bibtex = "@article{henkelman2000, title={CI-NEB}, year={2000}}"
""",
        encoding="utf-8",
    )
    cfg = load_citations_config(cit_path)

    org = render_citing_page(cfg, fmt="org")
    assert "#+TITLE: Citing eOn" in org
    assert "* Base Citation" in org
    assert "* Method-Specific Citations" in org
    assert "neb.climbing_image = true" in org
    assert "EON_NO_CITE=1" in org

    myst = render_citing_page(cfg, fmt="myst")
    assert "# Citing eOn" in myst
    assert "## Method-Specific Citations" in myst
    assert "```bibtex" in myst


def test_opt_in_widget_embed_in_org_and_myst(tmp_path: Path) -> None:
    cfg_path = tmp_path / ".adoption-stats.toml"
    cfg_path.write_text(
        """
schema_version = 1

[project]
name = "Demo"
slug = "demo"
docs_url = "https://demo.rgoswami.me"

[antics]
mode = "dashboard"
share_token = "tok1"
embed = true
widget_url = "https://antics-api.turtletech.us/d/tok1/widget?sig=abc"

[output]
format = "org"
""",
        encoding="utf-8",
    )
    cfg = load_project_config(cfg_path)
    run_fetch(
        cfg,
        fetcher=lambda _u, _h, _t: {"traffic": {"visitors": 10, "pageviews": 25}, "pages": []},
        now_utc="2026-12-13T08:00:00Z",
    )
    page = (tmp_path / "docs/orgmode/stats.org").read_text(encoding="utf-8")
    assert "<details>" in page
    assert "https://antics-api.turtletech.us/d/tok1/widget?sig=abc" in page
    assert 'loading="lazy"' in page


def test_table_rows_never_contain_unescaped_pipe_in_cells(tmp_path: Path) -> None:
    cfg_path = tmp_path / ".adoption-stats.toml"
    cfg_path.write_text(
        """
schema_version = 1

[project]
name = "Demo"
slug = "demo"
repo = "TheochemUI/eOn"

[registries]
crates = ["rsxcore"]
pypi = ["pyrsx"]
conda_forge = ["eon"]

[output]
format = "org"
""",
        encoding="utf-8",
    )
    cfg = load_project_config(cfg_path)
    fixtures = {
        "https://crates.io/api/v1/crates/rsxcore": {
            "crate": {"max_stable_version": "0.3.1", "downloads": 100, "recent_downloads": 10},
            "versions": [1, 2],
        },
        "https://pypi.org/pypi/pyrsx/json": {"info": {"version": "0.3.1"}, "releases": {"0.3.1": []}},
        "https://pypistats.org/api/packages/pyrsx/recent": {"data": {"last_month": 50}},
        "https://pypistats.org/api/packages/pyrsx/overall?mirrors=false": {"data": []},
        "https://api.anaconda.org/package/conda-forge/eon": {
            "latest_version": "2.9.0",
            "versions": ["2.9.0"],
            "files": [{"ndownloads": 10, "attrs": {"subdir": "linux-64"}}],
        },
        "https://api.github.com/repos/TheochemUI/eOn": {"stargazers_count": 5},
        "https://api.github.com/repos/TheochemUI/eOn/releases?per_page=100": [],
        "https://api.github.com/repos/TheochemUI/eOn/contributors?per_page=100": [],
    }
    run_fetch(cfg, fetcher=lambda u, _h, _t: fixtures.get(u), now_utc="2026-12-13T08:00:00Z")
    page = (tmp_path / "docs/orgmode/stats.org").read_text(encoding="utf-8")
    table_lines = [ln for ln in page.splitlines() if ln.startswith("| ") and "Channel" not in ln]
    assert len(table_lines) == 4
    for ln in table_lines:
        # 5 columns -> 6 pipe delimiters
        assert ln.count("|") == 6, ln
