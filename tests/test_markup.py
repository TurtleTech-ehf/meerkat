"""Tests for values inside generated documents."""

from __future__ import annotations

import pytest

from meerkat.markup import (
    Markup,
    html,
    latex,
    latex_url,
    link_target,
    one_line,
    rst_code,
    rst_text,
    typst,
    yaml_string,
)

ORG, MARKDOWN = Markup.ORG, Markup.MARKDOWN


def test_a_value_from_elsewhere_starts_no_markup() -> None:
    for plain in ("C++ / Lua, 3.1 (beta)", "linux-64", '#2 "next"!', "größe"):
        assert (ORG.text(plain), MARKDOWN.text(plain), rst_text(plain)) == (plain,) * 3

    assert ORG.text("my_tag") == r"my\under{}tag"
    assert ORG.text("_tag") == "=_tag="
    assert ORG.text("R&D") == "R&D"
    assert ORG.text("v1\n* @@html:<b>@@") == "=v1 * @@html:<b>@@="
    assert ORG.text("[[elisp:(f)][a|b]]") == "=[[elisp:(f)][a%7Cb]]="

    assert MARKDOWN.text("my_tag") == r"my\_tag"
    assert MARKDOWN.text("<img>|`a`") == r"&lt;img&gt;\|\`a\`"
    assert MARKDOWN.text("[a](b)\n{{< c") == r"\[a\](b) \{\{&lt; c"
    assert MARKDOWN.text("&lt; $x$") == "&amp;lt; &#36;x&#36;"
    assert rst_text("v1_ |x|\n.. raw:: html") == r"v1\_ \|x\| .. raw\:\: html"


def test_a_value_stays_on_one_line() -> None:
    assert one_line(" a\r\n\n b\x00\x85c\u2028d ") == "a b c d"
    # JSON can carry half of a surrogate pair, which cannot be written to a file.
    assert one_line("a\ud800b") == "a b"


def test_a_code_span_ends_where_its_value_ends() -> None:
    assert ORG.code("/guide/") == "=/guide/="
    assert ORG.code("eon=2.0") == "~eon=2.0~"
    assert ORG.code("a= @@html:~@@") == "=a%3D @@html:~@@="
    assert ORG.code("a|b") == "=a%7Cb="
    assert MARKDOWN.code("a` <b>|{{< c") == "`a%60 <b>%7C%7B%7B< c`"
    assert rst_code("a`` b") == "``a%60%60 b``"
    assert (ORG.code(" \n"), MARKDOWN.code(" \n")) == ("", "")


def test_manifest_text_stays_in_its_table_cell() -> None:
    assert ORG.cell("a | *b*\nc") == r"a \vert{} *b* c"
    assert MARKDOWN.cell("a | *b*\nc") == r"a \| *b* c"
    # An escaped bar stays escaped once, and an escaped backslash escapes no bar.
    assert MARKDOWN.cell(r"a \| b \\| c") == r"a \| b \\\| c"


@pytest.mark.parametrize(
    ("url", "target"),
    [
        ("HTTPS://example.org/a?b=c:d#e", "HTTPS://example.org/a?b=c:d#e"),
        ("https://example.org/a (b)|]c\n", "https://example.org/a%20%28b%29%7C%5Dc"),
        ("../_static/stats.json", "../_static/stats.json"),
        ("/größe:1", "/gr%C3%B6%C3%9Fe:1"),
        ("", None),
        (" \n", None),
        ("javascript:alert(1)", None),
        ("java\nscript:alert(1)", None),
        ("elisp:(f)", None),
        ("data:text/html,x", None),
        ("https:example.org", None),
        ("file:///etc/passwd", None),
    ],
)
def test_links_lead_to_web_addresses_and_paths_only(url: str, target: str | None) -> None:
    assert link_target(url) == target
    if target is None:
        assert ORG.link("Docs", url) is None
        assert MARKDOWN.link("Docs", url) is None


def test_the_text_of_a_link_does_not_end_it() -> None:
    url = "https://example.org/x"
    assert ORG.link("a_b", url) == r"[[https://example.org/x][a\under{}b]]"
    assert ORG.link("a]][[b", url) == "[[https://example.org/x][=a%5D%5D[[b=]]"
    assert MARKDOWN.link("a](b) <c>", url) == r"[a\](b) &lt;c&gt;](https://example.org/x)"


def test_a_doi_link_keeps_every_character() -> None:
    doi = "10.1002/(SICI)1096<490::AID>3.0.CO;2-P"
    url = "https://doi.org/10.1002/%28SICI%291096%3C490%3A%3AAID%3E3.0.CO%3B2-P"
    assert ORG.doi(doi, doi) == f"[[{url}][{doi}]]"
    assert MARKDOWN.doi(doi, doi) == f"[10.1002/(SICI)1096&lt;490::AID&gt;3.0.CO;2-P]({url})"
    assert (
        MARKDOWN.doi("doi:10.1021/acs.jctc.5c00866", "10.1021/acs.jctc.5c00866")
        == "[doi:10.1021/acs.jctc.5c00866](https://doi.org/10.1021/acs.jctc.5c00866)"
    )


def test_a_source_block_ends_with_its_code() -> None:
    assert (
        ORG.code_block("bibtex", "@misc{a}\n* b\n  #+end_src\n,* c\n")
        == "#+begin_src bibtex\n@misc{a}\n,* b\n  ,#+end_src\n,,* c\n#+end_src"
    )
    assert MARKDOWN.code_block("bibtex", "@misc{a}\n") == "```bibtex\n@misc{a}\n```"
    assert MARKDOWN.code_block("bibtex", "a\n```\nb") == "````bibtex\na\n```\nb\n````"


def test_other_formats_escape_their_own_syntax() -> None:
    assert yaml_string('a "b"\\\n---') == r'"a \"b\"\\\n---"'
    assert html("<a href='x'>\n\"&") == "&lt;a href=&#x27;x&#x27;&gt; &quot;&amp;"
    assert (
        latex("50% \\x{a}_b\n\nc~^")
        == r"50\% \textbackslash{}x\{a\}\_b c\textasciitilde{}\textasciicircum{}"
    )
    assert (
        latex_url("https://example.org/a_b?q=is%3Apr&x=1#c}")
        == r"https://example.org/a\_b?q=is\%3Apr\&x=1\#c\%7D"
    )
    assert latex_url("javascript:alert(1)") is None
    assert typst('a"\n#b\\') == r'a\" #b\\'


def test_a_latex_row_starts_with_its_own_text() -> None:
    assert latex("[a] *b*") == "{[}a] *b*"
    assert latex("*a") == "{*}a"
