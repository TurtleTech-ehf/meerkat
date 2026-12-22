"""Tests for Org/MyST renderers and synced 'How to Cite' pages."""

from __future__ import annotations

from dataclasses import replace
from pathlib import Path
from typing import Any

from meerkat.config import (
    CitationEntry,
    CitationsConfig,
    ProjectConfig,
    load_citations_config,
    load_contributions_config,
    load_project_config,
    load_rollup_config,
)
from meerkat.fetch import run_fetch
from meerkat.render import (
    render_citing_page,
    render_contributions_page,
    render_project_page,
    render_rollup_page,
)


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
    cfg_path = tmp_path / ".meerkat.toml"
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
    cfg_path = tmp_path / ".meerkat.toml"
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
        "https://api.github.com/repos/TheochemUI/eOn/releases?per_page=100&page=1": [],
        "https://api.github.com/repos/TheochemUI/eOn/contributors?per_page=100": [],
    }
    run_fetch(cfg, fetcher=lambda u, _h, _t: fixtures.get(u), now_utc="2026-12-13T08:00:00Z")
    page = (tmp_path / "docs/orgmode/stats.org").read_text(encoding="utf-8")
    table_lines = [ln for ln in page.splitlines() if ln.startswith("| ") and "Channel" not in ln]
    assert len(table_lines) == 4
    for ln in table_lines:
        # 5 columns -> 6 pipe delimiters
        assert ln.count("|") == 6, ln


def _manifest(directory: Path, text: str) -> Path:
    path = directory / "manifest.toml"
    path.write_text(text, encoding="utf-8")
    return path


def _project(directory: Path, fmt: str) -> ProjectConfig:
    text = f'[project]\nname = "Demo"\n[output]\nformat = "{fmt}"\n'
    return load_project_config(_manifest(directory, text))


def _stats(**sections: Any) -> dict[str, Any]:
    return {"updated_utc": "2026-12-13T18:00:00Z", "totals": {"all_downloads": 0}} | sections


def _assert_lines(page: str, *lines: str) -> None:
    written = page.split("\n")
    for line in lines:
        assert line in written, page


def test_registry_values_stay_in_their_cells(tmp_path: Path) -> None:
    stats = _stats(
        crates={"demo": {"url": "javascript:alert(1)", "latest_version": "1|0` = \n* x"}},
        conda_forge={"demo": {"latest_version": "", "platforms": ["linux_64", "<b>|x"]}},
        ecosystems=[
            {"channel": "R | *Bioc*", "latest": "", "downloads_label": "n/a", "notes": "by\nus | *all*"}
        ],
        scholarly={
            "works": [
                {
                    "doi": "10.1000/a_b(1)<c>]]",
                    "label": "Paper | *2026*",
                    "crossref_citations": 0,
                    "openalex_citations": 0,
                }
            ],
            "zenodo": [
                {
                    "doi": "10.5281/zenodo.1",
                    "label": "Archive",
                    "note": "(all | any)",
                    "unique_downloads": 0,
                    "unique_views": 0,
                }
            ],
        },
    )

    _assert_lines(
        render_project_page(_project(tmp_path, "org"), stats),
        "| crates.io | =demo= | ~1%7C0%60 = * x~ | 0 | 0 (90d), 0 versions |",
        "| [[https://anaconda.org/conda-forge/demo][conda-forge]] | =demo= |  | 0 | 0 versions (=linux_64, <b>%7Cx=) |",
        r"| R \vert{} *Bioc* |  |  | n/a | by us \vert{} *all* |",
        r"| Paper \vert{} *2026* | [[https://doi.org/10.1000/a_b%281%29%3Cc%3E%5D%5D][=doi:10.1000/a_b(1)<c>%5D%5D=]] | 0 (Crossref) / 0 (OpenAlex) | paper |",
        r"| Archive | [[https://doi.org/10.5281/zenodo.1][doi:10.5281/zenodo.1]] | 0 unique downloads | 0 unique views (all \vert{} any) |",
    )
    for fmt in ("myst", "hugo", "mkdocs"):
        _assert_lines(
            render_project_page(_project(tmp_path, fmt), stats),
            "| crates.io | `demo` | `1%7C0%60 = * x` | 0 | 0 (90d), 0 versions |",
            r"| [conda-forge](https://anaconda.org/conda-forge/demo) | `demo` |  | 0 | 0 versions (linux\_64, &lt;b&gt;\|x) |",
            r"| R \| *Bioc* |  |  | n/a | by us \| *all* |",
            r"| Paper \| *2026* | [doi:10.1000/a\_b(1)&lt;c&gt;\]\]](https://doi.org/10.1000/a_b%281%29%3Cc%3E%5D%5D) | 0 (Crossref) / 0 (OpenAlex) | paper |",
            r"| Archive | [doi:10.5281/zenodo.1](https://doi.org/10.5281/zenodo.1) | 0 unique downloads | 0 unique views (all \| any) |",
        )


def test_a_value_does_not_leave_its_block(tmp_path: Path) -> None:
    raw = "\n#+end_export\n.. raw:: html\n\n   <b>"
    cfg = _project(tmp_path, "org")
    stats = _stats(github={"latest_tag": f"v1|{raw}"})

    def page(**output: Any) -> str:
        return render_project_page(replace(cfg, output=replace(cfg.output, **output)), stats)

    for sphinx_design in (False, True):
        org = page(
            privacy_note=f"None.{raw}", svg_doc_path=f"chart.svg{raw}", sphinx_design=sphinx_design
        )
        _assert_lines(
            org,
            "   **Privacy guarantee**: None. #+end_export .. raw:: html <b>",
            ".. figure:: chart.svg #+end_export .. raw:: html <b>",
        )
        assert r" 0 releases (v1\| #+end\_export .. raw\:\: html \<b\>)" in org
        assert org.count("\n#+end_export") == 1, org

    chart = "chart.svg\n```\n<b>"
    _assert_lines(
        page(format="myst", privacy_note="None.\n:::\n<b>", svg_doc_path=chart),
        "**Privacy guarantee**: None. ::: <b>",
        "```{figure} chart.svg ``` <b>",
    )
    hugo = page(format="hugo", title='A "b"\n---\u0301', svg_doc_path=chart)
    assert hugo.startswith('---\ntitle: "A \\"b\\"\\n---\u0301"\ndate: '), hugo
    _assert_lines(hugo, "![Demo cumulative downloads](chart.svg%20%60%60%60%20%3Cb%3E)")
    assert "![" not in page(format="hugo", svg_doc_path="javascript:alert(1)")


def test_traffic_numbers_carry_no_markup(tmp_path: Path) -> None:
    antics = {
        "embed": True,
        "domain": "docs`|=",
        "period": "30d|[[x]]",
        "pageviews": 3,
        "dashboard_url": "javascript:alert(1)",
        "widget_url": 'https://antics.example.org/d/t/widget?a=1&b="><script>',
        "top_pages": [{"label": "/a|b = \n@@html:<script>@@", "visitors": 1, "pageviews": 2}],
    }
    frame = (
        '<iframe src="https://antics.example.org/d/t/widget?a=1&amp;b=%22%3E%3Cscript%3E" '
        'title="Antics public traffic widget" width="320" height="140" style="border:0" '
        'loading="lazy" referrerpolicy="no-referrer" sandbox="allow-forms allow-same-origin"></iframe>'
    )
    org = render_project_page(_project(tmp_path, "org"), _stats(antics=antics))
    _assert_lines(
        org,
        r"   * - **Docs Traffic (30d\|\[\[x\]\])**",
        "| Metric (=30d%7C[[x]]= snapshot) | Count |",
        "| ~/a%7Cb = @@html:<script>@@~ | 1 | 2 |",
        frame,
    )
    assert "Documentation pages on ~docs%60%7C=~ use" in org
    myst = render_project_page(_project(tmp_path, "myst"), _stats(antics=antics))
    _assert_lines(
        myst,
        r"| **Docs Traffic (30d\|\[\[x\]\])** | **3 views** | 0 visitor-days (Antics) |",
        r"| Metric (30d\|\[\[x\]\] snapshot) | Count |",
        "| `/a%7Cb = @@html:<script>@@` | 1 | 2 |",
        frame,
    )
    assert "Documentation pages on `docs%60%7C=` use" in myst
    assert "javascript:" not in org + myst

    antics["widget_url"] = "javascript:alert(1)"
    for fmt in ("org", "myst"):
        page = render_project_page(_project(tmp_path, fmt), _stats(antics=antics))
        assert "<iframe" not in page and "javascript:" not in page, page


def test_a_portfolio_page_links_to_web_pages_only(tmp_path: Path) -> None:
    text = '[rollup]\n[[projects]]\nname = "Demo"\nstats_json_url = "stats.json"\n'
    cfg = load_rollup_config(_manifest(tmp_path, text))
    counters = dict.fromkeys(
        ("all_downloads", "citations", "stars", "antics_pageviews", "antics_visitor_days"), 0
    )
    missing = counters | {
        "name": "Demo\n* x",
        "status": "error",
        "docs_url": "javascript:alert(1)",
        "repo_url": "https://example.org/a b",
    }
    kept = missing | {
        "status": "cached",
        "updated_utc": "2026-[[x]]",
        "role": "creator",
        "note": "All\nof *it*",
    }
    rollup = {
        "updated_utc": "2026-12-13T18:00:00Z",
        "totals": counters | {"unique_doi_count": 0},
        "projects": [kept, missing],
    }

    _assert_lines(
        render_rollup_page(replace(cfg, format="org"), rollup),
        "** Demo * x",
        "*Creator* — All of *it*",
        "Figures kept from the report of =2026-[[x]]= UTC.",
        "[[https://example.org/a%20b][Repository]]",
        "- Demo * x / [[https://example.org/a%20b][Repository]]",
    )
    _assert_lines(
        render_rollup_page(replace(cfg, format="myst"), rollup),
        "### Demo * x",
        "**Creator** — All of *it*",
        r"Figures kept from the report of 2026-\[\[x\]\] UTC.",
        "[Repository](https://example.org/a%20b)",
        "- Demo * x / [Repository](https://example.org/a%20b)",
    )


def test_contributions_stay_in_their_cells(tmp_path: Path) -> None:
    text = '[contributor]\nhandle = "octocat"\n[[contributions]]\nrepo = "example/widgets"\n'
    cfg = load_contributions_config(_manifest(tmp_path, text))
    row = {
        "name": "a|b](c)",
        "role": "contributor",
        "area": "x|y",
        "note": "n|m",
        "merged_prs": 1200,
        "reviewed_prs": 0,
        "stars": 3,
        "repo_url": "javascript:alert(1)",
        "merged_prs_url": "",
        "reviewed_prs_url": "https://example.org/a|b",
    }
    snapshot = {
        "updated_utc": "2026-12-13T18:00:00Z",
        "contributor": {"handle": "octo`cat"},
        "contributions": [row],
    }

    org = render_contributions_page(replace(cfg, format="org"), snapshot)
    _assert_lines(
        org,
        r"| =a%7Cb](c)= | Contributor (x\vert{}y) | 1,200 | [[https://example.org/a%7Cb][0]] | 3 | n\vert{}m |",
    )
    assert "contributions by =@octo%60cat= as of" in org
    myst = render_contributions_page(replace(cfg, format="myst"), snapshot)
    _assert_lines(
        myst,
        r"| a\|b\](c) | Contributor (x\|y) | 1,200 | [0](https://example.org/a%7Cb) | 3 | n\|m |",
    )
    assert "contributions by `@octo%60cat` as of" in myst


def test_citations_stay_in_their_cells_and_blocks() -> None:
    entry = CitationEntry(
        key="demo",
        label="Demo | 1",
        doi="10.1000/a_b",
        citation="A | B,\n*J. X*",
        bibtex="@misc{a,\n* b\n```\n}\n",
    )
    cfg = CitationsConfig(
        software="Demo",
        slug="demo",
        env_disable="DEMO_NO_CITE",
        bibtex_filename="demo_citations.bib",
        banner_header="",
        entries=(replace(entry, always=True), entry),
    )

    org = render_citing_page(cfg, "org")
    link = r"[[https://doi.org/10.1000/a_b][10.1000/a\under{}b]]"
    _assert_lines(
        org,
        "#+TITLE: Citing Demo",
        r"- *Demo | 1*: A | B, *J. X* ([[https://doi.org/10.1000/a_b][doi:10.1000/a\under{}b]])",
        rf"| Demo \vert{{}} 1 | Method invoked | A \vert{{}} B, *J. X* | {link} |",
    )
    assert "set ~DEMO_NO_CITE=1~ (or ~NO_CITE=1~)." in org
    assert org.endswith(
        "#+begin_src bibtex\n@misc{a,\n,* b\n```\n}\n\n@misc{a,\n,* b\n```\n}\n#+end_src\n"
    )

    myst = render_citing_page(cfg, "myst")
    link = r"[10.1000/a\_b](https://doi.org/10.1000/a_b)"
    _assert_lines(
        myst,
        "# Citing Demo",
        r"- **Demo | 1**: A | B, *J. X* ([doi:10.1000/a\_b](https://doi.org/10.1000/a_b))",
        rf"| Demo \| 1 | Method invoked | A \| B, *J. X* | {link} |",
    )
    assert "set `DEMO_NO_CITE=1` (or `NO_CITE=1`)." in myst
    assert myst.endswith("````bibtex\n@misc{a,\n* b\n```\n}\n\n@misc{a,\n* b\n```\n}\n````\n")
