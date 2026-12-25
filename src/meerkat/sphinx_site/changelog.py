"""Write the changelog of a project as a page of its manual."""

from __future__ import annotations

import re
from collections.abc import Iterator
from pathlib import Path

# A page outside every table of contents is no mistake when it is marked as an orphan.
_TOP = "---\norphan: true\n---\n\n% Written by meerkat from CHANGELOG.md\n\n"
_FENCE = re.compile(r" {0,3}(`{3,}|~{3,})")
_HEADING = re.compile(r"(#{1,6})(?=[ \t])")
_RULE = re.compile(r" {0,3}([-*_])([ \t]*\1){2,}[ \t]*$")
_COMMENT = re.compile(r"<!--.*?-->\n?", re.DOTALL)
_RELATIVE_LINK = re.compile(
    r"(\]\(|^ {0,3}\[[^\]\n]+\]:[ \t]+)(?![a-z][a-z0-9+.-]*:|[#/<])(?:\./)?(?=[^\s)])",
    re.IGNORECASE | re.MULTILINE,
)
_REF_DEF = re.compile(r"^ {0,3}\[([^\]\n]+)\]:[ \t]+\S")
_CODE_OR_BARE_REF = re.compile(r"(`+[^`]*`+)|(?<!\\)\[([^\]\n]+)\](?![(\[])")


def write_changelog(source: Path, page: Path, repository: str) -> None:
    """Write ``source`` as the Markdown ``page``, unless the page holds that text already."""
    text = _TOP + _as_page(source.read_text(encoding="utf-8"), repository)
    if not page.is_file() or page.read_text(encoding="utf-8") != text:
        page.parent.mkdir(parents=True, exist_ok=True)
        page.write_text(text, encoding="utf-8")


def is_written_here(page: Path) -> bool:
    return page.read_text(encoding="utf-8", errors="replace").startswith(_TOP)


def _as_page(text: str, repository: str) -> str:
    """The changelog with one title, and with headings that go down one level at a time.

    Cocogitto writes a rule between two releases and leaves out a level, which Sphinx reports.
    A link to a file of the repository leads to that file on GitHub.
    """
    lines = _COMMENT.sub("", text).splitlines()
    prose = list(_prose(lines))
    marks = {number: mark[1] for number in prose if (mark := _HEADING.match(lines[number]))}
    defined = {
        match[1].strip().casefold()
        for number in prose
        if (match := _REF_DEF.match(lines[number]))
    }
    levels = [len(mark) for mark in marks.values()]
    titled = bool(levels) and levels[0] == min(levels) and levels.count(levels[0]) == 1
    above = [] if titled else [0]
    for number in prose:
        line = lines[number]
        if number in marks:
            level = len(marks[number])
            while above and above[-1] >= level:
                above.pop()
            above.append(level)
            line = "#" * len(above) + line[level:]
            line = _CODE_OR_BARE_REF.sub(
                lambda match: match[1]
                if match[1] is not None
                else (match[0] if match[2].strip().casefold() in defined else rf"\[{match[2]}\]"),
                line,
            )
        elif _RULE.match(line) and not (number and lines[number - 1].strip()):
            line = ""
        if repository:
            line = _RELATIVE_LINK.sub(rf"\1{repository}/blob/main/", line)
        lines[number] = line
    return ("" if titled else "# Changelog\n\n") + "\n".join(lines) + "\n"


def _prose(lines: list[str]) -> Iterator[int]:
    """The numbers of the lines outside of code blocks."""
    fence = ""
    for number, line in enumerate(lines):
        mark = _FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence) and line.strip() == mark[1]:
                fence = ""
        elif mark:
            fence = mark[1]
        else:
            yield number
