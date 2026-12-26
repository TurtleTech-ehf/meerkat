"""Keep the links between generated API pages when they move into a manual."""

from __future__ import annotations

import os
import re
from pathlib import Path

_INDEX = re.compile(r"(?:functions|globals|namespacemembers)(?:_[a-zA-Z0-9_~]+)?\.html")
_LETTER_PAGE = re.compile(r"_[a-zA-Z0-9_~]$")
_ANCHOR = re.compile(r'<a id="index_([a-zA-Z0-9_]+)"')
_LETTER_LINK = re.compile(r'<a class="qindex" href="([^"#]*)#index_([a-zA-Z0-9_~])"')
_SINGLE_LIST = re.compile(r'(<div class="qindex">[^\n]*</div>\s*)<ul>')
Targets = dict[tuple[str, str], str]


def _group(name: str) -> str:
    """The index shared by the pages for individual letters."""
    return _LETTER_PAGE.sub("", name.removesuffix(".html"))


def doxygen_targets(folder: Path, names: list[str]) -> Targets | None:
    """Read the anchors Doxygen wrote. The first letter can have an unsuffixed file name."""
    if "doxygen.css" not in names:
        return None
    targets: Targets = {}
    for name in names:
        if not _INDEX.fullmatch(name):
            continue
        text = (folder / name).read_text(encoding="utf-8")
        for anchor in _ANCHOR.findall(text):
            letter = {"_5F": "_", "_7E": "~"}.get(anchor, anchor)
            targets[_group(name), letter] = f"{name}#index_{anchor}"
    return targets


def page_links(text: str, page: Path, root: Path, targets: Targets | None) -> str:
    """Relocate FORD's local links and match Doxygen's letter links to their sections."""
    prefix = root.as_posix() + "/"
    if prefix in text:
        relative = Path(os.path.relpath(root, page.parent)).as_posix()
        link = r"""(<a\b[^<>]*?\shref=["'])""" + re.escape(prefix)
        text = re.sub(link, rf"\1{relative}/", text)
    if targets is None or not _INDEX.fullmatch(page.name):
        return text
    if 'class="qindex"' not in text:
        return text

    group = _group(page.name)
    links = _LETTER_LINK.findall(text)
    if len(links) == 1 and not links[0][0]:
        letter = links[0][1]
        if (group, letter) not in targets and f'id="index_{letter}"' not in text:
            return _SINGLE_LIST.sub(rf'\1<ul id="index_{letter}">', text, count=1)

    def destination(match: re.Match[str]) -> str:
        file, letter = match.groups()
        target = targets.get((group, letter))
        if not target or (file and _group(file) != group):
            return match.group()
        if not file:
            target = target.removeprefix(page.name)
        return f'<a class="qindex" href="{target}"'

    return _LETTER_LINK.sub(destination, text)
