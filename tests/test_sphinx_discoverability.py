"""Unit and Sphinx integration tests for discoverability metadata."""

from __future__ import annotations

import base64
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from meerkat import __version__
from meerkat.sphinx_discoverability import (
    AGENT_SKILLS_SCHEMA,
    DEFAULT_PGP_FINGERPRINT,
    UNIFIED_AUTHOR_ID,
    agent_skill_markdown,
    agent_skills_index,
    antics_head_tags,
    antics_share_url_from_meerkat_toml,
    build_jsonld_graph,
    canonical_url,
    cf_headers_content,
    cf_middleware_js_content,
    cf_routes_json_content,
    clearsign_security_txt,
    clip_description,
    ecosystem_nav_links,
    extract_page_description,
    image_dimensions,
    inject_image_dimensions,
    parse_citation_cff,
    registry_same_as_from_meerkat_toml,
    robots_txt_content,
    security_txt_content,
    setup,
    skill_slug,
    snapper_head_tags,
    stamp_sitemap_lastmod,
)
import meerkat.sphinx_discoverability as discoverability

_REPO = Path(__file__).resolve().parents[1]
_NS = {"sm": "http://www.sitemaps.org/schemas/sitemap/0.9"}

_CFF = """\
cff-version: 1.2.0
title: "DemoKit"
version: "1.4.2"
license: MIT
doi: "10.5281/zenodo.99"
repository-code: "https://github.com/example/demokit"
url: "https://demo.example/docs"
abstract: |
  Line one of the abstract.
  Line two of the abstract.
keywords:
  - rust
  - python
authors:
  - family-names: Goswami
    given-names: Rohit
    orcid: "https://orcid.org/0000-0002-2393-8056"
  - name: "TurtleTech ehf."
preferred-citation:
  type: article
  title: "DemoKit methods"
  doi: "10.1000/demokit.2026"
  url: "https://arxiv.org/abs/2601.00001"
  year: "2026"
  journal: "J. Demo"
  authors:
    - family-names: Goswami
      given-names: Rohit
"""

_TOML = """\
schema_version = 1

[project]
name = "DemoKit"
repo = "example/demokit"
docs_url = "https://demo.example/docs"

[registries]
crates = ["demokit-core"]
pypi = ["demokit"]
conda_forge = ["demokit"]
npm = ["@example/demokit"]
cran = ["demokit"]

[scholarly]
zenodo_records = [99]
dois = ["10.5281/zenodo.99", "10.1000/other"]
"""


def _by_type(raw: str) -> dict[str, dict]:
    payload = json.loads(raw)
    assert payload["@context"] == "https://schema.org"
    found: dict[str, dict] = {}
    for node in payload["@graph"]:
        found[node["@type"]] = node
    return found


class _Paragraphs:
    def __init__(self, paragraphs: list[str]) -> None:
        self.paragraphs = paragraphs


class _Config:
    def __init__(self) -> None:
        object.__setattr__(self, "_values", {})
        object.__setattr__(self, "_raw_config", {})
        object.__setattr__(self, "_overrides", {})

    def __getattr__(self, name: str):
        try:
            return self._values[name]
        except KeyError as exc:
            raise AttributeError(name) from exc

    def __setattr__(self, name: str, value) -> None:
        if name in {"_values", "_raw_config", "_overrides"}:
            object.__setattr__(self, name, value)
            return
        self._values[name] = value


class _App:
    def __init__(self, outdir: Path, confdir: Path) -> None:
        self.config = _Config()
        self.config.project = "DemoKit"
        self.config.release = "9.9.9"
        self.config.html_baseurl = "https://demo.example/"
        self.config.language = "en"
        self.builder = SimpleNamespace(name="html")
        self.outdir = str(outdir)
        self.confdir = str(confdir)
        self.events: list[tuple[str, object, int]] = []

    def add_config_value(self, name, default, rebuild, types=(), description=""):
        del rebuild, types, description
        if name not in self.config._values:
            setattr(self.config, name, default)

    def connect(self, event, callback, priority=500):
        self.events.append((event, callback, priority))
        return len(self.events)


def _callback(app: _App, event: str):
    for name, callback, _priority in app.events:
        if name == event:
            return callback
    raise AssertionError(f"missing {event}")


def _hook_app(tmp_path: Path, toml: str | None = _TOML) -> _App:
    root = tmp_path / "proj"
    root.mkdir()
    (root / "CITATION.cff").write_text(_CFF, encoding="utf-8")
    if toml is not None:
        (root / "meerkat.toml").write_text(toml, encoding="utf-8")
    out = tmp_path / "out"
    out.mkdir()
    app = _App(out, root)
    setup(app)
    app.config.meerkat_repo_root = str(root)
    return app


def _render_page(app: _App, context: dict | None = None, pagename: str = "guide") -> dict:
    ctx = context if context is not None else {
        "title": "Guide",
        "metatags": '<meta name="viewport" content="width=device-width" />\n',
        "meta": {},
    }
    doctree = _Paragraphs(
        ["This guide explains how to install the package from PyPI today."]
    )
    _callback(app, "html-page-context")(app, pagename, "page.html", ctx, doctree)
    return ctx


def test_clip_description_sentence_word_and_abbreviation() -> None:
    first = "This sentence is long enough to be a complete description of the page."
    trailing = " " + ("Trailing words " * 20)
    assert clip_description(first + trailing, 155) == first
    assert len(clip_description(first + trailing, 155)) <= 155

    words = clip_description("alpha " * 50, 40)
    assert len(words) <= 40
    assert words.split()[-1] == "alpha"
    assert not words.endswith(" ")

    dr = "Dr. Smith wrote " + ("token " * 40)
    clipped = clip_description(dr, 80)
    assert clipped.startswith("Dr. Smith")
    assert not clipped.endswith("Dr.")
    assert len(clipped) <= 80

    decimal = "Version 1.5 is supported today. " + ("more " * 40)
    decimal_clip = clip_description(decimal, 60)
    assert "1.5" in decimal_clip
    assert len(decimal_clip) <= 60

    assert clip_description("  Hello\nworld.  ") == "Hello world."
    assert clip_description("   ") == ""
    assert clip_description("abcdef", 3) == "abc"
    assert clip_description("<b>Hello</b> there.") == "Hello there."


def test_extract_skips_boilerplate_and_prefers_explicit_meta() -> None:
    docutils = pytest.importorskip("docutils")
    from docutils.core import publish_doctree

    del docutils
    fallback = "Shared site boilerplate that should not be repeated on inner pages."
    source = f"""Inner
=====

{fallback}

This inner page explains how the citation registry is generated at build time.
"""
    doctree = publish_doctree(source)
    description = extract_page_description("inner", "Inner", doctree, fallback)
    assert description.startswith("This inner page explains")
    assert fallback not in description

    explicit = extract_page_description(
        "inner",
        "Inner",
        doctree,
        fallback,
        existing_meta="Hand-written summary of the inner page for search.",
    )
    assert explicit.startswith("Hand-written summary")

    meta_source = """.. meta::
   :description: Directive summary that is specific to this page.

Page
====

This paragraph would otherwise be the description of the page content.
"""
    from_meta = extract_page_description(
        "page",
        "Page",
        publish_doctree(meta_source),
        "Fallback description used only when the page has no prose.",
    )
    assert from_meta.startswith("Directive summary")

    duck = _Paragraphs(
        ["Short.", "This paragraph is the meaningful page summary for readers."]
    )
    ducked = extract_page_description(
        "p",
        "Title",
        duck,
        "Fallback description for the site itself.",
    )
    assert ducked.startswith("This paragraph is the meaningful")

    utility = extract_page_description(
        "search",
        "Search",
        publish_doctree(
            "Search\n======\n\nThis search page has a paragraph that should be ignored.\n"
        ),
        "Site fallback description.",
    )
    assert utility == "Site fallback description."


def test_canonical_url_root_html_and_clean_urls() -> None:
    base = "https://demo.example/docs"
    assert canonical_url(base, "index") == "https://demo.example/docs/"
    assert canonical_url(base + "/", "") == "https://demo.example/docs/"
    assert canonical_url(base, "guide", clean_urls=False) == "https://demo.example/docs/guide.html"
    assert canonical_url(base, "guide", clean_urls=True) == "https://demo.example/docs/guide"
    assert (
        canonical_url("https://host/", "a/b", clean_urls=False) == "https://host/a/b.html"
    )
    assert canonical_url("https://host/", "a/b", clean_urls=True) == "https://host/a/b"
    assert canonical_url("https://host/", "index.html") == "https://host/"


def test_citation_cff_yaml_and_stdlib_fallback(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    path = tmp_path / "CITATION.cff"
    path.write_text(_CFF, encoding="utf-8")
    via_yaml = parse_citation_cff(path)
    assert via_yaml["title"] == "DemoKit"
    assert via_yaml["preferred-citation"]["doi"] == "10.1000/demokit.2026"
    assert "Line two of the abstract." in str(via_yaml["abstract"])

    import meerkat.sphinx_discoverability as mod

    monkeypatch.setattr(mod, "_yaml_safe_load", lambda _text: None)
    via_std = parse_citation_cff(path)
    assert via_std["title"] == "DemoKit"
    assert via_std["version"] == "1.4.2"
    assert via_std["license"] == "MIT"
    assert via_std["doi"] == "10.5281/zenodo.99"
    assert via_std["repository-code"] == "https://github.com/example/demokit"
    assert via_std["url"] == "https://demo.example/docs"
    assert via_std["keywords"] == ["rust", "python"]
    assert via_std["authors"][0]["given-names"] == "Rohit"
    assert via_std["authors"][0]["orcid"] == "https://orcid.org/0000-0002-2393-8056"
    assert via_std["authors"][1]["name"] == "TurtleTech ehf."
    assert via_std["preferred-citation"]["title"] == "DemoKit methods"
    assert via_std["preferred-citation"]["doi"] == "10.1000/demokit.2026"
    assert via_std["preferred-citation"]["url"] == "https://arxiv.org/abs/2601.00001"
    assert via_std["preferred-citation"]["authors"][0]["family-names"] == "Goswami"
    assert "Line one of the abstract." in via_std["abstract"]
    assert "Line two of the abstract." in via_std["abstract"]

    repo_cff = _REPO / "CITATION.cff"
    monkeypatch.setattr(mod, "_yaml_safe_load", lambda _text: None)
    parsed_repo = parse_citation_cff(repo_cff)
    assert parsed_repo["title"] == "meerkat"
    assert parsed_repo["version"] == __version__
    assert parsed_repo["license"] == "MIT"
    assert parsed_repo["repository-code"] == "https://github.com/TurtleTech-ehf/meerkat"
    assert parsed_repo["authors"][0]["name"] == "TurtleTech ehf."


def test_yaml_dispatch_is_used_when_present(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    path = tmp_path / "CITATION.cff"
    path.write_text("title: ignored\n", encoding="utf-8")
    import meerkat.sphinx_discoverability as mod

    monkeypatch.setattr(mod, "_yaml_safe_load", lambda _text: {"title": "from-yaml", "authors": []})
    assert parse_citation_cff(path)["title"] == "from-yaml"


def test_registry_same_as_urls(tmp_path: Path) -> None:
    path = tmp_path / "meerkat.toml"
    path.write_text(_TOML, encoding="utf-8")
    urls = registry_same_as_from_meerkat_toml(path)
    assert urls == [
        "https://crates.io/crates/demokit-core",
        "https://pypi.org/project/demokit/",
        "https://anaconda.org/conda-forge/demokit",
        "https://www.npmjs.com/package/@example/demokit",
        "https://cran.r-project.org/package=demokit",
        "https://doi.org/10.5281/zenodo.99",
        "https://github.com/example/demokit",
    ]
    live = registry_same_as_from_meerkat_toml(_REPO / "meerkat.toml")
    assert live == ["https://github.com/TurtleTech-ehf/meerkat"]


def test_jsonld_graph_types_author_and_xss() -> None:
    raw = build_jsonld_graph(
        pagename="guide/install",
        page_url="https://demo.example/guide/install.html",
        page_title="Install",
        page_description="<script>alert(1)</script>",
        site_name="DemoKit",
        site_url="https://demo.example/",
        site_description="Site summary.",
        version="1.4.2",
        license_id="MIT",
        code_repository="https://github.com/example/demokit",
        programming_languages=["Python", "Rust"],
        author_name="TurtleTech ehf.",
        author_id=UNIFIED_AUTHOR_ID,
        authors=[
            {"given-names": "Rohit", "family-names": "Goswami"},
            {"name": "TurtleTech ehf."},
        ],
        same_as=["https://pypi.org/project/demokit/", "https://github.com/example/demokit"],
        citation={
            "title": "DemoKit methods",
            "doi": "10.1000/demokit.2026",
            "url": "https://arxiv.org/abs/2601.00001",
            "year": "2026",
            "authors": [{"given-names": "Rohit", "family-names": "Goswami"}],
        },
        faq_pages={"guide/install": [{"question": "How?", "answer": "With pip."}]},
        clean_urls=False,
    )
    assert "<" not in raw
    nodes = _by_type(raw)
    assert set(nodes) >= {
        "SoftwareSourceCode",
        "ScholarlyArticle",
        "WebPage",
        "BreadcrumbList",
        "FAQPage",
    }
    software = nodes["SoftwareSourceCode"]
    assert software["author"][0]["@id"] == UNIFIED_AUTHOR_ID
    assert software["author"][0]["name"] == "Rohit Goswami"
    assert "https://orcid.org/0000-0002-2393-8056" in software["author"][0]["sameAs"]
    assert software["author"][1]["@type"] == "Organization"
    assert software["sameAs"] == [
        "https://pypi.org/project/demokit/",
        "https://github.com/example/demokit",
    ]
    assert "pypi.org" not in json.dumps(software["author"][0]["sameAs"])
    assert software["license"] == "https://spdx.org/licenses/MIT"
    assert software["programmingLanguage"] == ["Python", "Rust"]
    assert software["citation"]["@id"] == nodes["ScholarlyArticle"]["@id"]
    assert nodes["ScholarlyArticle"]["@id"] == "https://doi.org/10.1000/demokit.2026"
    assert nodes["ScholarlyArticle"]["sameAs"] == ["https://arxiv.org/abs/2601.00001"]
    assert nodes["ScholarlyArticle"]["author"][0]["@id"] == UNIFIED_AUTHOR_ID
    assert nodes["WebPage"]["description"] == "<script>alert(1)</script>"
    assert nodes["WebPage"]["isPartOf"]["@type"] == "WebSite"
    assert nodes["WebPage"]["inLanguage"] == "en"
    crumbs = nodes["BreadcrumbList"]["itemListElement"]
    assert [item["name"] for item in crumbs] == ["Home", "Guide", "Install"]
    assert crumbs[0]["item"] == "https://demo.example/"
    assert crumbs[1]["item"] == "https://demo.example/guide.html"
    assert crumbs[2]["item"] == "https://demo.example/guide/install.html"
    assert nodes["FAQPage"]["mainEntity"][0]["name"] == "How?"
    assert nodes["FAQPage"]["mainEntity"][0]["acceptedAnswer"]["text"] == "With pip."

    index = build_jsonld_graph(
        pagename="index",
        page_url="https://demo.example/",
        page_title="DemoKit",
        page_description="Home.",
        site_name="DemoKit",
        site_url="https://demo.example/",
        author_name="Ada Lovelace",
        author_id="https://example.org/#ada",
    )
    index_nodes = _by_type(index)
    assert "BreadcrumbList" not in index_nodes
    assert "FAQPage" not in index_nodes
    assert "ScholarlyArticle" not in index_nodes
    assert index_nodes["SoftwareSourceCode"]["author"][0]["@id"] == "https://example.org/#ada"
    assert index_nodes["SoftwareSourceCode"]["author"][0]["name"] == "Ada Lovelace"

    rohit = build_jsonld_graph(
        pagename="index",
        page_url="https://demo.example/",
        page_title="Demo",
        page_description="Home.",
        site_name="Demo",
        site_url="https://demo.example/",
        author_name="Rohit Goswami",
        author_id="",
    )
    assert _by_type(rohit)["SoftwareSourceCode"]["author"][0]["@id"] == UNIFIED_AUTHOR_ID


def test_ecosystem_nav_and_robots() -> None:
    menu = ecosystem_nav_links()
    assert menu["title"] == "Ecosystem"
    urls = [item["url"] for item in menu["children"]]
    assert urls[0] == "https://research.rgoswami.me/software/"
    assert "https://rsx.rgoswami.me/" in urls
    assert "https://rgconf.rgoswami.me/" in urls
    assert "https://rgdesc.rgoswami.me/" in urls
    assert len(menu["children"]) == 16
    dropped = ecosystem_nav_links(exclude={"https://rsx.rgoswami.me", "SciMap"})
    dropped_urls = [item["url"] for item in dropped["children"]]
    dropped_titles = [item["title"] for item in dropped["children"]]
    assert "https://rsx.rgoswami.me/" not in dropped_urls
    assert "SciMap" not in dropped_titles
    assert len(dropped["children"]) == 14

    robots = robots_txt_content("https://demo.example/docs")
    assert "Content-Signal: search=yes, ai-input=yes, ai-train=yes" in robots
    assert "Sitemap: https://demo.example/docs/sitemap.xml" in robots
    assert "User-agent: *" in robots
    custom = robots_txt_content("https://demo.example/", content_signal="search=yes, ai-train=no")
    assert "Content-Signal: search=yes, ai-train=no" in custom


def _sitemap_locs(path: Path) -> dict[str, str | None]:
    root = ET.parse(path).getroot()
    found: dict[str, str | None] = {}
    for url in root.findall("sm:url", _NS):
        loc = url.findtext("sm:loc", default="", namespaces=_NS)
        last = url.findtext("sm:lastmod", default=None, namespaces=_NS)
        found[loc] = last
    return found


def test_stamp_sitemap_lastmod_round_trip(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import meerkat.sphinx_discoverability as mod

    # Real git-log probe against the live meerkat repository (no temp commits).
    live_sitemap = tmp_path / "live.xml"
    live_sitemap.write_text(
        """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://meerkat.turtletech.us/index.html</loc></url>
</urlset>
""",
        encoding="utf-8",
    )
    stamp_sitemap_lastmod(
        live_sitemap, _REPO, baseurl="https://meerkat.turtletech.us/", clean_urls=False
    )
    live_locs = _sitemap_locs(live_sitemap)
    assert set(live_locs) == {"https://meerkat.turtletech.us/"}
    assert live_locs["https://meerkat.turtletech.us/"] is not None
    assert "T" in live_locs["https://meerkat.turtletech.us/"]

    repo = tmp_path / "repo"
    docs = repo / "docs" / "source"
    docs.mkdir(parents=True)
    (docs / "index.rst").write_text("Index\n=====\n\nHello.\n", encoding="utf-8")
    (docs / "guide.rst").write_text("Guide\n=====\n\nMore.\n", encoding="utf-8")

    stamps = {
        "docs/source/index.rst": "2024-06-01T12:00:00+00:00",
        "docs/source/guide.rst": "2024-07-02T08:30:00+00:00",
    }

    def _fake_git_time(_repo_root: Path, rels: list[str]) -> str | None:
        for rel in rels:
            if rel in stamps:
                return stamps[rel]
        return "2024-07-02T08:30:00+00:00"

    monkeypatch.setattr(mod, "_git_time", _fake_git_time)

    sitemap = tmp_path / "sitemap.xml"
    sitemap.write_text(
        """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url>
    <loc>https://demo.example/index.html</loc>
    <changefreq>weekly</changefreq>
  </url>
  <url>
    <loc>https://demo.example/guide.html</loc>
    <lastmod>1999-01-01</lastmod>
  </url>
</urlset>
""",
        encoding="utf-8",
    )
    base = "https://demo.example/"
    stamp_sitemap_lastmod(sitemap, repo, baseurl=base, clean_urls=False)
    locs = _sitemap_locs(sitemap)
    assert set(locs) == {
        canonical_url(base, "index", False),
        canonical_url(base, "guide", False),
    }
    assert locs["https://demo.example/"] is not None
    assert locs["https://demo.example/"].startswith("2024-06-01T12:00:00")
    assert locs["https://demo.example/guide.html"] == "1999-01-01"
    text = sitemap.read_text(encoding="utf-8")
    assert "<changefreq>weekly</changefreq>" in text

    stamp_sitemap_lastmod(sitemap, repo, baseurl=base, clean_urls=False)
    assert _sitemap_locs(sitemap) == locs

    clean = tmp_path / "clean.xml"
    clean.write_text(sitemap.read_text(encoding="utf-8").replace("1999-01-01", ""), encoding="utf-8")
    # The preserved lastmod was removed above; rewrite from the original shape.
    clean.write_text(
        """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://demo.example/guide.html</loc></url>
</urlset>
""",
        encoding="utf-8",
    )
    stamp_sitemap_lastmod(clean, repo, baseurl=base, clean_urls=True)
    clean_locs = _sitemap_locs(clean)
    assert set(clean_locs) == {canonical_url(base, "guide", True)}
    assert clean_locs["https://demo.example/guide"].startswith("2024-07-02T08:30:00")


_STAMP = "2026-06-01T12:00:00+00:00"
_RICH_SITEMAP = """\
<?xml version='1.0' encoding='utf-8'?>
<?xml-stylesheet type="text/xsl" href="sitemap.xsl"?>
<!-- Made by a build. -->
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
        xmlns:xhtml="http://www.w3.org/1999/xhtml"
        xmlns:image="http://www.google.com/schemas/sitemap-image/1.1"
        xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
        xsi:schemaLocation="http://www.sitemaps.org/schemas/sitemap/0.9 sitemap.xsd">
  <url>
    <loc>https://demo.example/index.html</loc>
    <xhtml:link rel="alternate" hreflang="is" href="https://demo.example/is/?a=1&amp;b=2"/>
    <image:image>
      <image:loc>https://demo.example/index.html</image:loc>
      <image:caption><![CDATA[Before & after]]></image:caption>
    </image:image>
    <priority note='a > b'>0.5</priority>
  </url>
  <!-- <url><loc>https://demo.example/index.html</loc></url> -->
  <url id="guide"><lastmod/><loc note="a > b">https://demo.example/guide.html</loc></url>
  <url><loc>https://demo.example/faq.html</loc><lastmod note="/"> </lastmod></url>
  <url>
    <loc>
      https://demo.example/news.html
    </loc>
    <lastmod>1999-01-01</lastmod>
  </url>
</urlset>
"""


@pytest.fixture
def stamped(monkeypatch: pytest.MonkeyPatch) -> str:
    """The date that every page of a sitemap gets in these tests."""
    monkeypatch.setattr(discoverability, "_git_time", lambda _root, _rels: _STAMP)
    return f"<lastmod>{_STAMP}</lastmod>"


def test_only_addresses_and_missing_dates_of_a_sitemap_change(tmp_path: Path, stamped: str) -> None:
    sitemap = tmp_path / "sitemap.xml"
    sitemap.write_text(_RICH_SITEMAP, encoding="utf-8")
    page = "\n  <url>\n    <loc>https://demo.example/"
    expected = (
        _RICH_SITEMAP.replace(f"{page}index.html</loc>", f"{page}</loc>\n    {stamped}")
        .replace("<lastmod/>", stamped)
        .replace('<lastmod note="/"> <', f'<lastmod note="/">{_STAMP}<')
    )
    # The second run finds nothing to do.
    for _ in range(2):
        stamp_sitemap_lastmod(sitemap, tmp_path, baseurl="https://demo.example/")
        assert sitemap.read_text(encoding="utf-8") == expected


@pytest.mark.parametrize(
    ("before", "after"),
    [
        # Without line breaks, and without a namespace.
        (
            "<urlset><url><loc>https://demo.example/a.html</loc></url></urlset>",
            "<urlset><url><loc>https://demo.example/a</loc>{date}</url></urlset>",
        ),
        # The tags of the file have a prefix, and its lines end as on Windows.
        (
            '\ufeff<s:urlset xmlns:s="urn:s">\r\n\t<s:url>\r\n\t\t<s:loc>https://demo.example/a</s:loc >'
            "\r\n\t</s:url>\r\n</s:urlset>\r\n",
            '\ufeff<s:urlset xmlns:s="urn:s">\r\n\t<s:url>\r\n\t\t<s:loc>https://demo.example/a</s:loc >'
            "\r\n\t\t{s_date}\r\n\t</s:url>\r\n</s:urlset>\r\n",
        ),
        # A new address is escaped again.
        (
            "<urlset><url><loc>https://demo.example/\u00fc&amp;b.html</loc>{date}</url></urlset>",
            "<urlset><url><loc>https://demo.example/&#252;&amp;b</loc>{date}</url></urlset>",
        ),
        # The entries of an index are other sitemaps, not pages.
        (
            '<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
            "  <sitemap><loc>https://demo.example/a/index.html</loc></sitemap>\n</sitemapindex>\n",
            None,
        ),
    ],
    ids=["one-line", "prefix", "escaped", "index"],
)
def test_a_sitemap_keeps_the_way_it_is_written(
    tmp_path: Path, stamped: str, before: str, after: str | None
) -> None:
    dates = {"date": stamped, "s_date": stamped.replace("lastmod", "s:lastmod")}
    before = before.format(**dates)
    sitemap = tmp_path / "sitemap.xml"
    sitemap.write_bytes(before.encode())
    stamp_sitemap_lastmod(sitemap, tmp_path, baseurl="https://demo.example/", clean_urls=True)
    assert sitemap.read_bytes().decode() == (before if after is None else after.format(**dates))


@pytest.mark.parametrize(
    "content",
    [
        b"",
        b"User-agent: *\n",
        b"<urlset><url><loc>https://demo.example/index.html</loc></url>",
        b"<urlset><url><loc>https://demo.example/a&nbsp;b.html</loc></url></urlset>",
        b'<!DOCTYPE urlset [<!ENTITY site "https://demo.example">]>\n'
        b"<urlset><url><loc>&site;/index.html</loc></url></urlset>",
        "<urlset><url><loc>https://demo.example/index.html</loc></url></urlset>".encode("utf-16"),
        "<urlset><url><loc>https://demo.example/\u00fc.html</loc></url></urlset>".encode("latin-1"),
    ],
    ids=["empty", "text", "cut", "unknown-entity", "document-type", "utf-16", "latin-1"],
)
def test_a_sitemap_that_cannot_be_read_is_left_unchanged_with_one_warning(
    tmp_path: Path, stamped: str, monkeypatch: pytest.MonkeyPatch, content: bytes
) -> None:
    warnings: list[str] = []
    monkeypatch.setattr(discoverability, "_warn", warnings.append)
    sitemap = tmp_path / "sitemap.xml"
    sitemap.write_bytes(content)
    stamp_sitemap_lastmod(sitemap, tmp_path, baseurl="https://demo.example/")
    assert sitemap.read_bytes() == content
    assert len(warnings) == 1
    assert warnings[0].startswith(f"{sitemap} is left unchanged: ")


def test_an_interrupted_build_leaves_the_old_sitemap(
    tmp_path: Path, stamped: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    sitemap = tmp_path / "sitemap.xml"
    sitemap.write_text(_RICH_SITEMAP, encoding="utf-8")
    sitemap.chmod(0o640)

    def refuse(_src: Path, _dst: Path) -> None:
        raise OSError("no space left")

    with monkeypatch.context() as patched:
        patched.setattr("os.replace", refuse)
        with pytest.raises(OSError, match="no space left"):
            stamp_sitemap_lastmod(sitemap, tmp_path, baseurl="https://demo.example/")
    assert sitemap.read_text(encoding="utf-8") == _RICH_SITEMAP

    stamp_sitemap_lastmod(sitemap, tmp_path, baseurl="https://demo.example/")
    assert stamped in sitemap.read_text(encoding="utf-8")
    assert sitemap.stat().st_mode & 0o777 == 0o640
    assert list(tmp_path.iterdir()) == [sitemap]


def test_extension_hooks_without_sphinx(tmp_path: Path) -> None:
    root = tmp_path / "proj"
    root.mkdir()
    (root / "CITATION.cff").write_text(_CFF, encoding="utf-8")
    (root / "meerkat.toml").write_text(_TOML, encoding="utf-8")
    out = tmp_path / "out"
    out.mkdir()
    app = _App(out, root)
    meta = setup(app)
    assert meta["parallel_read_safe"] is True
    app.config._raw_config["sitemap_url_scheme"] = "keep/{link}"
    _callback(app, "config-inited")(app, app.config)
    assert app.config.sitemap_url_scheme == "keep/{link}"

    app.config._raw_config.pop("sitemap_url_scheme")
    del app.config._values["sitemap_url_scheme"]
    app.config.sitemap_url_scheme = "{lang}{version}{link}"
    _callback(app, "config-inited")(app, app.config)
    assert app.config.sitemap_url_scheme == "{link}"
    assert app.config.sitemap_excludes == ["search.html", "genindex.html", "404.html"]

    app.config.meerkat_repo_root = str(root)
    app.config.meerkat_site_description = "Fallback used when a page has no prose."
    app.config.meerkat_author_id = UNIFIED_AUTHOR_ID
    app.config.meerkat_programming_languages = ["Python"]
    app.config.meerkat_faq_pages = {"faq": [{"question": "Why?", "answer": "Because."}]}
    context = {
        "title": "Install",
        "metatags": '<meta name="viewport" content="width=device-width" />\n',
        "meta": {},
    }
    doctree = _Paragraphs(
        ["This install page tells readers how to fetch the package from PyPI."]
    )
    _callback(app, "html-page-context")(app, "faq", "page.html", context, doctree)
    tags = context["metatags"]
    assert 'rel="canonical" href="https://demo.example/faq.html"' in tags
    assert context["pageurl"] == "https://demo.example/faq.html"
    assert "This install page tells readers" in tags
    assert "application/ld+json" in tags
    assert UNIFIED_AUTHOR_ID.replace("/", "\\u002f") in tags or UNIFIED_AUTHOR_ID in tags
    assert "FAQPage" in tags
    assert 'name="viewport"' in tags
    assert "<script>alert" not in tags
    assert "antics.js" not in tags
    assert "sembr.js" not in tags
    assert context["meerkat_antics_share_url"] == ""

    (out / "sitemap.xml").write_text(
        """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://demo.example/faq.html</loc></url>
</urlset>
""",
        encoding="utf-8",
    )
    _callback(app, "build-finished")(app, None)
    robots = (out / "robots.txt").read_text(encoding="utf-8")
    assert "Content-Signal: search=yes, ai-input=yes, ai-train=yes" in robots
    assert "Sitemap: https://demo.example/sitemap.xml" in robots


def test_sphinx_build_injects_aligned_metadata(tmp_path: Path) -> None:
    pytest.importorskip("sphinx")
    from sphinx.testing.util import SphinxTestApp

    src_root = _REPO / "src"
    if str(src_root) not in sys.path:
        sys.path.insert(0, str(src_root))

    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "CITATION.cff").write_text(_CFF, encoding="utf-8")
    (repo / "meerkat.toml").write_text(_TOML, encoding="utf-8")
    docs = repo / "docs"
    docs.mkdir()
    (docs / "conf.py").write_text(
        f"""
project = "DemoKit"
html_baseurl = "https://demo.example/"
extensions = ["meerkat.sphinx_discoverability"]
meerkat_repo_root = {str(repo)!r}
meerkat_site_description = "Shared site boilerplate that should not be repeated on inner pages."
meerkat_author_id = "https://research.rgoswami.me/#person"
meerkat_programming_languages = ["Python"]
meerkat_clean_urls = False
meerkat_faq_pages = {{"faq": [{{"question": "What is it?", "answer": "A demo."}}]}}
""",
        encoding="utf-8",
    )
    (docs / "index.rst").write_text(
        """DemoKit
=======

Shared site boilerplate that should not be repeated on inner pages.

The index page introduces the demo kit and its zero-telemetry citation tools.
""",
        encoding="utf-8",
    )
    (docs / "guide.rst").write_text(
        """Guide
=====

This guide explains how to install DemoKit and generate a citation registry.
""",
        encoding="utf-8",
    )
    (docs / "faq.rst").write_text(
        """FAQ
===

Answers to common questions about DemoKit live on this page for readers.
""",
        encoding="utf-8",
    )
    app = SphinxTestApp(srcdir=docs, freshenv=True)
    try:
        assert app.config.sitemap_url_scheme == "{link}"
        assert app.config.sitemap_excludes == ["search.html", "genindex.html", "404.html"]
        app.build()
        warnings = app.warning.getvalue()
        assert "ERROR" not in warnings
        index = (Path(app.outdir) / "index.html").read_text(encoding="utf-8")
        guide = (Path(app.outdir) / "guide.html").read_text(encoding="utf-8")
        faq = (Path(app.outdir) / "faq.html").read_text(encoding="utf-8")
        assert _canonicals(index) == {"https://demo.example/"}
        assert _canonicals(guide) == {"https://demo.example/guide.html"}
        assert "The index page introduces the demo kit" in index
        assert "Shared site boilerplate" not in _meta_description(index)
        assert "SoftwareSourceCode" in index
        assert "ScholarlyArticle" in index
        assert "BreadcrumbList" not in index
        assert "BreadcrumbList" in guide
        assert "FAQPage" in faq
        assert "What is it?" in faq
        assert UNIFIED_AUTHOR_ID in index or UNIFIED_AUTHOR_ID.replace("/", "\\u002f") in index
        assert "<script>alert" not in index
        assert "antics.js" not in index
        assert "sembr.js" not in index
        robots = (Path(app.outdir) / "robots.txt").read_text(encoding="utf-8")
        assert "Content-Signal: search=yes, ai-input=yes, ai-train=yes" in robots
        assert "Sitemap: https://demo.example/sitemap.xml" in robots
    finally:
        app.cleanup()


def test_sphinx_keeps_explicit_sitemap_scheme(tmp_path: Path) -> None:
    pytest.importorskip("sphinx")
    from sphinx.testing.util import SphinxTestApp

    src_root = _REPO / "src"
    if str(src_root) not in sys.path:
        sys.path.insert(0, str(src_root))
    docs = tmp_path / "docs"
    docs.mkdir()
    (docs / "conf.py").write_text(
        """
project = "DemoKit"
extensions = ["meerkat.sphinx_discoverability"]
sitemap_url_scheme = "prefix/{link}"
sitemap_excludes = ["search.html"]
""",
        encoding="utf-8",
    )
    (docs / "index.rst").write_text("DemoKit\n=======\n\nHello from the explicit scheme page.\n", encoding="utf-8")
    app = SphinxTestApp(srcdir=docs, freshenv=True)
    try:
        assert app.config.sitemap_url_scheme == "prefix/{link}"
        assert app.config.sitemap_excludes == ["search.html"]
        assert app.config.meerkat_antics_enable is False
        assert app.config.meerkat_antics_host == "https://antics-api.turtletech.us"
        assert app.config.meerkat_antics_token == ""
        assert app.config.meerkat_antics_errors is True
        assert app.config.meerkat_antics_outbound is True
        assert app.config.meerkat_snapper_enable is False
        assert app.config.meerkat_snapper_src == "https://snapper.turtletech.us/sembr.js"
        assert app.config.meerkat_snapper_default == ""
        assert app.config.meerkat_snapper_engine == ""
    finally:
        app.cleanup()


def test_antics_and_snapper_head_tags() -> None:
    assert {
        "antics_head_tags",
        "antics_share_url_from_meerkat_toml",
        "snapper_head_tags",
    } <= set(discoverability.__all__)
    tags = antics_head_tags()
    assert 'defer src="https://antics-api.turtletech.us/antics.js"' in tags
    assert 'data-errors="true"' in tags
    assert "data-token" not in tags
    assert tags.count("<script") == 2
    assert (
        "window.antics=window.antics||{event:function(){}};document.addEventListener('click',"
        "function(e){var a=e.target.closest('a');if(a&&a.hostname&&a.hostname!==location.hostname)"
        "antics.event('Outbound Link',{url:a.href});});"
    ) in tags

    quiet = antics_head_tags(
        host="https://example.test/",
        token='a"b',
        errors=False,
        outbound=False,
    )
    assert quiet == '<script defer src="https://example.test/antics.js" data-token="a&quot;b"></script>\n'
    assert antics_head_tags(host="  ", token="   ", errors=False, outbound=False) == (
        '<script defer src="https://antics-api.turtletech.us/antics.js"></script>\n'
    )

    snap = snapper_head_tags()
    assert snap == '<script defer src="https://snapper.turtletech.us/sembr.js"></script>\n'
    tuned = snapper_head_tags(src="https://cdn.example/sembr.js", default="OFF", engine="WASM")
    assert tuned == (
        '<script defer src="https://cdn.example/sembr.js" '
        'data-sembr-default="off" data-sembr-engine="wasm"></script>\n'
    )
    plain = snapper_head_tags(default="maybe", engine="py")
    assert "data-sembr" not in plain
    assert snapper_head_tags(default="on", engine="js").count("data-sembr") == 2


def test_antics_share_url_from_meerkat_toml(tmp_path: Path) -> None:
    assert antics_share_url_from_meerkat_toml(tmp_path / "missing.toml") == ""
    blank = tmp_path / "blank.toml"
    blank.write_text("schema_version = 1\n", encoding="utf-8")
    assert antics_share_url_from_meerkat_toml(blank) == ""
    broken = tmp_path / "bad.toml"
    broken.write_text("[antics\n", encoding="utf-8")
    assert antics_share_url_from_meerkat_toml(broken) == ""
    both = tmp_path / "both.toml"
    both.write_text(
        '[antics]\nshare_token = "abc"\ndashboard_url = "https://dash.example/d"\n',
        encoding="utf-8",
    )
    assert antics_share_url_from_meerkat_toml(both) == "https://dash.example/d"
    token = tmp_path / "token.toml"
    token.write_text('[antics]\nshare_token = "a/b"\ndashboard_url = "  "\n', encoding="utf-8")
    assert antics_share_url_from_meerkat_toml(token) == "https://antics.turtletech.us/share/a%2Fb"
    empty = tmp_path / "empty.toml"
    empty.write_text('[antics]\nshare_token = "  "\n', encoding="utf-8")
    assert antics_share_url_from_meerkat_toml(empty) == ""


def test_page_context_defaults_leave_existing_scripts(tmp_path: Path) -> None:
    app = _hook_app(tmp_path)
    assert app.config.meerkat_antics_enable is False
    assert app.config.meerkat_snapper_enable is False
    preexisting = (
        '<meta name="viewport" content="width=device-width" />\n'
        '<script defer src="https://antics-api.turtletech.us/antics.js" data-token="keep-me"></script>\n'
        '<script defer src="https://snapper.turtletech.us/sembr.js"></script>\n'
    )
    ctx = _render_page(
        app,
        {"title": "Guide", "metatags": preexisting, "meta": {}},
    )
    tags = ctx["metatags"]
    assert tags.count("antics.js") == 1
    assert 'data-token="keep-me"' in tags
    assert "data-errors" not in tags
    assert "Outbound Link" not in tags
    assert tags.count("sembr.js") == 1
    assert ctx["meerkat_antics_share_url"] == ""
    assert ctx["pageurl"] == "https://demo.example/guide.html"
    _render_page(app, ctx)
    assert ctx["metatags"] == tags

    app.config.meerkat_antics_token = "   "
    _render_page(app, ctx)
    assert ctx["metatags"].count("antics.js") == 1
    assert 'data-token="keep-me"' in ctx["metatags"]
    assert "Outbound Link" not in ctx["metatags"]


def test_page_context_injects_antics_and_snapper_once(tmp_path: Path) -> None:
    app = _hook_app(
        tmp_path,
        _TOML + '\n[antics]\nshare_token = "tok/1"\ndashboard_url = "https://antics.turtletech.us/share/custom"\n',
    )
    app.builder.name = "dirhtml"
    app.config.meerkat_antics_enable = False
    app.config.meerkat_antics_token = "beacon"
    app.config.meerkat_antics_host = "https://example.test/"
    app.config.meerkat_snapper_enable = True
    app.config.meerkat_snapper_default = "OFF"
    app.config.meerkat_snapper_engine = "WASM"
    ctx = _render_page(app)
    tags = ctx["metatags"]
    assert tags.count("antics.js") == 1
    assert 'src="https://example.test/antics.js"' in tags
    assert 'data-token="beacon"' in tags
    assert 'data-errors="true"' in tags
    assert tags.count("Outbound Link") == 1
    assert tags.count("sembr.js") == 1
    assert 'data-sembr-default="off"' in tags
    assert 'data-sembr-engine="wasm"' in tags
    assert tags.count('rel="canonical"') == 1
    assert ctx["meerkat_antics_share_url"] == "https://antics.turtletech.us/share/custom"
    _render_page(app, ctx)
    assert ctx["metatags"].count("antics.js") == 1
    assert ctx["metatags"].count("sembr.js") == 1
    assert ctx["metatags"].count("Outbound Link") == 1
    assert ctx["metatags"].count('rel="canonical"') == 1
    assert ctx["metatags"] == tags


def test_enable_flag_without_token_skips_optional_antics_attrs(tmp_path: Path) -> None:
    app = _hook_app(tmp_path, _TOML + '\n[antics]\nshare_token = "plain"\n')
    app.config.meerkat_antics_enable = True
    app.config.meerkat_antics_errors = False
    app.config.meerkat_antics_outbound = False
    ctx = _render_page(app)
    tags = ctx["metatags"]
    assert "antics.js" in tags
    assert "data-token" not in tags
    assert "data-errors" not in tags
    assert "Outbound Link" not in tags
    assert "sembr.js" not in tags
    assert ctx["meerkat_antics_share_url"] == "https://antics.turtletech.us/share/plain"


def test_non_html_builder_skips_injection(tmp_path: Path) -> None:
    app = _hook_app(tmp_path, _TOML + '\n[antics]\nshare_token = "plain"\n')
    app.builder.name = "epub"
    app.config.meerkat_antics_enable = True
    app.config.meerkat_snapper_enable = True
    raw = '<meta name="viewport" content="width=device-width" />\n'
    ctx = {"title": "Guide", "metatags": raw, "meta": {}}
    result = _callback(app, "html-page-context")(
        app,
        "guide",
        "page.html",
        ctx,
        _Paragraphs(["This epub page should not receive HTML head tags."]),
    )
    assert result is None
    assert ctx["metatags"] == raw
    assert "pageurl" not in ctx
    assert "meerkat_antics_share_url" not in ctx


def test_sphinx_build_injects_antics_and_snapper(tmp_path: Path) -> None:
    pytest.importorskip("sphinx")
    from sphinx.testing.util import SphinxTestApp

    src_root = _REPO / "src"
    if str(src_root) not in sys.path:
        sys.path.insert(0, str(src_root))

    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "CITATION.cff").write_text(_CFF, encoding="utf-8")
    (repo / "meerkat.toml").write_text(
        _TOML + '\n[antics]\nshare_token = "sharetok"\n',
        encoding="utf-8",
    )
    docs = repo / "docs"
    docs.mkdir()
    (docs / "conf.py").write_text(
        f"""
project = "DemoKit"
html_baseurl = "https://demo.example/"
extensions = ["meerkat.sphinx_discoverability"]
meerkat_repo_root = {str(repo)!r}
meerkat_antics_token = "abc123"
meerkat_snapper_enable = True
meerkat_snapper_default = "off"
meerkat_snapper_engine = "wasm"
""",
        encoding="utf-8",
    )
    (docs / "index.rst").write_text(
        "DemoKit\n=======\n\nThe index page introduces the demo kit and its citation tools.\n",
        encoding="utf-8",
    )
    app = SphinxTestApp(srcdir=docs, freshenv=True)
    try:
        assert app.config.meerkat_antics_enable is False
        assert app.config.meerkat_antics_token == "abc123"
        app.build()
        warnings = app.warning.getvalue()
        assert "ERROR" not in warnings
        index = (Path(app.outdir) / "index.html").read_text(encoding="utf-8")
        assert index.count("antics.js") == 1
        assert 'data-token="abc123"' in index
        assert 'data-errors="true"' in index
        assert "Outbound Link" in index
        assert index.count("sembr.js") == 1
        assert 'data-sembr-default="off"' in index
        assert 'data-sembr-engine="wasm"' in index
    finally:
        app.cleanup()


def _canonicals(page: str) -> set[str]:
    import re

    return set(re.findall(r'rel="canonical" href="([^"]+)"', page))


def _meta_description(page: str) -> str:
    import re

    match = re.search(r'<meta name="description" content="([^"]*)"', page)
    assert match is not None
    return match.group(1)


def test_a_theme_that_leaves_the_head_tags_out_gets_them_once() -> None:
    script = '<script type="application/ld+json">{"@graph":[]}</script>'
    tags = (
        '<meta name="description" content="Ours" />\n'
        '<link rel="canonical" href="https://demo.example/a.html" />\n'
        f'<meta property="og:title" content="Ours" />\n{script}\n'
    )
    theme = (
        '<html><head><title>A</title><link rel="canonical" href="https://demo.example/a.html" />'
        '<meta property="og:title" content="Theirs"/><meta name="twitter:creator" content="@a"/>'
        '<meta property="og:image" content="https://demo.example/logo.png"/></head>'
        '<body><p>&lt;/head> <meta property="og:title" content="in the text"/></p></body></html>'
    )

    class Templates:
        printed = ""

        def render(self, _template: str, _context: dict[str, Any]) -> str:
            return theme.replace("</title>", f"</title>{self.printed}")

    app = SimpleNamespace(builder=SimpleNamespace(templates=Templates()))
    discoverability._on_builder_inited(app)
    render = app.builder.templates.render

    page = render("page.html", {"meerkat_head_tags": tags})
    head, body = page.split("</head>", 1)
    assert head.endswith(tags)
    assert head.count('rel="canonical"') == head.count("og:title") == 1
    assert "@a" in head and "logo.png" in head and "Theirs" not in head
    assert body == theme.split("</head>", 1)[1]

    # Search and index pages of other builders have no tags of ours.
    assert render("page.html", {}) == theme
    app.builder.templates.printed = Templates.printed = tags
    assert render("page.html", {"meerkat_head_tags": tags}).count(script) == 1


@pytest.mark.parametrize("theme", ["shibuya", "alabaster"])
def test_the_documentation_site_has_its_head_tags_and_a_dated_sitemap(
    tmp_path: Path, theme: str
) -> None:
    pytest.importorskip("sphinx")
    pytest.importorskip("sphinx_sitemap")
    pytest.importorskip(theme)
    source = tmp_path / "docs"
    source.mkdir()
    (source / "conf.py").write_text(
        f"""project = "Demo Kit"
html_theme = {theme!r}
extensions = ["meerkat.sphinx_discoverability", "sphinx_sitemap"]
html_baseurl = "https://demo.example/docs/"
meerkat_repo_root = {str(tmp_path)!r}
""",
        encoding="utf-8",
    )
    text = "The first paragraph of this page says what the page is about."
    for name, more in (("index", "\n.. toctree::\n\n   guide\n"), ("guide", "")):
        (source / f"{name}.rst").write_text(f"Title\n=====\n\n{text}\n{more}", encoding="utf-8")
    git = ["git", "-c", "user.name=A", "-c", "user.email=a@example.org", "-C", str(tmp_path)]
    subprocess.run([*git, "init", "-q"], check=True)
    subprocess.run([*git, "add", "docs"], check=True)
    subprocess.run([*git, "commit", "-q", "-m", "docs"], check=True)

    out = tmp_path / "html"
    build = [sys.executable, "-m", "sphinx", "-q", "-j", "2", "-b", "html", str(source), str(out)]
    env = os.environ | {"PYTHONPATH": str(_REPO / "src")}
    subprocess.run(build, check=True, env=env)

    for name in ("index", "guide", "genindex"):
        head = (out / f"{name}.html").read_text(encoding="utf-8").split("</head>")[0]
        for tag in ('rel="canonical"', "og:title", "og:url", "twitter:card", "ld+json"):
            assert head.count(tag) == 1, (name, tag)
        assert head.count('name="description"') == (name != "genindex"), name
    sitemap = (out / "sitemap.xml").read_text(encoding="utf-8")
    assert "<loc>https://demo.example/docs/</loc>" in sitemap
    assert "index.html" not in sitemap
    assert sitemap.count("<lastmod>") == 2


@pytest.mark.parametrize(
    ("conf", "found", "warnings"),
    [
        ('extensions.append("sphinx_sitemap")\nsitemap_locales = ["en", "is"]\n', 'hreflang="is"', 0),
        ('html_extra_path = ["extra"]\n', "<urlset><url>", 1),
    ],
    ids=["other-languages", "broken"],
)
def test_a_build_goes_on_and_keeps_what_the_sitemap_says(
    tmp_path: Path, conf: str, found: str, warnings: int
) -> None:
    pytest.importorskip("sphinx")
    pytest.importorskip("sphinx_sitemap")
    source, out = tmp_path / "docs", tmp_path / "html"
    (source / "extra").mkdir(parents=True)
    (source / "extra/sitemap.xml").write_text("<urlset><url>", encoding="utf-8")
    (source / "index.rst").write_text("Title\n=====\n\nWhat it is about.\n", encoding="utf-8")
    (source / "conf.py").write_text(
        f"""project = "Demo Kit"
extensions = ["meerkat.sphinx_discoverability"]
html_baseurl = "https://demo.example/docs/"
meerkat_repo_root = {str(_REPO)!r}
{conf}""",
        encoding="utf-8",
    )
    build = subprocess.run(
        [sys.executable, "-m", "sphinx", "-q", "-b", "html", str(source), str(out)],
        check=True,
        capture_output=True,
        text=True,
        env=os.environ | {"PYTHONPATH": str(_REPO / "src")},
    )
    sitemap = (out / "sitemap.xml").read_text(encoding="utf-8")
    assert found in sitemap
    assert sitemap.count("<lastmod>") == 1 - warnings
    assert build.stderr.count("sitemap.xml is left unchanged") == warnings, build.stderr


def test_the_sitemap_of_the_website_lists_every_documentation_page() -> None:
    listed = (_REPO / "site-svelte/static/sitemap.xml").read_text(encoding="utf-8")
    docs = "https://meerkat.turtletech.us/docs/"
    for page in (_REPO / "docs/source").glob("*.*"):
        if page.suffix in {".rst", ".md"}:
            address = docs if page.stem == "index" else f"{docs}{page.stem}.html"
            assert f"<loc>{address}</loc>" in listed, page.name


def test_dirhtml_canonical_og_breadcrumbs_and_sitemap(
    tmp_path: Path, stamped: str
) -> None:
    base = "https://demo.example/docs"
    assert canonical_url(base, "index", dirhtml=True) == "https://demo.example/docs/"
    assert canonical_url(base + "/", "", dirhtml=True) == "https://demo.example/docs/"
    assert canonical_url(base, "guide", dirhtml=True) == "https://demo.example/docs/guide/"
    assert canonical_url(base, "guide.html", dirhtml=True) == "https://demo.example/docs/guide/"
    assert canonical_url(base, "guide/index", dirhtml=True) == "https://demo.example/docs/guide/"
    assert (
        canonical_url(base, "guide/install", clean_urls=True, dirhtml=True)
        == "https://demo.example/docs/guide/install/"
    )

    app = _hook_app(tmp_path)
    app.builder.name = "dirhtml"
    ctx = _render_page(app, pagename="guide/install")
    tags = ctx["metatags"]
    assert ctx["pageurl"] == "https://demo.example/guide/install/"
    assert '<link rel="canonical" href="https://demo.example/guide/install/" />' in tags
    assert '<meta property="og:url" content="https://demo.example/guide/install/" />' in tags

    jsonld_match = discoverability._JSONLD_SCRIPT.search(tags)
    assert jsonld_match is not None
    raw_jsonld = jsonld_match.group().split(">", 1)[1].rsplit("<", 1)[0]
    nodes = _by_type(raw_jsonld)
    assert nodes["WebPage"]["url"] == "https://demo.example/guide/install/"
    crumbs = nodes["BreadcrumbList"]["itemListElement"]
    assert [item["item"] for item in crumbs] == [
        "https://demo.example/",
        "https://demo.example/guide/",
        "https://demo.example/guide/install/",
    ]

    sitemap = Path(app.outdir) / "sitemap.xml"
    sitemap.write_text(
        """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://demo.example/index.html</loc></url>
  <url><loc>https://demo.example/guide.html</loc></url>
  <url><loc>https://demo.example/guide/index.html</loc></url>
  <url><loc>https://demo.example/guide/install.html</loc></url>
</urlset>
""",
        encoding="utf-8",
    )
    _callback(app, "build-finished")(app, None)
    locs = _sitemap_locs(sitemap)
    assert set(locs) == {
        "https://demo.example/",
        "https://demo.example/guide/",
        "https://demo.example/guide/install/",
    }
    assert all(val == _STAMP for val in locs.values())
    assert stamped in sitemap.read_text(encoding="utf-8")


def test_sitemap_preserves_query_and_foreign_urls(tmp_path: Path, stamped: str) -> None:
    del stamped
    sitemap = tmp_path / "sitemap.xml"
    original = """<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://demo.example/docs/index.html</loc></url>
  <url><loc>https://demo.example/docs/guide.html?lang=is&amp;v=2</loc></url>
  <url><loc>https://demo.example/docs/guide.html?</loc></url>
  <url><loc>https://demo.example/docs/guide.html#section</loc></url>
  <url><loc>https://other.example/guide.html</loc></url>
  <url><loc>http://demo.example/docs/guide.html</loc></url>
  <url><loc>https://demo.example/other/guide.html</loc></url>
  <url><loc>https://demo.example.evil/docs/guide.html</loc></url>
</urlset>
"""
    sitemap.write_text(original, encoding="utf-8")
    stamp_sitemap_lastmod(
        sitemap,
        tmp_path,
        baseurl="https://demo.example/docs/",
        clean_urls=False,
    )
    locs = _sitemap_locs(sitemap)
    assert locs["https://demo.example/docs/"] == _STAMP
    assert locs["https://demo.example/docs/guide.html?lang=is&v=2"] is None
    assert locs["https://demo.example/docs/guide.html?"] is None
    assert locs["https://demo.example/docs/guide.html#section"] is None
    assert locs["https://other.example/guide.html"] is None
    assert locs["http://demo.example/docs/guide.html"] is None
    assert locs["https://demo.example/other/guide.html"] is None
    assert locs["https://demo.example.evil/docs/guide.html"] is None
    assert "https://demo.example/docs/guide.html" not in locs


def test_color_scheme_emitted_deduped_and_configurable(tmp_path: Path) -> None:
    app = _hook_app(tmp_path)
    ctx = _render_page(
        app,
        {
            "title": "Guide",
            "metatags": '<meta name="color-scheme" content="light" />\n',
            "meta": {},
        },
    )
    assert ctx["metatags"].count('name="color-scheme"') == 1
    assert '<meta name="color-scheme" content="light dark" />' in ctx["metatags"]

    app.config.meerkat_color_scheme = ""
    ctx2 = _render_page(app, {"title": "Guide", "metatags": "", "meta": {}})
    assert 'name="color-scheme"' not in ctx2["metatags"]


def test_agent_skills_v020_index_and_sha256(tmp_path: Path) -> None:
    assert skill_slug("Demo Kit: v2!") == "demo-kit-v2"
    assert skill_slug("___") == "documentation"

    md = agent_skill_markdown(
        name="Demo_Kit",
        title="DemoKit Docs",
        description="Zero-telemetry citation and adoption tooling.",
        baseurl="https://demo.example",
        repository="https://github.com/example/demokit",
        pages=[("Install", "https://demo.example/install.html", "How to install.")],
        doi="10.5281/zenodo.99",
    )
    assert "name: demo-kit\n" in md
    assert "https://demo.example/llms.txt" in md
    assert "https://doi.org/10.5281/zenodo.99" in md
    assert "- [Install](https://demo.example/install.html): How to install." in md

    raw_index, files = agent_skills_index(
        [{"name": "Demo_Kit", "description": "Use DemoKit docs.", "body": md}],
        baseurl="https://demo.example/",
    )
    parsed = json.loads(raw_index)
    assert parsed["$schema"] == AGENT_SKILLS_SCHEMA
    assert len(parsed["skills"]) == 1
    skill = parsed["skills"][0]
    assert skill["name"] == "demo-kit"
    assert skill["type"] == "skill-md"
    assert skill["url"] == "https://demo.example/.well-known/agent-skills/demo-kit/SKILL.md"
    expected_digest = f"sha256:{hashlib.sha256(files['demo-kit/SKILL.md']).hexdigest()}"
    assert skill["digest"] == expected_digest

    app = _hook_app(tmp_path)
    app.config.meerkat_security_sign = "off"
    _callback(app, "build-finished")(app, None)
    idx_path = Path(app.outdir) / ".well-known/agent-skills/index.json"
    assert idx_path.is_file()
    written = json.loads(idx_path.read_text(encoding="utf-8"))
    entry = written["skills"][0]
    skill_file = Path(app.outdir) / ".well-known/agent-skills" / entry["name"] / "SKILL.md"
    assert skill_file.is_file()
    actual = f"sha256:{hashlib.sha256(skill_file.read_bytes()).hexdigest()}"
    assert entry["digest"] == actual


def test_security_txt_rfc9116_and_pgp_signing_modes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    plain = security_txt_content(
        baseurl="https://demo.example",
        contact="mailto:security@demo.example",
        policy="https://demo.example/security/",
    )
    assert "Contact: mailto:security@demo.example" in plain
    assert f"Encryption: openpgp4fpr:{DEFAULT_PGP_FINGERPRINT}" in plain
    assert "Canonical: https://demo.example/.well-known/security.txt" in plain
    assert "Policy: https://demo.example/security/" in plain

    signed_blob = (
        "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n\n"
        + plain
        + "\n-----BEGIN PGP SIGNATURE-----\nFAKE\n-----END PGP SIGNATURE-----\n"
    )

    def _fake_gpg_ok(cmd, **kwargs):
        assert "--clearsign" in cmd and "--pinentry-mode" in cmd
        return SimpleNamespace(returncode=0, stdout=signed_blob, stderr="")

    monkeypatch.setattr(discoverability.subprocess, "run", _fake_gpg_ok)
    assert clearsign_security_txt(plain) == signed_blob

    app = _hook_app(tmp_path)
    app.config.meerkat_security_sign = "require"
    _callback(app, "build-finished")(app, None)
    sec_path = Path(app.outdir) / ".well-known/security.txt"
    assert "-----BEGIN PGP SIGNED MESSAGE-----" in sec_path.read_text(encoding="utf-8")

    monkeypatch.setattr(
        discoverability.subprocess,
        "run",
        lambda *_a, **_kw: SimpleNamespace(returncode=2, stdout="", stderr="no key"),
    )
    assert clearsign_security_txt(plain) is None
    with pytest.raises(RuntimeError, match="clearsign"):
        _callback(app, "build-finished")(app, None)

    app.config.meerkat_security_sign = "auto"
    _callback(app, "build-finished")(app, None)
    fallback = sec_path.read_text(encoding="utf-8")
    assert "Contact: mailto:security@turtletech.us" in fallback
    assert "-----BEGIN PGP SIGNED MESSAGE-----" not in fallback

    preset = tmp_path / "proj/.well-known/security.txt"
    preset.parent.mkdir(parents=True, exist_ok=True)
    preset.write_text(signed_blob, encoding="utf-8")
    _callback(app, "build-finished")(app, None)
    assert sec_path.read_text(encoding="utf-8") == signed_blob


def test_cf_pages_artifacts_opt_in_and_scoped(tmp_path: Path) -> None:
    headers = cf_headers_content()
    assert "Strict-Transport-Security: max-age=31536000; includeSubDomains" in headers
    assert "Content-Type: text/markdown; charset=utf-8" in headers
    assert "Cross-Origin-Opener-Policy: same-origin" in headers
    assert "No-Vary-Search:" in headers
    assert "Content-Signal:" in headers
    policy = re.search(r"Content-Security-Policy: (.*)", headers)
    assert policy is not None
    rules = dict(rule.split(None, 1) for rule in policy[1].split("; ") if " " in rule)
    for kind in ("script-src", "connect-src"):  # the script of the reading switch and its formatter
        assert "https://snapper.turtletech.us" in rules[kind].split()
        assert "https://app.snapper.turtletech.us" in rules[kind].split()
    for kind in ("script-src", "font-src", "connect-src"):  # MathJax, its fonts and its tables
        assert "https://cdn.jsdelivr.net" in rules[kind].split()
    assert rules["worker-src"].split() == ["'self'", "blob:"]  # its worker for screen readers
    without_formulas = cf_headers_content(allow_mathjax_cdn=False)
    assert "cdn.jsdelivr.net" not in without_formulas
    assert "blob:" not in without_formulas

    routes = json.loads(cf_routes_json_content())
    assert routes == {
        "version": 1,
        "include": ["/", "/index.html", "/.well-known/*"],
        "exclude": ["/.well-known/security.txt", "/.well-known/agent-skills/*"],
    }
    with pytest.raises(ValueError, match="at least one include rule"):
        cf_routes_json_content(include=[])
    with pytest.raises(ValueError, match="limit is 100"):
        cf_routes_json_content(include=[f"/p{i}" for i in range(101)], exclude=[])

    mw = cf_middleware_js_content()
    assert "prefersMarkdown" in mw
    assert "assetResp.status === 304" in mw
    assert "x-markdown-tokens" in mw
    assert "'Cache-Control': 'no-store'" in mw

    app = _hook_app(tmp_path)
    app.config.meerkat_security_sign = "off"
    _callback(app, "build-finished")(app, None)
    assert not (Path(app.outdir) / "_headers").exists()
    assert not (Path(app.outdir) / "_routes.json").exists()

    app.config.meerkat_write_cf_pages = True
    fn_dir = tmp_path / "custom-fn"
    app.config.meerkat_cf_functions_dir = str(fn_dir)
    static_dir = Path(app.outdir) / "_static"
    static_dir.mkdir(parents=True, exist_ok=True)
    app_js = b"console.log('meerkat');\n"
    (static_dir / "app.js").write_bytes(app_js)
    (static_dir / "mystnb.11b39860a7a0cbfd.css").write_text("body{}\n", encoding="utf-8")
    inline_code = "window.__theme='dark';"
    (Path(app.outdir) / "index.html").write_text(
        f"<!doctype html><html><head><script>{inline_code}</script>"
        '<script type="application/ld+json">{"@type":"WebPage"}</script>'
        '<script src="_static/app.js?v=123"></script>'
        '<script defer src="https://antics-api.turtletech.us/antics.js"></script>'
        "</head><body></body></html>",
        encoding="utf-8",
    )
    _callback(app, "build-finished")(app, None)
    assert (Path(app.outdir) / "_headers").is_file()
    assert (Path(app.outdir) / "_routes.json").is_file()
    assert (fn_dir / "_middleware.js").is_file()
    rendered_html = (Path(app.outdir) / "index.html").read_text(encoding="utf-8")
    expected_sri = "sha384-" + base64.b64encode(hashlib.sha384(app_js).digest()).decode("ascii")
    assert f'<script src="_static/app.js?v=123" integrity="{expected_sri}"></script>' in rendered_html
    assert '<script defer src="https://antics-api.turtletech.us/antics.js"></script>' in rendered_html
    rendered_headers = (Path(app.outdir) / "_headers").read_text(encoding="utf-8")
    expected_hash = "'sha256-" + base64.b64encode(hashlib.sha256(inline_code.encode("utf-8")).digest()).decode("ascii") + "'"
    csp_line = re.search(r"Content-Security-Policy: (.*)", rendered_headers)
    assert csp_line is not None
    script_src_rule = dict(rule.split(None, 1) for rule in csp_line[1].split("; ") if " " in rule)["script-src"]
    assert expected_hash in script_src_rule.split()
    assert "'unsafe-inline'" not in script_src_rule.split()
    assert "/_static/mystnb.11b39860a7a0cbfd.css\n  ! Cache-Control\n  Cache-Control: public, max-age=31536000, immutable" in rendered_headers


def test_image_dimensions_and_html_injection(tmp_path: Path) -> None:
    outdir = tmp_path / "out"
    images = outdir / "_images"
    images.mkdir(parents=True)

    # PNG (1200x630)
    png = images / "card.png"
    png.write_bytes(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + struct.pack(">II", 1200, 630))
    assert image_dimensions(png) == (1200, 630)

    # GIF (320x240)
    gif = images / "anim.gif"
    gif.write_bytes(b"GIF89a" + struct.pack("<HH", 320, 240))
    assert image_dimensions(gif) == (320, 240)

    # JPEG SOF0 (640x480)
    jpg = images / "photo.jpg"
    sof0 = b"\xff\xc0" + struct.pack(">HBHH", 11, 8, 480, 640) + b"\x01\x01\x11\x00"
    jpg.write_bytes(b"\xff\xd8" + sof0 + b"\xff\xd9")
    assert image_dimensions(jpg) == (640, 480)

    # WebP VP8X (800x600)
    webp = images / "hero.webp"
    vp8x = b"RIFF\x20\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00"
    vp8x += (800 - 1).to_bytes(3, "little") + (600 - 1).to_bytes(3, "little")
    webp.write_bytes(vp8x)
    assert image_dimensions(webp) == (800, 600)

    # SVG viewBox (400x200) and empty SVG
    svg = images / "diagram.svg"
    svg.write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200"></svg>', encoding="utf-8")
    assert image_dimensions(svg) == (400, 200)
    empty_svg = images / "empty.svg"
    empty_svg.write_text("<svg/>", encoding="utf-8")
    assert image_dimensions(empty_svg) == ()

    # Outside file must be ignored (path traversal protection)
    outside = tmp_path / "secret.png"
    outside.write_bytes(png.read_bytes())

    html_in = (
        '<img alt="card" src="_images/card.png" />'
        '<img alt="sized" src="_images/card.png" width="10" height="5" />'
        '<img alt="remote" src="https://example.org/x.png">'
        '<img alt="escape" src="../secret.png" />'
        '<img alt="diag" src="_images/diagram.svg">'
    )
    html_out = inject_image_dimensions(html_in, outdir, outdir)
    assert '<img alt="card" src="_images/card.png" width="1200" height="630" />' in html_out
    assert '<img alt="sized" src="_images/card.png" width="10" height="5" />' in html_out
    assert '<img alt="remote" src="https://example.org/x.png">' in html_out
    assert '<img alt="escape" src="../secret.png" />' in html_out
    assert '<img alt="diag" src="_images/diagram.svg" width="400" height="200">' in html_out


def test_a_given_size_brings_the_other_one_in_proportion(tmp_path: Path) -> None:
    static = tmp_path / "_static"
    static.mkdir()
    (static / "logo.png").write_bytes(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + struct.pack(">II", 512, 512))
    (static / "wide.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 288 56"></svg>', encoding="utf-8"
    )

    def sized(tag: str) -> str:
        return inject_image_dimensions(tag, tmp_path, tmp_path)

    assert sized('<img class="light-logo" src="_static/logo.png" alt="kit" height="28" />') == (
        '<img class="light-logo" src="_static/logo.png" alt="kit" height="28" width="28" />'
    )
    assert sized('<img src="_static/wide.svg" height="28">') == (
        '<img src="_static/wide.svg" height="28" width="144">'
    )
    assert sized('<img src="_static/wide.svg" width="144px">') == (
        '<img src="_static/wide.svg" width="144px" height="28">'
    )
    # A share of the column says nothing about pixels, so the tag stays as it is.
    for share in ('<img src="_static/logo.png" width="50%">', '<img src="_static/logo.png" height="auto">'):
        assert sized(share) == share


