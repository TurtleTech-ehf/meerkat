"""Values inside generated documents.

Pages and CV components mix text of the project's own manifest with values from registries, from
the reports of other sites and from visitors (page paths). Manifest text may carry inline markup.
Every other value is shown as it is: it starts no link, macro, export snippet or raw HTML, and it
stays in its line and in its table cell.
"""

from __future__ import annotations

import enum
import json
import re
from html import escape
from urllib.parse import quote

# Punctuation without a meaning inside a line of Org, Markdown or reStructuredText.
_PLAIN = " .,;-+/()#%'\"!?"
# Control characters, and halves of surrogate pairs, which no file can hold.
_CONTROL = re.compile(r"[\x00-\x1f\x7f-\x9f\ud800-\udfff]")
_ENDS_A_LINK = re.compile(r"""[^\x21-\x7e]|["<>\\^`{|}\[\]()]""")
_REFERENCES = {"&": "&amp;", "<": "&lt;", ">": "&gt;"}
_IN_A_SPAN = str.maketrans({"`": "%60", "{": "%7B", "|": "%7C", "}": "%7D"})
_LATEX = str.maketrans(
    {
        "\\": r"\textbackslash{}",
        "~": r"\textasciitilde{}",
        "^": r"\textasciicircum{}",
        "[": "{[}",
        **{char: f"\\{char}" for char in "&%$#_{}"},
    }
)


class Markup(enum.Enum):
    """The markup language of a page."""

    ORG = "org"
    MARKDOWN = "markdown"

    def text(self, text: str) -> str:
        """A value that is no markup, shown as it is."""
        text = one_line(text)
        if self is Markup.MARKDOWN:
            return _markdown_text(text)
        shown = _org_text(text, "&")
        return self.code(text) if shown is None else shown

    def code(self, text: str) -> str:
        """``text`` in a code span, or nothing when it is empty."""
        text = one_line(text).translate(_IN_A_SPAN)
        if not text:
            return ""
        if self is Markup.MARKDOWN:
            return f"`{text}`"
        # An inner mark before a space or a period would end the span.
        if "=" in text and "~" not in text:
            return f"~{text}~"
        return f"={text.replace('=', '%3D')}="

    def cell(self, text: str) -> str:
        """Manifest text in one table cell. Its inline markup is kept."""
        text = one_line(text)
        if self is Markup.ORG:
            return text.replace("|", r"\vert{}")
        # A bar behind a backslash is escaped already.
        return re.sub(r"\\.|\|", lambda m: r"\|" if m[0] == "|" else m[0], text)

    def link(self, label: str, url: str) -> str | None:
        """A link to ``url``, or ``None`` when that is neither a web address nor a path."""
        target = link_target(url)
        return None if target is None else self._link_to(label, target)

    def doi(self, label: str, doi: str) -> str:
        """A link to the work that ``doi`` names."""
        return self._link_to(label, f"https://doi.org/{quote(one_line(doi), safe='/')}")

    def _link_to(self, label: str, url: str) -> str:
        label = one_line(label)
        if self is Markup.MARKDOWN:
            return f"[{_markdown_text(label, ':')}]({url})"
        # No further link, target or timestamp starts inside the text of a link, but the first
        # pair of closing brackets ends it, also in a code span.
        shown = _org_text(label, "&:<>")
        if shown is None:
            shown = self.code(label).replace("]", "%5D")
        return f"[[{url}][{shown}]]"

    def code_block(self, language: str, code: str) -> str:
        """``code`` as a source block."""
        code = code.rstrip()
        if self is Markup.ORG:
            # A headline star or "#+" at the start of a line needs a comma to stay in the block.
            code = re.sub(r"(?m)^([ \t]*)(?=,*(?:\*|#\+))", r"\1,", code)
            return f"#+begin_src {language}\n{code}\n#+end_src"
        fence = "```"
        while fence in code:
            fence += "`"
        return f"{fence}{language}\n{code}\n{fence}"


def one_line(text: str) -> str:
    """``text`` on one line: a run of white space and control characters becomes one space."""
    return " ".join(_CONTROL.sub(" ", text).split())


def link_target(url: str) -> str | None:
    """The target of a link to ``url``: an http(s) address, or a path without a scheme.

    Characters that could end the link are percent-encoded.
    """
    url = one_line(url)
    scheme, colon, rest = url.partition(":")
    is_web = scheme.lower() in ("http", "https") and rest.startswith("//")
    # A colon behind the first slash, question mark or number sign belongs to the path.
    if colon and not is_web and not set("/?#") & set(scheme):
        return None
    return _ENDS_A_LINK.sub(lambda m: quote(m[0], safe=""), url) or None


def rst_text(text: str) -> str:
    """A value inside a reStructuredText block, shown as it is."""
    return "".join(char if _is_plain(char, "") else f"\\{char}" for char in one_line(text))


def rst_code(text: str) -> str:
    """``text`` as inline literal of a reStructuredText block."""
    return f"``{one_line(text).translate(_IN_A_SPAN)}``"


def yaml_string(text: str) -> str:
    """``text`` as a string of YAML front matter."""
    return json.dumps(text, ensure_ascii=False)


def html(text: str) -> str:
    """``text`` inside HTML or SVG, also in a quoted attribute."""
    return escape(one_line(text))


def latex(text: str) -> str:
    """``text`` inside a LaTeX document."""
    escaped = one_line(text).translate(_LATEX)
    # The end of a table row looks for an argument or a star behind it, also when that is the
    # first character of the next row.
    return f"{{*}}{escaped[1:]}" if escaped.startswith("*") else escaped


def latex_url(url: str) -> str | None:
    """The address of a LaTeX link.

    A bare percent or number sign works in the first argument of ``href``, but not in the argument
    of another macro, where a percent sign hides the rest of the line.
    """
    target = link_target(url)
    return None if target is None else re.sub(r"([%#&_$])", r"\\\1", target)


def typst(text: str) -> str:
    """``text`` inside a quoted string of Typst."""
    return one_line(text).replace("\\", "\\\\").replace('"', '\\"')


def _is_plain(char: str, inert: str) -> bool:
    return not char.isascii() or char.isalnum() or char in _PLAIN or char in inert


def _markdown_text(text: str, inert: str = "") -> str:
    """``text`` for a line of Markdown.

    ``inert`` names more characters that mean nothing where the text stands. Not every dialect
    lets a backslash escape all punctuation, and a tag behind an unknown escape stays a tag, so
    everything outside the common set becomes a reference.
    """
    out = []
    for char in text:
        if _is_plain(char, inert):
            out.append(char)
        elif char in "\\`*_{}[]|":
            out.append(f"\\{char}")
        else:
            out.append(_REFERENCES.get(char, f"&#{ord(char)};"))
    return "".join(out)


def _org_text(text: str, inert: str) -> str | None:
    """``text`` for a line of Org, which has no escape character.

    ``None`` when only a code span can show it. ``inert`` as in ``_markdown_text``.
    """
    out = []
    for i, char in enumerate(text):
        if _is_plain(char, inert):
            out.append(char)
        elif char == "_" and text[max(i - 1, 0) : i].isalnum() and text[i + 1 : i + 2].isalnum():
            # A bare underscore starts a subscript.
            out.append(r"\under{}")
        else:
            return None
    return "".join(out)
