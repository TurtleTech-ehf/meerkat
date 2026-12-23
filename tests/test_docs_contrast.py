"""Text on the documentation pages reaches 4.5:1 in both modes.

The palettes and rules are read from the published sources.  Values that come
from the theme are listed below as they are
before our own rules apply, so removing one of our rules brings back the
colour a reader would then see.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
DOCS_CSS = ROOT / "docs/source/_static/meerkat.css"
MODES = ("light", "dark")
MINIMUM = 4.5

DOCS_THEME = {
    "light": {
        "--sy-c-text": "#202020",
        "--gray-9": "#8d8d8d",
        "--yue-c-ol-marker": "var(--gray-9)",
        "--syntax-light-comment-special": "#6e7781",
        "surface": "#00000006",
        "code": "#00a3460b",
        "header": "#ffffffcc",
    },
    "dark": {
        "--sy-c-text": "#eeeeee",
        "--gray-9": "#6e6e6e",
        "--yue-c-ol-marker": "var(--gray-9)",
        "--syntax-dark-comment": "#8b949e",
        "surface": "#ffffff09",
        "code": "#27fba60c",
        "header": "#212328cc",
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
    for name in (n for n in tokens if n.startswith("--syntax-")):
        low[name] = contrast(color(tokens[name], tokens), code)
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
