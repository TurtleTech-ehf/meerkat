"""Zero-dependency Sphinx extension for canonical URLs, social meta, and JSON-LD.

Enable it with ``extensions = ["meerkat.sphinx_discoverability"]``.
The extension writes ``<meta>``, canonical, Open Graph, Twitter, and
Schema.org tags through Sphinx's ``metatags`` context. A page of a theme
that does not print them gets them at the end of its head. On ``build-finished`` it writes ``robots.txt`` and stamps
``sitemap.xml`` ``<lastmod>`` values from git.

Antics and Snapper snippets stay out of ``metatags`` unless configured.
Canonical URLs and sitemap ``<loc>`` values share :func:`canonical_url`.
"""

from __future__ import annotations

import functools
import hashlib
import html
import json
import os
import re
import struct
import subprocess
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Mapping, Sequence
from urllib.parse import quote, unquote, urlsplit, urlunsplit
from xml.parsers import expat

from meerkat.cf_pages import (
    DEFAULT_CONTENT_SIGNAL,
    cf_headers_content,
    cf_middleware_js_content,
    cf_routes_json_content,
    harden_headers_csp,
    harden_html_scripts,
    harden_site_output,
)
from meerkat.files import atomic_write_bytes

__all__ = [
    "AGENT_SKILLS_SCHEMA",
    "DEFAULT_CONTENT_SIGNAL",
    "DEFAULT_PGP_FINGERPRINT",
    "UNIFIED_AUTHOR_ID",
    "agent_skill_markdown",
    "agent_skills_index",
    "antics_head_tags",
    "antics_share_url_from_meerkat_toml",
    "build_jsonld_graph",
    "canonical_url",
    "cf_headers_content",
    "cf_middleware_js_content",
    "cf_routes_json_content",
    "clearsign_security_txt",
    "clip_description",
    "ecosystem_nav_links",
    "extract_page_description",
    "harden_headers_csp",
    "harden_html_scripts",
    "harden_site_output",
    "image_dimensions",
    "inject_image_dimensions",
    "parse_citation_cff",
    "registry_same_as_from_meerkat_toml",
    "robots_txt_content",
    "security_txt_content",
    "setup",
    "skill_slug",
    "snapper_head_tags",
    "stamp_sitemap_lastmod",
]

AGENT_SKILLS_SCHEMA = "https://schemas.agentskills.io/discovery/0.2.0/schema.json"
DEFAULT_PGP_FINGERPRINT = "74B1F67D8E43A94A755407689CCCE36402CB49A6"
_DEFAULT_SECURITY_CONTACT = "mailto:security@turtletech.us"
_DEFAULT_SECURITY_EXPIRES = "2027-12-31T23:59:59Z"
_DEFAULT_COLOR_SCHEME = "light dark"
UNIFIED_AUTHOR_ID = "https://research.rgoswami.me/#person"
_UNIFIED_AUTHOR_URL = "https://research.rgoswami.me/"
_UNIFIED_ORCID = "https://orcid.org/0000-0002-2393-8056"
_UNIFIED_SAME_AS = (
    "https://rgoswami.me/",
    _UNIFIED_AUTHOR_URL,
    _UNIFIED_ORCID,
    "https://github.com/HaoZeke",
    "https://scholar.google.com/citations?user=36gIdJMAAAAJ",
    "https://bsky.app/profile/rgoswami.me",
)

_SITEMAP_SCHEME_DEFAULT = "{link}"
_SITEMAP_EXCLUDES_DEFAULT = ("search.html", "genindex.html", "404.html")
_STOCK_SITEMAP_SCHEME = "{lang}{version}{link}"

_SENTENCE_BREAK = re.compile(r"[.!?](?=\s|$)")
_HTML_TAG = re.compile(r"<[^>]+>")
# The name of an XML start tag, and the whole tag: a ">" in quotes belongs to an attribute.
_XML_START_TAG = re.compile(rb"""<([^\s/>]+)(?:[^"'>]|"[^"]*"|'[^']*')*>""")
_META_TAG = re.compile(r"<meta\b([^>]*)/?>", re.IGNORECASE)
_ATTR = re.compile(r"""([:\w-]+)\s*=\s*["']([^"']*)["']""")
_OWNED_HEAD = re.compile(
    r"<(?:meta|link)\b[^>]*(?:"
    r"""name=["'](?:description|color-scheme|twitter:(?:card|title|description|image|image:alt))["']|"""
    r"""property=["']og:[^"']+["']|"""
    r"""rel=["']canonical["']"""
    r")[^>]*/?>\s*",
    re.IGNORECASE,
)
_SKILL_NAME_RE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
_IMG_TAG = re.compile(r"<img\b([^>]*?)(/?)>", re.IGNORECASE)
_SVG_TAG = re.compile(r"<svg\b([^>]*)>", re.IGNORECASE)
_SVG_LENGTH = re.compile(r"^\s*([0-9]+(?:\.[0-9]+)?)(?:px)?\s*$", re.IGNORECASE)
_JPEG_SOF_MARKERS = frozenset(
    {0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF}
)
_JSONLD_SCRIPT = re.compile(
    r"""<script\b[^>]*type=["']application/ld\+json["'][^>]*>.*?</script>\s*""",
    re.IGNORECASE | re.DOTALL,
)
_ANTICS_TRACKER = re.compile(
    r"""<script\b(?=[^>]*\bsrc\s*=\s*["'][^"']*antics\.js)[^>]*>\s*</script>\s*""",
    re.IGNORECASE,
)
_ANTICS_OUTBOUND = re.compile(
    r"""<script\b[^>]*>[^<]*window\.antics\s*=\s*window\.antics[^<]*</script>\s*""",
    re.IGNORECASE,
)
_SNAPPER_TRACKER = re.compile(
    r"""<script\b(?=[^>]*\bsrc\s*=\s*["'][^"']*sembr\.js)[^>]*>\s*</script>\s*""",
    re.IGNORECASE,
)
_ANTICS_HOST = "https://antics-api.turtletech.us"
_ANTICS_SHARE_ORIGIN = "https://antics.turtletech.us"
_SNAPPER_SRC = "https://snapper.turtletech.us/sembr.js"
_ANTICS_OUTBOUND_JS = (
    "window.antics=window.antics||{event:function(){}};"
    "document.addEventListener('click',function(e){var a=e.target.closest('a');"
    "if(a&&a.hostname&&a.hostname!==location.hostname)"
    "antics.event('Outbound Link',{url:a.href});});"
)
_ABBREV = {
    "al",
    "cf",
    "dr",
    "e.g",
    "eq",
    "etc",
    "fig",
    "i.e",
    "mr",
    "mrs",
    "ms",
    "prof",
    "st",
    "vs",
}
_SKIP_ANCESTORS = {
    "citation",
    "comment",
    "footnote",
    "legend",
    "raw",
    "system_message",
}
_ORG_MARKERS = ("ehf", "foundation", "inc", "institute", "lab", "llc", "ltd", "university")
_DOC_ROOTS = (
    "docs/orgmode",
    "doc/orgmode",
    "docs/source",
    "docs",
    "doc/source",
    "doc",
    "site/content",
    "content",
)
_DOC_EXTS = (".rst", ".md", ".org", ".txt")
_UTILITY_PAGES = {"404", "genindex", "search"}

_ECOSYSTEM: tuple[tuple[str, str, str], ...] = (
    (
        "Research Portal",
        "https://research.rgoswami.me/software/",
        "Research software catalog",
    ),
    (
        "SciMap",
        "https://scimap.rgoswami.me/",
        "Research software and its dependencies",
    ),
    (
        "eOn",
        "https://eondocs.org/",
        "Saddle searches on potential energy surfaces",
    ),
    (
        "GPRidge",
        "https://gpridge.rgoswami.me/",
        "Gaussian-process minimum-energy paths and saddles",
    ),
    (
        "rgpot",
        "https://rgpot.rgoswami.me/",
        "Universal RPC potential interface",
    ),
    (
        "rgconf",
        "https://rgconf.rgoswami.me/",
        "Cap'n Proto configuration schema, 8-layer resolver, and RFC 9162 provenance",
    ),
    (
        "rgdesc",
        "https://rgdesc.rgoswami.me/",
        "Differentiable atomistic structural descriptors and pullback geometry",
    ),
    (
        "rgmin",
        "https://rgmin.rgoswami.me/",
        "Local first-order minimization over eindir objectives",
    ),
    (
        "rgsaddle",
        "https://rgsaddle.rgoswami.me/",
        "Saddle-point band, minimum-mode, and IRC sessions over rgmin",
    ),
    (
        "cpmdc",
        "https://cpmdc.rgoswami.me/",
        "Stable C ABI and Cap'n Proto interface for embedding OpenCPMD",
    ),
    (
        "rgsafemath",
        "https://rgsafemath.rgoswami.me/",
        "Safe numeric helpers for scientific code",
    ),
    (
        "d-SEAMS",
        "https://docs.dseams.info/",
        "Molecular structure analysis",
    ),
    (
        "rgpycrumbs",
        "https://rgpycrumbs.rgoswami.me/",
        "Small Python helpers for scientific workflows",
    ),
    (
        "chemparseplot",
        "https://chemparseplot.rgoswami.me/",
        "Parse and plot computational chemistry output",
    ),
    (
        "anneal",
        "https://anneal.rgoswami.me/",
        "Simulated annealing utilities",
    ),
    (
        "rsx-rs",
        "https://rsx.rgoswami.me/",
        "Streaming RAD-seq sex determination toolkit",
    ),
)


def clip_description(text: str, limit: int = 155) -> str:
    """Collapse whitespace and clip to ``limit`` on a sentence or word boundary."""
    if limit < 1:
        return ""
    cleaned = _single_line(text)
    if len(cleaned) <= limit:
        return cleaned
    cut = _sentence_cut(cleaned, limit)
    if cut is not None:
        return cleaned[:cut].rstrip()
    window = cleaned[:limit]
    space = window.rfind(" ")
    if space > 0:
        word = window[:space].rstrip(" ,;:-")
        if word:
            return word
    return window.rstrip()


def extract_page_description(
    pagename: str,
    title: str,
    doctree: Any,
    fallback: str,
    existing_meta: str = "",
) -> str:
    """Page description from explicit meta, else the first real paragraph.

    A paragraph or meta value that only repeats ``fallback`` or ``title`` is
    boilerplate. When the page has other prose, that boilerplate is not returned.
    """
    fallback_c = clip_description(fallback or "")
    if pagename in _UTILITY_PAGES and not (existing_meta or "").strip():
        return fallback_c
    explicit_raw = _explicit_description(doctree, existing_meta)
    explicit = clip_description(explicit_raw) if explicit_raw else ""
    title_n = _norm(title)
    fallback_norms = {norm for norm in (_norm(fallback or ""), _norm(fallback_c)) if norm}
    if explicit and _norm(explicit) not in fallback_norms and _norm(explicit) != title_n:
        return explicit
    for paragraph in _paragraph_strings(doctree):
        if _is_boilerplate_paragraph(paragraph, title_n, fallback_norms):
            continue
        return clip_description(paragraph)
    if explicit:
        return explicit
    return fallback_c


def canonical_url(
    baseurl: str,
    pagename: str,
    clean_urls: bool = False,
    dirhtml: bool = False,
) -> str:
    """Absolute canonical URL for ``pagename``.

    ``index`` (and the empty pagename) is the site root with a trailing slash.
    For ``dirhtml`` builds, other pages are ``{base}{pagename}/`` (with a
    nested ``/index`` stripped). Otherwise pages are ``{base}{pagename}.html``,
    or ``{base}{pagename}`` when ``clean_urls`` is true. Sitemap ``<loc>``
    values use this same function.
    """
    base = _normalize_base(baseurl)
    page = pagename.strip().strip("/")
    if page.endswith(".html"):
        page = page[: -len(".html")]
    if dirhtml and page.endswith("/index"):
        page = page[: -len("/index")]
    if page in {"", "index"}:
        return base
    if dirhtml:
        return f"{base}{page}/"
    if clean_urls:
        return f"{base}{page}"
    return f"{base}{page}.html"


def parse_citation_cff(path: Path) -> dict[str, Any]:
    """Parse ``CITATION.cff``.

    Uses :func:`yaml.safe_load` when PyYAML is installed. Otherwise a stdlib
    parser reads the common fields (``title``, ``version``, ``doi``,
    ``license``, ``repository-code``, ``url``, ``authors``,
    ``preferred-citation``) and any other similarly shaped keys.
    """
    text = Path(path).read_text(encoding="utf-8")
    loaded = _yaml_safe_load(text)
    if loaded is not None:
        return loaded
    return _parse_cff_fallback(text)


def read_manifest(path: Path) -> dict[str, Any]:
    """The tables of a ``meerkat.toml``, or none when there is no such file."""
    path = Path(path)
    return tomllib.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def registry_same_as_from_meerkat_toml(path: Path) -> list[str]:
    """Canonical registry URLs named by a ``meerkat.toml`` file.

    Covers crates.io, PyPI, conda-forge, npm, CRAN, Zenodo DOIs, and the
    GitHub repository in ``[project].repo``.
    """
    raw = read_manifest(path)
    urls: list[str] = []

    registries = raw.get("registries")
    if isinstance(registries, dict):
        for name in _string_list(registries.get("crates")):
            _append_unique(urls, f"https://crates.io/crates/{name}")
        for name in _string_list(registries.get("pypi")):
            _append_unique(urls, f"https://pypi.org/project/{name}/")
        for name in _string_list(registries.get("conda_forge")):
            _append_unique(urls, f"https://anaconda.org/conda-forge/{name}")
        for name in _string_list(registries.get("npm")):
            _append_unique(urls, f"https://www.npmjs.com/package/{name}")
        for name in _string_list(registries.get("cran")):
            _append_unique(urls, f"https://cran.r-project.org/package={name}")

    scholarly = raw.get("scholarly")
    if isinstance(scholarly, dict):
        for item in scholarly.get("zenodo_records") or []:
            record = _zenodo_record(item)
            if record:
                _append_unique(urls, _zenodo_url(record))
        for item in scholarly.get("dois") or []:
            doi = _doi_of(item)
            if doi.startswith("10.5281/zenodo."):
                _append_unique(urls, f"https://doi.org/{doi}")

    project = raw.get("project")
    if isinstance(project, dict):
        github = _github_url(str(project.get("repo") or ""))
        if github:
            _append_unique(urls, github)
    return urls


def build_jsonld_graph(
    *,
    pagename: str,
    page_url: str,
    page_title: str,
    page_description: str,
    site_name: str,
    site_url: str,
    site_description: str = "",
    version: str = "",
    license_id: str = "",
    code_repository: str = "",
    programming_languages: Sequence[str] = (),
    author_name: str = "",
    author_id: str = "",
    authors: Sequence[Mapping[str, Any]] | None = None,
    same_as: Sequence[str] = (),
    citation: Mapping[str, Any] | None = None,
    in_language: str = "en",
    faq_pages: Mapping[str, Sequence[Mapping[str, Any]]] | None = None,
    clean_urls: bool = False,
    dirhtml: bool = False,
) -> str:
    """Schema.org ``@graph`` as compact JSON with ``<`` escaped for HTML."""
    site = _normalize_base(site_url) if site_url else ""
    page = page_url or (canonical_url(site, pagename, clean_urls, dirhtml=dirhtml) if site else "")
    software_description = site_description or page_description
    graph: list[dict[str, Any]] = []

    article = _scholarly_article(citation)
    software: dict[str, Any] = {
        "@type": "SoftwareSourceCode",
        "@id": _frag(site or page, "software"),
        "name": site_name,
        "version": version,
        "description": software_description,
        "url": site or page,
        "codeRepository": code_repository,
        "license": _license_url(license_id),
        "programmingLanguage": [str(lang) for lang in programming_languages if str(lang).strip()],
        "author": _author_nodes(author_name, author_id, authors),
        "sameAs": _unique([str(item) for item in same_as if str(item).strip()]),
    }
    if article and article.get("@id"):
        software["citation"] = {"@id": article["@id"]}
    graph.append(_compact(software))
    if article:
        graph.append(article)

    webpage: dict[str, Any] = {
        "@type": "WebPage",
        "@id": _frag(page, "webpage"),
        "name": page_title,
        "description": page_description,
        "url": page,
        "inLanguage": in_language or "en",
    }
    if site or site_name:
        webpage["isPartOf"] = _compact(
            {
                "@type": "WebSite",
                "@id": _frag(site or page, "website"),
                "name": site_name,
                "url": site or page,
            }
        )
    graph.append(_compact(webpage))

    crumbs = _breadcrumb(pagename, site, page, page_title, clean_urls, dirhtml=dirhtml)
    if crumbs:
        graph.append(crumbs)
    faq = _faq_page(pagename, page, faq_pages)
    if faq:
        graph.append(faq)

    payload = {"@context": "https://schema.org", "@graph": graph}
    raw = json.dumps(payload, ensure_ascii=True, separators=(",", ":"))
    return raw.replace("<", r"\u003c")


def ecosystem_nav_links(exclude: set[str] | None = None) -> dict[str, Any]:
    """Shibuya ``nav_links`` entry for the shared research software menu.

    ``exclude`` drops a site by title or by URL (trailing slashes ignored),
    so a project can omit itself.
    """
    skip = {item.strip().rstrip("/").lower() for item in (exclude or set()) if item.strip()}
    children: list[dict[str, str]] = []
    for title, url, summary in _ECOSYSTEM:
        if title.lower() in skip or url.rstrip("/").lower() in skip:
            continue
        children.append({"title": title, "url": url, "summary": summary})
    return {"title": "Ecosystem", "children": children}


def robots_txt_content(
    baseurl: str,
    content_signal: str = "search=yes, ai-input=yes, ai-train=yes",
) -> str:
    """``robots.txt`` body with a Content-Signal policy and a sitemap URL."""
    lines = [
        "User-agent: *",
        f"Content-Signal: {content_signal}",
        "Allow: /",
        "",
    ]
    base = _normalize_base(baseurl)
    if base:
        lines.append(f"Sitemap: {base}sitemap.xml")
    return "\n".join(lines) + "\n"


def antics_head_tags(
    *,
    host: str = _ANTICS_HOST,
    token: str = "",
    errors: bool = True,
    outbound: bool = True,
) -> str:
    """Antics tracker ``<script>`` tags for an HTML ``<head>``.

    ``data-token`` is omitted when ``token`` is blank. ``data-errors="true"``
    is omitted when ``errors`` is false. The outbound-click listener is the
    shared Antics snippet and is omitted when ``outbound`` is false.
    """
    src = _joined_script(host, "antics.js", _ANTICS_HOST)
    parts = ["<script defer", f'src="{_attr(src)}"']
    token_text = str(token or "").strip()
    if token_text:
        parts.append(f'data-token="{_attr(token_text)}"')
    if errors:
        parts.append('data-errors="true"')
    tags = [" ".join(parts) + "></script>"]
    if outbound:
        tags.append(f"<script>{_ANTICS_OUTBOUND_JS}</script>")
    return "\n".join(tags) + "\n"


def snapper_head_tags(
    *,
    src: str = _SNAPPER_SRC,
    default: str = "",
    engine: str = "",
) -> str:
    """Snapper semantic-line-break ``<script>`` tag.

    ``default`` accepts ``on`` or ``off``. ``engine`` accepts ``wasm`` or
    ``js``. Any other value is left off the tag.
    """
    href = str(src or "").strip() or _SNAPPER_SRC
    parts = ["<script defer", f'src="{_attr(href)}"']
    choice = str(default or "").strip().lower()
    if choice in {"on", "off"}:
        parts.append(f'data-sembr-default="{choice}"')
    kind = str(engine or "").strip().lower()
    if kind in {"wasm", "js"}:
        parts.append(f'data-sembr-engine="{kind}"')
    return " ".join(parts) + "></script>\n"


def antics_share_url_from_meerkat_toml(path: Path) -> str:
    """Public Antics URL named by a ``meerkat.toml`` ``[antics]`` table.

    Uses ``dashboard_url`` when it is set. Otherwise builds
    ``https://antics.turtletech.us/share/{share_token}`` when ``share_token``
    is set. A missing file, a missing table, or invalid TOML yields ``""``.
    """
    try:
        antics = read_manifest(path).get("antics")
    except (OSError, UnicodeError, tomllib.TOMLDecodeError):
        return ""
    if not isinstance(antics, dict):
        return ""
    dashboard = str(antics.get("dashboard_url") or "").strip()
    if dashboard:
        return dashboard
    token = str(antics.get("share_token") or "").strip()
    if not token:
        return ""
    return f"{_ANTICS_SHARE_ORIGIN}/share/{quote(token, safe='')}"


def stamp_sitemap_lastmod(
    sitemap_path: Path,
    repo_root: Path,
    *,
    baseurl: str = "",
    clean_urls: bool = False,
    dirhtml: bool = False,
) -> None:
    """Fill missing ``<lastmod>`` values from git and align ``<loc>``.

    ``<loc>`` is rewritten through :func:`canonical_url` when ``baseurl`` is
    set and the entry lies under ``baseurl`` with no query or fragment, so the
    sitemap matches the canonical tags without altering foreign or query URLs.
    An existing ``<lastmod>`` is left unchanged, and so is the rest of the
    file: other languages, images, comments, and the entries of a sitemap
    index. A file that is not XML or that has a document type is not changed at
    all, and a warning names it.
    """
    path = Path(sitemap_path)
    root = Path(repo_root)
    data = path.read_bytes()
    try:
        pages = _sitemap_pages(data)
    except (ValueError, expat.ExpatError) as exc:
        _warn(f"{path} is left unchanged: {exc}")
        return
    cache: dict[str, str | None] = {}
    edits: list[tuple[int, int, bytes]] = []
    for page in pages:
        loc, lastmod = page.loc, page.lastmod
        original = loc.text.strip() if loc else ""
        if loc is None or not original:
            continue
        pagename = _pagename_from_url(original, baseurl) if baseurl else ""
        if baseurl and pagename:
            address = canonical_url(baseurl, pagename, clean_urls, dirhtml=dirhtml)
            if address != original:
                edits.append(loc.filled(address))
        if lastmod is not None and lastmod.text.strip():
            continue
        if not pagename:
            pagename = _pagename_from_url(original, baseurl or _infer_base(original))
        if not pagename:
            continue
        if pagename not in cache:
            cache[pagename] = _git_lastmod(root, pagename)
        stamp = cache[pagename]
        if not stamp:
            continue
        if lastmod is not None:
            edits.append(lastmod.filled(stamp))
            continue
        tag = loc.tag.removesuffix(b"loc") + b"lastmod"
        element = b"%b<%b>%b</%b>" % (_indent_before(data, loc.start), tag, stamp.encode(), tag)
        edits.append((loc.end, loc.end, element))
    if not edits:
        return
    parts: list[bytes] = []
    done = 0
    for first, last, new in sorted(edits):
        parts += (data[done:first], new)
        done = last
    parts.append(data[done:])
    atomic_write_bytes(path, b"".join(parts))


def skill_slug(name: str) -> str:
    """Normalize a project name to a valid Agent Skills v0.2.0 slug."""
    cleaned = re.sub(r"[^a-z0-9]+", "-", str(name or "").lower()).strip("-")
    cleaned = re.sub(r"-{2,}", "-", cleaned)[:64].strip("-")
    return cleaned or "documentation"


def _yaml_scalar(value: str) -> str:
    text = _single_line(value)
    if not text:
        return '""'
    if any(ch in text for ch in (":", "#", '"', "'", "\n", "[", "]", "{", "}", "&", "*", "!", "|", ">", "%", "@", "`")):
        escaped = text.replace("\\", "\\\\").replace('"', '\\"')
        return f'"{escaped}"'
    return text


def agent_skill_markdown(
    *,
    name: str,
    title: str,
    description: str,
    baseurl: str,
    repository: str = "",
    pages: Sequence[tuple[str, str, str]] = (),
    doi: str = "",
) -> str:
    """Build an Agent Skills v0.2.0 ``SKILL.md`` document for a manual."""
    slug = skill_slug(name)
    base = _normalize_base(baseurl)
    heading = _single_line(title) or slug
    summary = clip_description(description or f"Documentation and usage reference for {heading}.", 240)
    lines = [
        "---",
        f"name: {slug}",
        f"description: {_yaml_scalar(summary)}",
        "---",
        "",
        f"# {heading}",
        "",
        summary,
        "",
        "## Canonical Endpoints",
        "",
    ]
    if base:
        lines.extend(
            [
                f"- Home: `{base}`",
                f"- Concise summary: `{base}llms.txt`",
                f"- Full reference: `{base}llms-full.txt`",
                f"- Sitemap: `{base}sitemap.xml`",
            ]
        )
    if repository.strip():
        lines.append(f"- Source repository: `{repository.strip()}`")
    if doi.strip():
        doi_clean = doi.strip().removeprefix("https://doi.org/")
        lines.append(f"- Citation DOI: `https://doi.org/{doi_clean}`")
    if pages:
        lines.extend(["", "## Key Pages", ""])
        for page_title, page_url, page_about in pages[:25]:
            entry = f"- [{page_title}]({page_url})"
            if page_about:
                entry += f": {page_about}"
            lines.append(entry)
    return "\n".join(lines).rstrip() + "\n"


def agent_skills_index(
    skills: Sequence[Mapping[str, Any]],
    *,
    baseurl: str = "",
) -> tuple[str, dict[str, bytes]]:
    """Build ``/.well-known/agent-skills/index.json`` and its ``SKILL.md`` bytes.

    Returns ``(index_json, files)`` where ``files`` maps relative paths under
    ``/.well-known/agent-skills/`` (for example ``"demo/SKILL.md"``) to UTF-8
    bytes matching the ``sha256:`` digest recorded in ``index_json``.
    """
    base = _normalize_base(baseurl)
    entries: list[dict[str, str]] = []
    artifacts: dict[str, bytes] = {}
    for item in skills:
        raw_name = str(item.get("name") or "").strip()
        slug = skill_slug(raw_name)
        if not _SKILL_NAME_RE.fullmatch(slug):
            raise ValueError(f"invalid Agent Skills name: {raw_name!r}")
        description = _single_line(str(item.get("description") or ""))
        if not description:
            raise ValueError(f"Agent Skills entry {slug!r} requires a non-empty description")
        body = str(item.get("body") or "")
        if not body.strip():
            raise ValueError(f"Agent Skills entry {slug!r} requires non-empty SKILL.md content")
        if not body.endswith("\n"):
            body += "\n"
        encoded = body.encode("utf-8")
        digest = f"sha256:{hashlib.sha256(encoded).hexdigest()}"
        rel_path = f"{slug}/SKILL.md"
        url = f"{base}.well-known/agent-skills/{rel_path}" if base else f"/.well-known/agent-skills/{rel_path}"
        artifacts[rel_path] = encoded
        entries.append(
            {
                "name": slug,
                "type": "skill-md",
                "description": description,
                "url": url,
                "digest": digest,
            }
        )
    if not entries:
        raise ValueError("Agent Skills index requires at least one skill")
    payload = {
        "$schema": AGENT_SKILLS_SCHEMA,
        "skills": entries,
    }
    return json.dumps(payload, indent=2, ensure_ascii=True) + "\n", artifacts


def security_txt_content(
    *,
    baseurl: str,
    contact: str = "",
    expires: str = _DEFAULT_SECURITY_EXPIRES,
    encryption: str = f"openpgp4fpr:{DEFAULT_PGP_FINGERPRINT}",
    preferred_languages: str = "en",
    policy: str = "",
) -> str:
    """Build an RFC 9116 ``/.well-known/security.txt`` document."""
    base = _normalize_base(baseurl)
    contact_val = str(contact or "").strip() or _DEFAULT_SECURITY_CONTACT
    expires_val = str(expires or "").strip() or _DEFAULT_SECURITY_EXPIRES
    lines = [
        f"Contact: {contact_val}",
        f"Expires: {expires_val}",
    ]
    enc_val = str(encryption or "").strip()
    if enc_val:
        lines.append(f"Encryption: {enc_val}")
    lang_val = str(preferred_languages or "").strip()
    if lang_val:
        lines.append(f"Preferred-Languages: {lang_val}")
    if base:
        lines.append(f"Canonical: {base}.well-known/security.txt")
    policy_val = str(policy or "").strip()
    if policy_val:
        lines.append(f"Policy: {policy_val}")
    return "\n".join(lines) + "\n"


def clearsign_security_txt(
    text: str,
    *,
    key_id: str = DEFAULT_PGP_FINGERPRINT,
    gpg: str = "gpg",
) -> str | None:
    """OpenPGP-clearsign ``security.txt`` non-interactively via ``gpg``.

    Returns the clearsigned ASCII-armored text when the secret key is usable
    without an interactive prompt, or ``None`` otherwise.
    """
    key = str(key_id or "").strip()
    if not key:
        return None
    cmd = [
        gpg,
        "--batch",
        "--no-tty",
        "--yes",
        "--pinentry-mode",
        "cancel",
        "--digest-algo",
        "SHA512",
        "--clearsign",
        "--local-user",
        key,
    ]
    try:
        proc = subprocess.run(
            cmd,
            input=text,
            check=False,
            capture_output=True,
            text=True,
        )
    except OSError:
        return None
    if proc.returncode != 0:
        return None
    signed = proc.stdout
    if "-----BEGIN PGP SIGNED MESSAGE-----" not in signed or "-----BEGIN PGP SIGNATURE-----" not in signed:
        return None
    return signed if signed.endswith("\n") else signed + "\n"


def image_dimensions(path: Path) -> tuple[int, int] | tuple[()]:
    """Read intrinsic ``(width, height)`` of a local PNG, JPEG, GIF, WebP, or SVG."""
    candidate = Path(path)
    if not candidate.is_file():
        return ()
    suffix = candidate.suffix.lower()
    if suffix == ".svg":
        return _svg_dimensions(candidate)
    try:
        with candidate.open("rb") as handle:
            head = handle.read(32)
            if head.startswith(b"\x89PNG\r\n\x1a\n") and len(head) >= 24:
                w, h = struct.unpack(">II", head[16:24])
                return (w, h) if w > 0 and h > 0 else ()
            if head[:6] in (b"GIF87a", b"GIF89a") and len(head) >= 10:
                w, h = struct.unpack("<HH", head[6:10])
                return (w, h) if w > 0 and h > 0 else ()
            if head[:4] == b"RIFF" and head[8:12] == b"WEBP" and len(head) >= 30:
                return _webp_dimensions(head)
            if head[:2] == b"\xff\xd8":
                handle.seek(0)
                return _jpeg_dimensions(handle.read(262144))
    except OSError:
        return ()
    return ()


def _webp_dimensions(head: bytes) -> tuple[int, int] | tuple[()]:
    chunk = head[12:16]
    if chunk == b"VP8X" and len(head) >= 30:
        w = 1 + int.from_bytes(head[24:27], "little")
        h = 1 + int.from_bytes(head[27:30], "little")
        return (w, h) if w > 0 and h > 0 else ()
    if chunk == b"VP8L" and len(head) >= 25 and head[20] == 0x2F:
        bits = int.from_bytes(head[21:25], "little")
        w = (bits & 0x3FFF) + 1
        h = ((bits >> 14) & 0x3FFF) + 1
        return (w, h) if w > 0 and h > 0 else ()
    if chunk == b"VP8 " and len(head) >= 30 and head[23:26] == b"\x9d\x01\x2a":
        w, h = struct.unpack("<HH", head[26:30])
        w &= 0x3FFF
        h &= 0x3FFF
        return (w, h) if w > 0 and h > 0 else ()
    return ()


def _jpeg_dimensions(data: bytes) -> tuple[int, int] | tuple[()]:
    pos = 2
    limit = len(data)
    while pos + 4 <= limit:
        if data[pos] != 0xFF:
            pos += 1
            continue
        while pos < limit and data[pos] == 0xFF:
            pos += 1
        if pos >= limit:
            break
        marker = data[pos]
        pos += 1
        if marker in (0xD8, 0xD9, 0x01) or 0xD0 <= marker <= 0xD7:
            continue
        if pos + 2 > limit:
            break
        length = struct.unpack(">H", data[pos : pos + 2])[0]
        if length < 2 or pos + length > limit:
            break
        if marker in _JPEG_SOF_MARKERS and length >= 7:
            h, w = struct.unpack(">HH", data[pos + 3 : pos + 7])
            return (w, h) if w > 0 and h > 0 else ()
        pos += length
    return ()


def _svg_dimensions(path: Path) -> tuple[int, int] | tuple[()]:
    try:
        snippet = path.read_bytes()[:8192].decode("utf-8", errors="ignore")
    except OSError:
        return ()
    match = _SVG_TAG.search(snippet)
    if not match:
        return ()
    attrs = {k.lower(): v for k, v in _ATTR.findall(match.group(1))}
    raw_w, raw_h = attrs.get("width", ""), attrs.get("height", "")
    mw, mh = _SVG_LENGTH.match(raw_w), _SVG_LENGTH.match(raw_h)
    if mw and mh:
        w, h = round(float(mw.group(1))), round(float(mh.group(1)))
        if w > 0 and h > 0:
            return (w, h)
    viewbox = attrs.get("viewbox", "").strip()
    if viewbox:
        parts = [p for p in re.split(r"[\s,]+", viewbox) if p]
        if len(parts) == 4:
            try:
                w, h = round(float(parts[2])), round(float(parts[3]))
            except ValueError:
                return ()
            if w > 0 and h > 0:
                return (w, h)
    return ()


def _pixels(length: str) -> int:
    """The pixels of a size attribute, or 0 when it gives a share or another unit."""
    match = _SVG_LENGTH.match(length)
    return round(float(match.group(1))) if match else 0


def inject_image_dimensions(page_html: str, page_dir: Path, outdir: Path) -> str:
    """Add missing ``width`` and ``height`` HTML attributes to local ``<img>`` tags.

    A tag that gives one of the two gets the other in the proportions of the
    picture. Preserves existing attributes and their order, leaves remote or data
    URIs untouched, and rejects paths that escape ``outdir``.
    """
    root = Path(outdir).resolve()
    base_dir = Path(page_dir).resolve()
    dim_cache: dict[Path, tuple[int, int] | tuple[()]] = {}

    def replace(match: re.Match[str]) -> str:
        attrs_text = match.group(1)
        closing_slash = match.group(2)
        attrs = {k.lower(): html.unescape(v) for k, v in _ATTR.findall(attrs_text)}
        has_width = "width" in attrs
        has_height = "height" in attrs
        if has_width and has_height:
            return match.group(0)
        src = attrs.get("src", "").strip()
        if not src or src.startswith(("http://", "https://", "//", "data:", "blob:")):
            return match.group(0)
        clean_src = unquote(src.split("?", 1)[0].split("#", 1)[0])
        if not clean_src:
            return match.group(0)
        target = (root / clean_src.lstrip("/")) if clean_src.startswith("/") else (base_dir / clean_src)
        try:
            resolved = target.resolve()
        except OSError:
            return match.group(0)
        if not resolved.is_relative_to(root):
            return match.group(0)
        dims = dim_cache.get(resolved)
        if dims is None:
            dims = image_dimensions(resolved)
            dim_cache[resolved] = dims
        if not dims:
            return match.group(0)
        width, height = dims
        if has_width or has_height:
            given = _pixels(attrs["width"] if has_width else attrs["height"])
            if not given:
                return match.group(0)
            if has_width:
                additions = [f'height="{max(1, round(given * height / width))}"']
            else:
                additions = [f'width="{max(1, round(given * width / height))}"']
        else:
            additions = [f'width="{width}"', f'height="{height}"']
        trimmed = attrs_text.rstrip()
        trailing = attrs_text[len(trimmed) :]
        suffix = f" {' '.join(additions)}"
        if closing_slash:
            return f"<img{trimmed}{suffix}{trailing or ' '}/>"
        return f"<img{trimmed}{suffix}{trailing}>"

    return _IMG_TAG.sub(replace, page_html)


def setup(app: Any) -> dict[str, Any]:
    """Register config values and HTML discoverability hooks."""
    app.add_config_value("meerkat_repo_root", None, "html")
    app.add_config_value("meerkat_site_description", "", "html")
    app.add_config_value("meerkat_color_scheme", _DEFAULT_COLOR_SCHEME, "html")
    app.add_config_value("meerkat_og_image", "", "html")
    app.add_config_value("meerkat_og_image_alt", "", "html")
    app.add_config_value("meerkat_clean_urls", False, "html")
    app.add_config_value("meerkat_write_robots", True, "html")
    app.add_config_value("meerkat_write_agent_skills", True, "html")
    app.add_config_value("meerkat_agent_skill_name", "", "html")
    app.add_config_value("meerkat_agent_skill_description", "", "html")
    app.add_config_value("meerkat_agent_skills", [], "html")
    app.add_config_value("meerkat_write_security_txt", True, "html")
    app.add_config_value("meerkat_security_txt", "", "html")
    app.add_config_value("meerkat_security_contact", "", "html")
    app.add_config_value("meerkat_security_expires", _DEFAULT_SECURITY_EXPIRES, "html")
    app.add_config_value("meerkat_security_encryption", f"openpgp4fpr:{DEFAULT_PGP_FINGERPRINT}", "html")
    app.add_config_value("meerkat_security_preferred_languages", "en", "html")
    app.add_config_value("meerkat_security_policy", "", "html")
    app.add_config_value("meerkat_security_pgp_key", DEFAULT_PGP_FINGERPRINT, "html")
    app.add_config_value("meerkat_security_sign", "auto", "html")
    app.add_config_value("meerkat_enforce_image_dimensions", True, "html")
    app.add_config_value("meerkat_harden_scripts", True, "html")
    app.add_config_value("meerkat_write_cf_pages", False, "html")
    app.add_config_value("meerkat_cf_functions_dir", "", "html")
    app.add_config_value("meerkat_cf_routes_include", None, "html")
    app.add_config_value("meerkat_cf_routes_exclude", [], "html")
    app.add_config_value("meerkat_cf_content_signal", DEFAULT_CONTENT_SIGNAL, "html")
    app.add_config_value("meerkat_cf_csp", None, "html")
    app.add_config_value("meerkat_stamp_sitemap", True, "html")
    app.add_config_value("meerkat_faq_pages", {}, "html")
    app.add_config_value("meerkat_programming_languages", [], "html")
    app.add_config_value("meerkat_author_id", UNIFIED_AUTHOR_ID, "html")
    app.add_config_value("meerkat_extra_same_as", [], "html")
    app.add_config_value("meerkat_citation", None, "html")
    app.add_config_value("meerkat_antics_enable", False, "html")
    app.add_config_value("meerkat_antics_host", _ANTICS_HOST, "html")
    app.add_config_value("meerkat_antics_token", "", "html")
    app.add_config_value("meerkat_antics_errors", True, "html")
    app.add_config_value("meerkat_antics_outbound", True, "html")
    app.add_config_value("meerkat_snapper_enable", False, "html")
    app.add_config_value("meerkat_snapper_src", _SNAPPER_SRC, "html")
    app.add_config_value("meerkat_snapper_default", "", "html")
    app.add_config_value("meerkat_snapper_engine", "", "html")
    app.connect("config-inited", _on_config_inited)
    app.connect("builder-inited", _on_builder_inited)
    app.connect("html-page-context", _on_html_page_context, priority=600)
    # The sitemap is written in the same event, by an extension that may be listed after this one.
    app.connect("build-finished", _on_build_finished, priority=900)
    try:
        from meerkat import __version__ as version
    except ImportError:  # pragma: no cover - package always provides __version__
        version = "0"
    return {
        "version": version,
        "parallel_read_safe": True,
        "parallel_write_safe": True,
    }


def _on_config_inited(app: Any, config: Any) -> None:
    _apply_unset_default(
        config,
        "sitemap_url_scheme",
        _SITEMAP_SCHEME_DEFAULT,
        ("", None, _STOCK_SITEMAP_SCHEME),
    )
    _apply_unset_default(
        config,
        "sitemap_excludes",
        list(_SITEMAP_EXCLUDES_DEFAULT),
        ("", None, []),
    )
    outdir_raw = getattr(app, "outdir", None)
    srcdir_raw = getattr(app, "srcdir", None)
    if outdir_raw and srcdir_raw:
        try:
            rel_out = Path(outdir_raw).resolve().relative_to(Path(srcdir_raw).resolve())
        except ValueError:
            rel_out = None
        if rel_out is not None and rel_out.parts:
            excludes = list(getattr(config, "exclude_patterns", ()) or ())
            for pattern in (rel_out.as_posix(), rel_out.parts[0]):
                if pattern and pattern not in excludes:
                    excludes.append(pattern)
            config.exclude_patterns = excludes


def _on_builder_inited(app: Any) -> None:
    """Look over every finished page, because not every theme prints ``metatags``."""
    templates = getattr(getattr(app, "builder", None), "templates", None)
    if templates is None:
        return
    render = templates.render

    def render_with_head_tags(template: str, context: dict[str, Any]) -> str:
        return _with_head_tags(render(template, context), context.get("meerkat_head_tags") or "")

    templates.render = render_with_head_tags


def _with_head_tags(page: str, tags: str) -> str:
    """``page`` with ``tags`` in its head, once.

    A tag of the theme that says the same thing in other words makes room.
    """
    jsonld = _JSONLD_SCRIPT.search(tags)
    head, end, rest = page.partition("</head>")
    head = head.replace(tags.strip(), "", 1)
    if jsonld is None or not end or jsonld.group().strip() in head:
        return page
    own = {_head_tag_key(tag.group()) for tag in _OWNED_HEAD.finditer(tags)}
    head = _OWNED_HEAD.sub(
        lambda tag: "" if _head_tag_key(tag.group()) in own else tag.group(), head
    )
    return f"{head}{tags}{end}{rest}"


def _head_tag_key(tag: str) -> str:
    attributes = {name.lower(): value for name, value in _ATTR.findall(tag)}
    key = attributes.get("property") or attributes.get("name") or attributes.get("rel") or ""
    return key.lower()


def script_tags(config: Any) -> str:
    """The scripts of the statistics and of the reader, where ``conf.py`` has them on."""
    tags = ""
    if counts_visits(config):
        tags += antics_head_tags(
            host=str(getattr(config, "meerkat_antics_host", "") or _ANTICS_HOST),
            token=str(getattr(config, "meerkat_antics_token", "") or ""),
            errors=bool(getattr(config, "meerkat_antics_errors", True)),
            outbound=bool(getattr(config, "meerkat_antics_outbound", True)),
        )
    if getattr(config, "meerkat_snapper_enable", False):
        tags += snapper_head_tags(
            src=str(getattr(config, "meerkat_snapper_src", "") or _SNAPPER_SRC),
            default=str(getattr(config, "meerkat_snapper_default", "") or ""),
            engine=str(getattr(config, "meerkat_snapper_engine", "") or ""),
        )
    return tags


def _on_html_page_context(
    app: Any,
    pagename: str,
    templatename: str,
    context: dict[str, Any],
    doctree: Any,
) -> None:
    del templatename
    builder = getattr(app, "builder", None)
    builder_name = getattr(builder, "name", "html") if builder is not None else "html"
    if builder_name not in {"html", "dirhtml"}:
        return None
    dirhtml = builder_name == "dirhtml"
    config = app.config
    facts = project_facts(app)
    cff = facts[1]
    base = _normalize_base(str(getattr(config, "html_baseurl", "") or cff.get("url") or ""))
    clean = bool(getattr(config, "meerkat_clean_urls", False))
    page_url = canonical_url(base, pagename, clean, dirhtml=dirhtml) if base else ""
    if page_url:
        context["pageurl"] = page_url
    title = _single_line(_strip_tags(str(context.get("title") or ""))) or str(
        getattr(config, "project", "") or cff.get("title") or ""
    )
    site_name = str(getattr(config, "project", "") or cff.get("title") or title)
    site_description = _configured_site_description(config, cff)
    meta = context.get("meta") if isinstance(context.get("meta"), dict) else {}
    existing = str(meta.get("description") or "") if isinstance(meta, dict) else ""
    if not existing:
        existing = _meta_content(str(context.get("metatags") or ""), "description")
    description = extract_page_description(pagename, title, doctree, site_description, existing)
    author_id = str(getattr(config, "meerkat_author_id", "") or "")
    languages = [str(item) for item in (getattr(config, "meerkat_programming_languages", []) or [])]
    citation = getattr(config, "meerkat_citation", None)
    if not isinstance(citation, dict):
        preferred = cff.get("preferred-citation")
        citation = preferred if isinstance(preferred, dict) else None
    cff_authors = cff.get("authors") if isinstance(cff.get("authors"), list) else []
    author_name = ""
    if cff_authors and isinstance(cff_authors[0], dict):
        author_name = person_name(cff_authors[0])
    same_as = _merge_same_as(facts[2], cff, getattr(config, "meerkat_extra_same_as", []) or [])
    # The theme gives a page its own preview picture with the field "cover".
    cover = str(meta.get("cover") or "")
    picture = cover or str(getattr(config, "meerkat_og_image", "") or "")
    image = _absolute_url(base, picture)
    image_alt = title if cover else str(getattr(config, "meerkat_og_image_alt", "") or "")
    language = str(getattr(config, "language", "") or "en")
    jsonld = build_jsonld_graph(
        pagename=pagename,
        page_url=page_url,
        page_title=title,
        page_description=description,
        site_name=site_name,
        site_url=base or page_url,
        site_description=site_description,
        version=str(cff.get("version") or getattr(config, "release", "") or ""),
        license_id=str(cff.get("license") or ""),
        code_repository=str(cff.get("repository-code") or _first_github(same_as)),
        programming_languages=languages,
        author_name=author_name,
        author_id=author_id,
        authors=[item for item in cff_authors if isinstance(item, dict)],
        same_as=same_as,
        citation=citation,
        in_language=language,
        faq_pages=getattr(config, "meerkat_faq_pages", None) or None,
        clean_urls=clean,
        dirhtml=dirhtml,
    )
    antics_on = counts_visits(config)
    snapper_on = bool(getattr(config, "meerkat_snapper_enable", False))
    raw_meta = str(context.get("metatags") or "")
    if antics_on:
        raw_meta = _ANTICS_OUTBOUND.sub("", _ANTICS_TRACKER.sub("", raw_meta))
    if snapper_on:
        raw_meta = _SNAPPER_TRACKER.sub("", raw_meta)
    previous = _JSONLD_SCRIPT.sub("", _OWNED_HEAD.sub("", raw_meta))
    color_scheme = str(getattr(config, "meerkat_color_scheme", _DEFAULT_COLOR_SCHEME) or "").strip()
    block = _head_tags(
        description=description,
        color_scheme=color_scheme,
        canonical=page_url,
        title=title,
        site_name=site_name,
        image=image,
        image_size=_png_size(Path(getattr(app, "confdir", "."), picture)),
        image_alt=image_alt,
        jsonld=jsonld,
    )
    context["metatags"] = previous + block + script_tags(config)
    context["meerkat_head_tags"] = context["metatags"]
    context["meerkat_antics_share_url"] = antics_share_url_from_meerkat_toml(facts[0] / "meerkat.toml")
    return None


def _extra_has(app: Any, relpath: str) -> bool:
    """True when ``html_extra_path`` already provides ``relpath``."""
    extras = getattr(app.config, "html_extra_path", None) or ()
    confdir = Path(getattr(app, "confdir", "."))
    rel = relpath.lstrip("/")
    for item in extras:
        candidate = Path(str(item))
        if not candidate.is_absolute():
            candidate = confdir / candidate
        if candidate.is_file() and candidate.name == rel:
            return True
        if candidate.is_dir() and (candidate / rel).is_file():
            return True
    return False


def _collected_pages(app: Any, base: str, *, dirhtml: bool) -> list[tuple[str, str, str]]:
    env = getattr(app, "env", None)
    found_docs = getattr(env, "found_docs", None)
    if not env or not found_docs:
        return []
    clean = bool(getattr(app.config, "meerkat_clean_urls", False))
    pages: list[tuple[str, str, str]] = []
    for page in sorted(set(found_docs) - _UTILITY_PAGES, key=lambda p: (p != "index", p)):
        title_node = env.titles.get(page) if hasattr(env, "titles") else None
        title = title_node.astext() if title_node is not None else page
        address = canonical_url(base, page, clean, dirhtml=dirhtml)
        known = ""
        if hasattr(env, "metadata"):
            known = str(env.metadata.get(page, {}).get("description") or "")
        doctree = env.get_doctree(page) if hasattr(env, "get_doctree") else None
        about = extract_page_description(page, title, doctree, "", known)
        pages.append((title, address, about))
    return pages


def _write_agent_skills(app: Any, outdir: Path, base: str, *, dirhtml: bool) -> None:
    if _extra_has(app, ".well-known/agent-skills/index.json"):
        return
    config = app.config
    root, cff, same_as = project_facts(app)
    configured = getattr(config, "meerkat_agent_skills", None) or []
    skills: list[dict[str, Any]] = []
    if configured:
        for item in configured:
            if isinstance(item, Mapping):
                skills.append(dict(item))
    else:
        manifest = read_manifest(root / "meerkat.toml")
        project_tbl = manifest.get("project") if isinstance(manifest.get("project"), dict) else {}
        project_title = str(getattr(config, "project", "") or cff.get("title") or "Documentation")
        raw_slug = (
            str(getattr(config, "meerkat_agent_skill_name", "") or "").strip()
            or str(project_tbl.get("slug") or "").strip()
            or project_title
        )
        slug = skill_slug(raw_slug)
        desc = (
            str(getattr(config, "meerkat_agent_skill_description", "") or "").strip()
            or _configured_site_description(config, cff)
            or f"Documentation and usage reference for {project_title}."
        )
        repository = str(cff.get("repository-code") or _first_github(same_as))
        doi = str(cff.get("doi") or "")
        pages = _collected_pages(app, base, dirhtml=dirhtml)
        body = agent_skill_markdown(
            name=slug,
            title=f"{project_title} Documentation",
            description=desc,
            baseurl=base,
            repository=repository,
            pages=pages,
            doi=doi,
        )
        skills.append({"name": slug, "description": clip_description(desc, 240), "body": body})
    index_json, artifacts = agent_skills_index(skills, baseurl=base)
    skills_dir = outdir / ".well-known" / "agent-skills"
    skills_dir.mkdir(parents=True, exist_ok=True)
    for rel_path, content in artifacts.items():
        target = skills_dir / rel_path
        target.parent.mkdir(parents=True, exist_ok=True)
        atomic_write_bytes(target, content)
    atomic_write_bytes(skills_dir / "index.json", index_json.encode("utf-8"))


def _resolve_security_txt(app: Any, base: str) -> str:
    config = app.config
    root = project_facts(app)[0]
    confdir = Path(getattr(app, "confdir", "."))
    configured = getattr(config, "meerkat_security_txt", "") or ""
    if isinstance(configured, Path):
        return configured.read_text(encoding="utf-8")
    text_opt = str(configured).strip()
    if text_opt:
        if "-----BEGIN PGP SIGNED MESSAGE-----" in text_opt or "Contact:" in text_opt:
            return text_opt if text_opt.endswith("\n") else text_opt + "\n"
        for candidate in (Path(text_opt), confdir / text_opt, root / text_opt):
            if candidate.is_file():
                return candidate.read_text(encoding="utf-8")
    for preset in (confdir / ".well-known" / "security.txt", root / ".well-known" / "security.txt"):
        if preset.is_file():
            return preset.read_text(encoding="utf-8")
    body = security_txt_content(
        baseurl=base,
        contact=str(getattr(config, "meerkat_security_contact", "") or ""),
        expires=str(getattr(config, "meerkat_security_expires", _DEFAULT_SECURITY_EXPIRES) or ""),
        encryption=str(
            getattr(config, "meerkat_security_encryption", f"openpgp4fpr:{DEFAULT_PGP_FINGERPRINT}")
            or ""
        ),
        preferred_languages=str(
            getattr(config, "meerkat_security_preferred_languages", "en") or "en"
        ),
        policy=str(getattr(config, "meerkat_security_policy", "") or ""),
    )
    sign_mode = str(getattr(config, "meerkat_security_sign", "auto") or "off").strip().lower()
    if sign_mode in {"auto", "require"}:
        key_id = str(getattr(config, "meerkat_security_pgp_key", DEFAULT_PGP_FINGERPRINT) or "")
        signed = clearsign_security_txt(body, key_id=key_id)
        if signed is not None:
            return signed
        if sign_mode == "require":
            raise RuntimeError(
                f"meerkat_security_sign='require' could not clearsign security.txt with key {key_id!r}"
            )
    return body


def _write_security_txt(app: Any, outdir: Path, base: str) -> None:
    if _extra_has(app, ".well-known/security.txt"):
        return
    body = _resolve_security_txt(app, base)
    target = outdir / ".well-known" / "security.txt"
    target.parent.mkdir(parents=True, exist_ok=True)
    atomic_write_bytes(target, body.encode("utf-8"))


def _write_cf_pages(app: Any, outdir: Path) -> None:
    config = app.config
    signal = str(getattr(config, "meerkat_cf_content_signal", DEFAULT_CONTENT_SIGNAL) or DEFAULT_CONTENT_SIGNAL)
    csp = getattr(config, "meerkat_cf_csp", None)
    extensions = getattr(config, "extensions", ()) or ()
    allow_mathjax = "sphinx.ext.mathjax" in extensions
    if not _extra_has(app, "_headers"):
        headers_body = cf_headers_content(
            content_signal=signal,
            csp=csp,
            allow_mathjax_cdn=allow_mathjax,
        )
        atomic_write_bytes(outdir / "_headers", headers_body.encode("utf-8"))
    if not _extra_has(app, "_routes.json"):
        routes_include = getattr(config, "meerkat_cf_routes_include", None)
        routes_exclude_extra = getattr(config, "meerkat_cf_routes_exclude", None) or ()
        if routes_exclude_extra:
            from meerkat.cf_pages import DEFAULT_ROUTES_EXCLUDE

            exclude = [*DEFAULT_ROUTES_EXCLUDE, *routes_exclude_extra]
        else:
            exclude = None
        routes_body = cf_routes_json_content(include=routes_include, exclude=exclude)
        atomic_write_bytes(outdir / "_routes.json", routes_body.encode("utf-8"))
    fn_dir_cfg = str(getattr(config, "meerkat_cf_functions_dir", "") or "").strip()
    if fn_dir_cfg:
        fn_dir = Path(fn_dir_cfg)
        if not fn_dir.is_absolute():
            fn_dir = Path(getattr(app, "confdir", ".")) / fn_dir
    else:
        fn_dir = outdir / "functions"
    fn_dir.mkdir(parents=True, exist_ok=True)
    atomic_write_bytes(
        fn_dir / "_middleware.js",
        cf_middleware_js_content(content_signal=signal).encode("utf-8"),
    )


def _enforce_outdir_image_dimensions(outdir: Path) -> None:
    for root_dir, _, filenames in os.walk(outdir):
        here = Path(root_dir)
        for name in filenames:
            if not name.endswith(".html"):
                continue
            page = here / name
            try:
                original = page.read_text(encoding="utf-8")
            except (OSError, UnicodeError):
                continue
            updated = inject_image_dimensions(original, here, outdir)
            if updated != original:
                atomic_write_bytes(page, updated.encode("utf-8"))


def _on_build_finished(app: Any, exception: BaseException | None) -> None:
    if exception is not None:
        return
    builder = getattr(app, "builder", None)
    builder_name = getattr(builder, "name", "") if builder is not None else ""
    if builder_name not in {"html", "dirhtml"}:
        return
    config = app.config
    outdir = Path(app.outdir)
    dirhtml = builder_name == "dirhtml"
    base = str(getattr(config, "html_baseurl", "") or "")
    if getattr(config, "meerkat_write_robots", True) and base.strip() and not _extra_has(app, "robots.txt"):
        (outdir / "robots.txt").write_text(robots_txt_content(base), encoding="utf-8")
    if getattr(config, "meerkat_write_agent_skills", True) and base.strip():
        _write_agent_skills(app, outdir, base, dirhtml=dirhtml)
    if getattr(config, "meerkat_write_security_txt", True) and base.strip():
        _write_security_txt(app, outdir, base)
    if getattr(config, "meerkat_write_cf_pages", False):
        _write_cf_pages(app, outdir)
    if getattr(config, "meerkat_enforce_image_dimensions", True):
        _enforce_outdir_image_dimensions(outdir)
    if getattr(config, "meerkat_harden_scripts", True):
        harden_site_output(outdir)
    if not getattr(config, "meerkat_stamp_sitemap", True):
        return
    sitemap = outdir / "sitemap.xml"
    if not sitemap.is_file():
        return
    facts = project_facts(app)
    stamp_sitemap_lastmod(
        sitemap,
        facts[0],
        baseurl=base,
        clean_urls=bool(getattr(config, "meerkat_clean_urls", False)),
        dirhtml=dirhtml,
    )


def project_facts(app: Any) -> tuple[Path, dict[str, Any], tuple[str, ...]]:
    cached = getattr(app, "_meerkat_discoverability", None)
    if cached is not None:
        return cached
    root = _discover_repo_root(app)
    cff_path = root / "CITATION.cff"
    cff = parse_citation_cff(cff_path) if cff_path.is_file() else {}
    same = tuple(registry_same_as_from_meerkat_toml(root / "meerkat.toml"))
    facts = (root, cff, same)
    app._meerkat_discoverability = facts
    return facts


def _discover_repo_root(app: Any) -> Path:
    """Prefer the project's citation over the copy for OokCite, up to the repository boundary."""
    configured = getattr(app.config, "meerkat_repo_root", None)
    if configured:
        return Path(str(configured)).expanduser().resolve()
    start = Path(getattr(app, "confdir", ".")).resolve()
    extensions = getattr(app.config, "extensions", ())
    local_copy = (
        "meerkat.sphinx_site" in extensions
        and "sphinx_ookcite" in extensions
        and start == Path(app.srcdir).resolve()
        and (start / "CITATION.cff").is_file()
    )
    for candidate in (start, *start.parents):
        if (candidate != start or not local_copy) and (candidate / "CITATION.cff").is_file():
            return candidate
        if (candidate / "meerkat.toml").is_file() or (candidate / ".git").exists():
            return start if local_copy else candidate
    return start


def _configured_site_description(config: Any, cff: Mapping[str, Any]) -> str:
    configured = str(getattr(config, "meerkat_site_description", "") or "").strip()
    if configured:
        return configured
    abstract = cff.get("abstract")
    if isinstance(abstract, str) and abstract.strip():
        return clip_description(abstract)
    return ""


def _merge_same_as(
    registry_urls: Sequence[str],
    cff: Mapping[str, Any],
    extra: Sequence[Any],
) -> list[str]:
    urls = list(registry_urls)
    repository = str(cff.get("repository-code") or "").strip()
    if repository:
        _append_unique(urls, repository)
    for item in extra:
        text = str(item).strip()
        if text:
            _append_unique(urls, text)
    return urls


def counts_visits(config: Any) -> bool:
    """Whether the pages load the counter of visits."""
    if bool(getattr(config, "meerkat_antics_enable", False)):
        return True
    return bool(str(getattr(config, "meerkat_antics_token", "") or "").strip())


def _joined_script(host: str, name: str, fallback_host: str) -> str:
    base = str(host or "").strip().rstrip("/")
    if not base:
        base = fallback_host
    return f"{base}/{name}"


def _attr(value: str) -> str:
    return html.escape(value, quote=True)


@functools.cache
def _png_size(path: Path) -> tuple[int, ...]:
    """Intrinsic width and height for social preview images."""
    return image_dimensions(path)


def _head_tags(
    *,
    description: str,
    color_scheme: str = _DEFAULT_COLOR_SCHEME,
    canonical: str,
    title: str,
    site_name: str,
    image: str,
    image_size: tuple[int, ...],
    image_alt: str,
    jsonld: str,
) -> str:
    tags: list[str] = []
    if color_scheme:
        tags.append(f'<meta name="color-scheme" content="{_attr(color_scheme)}" />')
    if description:
        tags.append(f'<meta name="description" content="{_attr(description)}" />')
    if canonical:
        tags.append(f'<link rel="canonical" href="{_attr(canonical)}" />')
        tags.append(f'<meta property="og:url" content="{_attr(canonical)}" />')
    if title:
        tags.append(f'<meta property="og:title" content="{_attr(title)}" />')
        tags.append(f'<meta name="twitter:title" content="{_attr(title)}" />')
    if description:
        tags.append(f'<meta property="og:description" content="{_attr(description)}" />')
        tags.append(f'<meta name="twitter:description" content="{_attr(description)}" />')
    tags.append('<meta property="og:type" content="website" />')
    if site_name:
        tags.append(f'<meta property="og:site_name" content="{_attr(site_name)}" />')
    if image:
        tags.append(f'<meta property="og:image" content="{_attr(image)}" />')
        for side, pixels in zip(("width", "height"), image_size):
            tags.append(f'<meta property="og:image:{side}" content="{pixels}" />')
        tags.append(f'<meta name="twitter:image" content="{_attr(image)}" />')
        tags.append('<meta name="twitter:card" content="summary_large_image" />')
        if image_alt:
            tags.append(f'<meta property="og:image:alt" content="{_attr(image_alt)}" />')
            tags.append(f'<meta name="twitter:image:alt" content="{_attr(image_alt)}" />')
    else:
        tags.append('<meta name="twitter:card" content="summary" />')
    if jsonld:
        tags.append(f'<script type="application/ld+json">{jsonld}</script>')
    return "\n".join(tags) + "\n"


def _author_nodes(
    author_name: str,
    author_id: str,
    cff_authors: Sequence[Mapping[str, Any]] | None,
) -> list[dict[str, Any]]:
    nodes: list[dict[str, Any]] = []

    def push(node: Mapping[str, Any]) -> None:
        if any(_same_author(node, existing) for existing in nodes):
            return
        nodes.append(dict(node))

    if author_id == UNIFIED_AUTHOR_ID or _is_rohit(author_name):
        push(_unified_author())
    elif author_id:
        push({"@type": "Person", "@id": author_id, "name": author_name or "Rohit Goswami"})
    elif author_name:
        push(_node_for_name(author_name))

    for entry in cff_authors or ():
        name = person_name(entry)
        if not name:
            continue
        if _is_rohit(name):
            push(_unified_author())
            continue
        node = _node_for_name(name)
        orcid = str(entry.get("orcid") or "").strip()
        if orcid:
            if orcid.startswith(("http://", "https://")):
                node["identifier"] = orcid
            else:
                node["identifier"] = f"https://orcid.org/{orcid}"
        push(node)
    return nodes


def _unified_author() -> dict[str, Any]:
    return {
        "@type": "Person",
        "@id": UNIFIED_AUTHOR_ID,
        "name": "Rohit Goswami",
        "url": _UNIFIED_AUTHOR_URL,
        "identifier": _UNIFIED_ORCID,
        "sameAs": list(_UNIFIED_SAME_AS),
    }


def _scholarly_article(citation: Mapping[str, Any] | None) -> dict[str, Any] | None:
    if not isinstance(citation, Mapping) or not citation:
        return None
    title = str(citation.get("title") or citation.get("name") or citation.get("headline") or "")
    doi = str(citation.get("doi") or "").strip().removeprefix("https://doi.org/")
    given_url = str(citation.get("url") or "").strip()
    doi_url = f"https://doi.org/{doi}" if doi else ""
    if not title and not doi and not given_url:
        return None
    node: dict[str, Any] = {
        "@type": "ScholarlyArticle",
        "name": title,
        "headline": title,
    }
    if doi_url:
        node["@id"] = doi_url
        node["identifier"] = doi_url
        node["url"] = doi_url
        if given_url and given_url.rstrip("/") != doi_url.rstrip("/"):
            node["sameAs"] = [given_url]
    elif given_url:
        node["@id"] = given_url
        node["url"] = given_url
    raw_authors = citation.get("authors")
    if isinstance(raw_authors, list) and raw_authors:
        author_nodes: list[dict[str, Any]] = []
        for item in raw_authors:
            if isinstance(item, Mapping):
                author_nodes.extend(_author_nodes(person_name(item), "", [item]))
            elif str(item).strip():
                author_nodes.extend(_author_nodes(str(item).strip(), "", []))
        if author_nodes:
            node["author"] = author_nodes
    published = citation.get("date-published") or citation.get("year") or citation.get("datePublished")
    if published:
        node["datePublished"] = str(published)
    journal = citation.get("journal") or citation.get("container-title")
    if journal:
        node["isPartOf"] = {"@type": "Periodical", "name": str(journal)}
    return _compact(node)


def _breadcrumb(
    pagename: str,
    site_url: str,
    page_url: str,
    page_title: str,
    clean_urls: bool,
    dirhtml: bool = False,
) -> dict[str, Any] | None:
    if not site_url or pagename.strip().strip("/") in {"", "index"}:
        return None
    segments = [part for part in pagename.strip().strip("/").split("/") if part]
    if segments == ["index"]:
        return None
    if segments and segments[-1] == "index":
        segments = segments[:-1]
    if not segments:
        return None
    items: list[dict[str, Any]] = [
        {
            "@type": "ListItem",
            "position": 1,
            "name": "Home",
            "item": canonical_url(site_url, "index", clean_urls, dirhtml=dirhtml),
        }
    ]
    acc: list[str] = []
    for index, segment in enumerate(segments):
        acc.append(segment)
        last = index == len(segments) - 1
        if last and page_title:
            name = page_title
            item = page_url or canonical_url(site_url, "/".join(acc), clean_urls, dirhtml=dirhtml)
        else:
            name = segment.replace("-", " ").replace("_", " ")
            name = name[:1].upper() + name[1:] if name else name
            item = canonical_url(site_url, "/".join(acc), clean_urls, dirhtml=dirhtml)
        items.append(
            {
                "@type": "ListItem",
                "position": len(items) + 1,
                "name": name,
                "item": item,
            }
        )
    return {
        "@type": "BreadcrumbList",
        "@id": _frag(page_url or site_url, "breadcrumb"),
        "itemListElement": items,
    }


def _faq_page(
    pagename: str,
    page_url: str,
    faq_pages: Mapping[str, Sequence[Mapping[str, Any]]] | None,
) -> dict[str, Any] | None:
    if not faq_pages or pagename not in faq_pages:
        return None
    entities: list[dict[str, Any]] = []
    for entry in faq_pages.get(pagename) or []:
        if not isinstance(entry, Mapping):
            continue
        question = str(entry.get("question") or entry.get("q") or "").strip()
        answer = str(entry.get("answer") or entry.get("a") or "").strip()
        if not question or not answer:
            continue
        entities.append(
            {
                "@type": "Question",
                "name": question,
                "acceptedAnswer": {"@type": "Answer", "text": answer},
            }
        )
    if not entities:
        return None
    return {
        "@type": "FAQPage",
        "@id": _frag(page_url, "faq"),
        "mainEntity": entities,
    }


def _pagename_from_url(url: str, baseurl: str) -> str:
    stripped = url.strip()
    parts = urlsplit(stripped)
    if parts.query or parts.fragment or "?" in stripped or "#" in stripped:
        return ""
    base = _normalize_base(baseurl)
    if base:
        base_parts = urlsplit(base)
        norm_base = urlunsplit(
            (base_parts.scheme, base_parts.netloc.lower(), base_parts.path, "", "")
        )
        norm_loc = urlunsplit((parts.scheme, parts.netloc.lower(), parts.path, "", ""))
        if norm_loc == norm_base or norm_loc.rstrip("/") + "/" == norm_base:
            return "index"
        if not norm_loc.startswith(norm_base):
            return ""
        path = norm_loc[len(norm_base) :]
    else:
        path = parts.path
    path = path.strip("/")
    if path.endswith(".html"):
        path = path[: -len(".html")]
    if path in {"", "index"}:
        return "index"
    return path


def _infer_base(url: str) -> str:
    parts = urlsplit(url.strip())
    if not parts.scheme or not parts.netloc:
        return ""
    return urlunsplit((parts.scheme, parts.netloc, "/", "", ""))


def _git_lastmod(repo_root: Path, pagename: str) -> str | None:
    if not pagename:
        return _git_time(repo_root, [])
    rels = source_candidates(repo_root, pagename)
    stamp = _git_time(repo_root, rels)
    if stamp:
        return stamp
    return _git_time(repo_root, [])


def source_candidates(repo_root: Path, pagename: str) -> list[str]:
    """The files that a page can come from: an Org file before the page that is written from it."""
    pages = [pagename]
    if not pagename.endswith("/index"):
        pages.append(f"{pagename}/index")
    found: list[str] = []
    for page in pages:
        for root in _DOC_ROOTS:
            for ext in _DOC_EXTS:
                rel = f"{root}/{page}{ext}"
                if (repo_root / rel).is_file():
                    found.append(rel)
    return found


def _git_time(repo_root: Path, rels: list[str]) -> str | None:
    if rels and not any((repo_root / rel).is_file() for rel in rels):
        return None
    cmd = ["git", "-C", str(repo_root), "log", "-1", "--format=%cI"]
    if rels:
        cmd.append("--")
        cmd.extend(rels)
    try:
        proc = subprocess.run(cmd, check=False, capture_output=True, text=True)
    except OSError:
        return None
    if proc.returncode != 0:
        return None
    stamp = proc.stdout.strip()
    return stamp or None


@dataclass(slots=True)
class _SitemapField:
    """A ``<loc>`` or ``<lastmod>``, and where it stands in the file in bytes."""

    tag: bytes
    start: int
    content: int
    content_end: int
    end: int
    text: str = ""

    def filled(self, text: str) -> tuple[int, int, bytes]:
        """The edit that makes ``text`` the content: where it begins and ends, and the new bytes."""
        new = html.escape(text, quote=False).encode("ascii", "xmlcharrefreplace")
        if self.content == self.end:
            # <lastmod/> is a single tag, and "/>" are its last two bytes.
            return self.content - 2, self.content, b">%b</%b>" % (new, self.tag)
        return self.content, self.content_end, new


@dataclass(slots=True)
class _SitemapPage:
    """One ``<url>``. Its fields are direct children in the same namespace, not ``<image:loc>``."""

    namespace: str
    loc: _SitemapField | None = None
    lastmod: _SitemapField | None = None


def _sitemap_pages(data: bytes) -> list[_SitemapPage]:
    """Every ``<url>`` of a sitemap in the order of the file. A sitemap index has none."""
    if b"\0" in data:
        # The parser would read UTF-16, where a tag does not end with the byte of ">".
        raise ValueError("it is not in UTF-8")
    pages: list[_SitemapPage] = []
    open_elements: list[Any] = []
    parser = expat.ParserCreate("utf-8", "}")

    def doctype(*_declaration: Any) -> None:
        raise ValueError("it has a document type declaration")

    def start(name: str, _attributes: dict[str, str]) -> None:
        namespace, _, local = name.rpartition("}")
        parent = open_elements[-1] if open_elements else None
        element: Any = None
        if len(open_elements) == 1 and local == "url":
            element = _SitemapPage(namespace)
            pages.append(element)
        elif (
            isinstance(parent, _SitemapPage)
            and namespace == parent.namespace
            and local in ("loc", "lastmod")
            and getattr(parent, local) is None
        ):
            tag = _XML_START_TAG.match(data, parser.CurrentByteIndex)
            element = _SitemapField(tag[1], tag.start(), tag.end(), tag.end(), tag.end())
            setattr(parent, local, element)
        open_elements.append(element)

    def characters(text: str) -> None:
        if isinstance(open_elements[-1], _SitemapField):
            open_elements[-1].text += text

    def end(_name: str) -> None:
        field = open_elements.pop()
        if isinstance(field, _SitemapField) and data[field.content - 2 : field.content] != b"/>":
            field.content_end = parser.CurrentByteIndex
            field.end = data.index(b">", field.content_end) + 1

    parser.StartDoctypeDeclHandler = doctype
    parser.StartElementHandler = start
    parser.CharacterDataHandler = characters
    parser.EndElementHandler = end
    parser.Parse(data, True)
    return pages


def _indent_before(data: bytes, index: int) -> bytes:
    """The line break and the indentation in front of ``index``, if nothing else is there."""
    start = index
    while data[start - 1 : start] in (b" ", b"\t"):
        start -= 1
    for line_break in (b"\r\n", b"\n"):
        if data.endswith(line_break, 0, start):
            return data[start - len(line_break) : index]
    return b""


def _warn(message: str) -> None:
    """Print a warning through Sphinx where it is installed, so that its options apply."""
    try:
        from sphinx.util import logging
    except ImportError:
        import logging
    logging.getLogger(__name__).warning(message)


def _yaml_safe_load(text: str) -> dict[str, Any] | None:
    try:
        import yaml
    except ImportError:
        return None
    try:
        loaded = yaml.safe_load(text)
    except yaml.YAMLError:
        return None
    if isinstance(loaded, dict):
        return loaded
    return None


def _parse_cff_fallback(text: str) -> dict[str, Any]:
    lines = text.lstrip("\ufeff").splitlines()
    parsed, _idx = _parse_mapping(lines, 0, 0)
    return parsed if isinstance(parsed, dict) else {}


def _parse_mapping(lines: list[str], idx: int, min_indent: int) -> tuple[dict[str, Any], int]:
    out: dict[str, Any] = {}
    while idx < len(lines):
        nxt = _next_content(lines, idx)
        if nxt is None:
            break
        idx = nxt
        raw = lines[idx]
        indent = _indent_of(raw)
        if out and indent < min_indent:
            break
        if not out and indent > min_indent:
            min_indent = indent
        if indent != min_indent:
            break
        stripped = raw.strip()
        if stripped.startswith("- "):
            break
        key, _, rest = stripped.partition(":")
        key = key.strip()
        if not key:
            idx += 1
            continue
        rest = rest.strip()
        if rest in {"|", ">", "|-", ">-", "|+", ">+"}:
            value, idx = _parse_block(lines, idx + 1, indent, folded=rest.startswith(">"))
            out[key] = value
            continue
        if rest == "":
            idx += 1
            nxt = _next_content(lines, idx)
            if nxt is None:
                out[key] = ""
                break
            peek = lines[nxt]
            peek_indent = _indent_of(peek)
            if peek_indent <= indent:
                out[key] = ""
                continue
            if peek.strip().startswith("- "):
                value, idx = _parse_list(lines, nxt, peek_indent)
            else:
                value, idx = _parse_mapping(lines, nxt, peek_indent)
            out[key] = value
            continue
        out[key] = _unquote(rest)
        idx += 1
    return out, idx


def _parse_list(lines: list[str], idx: int, min_indent: int) -> tuple[list[Any], int]:
    items: list[Any] = []
    while idx < len(lines):
        nxt = _next_content(lines, idx)
        if nxt is None:
            break
        idx = nxt
        raw = lines[idx]
        indent = _indent_of(raw)
        if indent < min_indent:
            break
        if items and indent > min_indent:
            break
        stripped = raw.strip()
        if not stripped.startswith("- "):
            break
        if indent > min_indent and not items:
            min_indent = indent
        if indent != min_indent:
            break
        payload = stripped[2:].strip()
        if payload == "":
            idx += 1
            nxt = _next_content(lines, idx)
            if nxt is None:
                items.append("")
                break
            peek_indent = _indent_of(lines[nxt])
            if lines[nxt].strip().startswith("- "):
                nested, idx = _parse_list(lines, nxt, peek_indent)
            else:
                nested, idx = _parse_mapping(lines, nxt, peek_indent)
            items.append(nested)
            continue
        if ":" in payload:
            key, _, val = payload.partition(":")
            key = key.strip()
            val = val.strip()
            item: dict[str, Any] = {}
            idx += 1
            if val in {"|", ">", "|-", ">-", "|+", ">+"}:
                item[key], idx = _parse_block(lines, idx, indent, folded=val.startswith(">"))
            elif val == "":
                nxt = _next_content(lines, idx)
                if nxt is None or _indent_of(lines[nxt]) <= indent:
                    item[key] = ""
                elif lines[nxt].strip().startswith("- "):
                    item[key], idx = _parse_list(lines, nxt, _indent_of(lines[nxt]))
                else:
                    item[key], idx = _parse_mapping(lines, nxt, _indent_of(lines[nxt]))
            else:
                item[key] = _unquote(val)
            while idx < len(lines):
                nxt = _next_content(lines, idx)
                if nxt is None:
                    idx = len(lines)
                    break
                cont = lines[nxt]
                cont_indent = _indent_of(cont)
                if cont_indent <= indent:
                    idx = nxt
                    break
                cont_stripped = cont.strip()
                if cont_stripped.startswith("- "):
                    idx = nxt
                    break
                ckey, _, cval = cont_stripped.partition(":")
                ckey = ckey.strip()
                cval = cval.strip()
                idx = nxt + 1
                if not ckey:
                    continue
                if cval in {"|", ">", "|-", ">-", "|+", ">+"}:
                    item[ckey], idx = _parse_block(
                        lines, idx, cont_indent, folded=cval.startswith(">")
                    )
                elif cval == "":
                    nxt2 = _next_content(lines, idx)
                    if nxt2 is None or _indent_of(lines[nxt2]) <= cont_indent:
                        item[ckey] = ""
                    elif lines[nxt2].strip().startswith("- "):
                        item[ckey], idx = _parse_list(lines, nxt2, _indent_of(lines[nxt2]))
                    else:
                        item[ckey], idx = _parse_mapping(lines, nxt2, _indent_of(lines[nxt2]))
                else:
                    item[ckey] = _unquote(cval)
            items.append(item)
            continue
        items.append(_unquote(payload))
        idx += 1
    return items, idx


def _parse_block(
    lines: list[str],
    idx: int,
    parent_indent: int,
    *,
    folded: bool,
) -> tuple[str, int]:
    block: list[str] = []
    content_indent: int | None = None
    while idx < len(lines):
        raw = lines[idx]
        if raw.strip() == "":
            block.append("")
            idx += 1
            continue
        indent = _indent_of(raw)
        if indent <= parent_indent:
            break
        if content_indent is None:
            content_indent = indent
        if indent < content_indent:
            break
        block.append(raw[content_indent:])
        idx += 1
    while block and block[-1] == "":
        block.pop()
    if folded:
        text = re.sub(r"(?<!\n)\n(?!\n)", " ", "\n".join(block))
    else:
        text = "\n".join(block)
    return text, idx


def _next_content(lines: list[str], idx: int) -> int | None:
    while idx < len(lines):
        stripped = lines[idx].strip()
        if stripped and not stripped.startswith("#"):
            return idx
        idx += 1
    return None


def _indent_of(raw: str) -> int:
    return len(raw) - len(raw.lstrip(" "))


def _unquote(value: str) -> str:
    text = value.strip()
    if len(text) >= 2 and text[0] == text[-1] and text[0] in {'"', "'"}:
        inner = text[1:-1]
        return inner.replace(r"\"", '"').replace(r"\'", "'").replace(r"\n", "\n")
    if " #" in text:
        text = text.split(" #", 1)[0].rstrip()
    return text


def _sentence_cut(text: str, limit: int) -> int | None:
    best: int | None = None
    for match in _SENTENCE_BREAK.finditer(text):
        end = match.end()
        if end > limit:
            break
        punct = match.start()
        if text[punct] == "." and (_looks_like_abbrev(text, punct) or _is_decimal(text, punct)):
            continue
        best = end
    if best is None:
        return None
    if best >= 40 or best >= int(limit * 0.6):
        return best
    return None


def _looks_like_abbrev(text: str, dot_index: int) -> bool:
    start = dot_index
    while start > 0 and text[start - 1].isalpha():
        start -= 1
    token = text[start:dot_index]
    if not token:
        return False
    if len(token) == 1:
        return True
    return token.lower() in _ABBREV


def _is_decimal(text: str, dot_index: int) -> bool:
    prev = text[dot_index - 1] if dot_index else ""
    nxt = text[dot_index + 1] if dot_index + 1 < len(text) else ""
    return prev.isdigit() and nxt.isdigit()


def _explicit_description(doctree: Any, existing_meta: str) -> str:
    if existing_meta and existing_meta.strip():
        return existing_meta.strip()
    if doctree is None or not (hasattr(doctree, "findall") or hasattr(doctree, "traverse")):
        return ""
    try:
        from docutils import nodes
    except ImportError:
        return ""
    try:
        metas = doctree.findall(nodes.meta) if hasattr(doctree, "findall") else doctree.traverse(nodes.meta)
    except (AttributeError, TypeError):
        return ""
    for node in metas:
        if str(node.get("name", "")).lower() == "description":
            return str(node.get("content") or "").strip()
    return ""


def _paragraph_strings(doctree: Any) -> list[str]:
    if doctree is None:
        return []
    texts: list[str] = []
    try:
        from docutils import nodes
    except ImportError:
        nodes = None  # type: ignore[assignment]
    if nodes is not None and (hasattr(doctree, "findall") or hasattr(doctree, "traverse")):
        try:
            found = (
                doctree.findall(nodes.paragraph)
                if hasattr(doctree, "findall")
                else doctree.traverse(nodes.paragraph)
            )
        except (AttributeError, TypeError):
            found = []
        for node in found:
            if _skip_paragraph(node):
                continue
            text = " ".join(node.astext().split())
            if text:
                texts.append(text)
        if texts:
            return texts
    plain = getattr(doctree, "paragraphs", None)
    if isinstance(plain, list):
        return [" ".join(str(item).split()) for item in plain if str(item).strip()]
    return texts


def _skip_paragraph(node: Any) -> bool:
    parent = getattr(node, "parent", None)
    while parent is not None:
        if type(parent).__name__ in _SKIP_ANCESTORS:
            return True
        parent = getattr(parent, "parent", None)
    return False


def _is_boilerplate_paragraph(paragraph: str, title_n: str, fallback_norms: set[str]) -> bool:
    norm = _norm(paragraph)
    if not norm:
        return True
    if title_n and norm == title_n:
        return True
    if norm in fallback_norms:
        return True
    if paragraph.startswith(("http://", "https://")) and " " not in paragraph:
        return True
    words = paragraph.split()
    return len(words) < 3 and len(paragraph) < 24


def _single_line(text: str) -> str:
    return " ".join(_HTML_TAG.sub("", text).split())


def _strip_tags(text: str) -> str:
    return _HTML_TAG.sub("", text)


def _norm(text: str) -> str:
    return " ".join(text.split())


def _meta_content(metatags: str, name: str) -> str:
    wanted = name.lower()
    for attrs in _META_TAG.findall(metatags or ""):
        values = {key.lower(): html.unescape(val) for key, val in _ATTR.findall(attrs)}
        if values.get("name", "").lower() == wanted and "content" in values:
            return values["content"]
    return ""


def _normalize_base(baseurl: str) -> str:
    base = baseurl.strip()
    if not base:
        return ""
    if not base.endswith("/"):
        base += "/"
    return base


def _absolute_url(baseurl: str, url: str) -> str:
    text = url.strip()
    if not text:
        return ""
    if text.startswith(("http://", "https://")):
        return text
    base = _normalize_base(baseurl)
    if not base:
        return text
    return base + text.lstrip("/")


def _frag(url: str, fragment: str) -> str:
    base = url.split("#", 1)[0]
    if not base:
        return f"#{fragment}"
    return f"{base}#{fragment}"


def _compact(node: Mapping[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for key, value in node.items():
        if value is None or value == "" or value == [] or value == {}:
            continue
        out[key] = value
    return out


def _license_url(license_id: str) -> str:
    text = license_id.strip()
    if not text:
        return ""
    if text.startswith(("http://", "https://")):
        return text
    return f"https://spdx.org/licenses/{text}"


def _is_rohit(name: str) -> bool:
    return " ".join(name.casefold().split()) in {"rohit goswami", "goswami, rohit"}


def _same_author(left: Mapping[str, Any], right: Mapping[str, Any]) -> bool:
    left_id = str(left.get("@id") or "")
    right_id = str(right.get("@id") or "")
    if left_id and left_id == right_id:
        return True
    left_name = _norm(str(left.get("name") or "")).casefold()
    right_name = _norm(str(right.get("name") or "")).casefold()
    return bool(left_name) and left_name == right_name


def _node_for_name(name: str) -> dict[str, Any]:
    if _is_rohit(name):
        return _unified_author()
    lowered = name.casefold()
    kind = "Organization" if any(marker in lowered for marker in _ORG_MARKERS) else "Person"
    return {"@type": kind, "name": name}


def person_name(entry: Mapping[str, Any]) -> str:
    if str(entry.get("name") or "").strip():
        return str(entry["name"]).strip()
    given = str(entry.get("given-names") or "").strip()
    family = str(entry.get("family-names") or "").strip()
    return f"{given} {family}".strip()


def _string_list(value: Any) -> list[str]:
    if not isinstance(value, list):
        return []
    return [str(item).strip() for item in value if str(item).strip()]


def _append_unique(urls: list[str], url: str) -> None:
    text = url.strip()
    if text and text not in urls:
        urls.append(text)


def _unique(urls: Sequence[str]) -> list[str]:
    out: list[str] = []
    for url in urls:
        _append_unique(out, url)
    return out


def _zenodo_record(item: Any) -> str:
    if isinstance(item, dict):
        return str(item.get("record_id") or item.get("id") or "").strip()
    return str(item).strip()


def _doi_of(item: Any) -> str:
    if isinstance(item, dict):
        return str(item.get("doi") or "").strip()
    return str(item).strip()


def _zenodo_url(record: str) -> str:
    text = record.strip()
    if text.startswith(("http://", "https://")):
        return text
    if text.startswith("10.5281/zenodo."):
        return f"https://doi.org/{text}"
    text = text.removeprefix("zenodo.")
    return f"https://doi.org/10.5281/zenodo.{text}"


def _github_url(repo: str) -> str:
    text = repo.strip().strip("/")
    if not text:
        return ""
    if text.startswith(("http://", "https://")):
        return text
    if text.startswith("github.com/"):
        return f"https://{text}"
    if "/" not in text:
        return ""
    return f"https://github.com/{text}"


def _first_github(urls: Sequence[str]) -> str:
    for url in urls:
        if "github.com/" in url:
            return url
    return ""


def _apply_unset_default(config: Any, name: str, default: Any, unset: tuple[Any, ...]) -> None:
    if user_set(config, name):
        _materialize_config(config, name)
        return
    if _peek_config(config, name) in unset:
        setattr(config, name, default)


def _peek_config(config: Any, name: str) -> Any:
    try:
        return getattr(config, name)
    except AttributeError:
        return None


def _materialize_config(config: Any, name: str) -> None:
    try:
        getattr(config, name)
    except AttributeError:
        overrides = getattr(config, "_overrides", None) or {}
        raw = getattr(config, "_raw_config", None) or {}
        if isinstance(overrides, dict) and name in overrides:
            setattr(config, name, overrides[name])
        elif isinstance(raw, dict) and name in raw:
            setattr(config, name, raw[name])


def user_set(config: Any, name: str) -> bool:
    raw = getattr(config, "_raw_config", None)
    overrides = getattr(config, "_overrides", None)
    if isinstance(raw, dict) and name in raw:
        return True
    return isinstance(overrides, dict) and name in overrides
