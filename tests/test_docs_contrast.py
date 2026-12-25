"""Text on the documentation and project pages reaches 4.5:1 in both modes.

The palettes and rules are read from the published sources.  Values that come
from the theme or from the shared page styles are listed below as they are
before our own rules apply, so removing one of our rules brings back the
colour a reader would then see.
"""

from __future__ import annotations

import re
from itertools import product
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
DOCS_CSS = ROOT / "docs/source/_static/meerkat.css"
SITE = ROOT / "site-svelte/src"
LAYOUT = SITE / "routes/+layout.svelte"
MODES = ("light", "dark")
MINIMUM = 4.5

DOCS_THEME = {
    "light": {
        "--sy-c-text": "#202020",
        "--gray-9": "#8d8d8d",
        "--yue-c-ol-marker": "var(--gray-9)",
        "--syntax-light-comment-special": "#6e7781",
        "--accent-a2": "#00a3460b",
        "--accent-a3": "#00ae4819",
        "--code-block-highlight": "var(--accent-a3)",
        "--sig-name": "#26997b",
        "--sig-typehint": "#3e63dd",
        "surface": "#00000006",
        "code": "#00a3460b",
        "header": "#ffffffcc",
    },
    "dark": {
        "--sy-c-text": "#eeeeee",
        "--gray-9": "#6e6e6e",
        "--yue-c-ol-marker": "var(--gray-9)",
        "--syntax-dark-comment": "#8b949e",
        "--accent-a2": "#27fba60c",
        "--accent-a3": "#02f99920",
        "--code-block-highlight": "var(--accent-a3)",
        "--sig-name": "#27b08b",
        "--sig-typehint": "#3e63dd",
        "surface": "#ffffff09",
        "code": "#27fba60c",
        "header": "#212328cc",
    },
}
# Title colour and strip behind it, for the notices whose title is hardest to read.
LIGHT_NOTICES = {
    "warning": ("#cc4e00", "#ffe8c6"),
    "note": ("#0b73cd", "#dceffc"),
    "tip": ("#1d8254", "#dcf2e1"),
    "hint": ("#0d7c97", "#d2f2f4"),
    "caution": ("#ab6400", "#fef3b0"),
    "error": ("#ce272c", "#fee3e3"),
    "attention": ("#cb1a61", "#fee1e9"),
}
SITE_BASE = {
    "light": {
        "--text": "#1a2e1f",
        "--on-primary": "#ffffff",
        "--code-bg": "#0d1f14",
        "--code-text": "#d4d4d4",
    },
    "dark": {
        "--text": "#e0e8e2",
        "--on-primary": "#0a140e",
        "--code-bg": "#0a140e",
        "--code-text": "#d4d4d4",
    },
}

Color = tuple[float, float, float, float]


def rules(css: str) -> list[tuple[str, dict[str, str]]]:
    """Every innermost ``selector { declarations }`` in source order."""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    found = []
    for selector, body in re.findall(r"([^{}]+)\{([^{}]*)\}", css):
        pairs = (line.split(":", 1) for line in body.split(";") if ":" in line)
        found.append((" ".join(selector.split()), {k.strip(): v.strip() for k, v in pairs}))
    return found


def style(path: Path) -> str:
    """The page's own CSS, with Svelte's ``:global(...)`` wrappers removed."""
    css = "\n".join(re.findall(r"<style>(.*?)</style>", path.read_text(encoding="utf-8"), re.S))
    return re.sub(r":global\(((?:[^()]|\([^()]*\))*)\)", r"\1", css)


def merged(css: str) -> dict[str, dict[str, str]]:
    found: dict[str, dict[str, str]] = {}
    for selector, declared in rules(css):
        found.setdefault(selector, {}).update(declared)
    return found


def color(value: str, tokens: dict[str, str]) -> Color:
    value = value.strip()
    if match := re.fullmatch(r"var\((--[\w-]+)\)", value):
        return color(tokens[match[1]], tokens)
    if match := re.fullmatch(r"color-mix\(in srgb, (.+) ([\d.]+)%, transparent\)", value):
        red, green, blue, alpha = color(match[1], tokens)
        return red, green, blue, alpha * float(match[2]) / 100
    value = {"white": "#ffffff", "transparent": "#00000000"}.get(value, value)
    digits = value.removeprefix("#")
    if len(digits) == 3:
        digits = "".join(2 * d for d in digits)
    digits = digits.ljust(8, "f")
    red, green, blue, alpha = (int(digits[i : i + 2], 16) for i in (0, 2, 4, 6))
    return red, green, blue, alpha / 255


def over(front: Color, back: Color, opacity: float = 1.0) -> Color:
    alpha = front[3] * opacity
    red, green, blue = (f * alpha + b * (1 - alpha) for f, b in zip(front[:3], back[:3], strict=True))
    return red, green, blue, 1.0


def luminance(value: Color) -> float:
    red, green, blue = (
        c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in (v / 255 for v in value[:3])
    )
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(text: Color, back: Color) -> float:
    dark, light = sorted((luminance(over(text, back)), luminance(back)))
    return (light + 0.05) / (dark + 0.05)


def docs_tokens(mode: str) -> dict[str, str]:
    tokens = dict(DOCS_THEME[mode])
    for selector, declared in rules(DOCS_CSS.read_text(encoding="utf-8")):
        only = "dark" if "html.dark" in selector else "light" if "html:not(.dark)" in selector else None
        if only in (None, mode):
            tokens.update({k: v for k, v in declared.items() if k.startswith("--")})
    return tokens


def last_declared(css: str, selector: str, prop: str, default: str) -> str:
    """The value our own rule gives ``prop``, or what applies without one."""
    for found, declared in rules(css):
        if any(part.strip().endswith(selector) for part in found.split(",")):
            default = declared.get(prop, default)
    return default


def site_tokens(mode: str, system: bool = False) -> dict[str, str]:
    palettes = {selector: declared for selector, declared in rules(style(LAYOUT)) if "--bg" in declared}
    tokens = {**SITE_BASE[mode], **palettes[":root"]}
    if mode == "dark":
        chosen = ":not([data-theme])" if system else '[data-theme="dark"]'
        tokens.update(palettes[f"html:root{chosen}"])
    return tokens


def test_contrast_of_known_colours():
    black, white, grey = (color(v, {}) for v in ("#000", "#fff", "#777777"))
    assert contrast(black, white) == pytest.approx(21)
    assert contrast(grey, white) == pytest.approx(4.48, abs=0.01)
    assert contrast(color("#00000080", {}), white) == pytest.approx(3.98, abs=0.05)


@pytest.mark.parametrize("mode", MODES)
def test_docs_text_colours_are_readable(mode):
    tokens = docs_tokens(mode)
    page = color("var(--sy-c-background)", tokens)
    code = over(color(tokens["code"], tokens), page)
    low = {}
    for name in ("--sy-c-text", "--sy-c-heading", "--sy-c-light", "--sy-c-link", "--sy-c-link-hover"):
        low[name] = contrast(color(tokens[name], tokens), page)
    low["list numbers"] = contrast(color(tokens["--yue-c-ol-marker"], tokens), page)
    for name in ("--sig-name", "--sig-typehint"):
        low[name] = contrast(color(tokens[name], tokens), page)
    marked = over(color(tokens["--code-block-highlight"], tokens), code)
    for name in (n for n in tokens if n.startswith("--syntax-")):
        low[name] = contrast(color(tokens[name], tokens), code)
        low[name, "marked line"] = contrast(color(tokens[name], tokens), marked)
    assert {k: round(v, 2) for k, v in low.items() if v < MINIMUM} == {}


@pytest.mark.parametrize("mode", MODES)
def test_docs_search_hint_is_readable(mode):
    tokens = docs_tokens(mode)
    css = DOCS_CSS.read_text(encoding="utf-8")
    half = "color-mix(in srgb, var(--sy-c-text) 50%, transparent)"
    hint = color(last_declared(css, "::placeholder", "color", half), tokens)
    page = color("var(--sy-c-background)", tokens)
    for bar in (page, over(color(tokens["header"], tokens), page)):
        assert contrast(hint, over(color(tokens["surface"], tokens), bar)) >= MINIMUM


@pytest.mark.parametrize("mode", MODES)
def test_docs_heading_links_are_readable(mode):
    tokens = docs_tokens(mode)
    css = DOCS_CSS.read_text(encoding="utf-8")
    page = color("var(--sy-c-background)", tokens)
    opacity = float(last_declared(css, "a.headerlink", "opacity", "0.5"))
    assert contrast(over(color("var(--sy-c-light)", tokens), page, opacity), page) >= MINIMUM


@pytest.mark.parametrize("notice", LIGHT_NOTICES)
def test_docs_notice_titles_are_readable(notice):
    tokens = docs_tokens("light")
    title, strip = LIGHT_NOTICES[notice]
    css = DOCS_CSS.read_text(encoding="utf-8")
    title = last_declared(css, "p.admonition-title", "color", title)
    assert contrast(color(title, tokens), color(strip, tokens)) >= MINIMUM


def test_system_and_chosen_dark_palettes_are_the_same():
    assert site_tokens("dark") == site_tokens("dark", system=True)


@pytest.mark.parametrize("mode", MODES)
def test_site_text_colours_are_readable(mode):
    tokens = site_tokens(mode)
    texts = ("--text", "--text-muted", "--heading", "--primary", "--accent")
    surfaces = ("--bg", "--surface-warm", "--surface-warm-light")
    pairs = [*product(texts, surfaces), *product(("--on-primary",), ("--primary", "--primary-light", "--accent"))]
    low = {p: contrast(color(tokens[p[0]], tokens), color(tokens[p[1]], tokens)) for p in pairs}
    assert {k: round(v, 2) for k, v in low.items() if v < MINIMUM} == {}


@pytest.mark.parametrize("mode", MODES)
def test_site_hints_and_separators_are_readable(mode):
    tokens = site_tokens(mode)
    page = color("var(--bg)", tokens)
    css = style(LAYOUT)
    hint = last_declared(css, "::placeholder", "color", "#757575")
    assert contrast(color(hint, tokens), page) >= MINIMUM
    opacity = float(last_declared(css, ".product-footer .sep", "opacity", "0.4"))
    assert contrast(over(color("var(--text-muted)", tokens), page, opacity), page) >= MINIMUM


@pytest.mark.parametrize("mode", MODES)
@pytest.mark.parametrize("path", sorted(SITE.rglob("*.svelte")), ids=lambda p: p.relative_to(SITE).as_posix())
def test_site_rules_with_text_and_background_are_readable(path, mode):
    tokens = site_tokens(mode)
    low = {}
    for selector, declared in rules(style(path)):
        tokens.update({k: v for k, v in declared.items() if k.startswith("--") and path != LAYOUT})
        back = declared.get("background", "")
        if "color" not in declared or not back or "gradient" in back or declared["color"] == "inherit":
            continue
        if path.name == "Portfolio.svelte" and back == "transparent":
            continue  # sits on the panel's own background, see the next test
        for surface in ("--bg", "--surface-warm", "--surface-warm-light"):
            base = over(color(back, tokens), color(tokens[surface], tokens))
            low[selector, surface] = contrast(color(declared["color"], tokens), base)
    assert {k: round(v, 2) for k, v in low.items() if v < MINIMUM} == {}


def test_portfolio_panel_text_is_readable():
    declared = merged(style(SITE / "lib/Portfolio.svelte"))
    tokens = declared[".portfolio"]
    panel, buttons = (color(declared[s]["background"], tokens) for s in (".portfolio", ".metrics"))
    for name in ("--paper", "--pale", "--gold"):
        assert contrast(color(tokens[name], tokens), panel) >= MINIMUM
    assert contrast(color(declared["button"]["color"], tokens), buttons) >= MINIMUM


def test_missing_page_text_is_readable():
    declared = merged(style(ROOT / "site-svelte/static/404.html"))
    tokens = declared[":root"]
    for name in ("--text", "--heading", "--muted"):
        assert contrast(color(tokens[name], tokens), color(tokens["--bg"], tokens)) >= MINIMUM


@pytest.mark.parametrize("name", ["antics", "meerkat", "ookcite", "snapper"])
def test_badge_text_is_readable(name):
    path = ROOT / f"src/meerkat/sphinx_site/static/badges/{name}-badge.svg"
    svg = path.read_text(encoding="utf-8")
    plate = re.search(r'<rect[^>]*\bfill="(#\w+)"', svg)[1]
    texts = re.findall(r'<(?:text|tspan)[^>]*\bfill="(#\w+)"', svg)
    assert len(texts) == 2
    for text in texts:
        assert contrast(color(text, {}), color(plate, {})) >= MINIMUM
