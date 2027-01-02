"""One Sphinx set-up for every documentation site.

    extensions = ["meerkat.sphinx_site"]

``CITATION.cff`` gives the name, the people, the version and the addresses of a project, and
``meerkat.toml`` its statistics. The pages below ``docs/orgmode`` are written beside ``conf.py``
before Sphinx looks for its sources. A value that ``conf.py`` sets itself wins.
"""

from __future__ import annotations

import html
import json
import os
import re
import shutil
import subprocess
import sys
from collections.abc import Callable, Iterator
from importlib import metadata
from pathlib import Path, PurePosixPath
from typing import Any
from urllib.parse import urlsplit

from docutils import nodes
from sphinx.errors import ExtensionError
from sphinx.util.osutil import relative_uri

from meerkat import __version__
from meerkat.sphinx_discoverability import (
    antics_share_url_from_meerkat_toml,
    canonical_url,
    clip_description,
    counts_visits,
    ecosystem_nav_links,
    extract_page_description,
    person_name,
    project_facts,
    read_manifest,
    script_tags,
    source_candidates,
    user_set,
)
from meerkat.sphinx_site.api_links import doxygen_targets, page_links
from meerkat.sphinx_site.changelog import is_written_here, write_changelog
from meerkat.sphinx_site.figures import pair_pictures
from meerkat.sphinx_site.hero import Hero
from meerkat.sphinx_site.org import write_pages
from meerkat.sphinx_site.pins import cache, write_pinned

_HERE = Path(__file__).resolve().parent
_FONTS = _HERE / "fonts.pin"
_MERMAID = _HERE / "mermaid.pin"
_FONT_TEMPLATE = "partials/webfonts.html"
_REPORTS = "https://scimap.rgoswami.me/reports"
_ANTICS = "https://antics.turtletech.us/"
_DOXYREST = Path(sys.prefix, "share", "doxyrest", "sphinx")

_EXTENSIONS = (
    "sphinx.ext.intersphinx",
    "sphinx.ext.mathjax",
    "sphinx_copybutton",
    "sphinx_design",
    "meerkat.sphinx_discoverability",
)
_SETTINGS = {
    "html_theme": "shibuya",
    "html_show_sourcelink": False,
    "html_sidebars": {
        "**": ["sidebars/localtoc.html", "sidebars/repo-stats.html", "sidebars/edit-this-page.html"]
    },
    "copybutton_prompt_text": r"\$ |>>> |\.\.\. ",
    "copybutton_prompt_is_regexp": True,
    "smartquotes_action": "qe",
    "intersphinx_timeout": 30,
    "meerkat_snapper_enable": True,
    "meerkat_snapper_engine": "wasm",
    "meerkat_webmcp_enable": True,
}
_FOR_EXTENSION = {
    "sphinx_ookcite": {"ookcite_strict": True, "ookcite_timeout": 25.0},
    "sphinxcontrib.bibtex": {"bibtex_bibfiles": ["references.bib"]},
    "sphinxcontrib_rust": {"rust_generate_mode": "always"},
}
_THEME = {
    "accent_color": "teal",
    "dark_code": True,
    "globaltoc_expand_depth": 1,
    "show_ai_links": False,
}
_PARTS = {
    "Get started": ("getting-started", "get-started", "quickstart"),
    "Tutorials": ("tutorials/index", "tutorials", "tutorial", "tutorials/"),
    "How-to": ("howto/index", "howto", "howto/"),
    "Reference": ("reference/index", "reference", "reference/"),
    "Explanation": ("explanation/index", "explanation", "explanation/"),
}
_BADGES = (
    ("antics", "Stats by Antics", 172),
    ("meerkat", "Tracked with Meerkat", 188),
    ("ookcite", "Cite with OokCite", 172),
    ("snapper", "Read with Snapper", 172),
)
_STATISTICS = ("stats", "reference/stats")
_CITATION = (
    "citation",
    "citing",
    "howto/cite",
    "reference/citation",
    "reference/citing",
    "explanation/citation",
)
_REDIRECT = re.compile(r"""<meta\b[^>]*http-equiv=["']?refresh\b""", re.IGNORECASE)
_FOREIGN_FONT = re.compile(r"""@font-face\s*\{[^{}]*url\(\s*["']?https?://[^{}]*\}""")


def setup(app: Any) -> dict[str, Any]:
    """Load the extensions of every site, and fill in what the project files say."""
    if _DOXYREST.is_dir():  # doxyrest and cpplexer, which no Python package holds
        sys.path.append(str(_DOXYREST))
    for extension in _EXTENSIONS:
        app.setup_extension(extension)
    if app.config.html_baseurl or project_facts(app)[1].get("url"):
        app.setup_extension("sphinx_sitemap")
    if "myst_nb" not in app.config.extensions:  # which reads Markdown itself
        app.setup_extension("myst_parser")
    app.add_directive("hero", Hero)
    app.add_config_value("meerkat_nav_links", [], "html")
    app.add_config_value("meerkat_api_pages", {}, "html")
    app.add_config_value("meerkat_changelog_page", "changelog", "env", str)
    app.add_config_value("meerkat_webmcp_enable", True, "html")
    app.connect("config-inited", _on_config_inited, priority=100)
    app.connect("builder-inited", _on_builder_inited)
    app.connect("doctree-read", pair_pictures, priority=100)  # before the images are collected
    app.connect("doctree-resolved", _on_doctree_resolved)
    app.connect("html-collect-pages", _on_collect_pages)
    app.connect("html-page-context", _on_page_context, priority=700)
    app.connect("build-finished", _on_build_finished)
    app.add_js_file("meerkat-icons.js", priority=100)  # before the script of the theme
    app.add_css_file("meerkat-site.css")
    if "sphinx_ookcite" in app.config.extensions:
        app.add_css_file("meerkat-ookcite.css")
    app.add_css_file("meerkat-services.css")
    return {"version": __version__, "parallel_read_safe": True, "parallel_write_safe": True}


def _on_config_inited(app: Any, config: Any) -> None:
    """Fill in the settings before Sphinx itself looks at them."""
    root, cff, _ = project_facts(app)
    source, here = Path(app.srcdir), Path(app.confdir)
    for pages in (root / "docs/orgmode", root / "doc/orgmode"):
        if pages.is_dir():
            write_pages(pages, source)
    repository = str(cff.get("repository-code") or "").removesuffix("/").removesuffix(".git")
    app._meerkat_changelog = _write_changelog(config, root, source, repository)
    for pin in sorted({*(root / "docs").glob("*.pin"), *here.glob("*.pin")}):
        write_pinned(pin, source / f"_{pin.stem}")
    citation = root / "CITATION.cff"
    if "sphinx_ookcite" in config.extensions and citation.is_file():
        _copy(citation, source)  # the extension reads no file outside of the manual

    def static(*names: str) -> str:
        places = (f"_static/{folder}{name}" for name in names for folder in ("", "favicons/"))
        return next((place for place in places if (here / place).is_file()), "")

    name = str(cff.get("title") or "").partition(":")[0]
    people = ", ".join(person_name(person) for person in cff.get("authors") or [])
    version = str(cff.get("version") or "")
    address = str(cff.get("url") or "").rstrip("/")
    manifest = read_manifest(root / "meerkat.toml")
    antics = manifest.get("antics", {})
    snapshot = root / manifest.get("output", {}).get("json", "docs/source/_static/stats.json")
    if snapshot.is_file():
        config.rst_epilog = f"{config.rst_epilog or ''}\n{_numbers(snapshot)}"
    found = {
        **_SETTINGS,
        "project": name,
        "html_title": name,
        "author": people,
        "copyright": people and f"%Y, {people}",
        "version": version,
        "release": version,
        "html_baseurl": address and f"{address}/",
        "html_favicon": static("favicon.svg", "favicon.ico", "favicon.png"),
        "html_css_files": [Path(name).name for name in [static("custom.css")] if name],
        "templates_path": [name for name in ["_templates"] if (here / name).is_dir()],
        "html_static_path": [name for name in ["_static"] if (here / name).is_dir()],
        "meerkat_og_image": static("og-card.png", "og-image.png", "og.png"),
        "meerkat_og_image_alt": str(cff.get("title") or ""),
        "meerkat_antics_token": str(antics.get("site_token") or ""),
    }
    for extension, settings in _FOR_EXTENSION.items():
        if extension in config.extensions:
            found.update(settings)
    if "sphinxcontrib_rust" in config.extensions:
        found["rust_doc_dir"] = str(source / "crates")
        found["rust_rustdocgen"] = _rustdocgen()
        config.rust_crates = {
            crate: str((here / path).resolve()) for crate, path in config.rust_crates.items()
        }
    for setting, value in found.items():
        if value != "" and not user_set(config, setting):
            setattr(config, setting, value)

    icons = {
        "apple-touch-icon": static("apple-touch-icon.png"),
        "manifest": static("site.webmanifest"),
    }
    app._meerkat_icons = {rel: path for rel, path in icons.items() if path}
    config.templates_path = [*config.templates_path, str(_HERE / "templates")]
    config.html_static_path = [*config.html_static_path, str(_HERE / "static")]
    owner, _, repo = urlsplit(repository).path.strip("/").partition("/")
    logos = {"light_logo": static("logo-light.svg"), "dark_logo": static("logo-dark.svg")}
    app._meerkat_own_menu = "nav_links" in config.html_theme_options
    config.html_theme_options = {
        **_THEME,
        **(logos if all(logos.values()) else {}),
        "github_url": repository,
        "nav_links": [
            *config.meerkat_nav_links,
            ecosystem_nav_links(exclude={config.html_baseurl or ""}),
        ],
        **config.html_theme_options,
    }
    config.html_context = {
        "source_type": "github",
        "source_user": owner,
        "source_repo": repo,
        "source_version": "main",
        **config.html_context,
    }


def _numbers(snapshot: Path) -> str:
    """A name for each number that ``meerkat fetch`` wrote, such as ``|github.release_count|``."""

    def names(table: dict[str, Any], place: str) -> Iterator[str]:
        for key, value in table.items():
            if isinstance(value, dict):
                yield from names(value, f"{place}{key}.")
            elif isinstance(value, int | float):
                yield f".. |{place}{key}| replace:: {value:,}\n"

    table = json.loads(snapshot.read_text(encoding="utf-8"))
    day = str(table.get("updated_utc"))[:10]
    return f".. |updated_utc| replace:: {day}\n{''.join(names(table, ''))}"


def _copy(path: Path, folder: Path) -> None:
    """Copy a file, unless the copy is equal: a new date makes Sphinx read its pages again."""
    copy, content = folder / path.name, path.read_bytes()
    if not copy.is_file() or copy.read_bytes() != content:
        copy.write_bytes(content)


def _rustdocgen() -> str:
    """The program that ``sphinxcontrib_rust`` calls. It has to be of the same version."""
    if found := shutil.which("sphinx-rustdocgen"):
        return found
    crate = f"sphinx-rustdocgen@{metadata.version('sphinxcontrib-rust')}"
    place = cache() / crate
    program = place / "bin" / "sphinx-rustdocgen"
    if not program.is_file():
        command = ["cargo", "install", "--quiet", "--locked", "--root", str(place), crate]
        subprocess.run(command, check=True)
    return str(program)


def _write_changelog(config: Any, root: Path, source: Path, repository: str) -> str:
    """The name of the page that was written from ``CHANGELOG.md``, or nothing.

    A manual that has a page of that name keeps it.
    """
    name, changelog = config.meerkat_changelog_page, root / "CHANGELOG.md"
    page = source / f"{name}.md"
    own = [source / f"{name}{kind}" for kind in (".rst", ".md", ".ipynb")]
    if not name or not changelog.is_file():
        return ""
    if any(path.is_file() and not (path == page and is_written_here(page)) for path in own):
        return ""
    write_changelog(changelog, page, repository)
    return name


def _parts(app: Any) -> Iterator[dict[str, str]]:
    """The parts that the manual has. A folder without an index begins with its first page."""
    contents = app.env.toctree_includes.get(app.config.root_doc, [])
    for title, places in _PARTS.items():
        for place in places:
            folder = place.endswith("/")
            pages = [page for page in contents if page.startswith(place)] if folder else [place]
            if pages and pages[0] in app.env.found_docs:
                yield {"title": title, "url": pages[0]}
                break


def _on_builder_inited(app: Any) -> None:
    """Learn what Git tracks, and bring the files that a page would ask another host for.

    A reader cannot change the source of a page that a tool writes.
    """
    root = project_facts(app)[0]
    listed = subprocess.run(
        ["git", "-C", root, "ls-files", "-z"], check=False, capture_output=True, text=True
    )
    app._meerkat_tracked = frozenset(listed.stdout.split("\0"))
    if app.builder.format != "html":
        return
    if app.config.meerkat_antics_token:
        app.add_js_file("meerkat-events.js", loading_method="defer")
    if app.config.meerkat_webmcp_enable:
        app.add_js_file("meerkat-webmcp.js", loading_method="defer")
    static = Path(app.doctreedir, "meerkat")
    app.config.html_static_path = [*app.config.html_static_path, str(static)]
    static.mkdir(parents=True, exist_ok=True)
    own = [Path(app.confdir, folder, _FONT_TEMPLATE) for folder in app.config.templates_path[:-1]]
    if not any(path.is_file() for path in own):
        write_pinned(_FONTS, static / "fonts")
        for style in sorted(static.glob("fonts/*/*.css")):
            app.add_css_file(style.relative_to(static).as_posix())
    if "sphinxcontrib.mermaid" in app.config.extensions and not app.config.mermaid_use_local:
        write_pinned(_MERMAID, static / "mermaid")
        script = next(static.glob("mermaid/*/dist/mermaid.min.js"))
        module = script.with_name("mermaid.mjs")
        module.write_text(
            script.read_text(encoding="utf-8") + "export default globalThis.mermaid;\n",
            encoding="utf-8",
        )
        app.config.mermaid_use_local = module.relative_to(static).as_posix()


def _on_doctree_resolved(app: Any, doctree: nodes.document, docname: str) -> None:
    """Take back the names that Shibuya copies to the scroll box around a table or an equation.

    A name that stands twice on a page is not valid, and a link would lead to the box.
    """
    for box in doctree.findall(nodes.container):
        if len(box) == 1 and isinstance(box[0], nodes.table | nodes.math_block):
            box["ids"] = [name for name in box["ids"] if name not in box[0]["ids"]]


def _on_collect_pages(app: Any) -> Iterator[tuple[str, dict[str, Any], str]]:
    if "404" not in app.env.found_docs:
        context = {
            "title": "Page not found",
            "body": "<h1>Page not found</h1>\n<p>There is no page at this address.</p>",
            "meta": {"layout": "404"},
        }
        yield "404", context, "page.html"
    for folder, pages in _api_folders(app):
        if not (pages / "index.html").is_file():
            names = [page.parent.name for page in sorted(pages.glob("*/index.html"))]
            entries = "".join(f'<li><a href="{name}/index.html">{name}</a></li>' for name in names)
            context = {
                "title": "API",
                "body": f"<h1>API</h1>\n<ul>{entries}</ul>",
                "meta": {"layout": "simple"},
            }
            yield f"{folder}/index", context, "page.html"


def _api_folders(app: Any) -> Iterator[tuple[str, Path]]:
    """The folders of the site that another generator fills, each with the folder it wrote."""
    for folder, written in app.config.meerkat_api_pages.items():
        pages = project_facts(app)[0] / written
        if not pages.is_dir():
            raise ExtensionError(
                f"meerkat_api_pages: {written} has to be written before the manual"
            )
        yield folder, pages


def _on_page_context(
    app: Any, pagename: str, templatename: str, context: dict[str, Any], doctree: Any
) -> None:
    """Add the parts of the manual, the icons and the links of the foot."""
    root = project_facts(app)[0]
    if not app._meerkat_own_menu:
        links = context.get("theme_nav_links", [])
        configured = {item.get("url") for item in links if not item.get("resource")}
        parts = [part for part in _parts(app) if part["url"] not in configured]
        context["theme_nav_links"] = [*parts, *links]
    options = app.config.html_context
    sources = [path for path in source_candidates(root, pagename) if path in app._meerkat_tracked]
    if pagename == app._meerkat_changelog:
        sources = ["CHANGELOG.md"]
    link = (
        "https://github.com/{source_user}/{source_repo}/blob/{source_version}/".format(**options)
        + sources[0]
        if sources and options["source_repo"]
        else None
    )
    context["edit_source_link"] = lambda _filename: link

    icons = "".join(
        f'<link rel="{rel}" href="{context["pathto"](path, 1)}" />\n'
        for rel, path in app._meerkat_icons.items()
    )
    if "meerkat_head_tags" in context:
        context["metatags"] = context["meerkat_head_tags"] = context["metatags"] + icons

    # The script of doxyrest asks for jQuery, which no page has. The style sheet marks a target.
    context["script_files"] = [
        script
        for script in context["script_files"]
        if Path(str(getattr(script, "filename", ""))).name != "target-highlight.js"
    ]
    context["meerkat_services"] = _services(app, context["pathto"], pagename)


def _services(app: Any, pathto: Callable[..., str], pagename: str = "") -> list[dict[str, Any]]:
    """The badges at the foot of a page, with the places that they lead to from there."""
    manifest = project_facts(app)[0] / "meerkat.toml"
    project = read_manifest(manifest).get("project", {})
    slug = str(project.get("slug") or app.config.html_context["source_repo"]).replace(".", "-")

    def place(pages: tuple[str, ...], part: str) -> str:
        """The first of ``pages`` that the manual has, or else a part of the SciMap report."""
        for page in pages:
            if page in app.env.found_docs and page != pagename:
                return pathto(page)
        return slug and f"{_REPORTS}/{slug}#{part}"

    # The counter puts the switch for a reader beside this badge, so a manual that counts has it.
    counter = _ANTICS if counts_visits(app.config) else ""
    links = {
        "antics": antics_share_url_from_meerkat_toml(manifest) or counter,
        "meerkat": place(_STATISTICS, "adoption"),
        "ookcite": place(_CITATION, "citation"),
        "snapper": "https://snapper.turtletech.us/community/",
    }
    return [
        {"url": links[badge], "badge": badge, "words": words, "width": width}
        for badge, words, width in _BADGES
        if links[badge]
    ]


def _on_build_finished(app: Any, exception: BaseException | None) -> None:
    """Write the text files, and make the error page work at an address of any depth.

    The theme's rule for a font of another host goes: a policy may refuse that host, and
    the browser then reports the rule on every page.
    """
    if exception is not None or app.builder.name not in {"html", "dirhtml"}:
        return
    _write_texts(app)
    _copy_api_pages(app)
    theme = Path(app.outdir) / "_static" / "shibuya.css"
    if theme.is_file():  # a project can name a theme of its own
        styles = theme.read_text(encoding="utf-8")
        theme.write_text(_FOREIGN_FONT.sub("", styles), encoding="utf-8")
    page = Path(app.outdir) / "404.html"
    text = page.read_text(encoding="utf-8")
    if app.config.html_baseurl and "<base " not in text:
        base = f'<head>\n  <base href="{canonical_url(app.config.html_baseurl, "index")}">'
        page.write_text(text.replace("<head>", base, 1), encoding="utf-8")


def _copy_api_pages(app: Any) -> None:
    """Add the manual's scripts and footer to API pages. Keep Doxygen's crawl index intact."""
    for folder, pages in _api_folders(app):
        for here, _, names in os.walk(pages):
            place = PurePosixPath(folder, Path(here).relative_to(pages).as_posix())
            (Path(app.outdir) / place).mkdir(parents=True, exist_ok=True)
            head, foot = _head_and_foot(app, f"{place}/")
            targets = doxygen_targets(Path(here), names)
            for name in names:
                copy = Path(app.outdir) / place / name
                shutil.copyfile(Path(here, name), copy)
                if copy.suffix == ".html" and name != "doxygen_crawl.html":
                    text = copy.read_text(encoding="utf-8")
                    text = page_links(text, Path(here, name), pages, targets)
                    copy.write_text(_with_foot(text, head, foot), encoding="utf-8")


def _head_and_foot(app: Any, folder: str) -> tuple[str, str]:
    """What the pages of a folder of the site, which Sphinx did not write, get from the manual."""

    def pathto(target: str, resource: int = 0) -> str:
        return relative_uri(folder, target if resource else app.builder.get_target_uri(target))

    style = f'<link rel="stylesheet" href="{pathto("_static/meerkat-services.css", 1)}">\n'
    extra_head = ""
    color_scheme = str(getattr(app.config, "meerkat_color_scheme", "") or "").strip()
    if color_scheme:
        extra_head += f'<meta name="color-scheme" content="{html.escape(color_scheme, quote=True)}" />\n'
    if getattr(app.config, "meerkat_webmcp_enable", False):
        extra_head += f'<script defer src="{pathto("_static/meerkat-webmcp.js", 1)}"></script>\n'
    context = {"pathto": pathto, "meerkat_services": _services(app, pathto)}
    foot = app.builder.templates.render("partials/meerkat-services.html", context)
    return extra_head + script_tags(app.config) + style, f"<footer>\n{foot}\n</footer>\n"


def _with_foot(text: str, head: str, foot: str) -> str:
    """``text`` with ``head`` in its head and ``foot`` below its content. A redirect stays."""
    top, end_of_top, rest = text.partition("</head>")
    content, end, last = rest.rpartition("</main>" if "</main>" in rest else "</body>")
    if not end or _REDIRECT.search(top):
        return text
    return f"{top}{head}{end_of_top}{content}{foot}{end}{last}"


def _write_texts(app: Any) -> None:
    """Write ``llms.txt``, which names every page, and ``llms-full.txt``, which holds them all."""
    config, env = app.config, app.env
    root, cff, _ = project_facts(app)
    summary = config.meerkat_site_description or clip_description(str(cff.get("abstract") or ""))
    names = [f"# {config.project}", f"> {summary}" if summary else "", "## Pages"]
    texts = names[:2]
    pages = []
    for page in sorted(env.found_docs - {"404"}, key=lambda page: (page != "index", page)):
        title = env.titles[page].astext()
        address = canonical_url(
            config.html_baseurl or "",
            page,
            config.meerkat_clean_urls,
            dirhtml=app.builder.name == "dirhtml",
        )
        known = str(env.metadata[page].get("description") or "")
        about = extract_page_description(page, title, env.get_doctree(page), "", known)
        pages.append(f"- [{title}]({address})" + (f": {about}" if about else ""))
        for source in source_candidates(root, page)[:1]:
            text = (root / source).read_text(encoding="utf-8").strip()
            texts.append(f"---\nTitle: {title}\nAddress: {address}\n\n{text}")
    own = {Path(path).name for path in config.html_extra_path}
    for name, parts in (("llms.txt", [*names, "\n".join(pages)]), ("llms-full.txt", texts)):
        if name not in own:
            text = "\n\n".join(part for part in parts if part)
            (Path(app.outdir) / name).write_text(text + "\n", encoding="utf-8")
