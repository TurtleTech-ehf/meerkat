"""A documentation site that takes its set-up from the files of the project."""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
from collections.abc import Callable, Iterator
from pathlib import Path
from types import SimpleNamespace
from urllib.error import HTTPError

import pytest

pytest.importorskip("sphinx_design")
pytest.importorskip("shibuya")

from sphinx.errors import ExtensionError
from sphinx.testing.util import SphinxTestApp

from meerkat import sphinx_site
from meerkat.sphinx_site import changelog, org, pins

_CFF = """\
cff-version: 1.2.0
title: "demokit: a kit to show"
version: "1.4.2"
abstract: What the demonstration kit is for.
repository-code: "https://github.com/example/demo.kit"
url: "https://demo.example"
authors:
  - family-names: Lovelace
    given-names: Ada
"""
_TOML = '[project]\nname = "demokit"\n[antics]\nsite_token = "abc123"\nshare_token = "f00-ba4"\n'
_TABLE = """
.. _measured:

.. list-table::

   * - one
     - two
"""

_PNG_1200_BY_630 = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x04\xb0\0\0\x02\x76"

Build = Callable[..., SimpleNamespace]


@pytest.fixture(autouse=True)
def fonts(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A pin of one small file on this disk, in place of the fonts of every site."""
    monkeypatch.setattr(sphinx_site, "_FONTS", _pin(tmp_path / "store", {"demo@1/a.css": b"a{}"}))


def _pin(store: Path, files: dict[str, bytes]) -> Path:
    """Write ``files``, and the pin file that names them with their digests."""
    lines = [f"{store.as_uri()}/"]
    for name, text in files.items():
        (store / name).parent.mkdir(parents=True, exist_ok=True)
        (store / name).write_bytes(text)
        lines.append(f"{hashlib.sha256(text).hexdigest()}  {name}")
    pin = store.with_suffix(".pin")
    pin.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return pin


@pytest.fixture
def build(tmp_path: Path) -> Iterator[Build]:
    """Build the site of a project with these files, of which Git knows the ``tracked`` ones."""
    apps: list[SphinxTestApp] = []

    def run(
        files: dict[str, str | bytes], tracked: str = "docs", conf: str = ""
    ) -> SimpleNamespace:
        conf = f'extensions = ["meerkat.sphinx_site"]\n{conf}'
        for name, text in {"docs/source/conf.py": conf, **files}.items():
            path = tmp_path / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(text if isinstance(text, bytes) else text.encode())
        for command in (["init", "-q"], ["add", tracked]):
            subprocess.run(["git", "-C", tmp_path, *command], check=True)
        app = SphinxTestApp(srcdir=tmp_path / "docs/source", freshenv=True)
        apps.append(app)
        app.build()
        assert app.statuscode == 0
        return SimpleNamespace(
            config=app.config,
            warnings=app.warning.getvalue(),
            text=lambda name: (Path(app.outdir) / name).read_text(encoding="utf-8"),
        )

    yield run
    for app in apps:
        app.cleanup()


def _page(title: str, text: str = "What this page is about.") -> str:
    return f"{title}\n{'=' * len(title)}\n\n{text}\n"


def test_the_project_files_set_up_the_site(build: Build) -> None:
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page(
                "Demo kit",
                f"What the kit does.\n{_TABLE}\n.. toctree::\n\n"
                "   howto/index\n   reference/units\n   reference/names\n   stats\n",
            ),
            "docs/source/howto/index.rst": _page("How to use it"),
            "docs/source/reference/names.rst": ":cover: https://demo.example/names.png\n\n"
            + _page("Names"),
            "docs/source/reference/units.rst": _page("Units"),
            "docs/source/stats.rst": _page("Statistics"),
            "docs/source/_static/custom.css": "",
            "docs/source/_static/og-card.png": _PNG_1200_BY_630,
            "docs/source/_static/apple-touch-icon.png": b"",
            "docs/source/_static/favicons/site.webmanifest": "{}",
        },
        tracked="docs/source/index.rst",
    )
    assert site.warnings == ""
    config = site.config
    assert (config.project, config.html_title, config.author) == (
        "demokit",
        "demokit",
        "Ada Lovelace",
    )
    assert re.fullmatch(r"\d{4}, Ada Lovelace", config.copyright)
    assert (config.release, config.html_theme) == ("1.4.2", "shibuya")
    assert config.html_baseurl == "https://demo.example/"
    assert "<loc>https://demo.example/reference/units.html</loc>" in site.text("sitemap.xml")
    home, howto = site.text("index.html"), site.text("howto/index.html")
    assert '<link rel="canonical" href="https://demo.example/"' in home
    assert "custom.css" in home and "meerkat-site.css" in home
    assert 'data-token="abc123"' in home and "sembr.js" in home
    assert '<meta property="og:image:width" content="1200" />' in home
    assert '<meta property="og:image:height" content="630" />' in home
    assert '<meta property="og:image:alt" content="demokit: a kit to show" />' in home
    names = site.text("reference/names.html")
    assert '<meta property="og:image" content="https://demo.example/names.png" />' in names
    assert '<meta property="og:image:alt" content="Names" />' in names
    assert "og:image:width" not in names
    assert home.count('<link rel="apple-touch-icon" href="_static/apple-touch-icon.png" />') == 1
    assert '<link rel="manifest" href="../_static/favicons/site.webmanifest" />' in howto

    assert re.search(r'<a href="howto/index\.html">How-to</a>', home)
    assert '<a href="../reference/units.html">Reference</a>' in howto
    assert ">Tutorials<" not in home and "Ecosystem" in home
    assert home.count('id="measured"') == 1
    assert "https://github.com/example/demo.kit/blob/main/docs/source/index.rst" in home
    assert "/blob/main/" not in howto

    assert "https://antics.turtletech.us/share/f00-ba4" in home
    assert re.search(r'<a href="\.\./stats\.html">\s*<img src="\.\./_static/badges/meerkat', howto)
    report = "https://scimap.rgoswami.me/reports/demo-kit"
    assert f"{report}#citation" in home and f"{report}#adoption" not in home
    assert f"{report}#adoption" in site.text("stats.html")

    assert '<base href="https://demo.example/">' in site.text("404.html")
    assert "- [Demo kit](https://demo.example/): What the kit does." in site.text("llms.txt")
    assert "Address: https://demo.example/stats.html" in site.text("llms-full.txt")


def test_conf_py_wins(build: Build) -> None:
    site = build(
        {
            "CITATION.cff": _CFF,
            "docs/source/index.rst": _page("Demo kit"),
            "docs/source/404.rst": ":orphan:\n\n" + _page("Lost"),
            "docs/source/llms.txt": "by hand",
        },
        conf=(
            'html_title = "Another title"\nhtml_extra_path = ["llms.txt"]\n'
            'html_theme_options = {"accent_color": "gold"}\n'
            'meerkat_nav_links = [{"title": "API", "url": "https://demo.example/api/"}]\n'
        ),
    )
    home = site.text("index.html")
    assert "<title>Another title</title>" in home
    assert 'data-accent-color="gold"' in home
    assert re.search(r'<a href="https://demo\.example/api/">\s*<span>API</span>', home)
    assert "Ecosystem" in home
    assert "Lost" in site.text("404.html")
    assert site.text("llms.txt") == "by hand"


def test_configured_destinations_keep_their_labels_and_appear_once(build: Build) -> None:
    site = build(
        {
            "docs/source/index.rst": _page(
                "Demo kit",
                ".. toctree::\n\n   tutorials/start\n   howto/index\n   reference/types\n",
            ),
            "docs/source/tutorials/start.rst": _page("First run"),
            "docs/source/howto/index.rst": _page("How to use it"),
            "docs/source/reference/types.rst": _page("Types"),
        },
        conf=(
            "meerkat_nav_links = [\n"
            '    {"title": "Build guide", "url": "howto/index"},\n'
            '    {"title": "Tutorials", "url": "tutorials/start"},\n'
            "]\n"
        ),
    )
    for path, prefix in (("index.html", ""), ("reference/types.html", "../")):
        header = site.text(path).split('<nav class="sy-head-links">')[1].split("</nav>")[0]
        assert header.count(f'href="{prefix}howto/index.html"') == 1
        assert header.count(f'href="{prefix}tutorials/start.html"') == 1
        assert "How-to" not in header
        assert header.index("Reference") < header.index("Build guide") < header.index("Tutorials")
        assert "Ecosystem" in header
    assert site.warnings == ""


def test_a_project_without_files_about_it_still_gets_a_site(build: Build) -> None:
    site = build({"docs/source/index.rst": _page("Demo kit")})
    home = site.text("index.html")
    assert "scimap.rgoswami.me/reports" not in home
    assert "Read with Snapper" in home
    assert site.warnings == ""


@pytest.mark.parametrize("conf", ["", "meerkat_antics_enable = True\n"])
def test_a_manual_that_counts_its_visits_has_the_badge_for_the_switch(
    build: Build, conf: str
) -> None:
    home = build({"docs/source/index.rst": _page("Demo kit")}, conf=conf).text("index.html")
    badge = r'<a href="https://antics\.turtletech\.us/">\s*<img src="_static/badges/antics-badge'
    assert bool(re.search(badge, home)) == ("antics.js" in home) == bool(conf)


_API = 'meerkat_api_pages = {"api": "target/doc"}\n'


def test_api_links_follow_their_generated_pages(build: Build, tmp_path: Path) -> None:
    nav = (
        '<div class="qindex"><a class="qindex" href="functions.html#index_a">A</a>'
        '<a class="qindex" href="functions__.html#index__">_</a>'
        '<a class="qindex" href="functions_~.html#index_~">~</a></div>'
    )
    base = (tmp_path / "target/doc").as_posix()
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page("Demo kit"),
            "target/doc/doxygen.css": "",
            "target/doc/functions.html": nav + '<a id="index__5F"></a>',
            "target/doc/functions_a.html": nav + '<a id="index_a"></a>',
            "target/doc/functions_~.html": nav + '<a id="index__7E"></a>',
            "target/doc/functions_func.html": (
                '<div class="qindex"><a class="qindex" href="#index_~">~</a></div>'
                '<a id="index__7E"></a>'
            ),
            "target/doc/globals_enum.html": (
                '<div class="qindex"><a class="qindex" href="#index_r">R</a></div>\n'
                "<ul><li>release</li></ul>"
            ),
            "target/doc/type/version.html": '<h1 id="fields">Version</h1>',
            "target/doc/interface/get.html": (
                f"<a href='{base}/type/version.html#fields'>Version</a>"
                f'<a href="{base}-other/type.html">Outside</a>'
                '<a href="https://example.org/type.html">Other library</a>'
            ),
        },
        conf=_API,
    )
    assert site.warnings == ""
    for page in ("functions.html", "functions_a.html", "functions_~.html"):
        text = site.text(f"api/{page}")
        assert 'href="functions_a.html#index_a"' in text
        assert 'href="functions.html#index__5F"' in text
        assert 'href="functions_~.html#index__7E"' in text
    assert 'href="#index__7E"' in site.text("api/functions_func.html")
    assert '<ul id="index_r">' in site.text("api/globals_enum.html")
    get = site.text("api/interface/get.html")
    assert "href='../type/version.html#fields'" in get
    assert f'href="{base}-other/type.html"' in get
    assert 'href="https://example.org/type.html"' in get


def test_only_readers_get_the_services_on_a_doxygen_site(build: Build) -> None:
    helper = (
        "<html><head><title>Validator / crawler helper</title></head>"
        '<body><a href="index.html">Index</a></body></html>'
    )
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page("Demo kit"),
            "target/doc/index.html": "<html><head></head><body>Functions</body></html>",
            "target/doc/doxygen_crawl.html": helper,
        },
        conf=_API,
    )
    assert site.warnings == ""
    assert site.text("api/doxygen_crawl.html") == helper
    index = site.text("api/index.html")
    assert index.count('data-token="abc123"') == 1
    assert index.count("sembr.js") == 1
    for badge in ("antics", "meerkat", "snapper", "ookcite"):
        assert index.count(f"{badge}-badge.svg") == 1


def test_the_pages_of_another_generator_get_the_foot_of_the_manual(build: Build) -> None:
    redirect = '<head><meta http-equiv="refresh" content="0; url=run.html"></head><body></body>'
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page("Demo kit", ".. toctree::\n\n   stats"),
            "docs/source/stats.rst": _page("Statistics"),
            "target/doc/kit/index.html": "<html><head></head><body><main>Kit</main></body></html>",
            "target/doc/kit/old.html": redirect,
            "target/doc/kit/items.js": "</head></body>",
        },
        conf=_API,
    )
    assert site.warnings == ""
    assert '<li><a href="kit/index.html">kit</a></li>' in site.text("api/index.html")
    head, _, body = site.text("api/kit/index.html").partition("</head>")
    assert 'data-token="abc123"' in head and "sembr.js" in head
    assert 'href="../../_static/meerkat-services.css"' in head
    assert re.search(r'Kit<footer>.*href="\.\./\.\./stats\.html".*</footer>\s*</main>', body, re.S)
    assert 'src="../../_static/badges/antics-badge.svg"' in body
    assert site.text("api/kit/old.html") == redirect
    assert site.text("api/kit/items.js") == "</head></body>"


def test_a_generator_that_has_not_run_is_named(build: Build) -> None:
    with pytest.raises(ExtensionError, match="target/doc has to be written before the manual"):
        build({"docs/source/index.rst": _page("Demo kit")}, conf=_API)


needs_emacs = pytest.mark.skipif(shutil.which("emacs") is None, reason="Emacs is not installed")

_ORG = """\
#+title: Demo kit
#+options: toc:nil
#+date: 2026-12-24

See [[file:guide.org][the ~guide~]], [[file:guide.org::#deep][its end]],
[[file:data.json][the data]], [[https://example.org/a][here]] and [[https://example.org/b][here]],
[[py:json.loads][loads]] and [[man:bwrap(1)]].

The name =EESSI_USER_INSTALL= stands beside EESSI_USER_INSTALL and =*.log=,
and 10^{-3} m of CO_{2}-rich gas at 10^{5}
Pa.

| only | 10^{-3} m |

#+begin_src sh :exports code
echo ran > ran.txt
#+end_src

#+begin_src sh :exports none
echo unseen
#+end_src

#+begin_export rst
.. toctree::

   guide
#+end_export
"""
_GUIDE = """\
#+title: The guide
#+description: Where the kit ends.

* The end
:PROPERTIES:
:CUSTOM_ID: deep
:END:

It ends here.
"""


@needs_emacs
def test_org_pages_become_pages_of_the_site(build: Build, tmp_path: Path) -> None:
    source = tmp_path / "docs/source"
    files = {
        "CITATION.cff": _CFF,
        "docs/orgmode/index.org": _ORG,
        "docs/orgmode/guide.org": _GUIDE,
        "docs/orgmode/data.json": "{}",
        "docs/source/gone.rst": ".. Written by meerkat from gone.org\n\nOld\n===\n",
        "docs/source/kept.rst": ":orphan:\n\nBy hand\n=======\n",
    }
    site = build(files, conf='nitpick_ignore = [("py:obj", "json.loads")]\n')
    assert site.warnings == ""
    home = site.text("index.html")
    article = re.sub(r"\s+", " ", home.split("<article")[1])
    assert (
        '<a class="reference internal" href="guide.html"><span class="doc">the guide</span></a>'
        in article
    )
    assert re.search(r'href="guide\.html#deep"><span class="std std-ref">its end<', article)
    assert "https://example.org/a" in article and "https://example.org/b" in article
    assert '<span class="pre">loads</span>' in article
    assert '<em class="manpage">bwrap(1)</em>' in article
    assert "stands beside EESSI_USER_INSTALL and" in article
    assert '<span class="pre">*.log</span>' in article
    assert "10<sup>-3</sup> m of CO<sub>2</sub>-rich gas at 10<sup>5</sup> Pa." in article
    assert "<td><p>only</p></td> <td><p>10<sup>-3</sup> m</p></td>" in article
    assert "ran.txt" in article and "unseen" not in article
    assert not list(tmp_path.rglob("ran.txt"))
    assert "2026-12-24" not in article
    guide = site.text("guide.html")
    assert re.search(r'<meta (?=[^>]*"description")[^>]*"Where the kit ends\."', guide)
    assert "https://github.com/example/demo.kit/blob/main/docs/orgmode/index.org" in home
    assert "The name =EESSI_USER_INSTALL= stands" in site.text("llms-full.txt")
    assert not (source / "gone.rst").exists() and (source / "kept.rst").exists()


@needs_emacs
def test_a_citation_names_the_entries_of_the_bibliography(tmp_path: Path) -> None:
    page = "Rings [cite:@one;@two] follow [cite/t:@three].\n\n#+print_bibliography:\n"
    (tmp_path / "org").mkdir()
    (tmp_path / "org/rings.org").write_text(page, encoding="utf-8")
    org.write_pages(tmp_path / "org", tmp_path / "rst")
    text = (tmp_path / "rst/rings.rst").read_text(encoding="utf-8")
    assert "Rings :cite:p:`one,two` follow :cite:t:`three`." in text
    assert ".. bibliography::\n   :all:\n" in text


@needs_emacs
def test_a_page_has_no_list_of_its_headings(tmp_path: Path) -> None:
    (tmp_path / "org").mkdir()
    page = "#+title: Rings\n#+options: toc:2\n\n* One\n** Two\n"
    (tmp_path / "org/rings.org").write_text(page, encoding="utf-8")
    org.write_pages(tmp_path / "org", tmp_path / "rst")
    text = (tmp_path / "rst/rings.rst").read_text(encoding="utf-8")
    assert "contents::" not in text and "One\n" in text and "Two\n" in text


@needs_emacs
def test_a_source_block_keeps_percent_tokens_in_its_body(tmp_path: Path) -> None:
    (tmp_path / "org").mkdir()
    page = (
        "#+title: Fortran\n\n"
        "#+begin_src fortran\n"
        "  call plan%eval_jacobian(molecule, features, jacobian, status)\n"
        "  call plan%lang_name(out)\n"
        "#+end_src\n"
    )
    (tmp_path / "org/fortran.org").write_text(page, encoding="utf-8")
    org.write_pages(tmp_path / "org", tmp_path / "rst")
    text = (tmp_path / "rst/fortran.rst").read_text(encoding="utf-8")
    assert "call plan%eval_jacobian(molecule, features, jacobian, status)" in text
    assert "call plan%lang_name(out)" in text
    assert "never-export" not in text


@needs_emacs
def test_a_dot_block_becomes_a_picture(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    dot = tmp_path / "bin/dot"
    dot.parent.mkdir()
    dot.write_text('#!/bin/sh\nfor last; do :; done\ncat > "$last"\n', encoding="utf-8")
    dot.chmod(0o755)
    monkeypatch.setenv("PATH", f"{dot.parent}:{os.environ['PATH']}")
    page = tmp_path / "org/howto/who.org"
    page.parent.mkdir(parents=True)
    page.write_text(
        "#+caption: Who asks whom\n#+attr_rst: :alt The reader asks.\n"
        "#+begin_src dot :file ../images/who.png :exports results\ndigraph { a -> b }\n#+end_src\n\n"
        "#+RESULTS:\n[[file:../images/who.png]]\n\nThe end.\n",
        encoding="utf-8",
    )
    org.write_pages(tmp_path / "org", tmp_path / "rst")
    text = (tmp_path / "rst/howto/who.rst").read_text(encoding="utf-8")
    assert text.count("who.svg") == 1 and "digraph" not in text and "who.png" not in text
    figure = text.partition(".. figure:: /_figures/howto/who.svg\n")[2].partition("The end.")[0]
    assert ":alt: The reader asks." in figure and ":class: drawing" in figure
    assert "Who asks whom" in figure
    drawn = tmp_path / "rst/_figures/howto/who.svg"
    assert drawn.read_text(encoding="utf-8").strip() == "digraph { a -> b }"


@needs_emacs
def test_only_changed_pages_are_written(tmp_path: Path) -> None:
    pages, output = tmp_path / "org", tmp_path / "rst"
    pages.mkdir()
    for name in ("one", "two"):
        (pages / f"{name}.org").write_text(f"#+title: {name}\n", encoding="utf-8")
    org.write_pages(pages, output)
    before = (output / "two.rst").stat().st_mtime_ns
    (output / "one.rst").unlink()
    org.write_pages(pages, output)
    assert (
        (output / "one.rst")
        .read_text(encoding="utf-8")
        .startswith(".. Written by meerkat from one.org")
    )
    assert (output / "two.rst").stat().st_mtime_ns == before


@needs_emacs
def test_a_page_that_cannot_be_written_stops_the_build(tmp_path: Path) -> None:
    pages = tmp_path / "org"
    pages.mkdir()
    (pages / "good.org").write_text("Fine.\n", encoding="utf-8")
    (pages / "bad.org").write_text("[[#nowhere][lost]]\n", encoding="utf-8")
    with pytest.raises(ExtensionError, match=r"bad\.org: .*nowhere"):
        org.write_pages(pages, tmp_path / "rst")
    assert (tmp_path / "rst/good.rst").is_file()


def test_a_missing_emacs_and_a_changed_converter_are_named(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    (tmp_path / "page.org").write_text("Text.\n", encoding="utf-8")
    monkeypatch.setattr(org.shutil, "which", lambda _name: None)
    with pytest.raises(ExtensionError, match="Emacs is needed"):
        org.write_pages(tmp_path, tmp_path / "rst")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    converter = tmp_path / "meerkat" / f"{org._OX_RST_SHA256[:16]}-ox-rst.el"
    converter.parent.mkdir()
    converter.write_text("changed", encoding="utf-8")
    with pytest.raises(ExtensionError, match="SHA-256"):
        pins.pinned(org._OX_RST, org._OX_RST_SHA256)
    assert not converter.exists()


_CHANGELOG = """\
# Changelog

All notable changes. The [guide](docs/guide.md) and [the site](https://demo.example) say more.

- - -
## v1.4.2 - 2026-12-01
<!-- a note -->
#### Features
- a thing

```sh
# no heading
```

- - -
## v1.4.1 - 2026-11-01
### Upgrade
#### From 1.3
"""


def test_the_changelog_is_a_page_of_the_manual(build: Build, tmp_path: Path) -> None:
    files = {"CITATION.cff": _CFF, "CHANGELOG.md": _CHANGELOG, "docs/source/index.rst": _page("A")}
    site = build(files, tracked=".")
    page = site.text("changelog.html")
    article = page.partition("<article")[2].partition("</article>")[0]
    assert re.findall(r"<h([1-6])>([^<]+)", article) == [
        ("1", "Changelog"),
        ("2", "v1.4.2 - 2026-12-01"),
        ("3", "Features"),
        ("2", "v1.4.1 - 2026-11-01"),
        ("3", "Upgrade"),
        ("4", "From 1.3"),
    ]
    assert "# no heading" in page
    for link in ("docs/guide.md", "CHANGELOG.md"):
        assert f'href="https://github.com/example/demo.kit/blob/main/{link}"' in page
    assert 'href="https://demo.example"' in page
    assert "changelog" in site.text("llms.txt")
    assert site.warnings == ""


def test_a_manual_keeps_its_own_changelog(build: Build, tmp_path: Path) -> None:
    history = ":orphan:\n\n" + _page("History")
    files = {"docs/source/index.rst": _page("A"), "docs/source/changelog.rst": history}
    site = build({"CHANGELOG.md": _CHANGELOG, **files})
    assert "History" in site.text("changelog.html")
    assert not (tmp_path / "docs/source/changelog.md").exists()


def test_a_changelog_without_a_title_gets_one() -> None:
    text = "# demo 2\n\n### Added\n\nTitle\n---\n\n# demo 1\n"
    page = "# Changelog\n\n## demo 2\n\n### Added\n\nTitle\n---\n\n## demo 1\n"
    assert changelog._as_page(text, "") == page


def test_changelog_headings_escape_undefined_bracket_versions(build: Build) -> None:
    text = (
        "# Changelog\n\n"
        "## [0.4.4] - 2026-12-24\n\n"
        "### Added\n\n- `arr[0]` note.\n\n"
        "## [0.4.3] - 2026-12-23\n\n"
        "### Fixed\n\n- Item.\n\n"
        "## `arr[0]` helper\n\n"
        "[0.4.3]: https://example.org/releases/v0.4.3\n"
    )
    rendered = changelog._as_page(text, "https://github.com/example/demo.kit")
    assert r"## \[0.4.4\] - 2026-12-24" in rendered
    assert "## [0.4.3] - 2026-12-23" in rendered
    assert "## `arr[0]` helper" in rendered
    site = build(
        {"CITATION.cff": _CFF, "CHANGELOG.md": text, "docs/source/index.rst": _page("A")},
        tracked=".",
    )
    assert site.warnings == ""
    page = site.text("changelog.html")
    assert "[0.4.4] - 2026-12-24" in page
    assert 'href="https://example.org/releases/v0.4.3"' in page


def test_a_picture_for_the_other_theme_stands_beside_its_twin(build: Build) -> None:
    pictures = {f"docs/source/{name}.png": _PNG_1200_BY_630 for name in ("map", "map-dark", "sky")}
    figures = "\n\n".join(f".. figure:: {name}.png\n   :alt: {name}" for name in ("map", "sky"))
    site = build({"docs/source/index.rst": _page("A", figures), **pictures})
    shown = re.findall(
        r'<img alt="(\w+)"(?: class="([\w-]+)")? src="_images/([\w-]+)\.png"',
        site.text("index.html"),
    )
    assert shown == [
        ("map", "light-only", "map"),
        ("map", "dark-only", "map-dark"),
        ("sky", "", "sky"),
    ]


def test_the_link_around_a_picture_goes_with_it(build: Build) -> None:
    figure = ".. figure:: map.png\n   :alt: map\n   :target: https://example.org/map.pdf"
    pictures = {f"docs/source/{name}.png": _PNG_1200_BY_630 for name in ("map", "map-dark")}
    site = build({"docs/source/index.rst": _page("A", figure), **pictures})
    shown = re.findall(
        r'<a class="([\w-]+) reference [^>]*><img alt="map" src="_images/([\w-]+)\.png"',
        site.text("index.html"),
    )
    assert shown == [("light-only", "map"), ("dark-only", "map-dark")]


def test_each_pin_file_fills_its_folder(build: Build, tmp_path: Path) -> None:
    pin = _pin(tmp_path / "shop", {"v1/demo.txt": b"a program"})
    site = build(
        {"docs/source/index.rst": _page("A"), "docs/downloads.pin": pin.read_bytes()},
        conf='html_extra_path = ["_downloads"]',
    )
    assert site.text("v1/demo.txt") == "a program"


def test_a_page_prints_the_numbers_of_the_statistics(build: Build) -> None:
    snapshot = {"updated_utc": "2026-12-19T14:04:19Z", "github": {"release_downloads": 12345}}
    text = "On |updated_utc| there were |github.release_downloads| downloads."
    site = build(
        {
            "docs/source/index.rst": _page("A", text),
            "docs/source/_static/stats.json": json.dumps(snapshot),
        }
    )
    assert "On 2026-12-19 there were 12,345 downloads." in site.text("index.html")


def test_a_front_page_begins_with_a_title_block(build: Build) -> None:
    index = _page(
        "A",
        """\
.. hero:: What it does in *few* words

   Who uses it, and what for.

   * No server
   * :doc:`Get started <first>`
   * `Source <https://github.com/example/demo.kit>`__
""",
    )
    pages = {"docs/source/index.rst": index, "docs/source/first.rst": _page("First")}
    site = build({**pages, "docs/source/_static/mark.svg": "<svg/>"})
    block = site.text("index.html").partition('<div class="meerkat-hero')[2].partition("</div>")[0]
    assert re.search(r'<img alt="" class="meerkat-hero-mark" src="[^"]*mark\.svg"', block)
    assert '<p class="meerkat-hero-line">What it does in <em>few</em> words</p>' in block
    assert re.findall(r"<li><p>(.*?)</p></li>", block) == ["No server"]
    buttons = re.findall(r'<a class="([^"]*)" href="([^"]*)">', block)
    assert [link for _, link in buttons] == ["first.html", "https://github.com/example/demo.kit"]
    assert "sd-btn-primary" in buttons[0][0].split()
    assert "sd-btn-outline-primary" in buttons[1][0].split()


def test_a_site_brings_its_fonts(build: Build) -> None:
    site = build({"docs/source/index.rst": _page("A")})
    assert "_static/fonts/demo@1/a.css" in site.text("index.html").replace("%40", "@")
    assert site.text("_static/fonts/demo@1/a.css") == "a{}"
    assert "googleapis" not in site.text("index.html")


def test_a_site_brings_the_drawing_of_every_sign(build: Build) -> None:
    site = build({"CITATION.cff": _CFF, "docs/source/index.rst": _page("A")})
    home = site.text("index.html")
    signs = set(re.findall(r'<iconify-icon icon="([^":]+):([^"]+)"', home))
    drawn = site.text("_static/meerkat-icons.js")
    assert ("simple-icons", "github") in signs
    assert [sign for sign in signs if f'prefix: "{sign[0]}"' not in drawn] == []
    assert [sign for sign in signs if f"{sign[1]}: {{" not in drawn] == []
    assert home.index("_static/meerkat-icons.js") < home.index("_static/shibuya.js")


def test_a_page_asks_the_host_of_the_source_for_nothing(build: Build) -> None:
    site = build({"CITATION.cff": _CFF, "docs/source/index.rst": _page("A")})
    home = site.text("index.html")
    box = re.search(r'<a class="repo-stats[^>]*>.*?</a>', home, re.DOTALL)
    assert box is not None
    assert 'href="https://github.com/example/demo.kit"' in box[0]
    assert "Source on GitHub" in box[0]
    assert "js-repo-stats" not in home


def test_the_styles_of_the_theme_name_no_font_of_another_host(build: Build) -> None:
    styles = build({"docs/source/index.rst": _page("A")}).text("_static/shibuya.css")
    rules = re.findall(r"@font-face\s*\{[^{}]*\}", styles)
    assert [rule for rule in rules if "//" in rule] == []
    assert ".yue" in styles


def test_a_site_brings_the_script_for_its_diagrams(
    build: Build, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    pytest.importorskip("sphinxcontrib.mermaid")
    script = {"mermaid@1/dist/mermaid.min.js": b"globalThis.mermaid = 1;\n"}
    monkeypatch.setattr(sphinx_site, "_MERMAID", _pin(tmp_path / "npm", script))
    site = build(
        {"docs/source/index.rst": _page("A", ".. mermaid::\n\n   graph LR; a --> b")},
        conf='extensions.append("sphinxcontrib.mermaid")\n',
    )
    assert "cdn.jsdelivr.net" not in site.text("index.html")
    name = "_static/mermaid/mermaid@1/dist/mermaid.mjs"
    assert name in site.text("index.html").replace("%40", "@")
    assert site.text(name).endswith("export default globalThis.mermaid;\n")


def test_a_page_leaves_out_the_script_that_asks_for_jquery(build: Build) -> None:
    home = build(
        {"docs/source/index.rst": _page("A")},
        conf='html_js_files = ["target-highlight.js", "own.js"]\n',
    ).text("index.html")
    assert "target-highlight.js" not in home
    assert home.count("own.js") == 1


def test_the_citation_extension_gets_a_copy_of_the_citation(
    build: Build, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setitem(sys.modules, "sphinx_ookcite", SimpleNamespace(setup=lambda app: {}))
    files = {"CITATION.cff": _CFF, "docs/source/index.rst": _page("Demo kit")}
    copy = tmp_path / "docs/source/CITATION.cff"

    build(files)
    assert not copy.exists()

    build(files, conf='extensions.append("sphinx_ookcite")\n')
    written = copy.stat().st_mtime_ns
    assert copy.read_text(encoding="utf-8") == _CFF

    build(files, conf='extensions.append("sphinx_ookcite")\n')
    assert copy.stat().st_mtime_ns == written


def test_a_second_build_reads_the_project_beside_the_original_citation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setitem(sys.modules, "sphinx_ookcite", SimpleNamespace(setup=lambda app: {}))
    source = tmp_path / "docs/source"
    api = tmp_path / "target/doc"
    source.mkdir(parents=True)
    api.mkdir(parents=True)
    conf = 'extensions = ["meerkat.sphinx_site", "sphinx_ookcite"]\n' + _API
    (source / "conf.py").write_text(conf, encoding="utf-8")
    (source / "index.rst").write_text(_page("Demo kit"), encoding="utf-8")
    (api / "index.html").write_text("<html><head></head><body>Functions</body></html>")
    for version, token in [("1.4.2", "abc123"), ("1.4.3", "new-token")]:
        citation = _CFF.replace("1.4.2", version)
        (tmp_path / "CITATION.cff").write_text(citation, encoding="utf-8")
        (tmp_path / "meerkat.toml").write_text(_TOML.replace("abc123", token), encoding="utf-8")
        app = SphinxTestApp(srcdir=source, freshenv=True)
        try:
            app.build()
            assert app.statuscode == 0
            assert app.warning.getvalue() == ""
            assert app.config.version == version
            assert (source / "CITATION.cff").read_text(encoding="utf-8") == citation
            for page in ("index.html", "api/index.html"):
                html = (Path(app.outdir) / page).read_text(encoding="utf-8")
                assert html.count(f'data-token="{token}"') == 1
                if version == "1.4.3":
                    assert "abc123" not in html
                assert "https://antics.turtletech.us/share/f00-ba4" in html
        finally:
            app.cleanup()


def test_the_program_for_rust_pages_has_the_version_of_its_package(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    runs: list[list[str]] = []

    def cargo(command: list[str], check: bool) -> None:
        runs.append(command)
        program = Path(command[command.index("--root") + 1], "bin", "sphinx-rustdocgen")
        program.parent.mkdir(parents=True)
        program.touch()

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setattr(sphinx_site.shutil, "which", lambda _name: None)
    monkeypatch.setattr(sphinx_site.metadata, "version", lambda _name: "1.3.0")
    monkeypatch.setattr(sphinx_site.subprocess, "run", cargo)
    first, second = sphinx_site._rustdocgen(), sphinx_site._rustdocgen()
    assert first == second == f"{tmp_path}/meerkat/sphinx-rustdocgen@1.3.0/bin/sphinx-rustdocgen"
    assert [command[-1] for command in runs] == ["sphinx-rustdocgen@1.3.0"]


def test_a_download_waits_for_a_busy_server(monkeypatch: pytest.MonkeyPatch) -> None:
    answers: list[int | bytes] = [503, 429, b"map"]
    waits: list[int] = []

    def urlopen(request, timeout):
        answer = answers.pop(0)
        if isinstance(answer, int):
            raise HTTPError(request.full_url, answer, "no answer", {}, None)
        return io.BytesIO(answer)

    monkeypatch.setattr(pins.urllib.request, "urlopen", urlopen)
    monkeypatch.setattr(pins.time, "sleep", waits.append)
    assert pins._download("https://example.org/map.png") == b"map"
    answers.append(404)
    with pytest.raises(ExtensionError, match="404"):
        pins._download("https://example.org/map.png")
    assert waits == [2, 4]


def test_pinned_files_are_the_named_ones(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    pin = _pin(tmp_path / "figures", {"atlas/map.png": b"map", "sky.png": b"sky"})
    output = tmp_path / "output"
    pins.write_pinned(pin, output)
    assert (output / "atlas/map.png").read_bytes() == b"map"
    (output / "sky.png").write_bytes(b"changed")
    pins.write_pinned(pin, output)
    assert (output / "sky.png").read_bytes() == b"sky"

    text = pin.read_text(encoding="utf-8")
    for changed, reason in (
        (text.replace(hashlib.sha256(b"sky").hexdigest(), "0" * 64), "SHA-256"),
        (text.replace("sky.png", "../sky.png"), "no pin"),
        ("plot-docs main\n", "no data set"),
    ):
        pin.write_text(changed, encoding="utf-8")
        with pytest.raises(ExtensionError, match=reason):
            pins.write_pinned(pin, tmp_path / "other")


def test_the_logo_of_a_manual_keeps_its_proportions(build: Build) -> None:
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page("Demo kit", "What the kit does."),
            "docs/source/logo.png": _PNG_1200_BY_630,
        },
        conf='html_logo = "logo.png"\n',
    )
    assert site.warnings == ""
    logos = re.findall(r'<img class="(?:light|dark)-logo"[^>]*>', site.text("index.html"))
    assert logos
    for logo in logos:
        # The theme gives the height. 1200 by 630 points at 28 high are 53 wide.
        assert 'height="28"' in logo
        assert 'width="53"' in logo


def test_sphinx_site_emits_sota_discovery_webmcp_and_image_dimensions(build: Build) -> None:
    site = build(
        {
            "CITATION.cff": _CFF,
            "meerkat.toml": _TOML,
            "docs/source/index.rst": _page(
                "Demo kit",
                "What the kit does.\n\n.. figure:: hero.png\n   :alt: hero\n",
            ),
            "docs/source/hero.png": _PNG_1200_BY_630,
            "target/doc/index.html": "<html><head></head><body><main>API</main></body></html>",
        },
        conf=(
            'meerkat_security_sign = "off"\n'
            "meerkat_write_cf_pages = True\n"
            'meerkat_api_pages = {"api": "target/doc"}\n'
        ),
    )
    assert site.warnings == ""
    home = site.text("index.html")
    assert '<meta name="color-scheme" content="light dark" />' in home
    assert "meerkat-webmcp.js" in home
    assert 'src="_images/hero.png" width="1200" height="630"' in home

    api_page = site.text("api/index.html")
    assert '<meta name="color-scheme" content="light dark" />' in api_page
    assert "meerkat-webmcp.js" in api_page

    index_data = json.loads(site.text(".well-known/agent-skills/index.json"))
    assert index_data["$schema"] == "https://schemas.agentskills.io/discovery/0.2.0/schema.json"
    skill = index_data["skills"][0]
    skill_md = site.text(f".well-known/agent-skills/{skill['name']}/SKILL.md")
    expected = f"sha256:{hashlib.sha256(skill_md.encode('utf-8')).hexdigest()}"
    assert skill["digest"] == expected

    sec = site.text(".well-known/security.txt")
    assert "Contact: mailto:security@turtletech.us" in sec
    assert "Canonical: https://demo.example/.well-known/security.txt" in sec

    headers = site.text("_headers")
    assert "Content-Type: text/markdown; charset=utf-8" in headers
    routes = json.loads(site.text("_routes.json"))
    assert routes["include"] == ["/", "/index.html", "/.well-known/*"]
    assert "prefersMarkdown" in site.text("functions/_middleware.js")

