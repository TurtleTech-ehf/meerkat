"""The title block of a front page."""

from __future__ import annotations

from collections.abc import Iterable
from pathlib import Path

from docutils import nodes
from docutils.parsers.rst import directives
from sphinx import addnodes
from sphinx.util.docutils import SphinxDirective

_MARKS = ("_static/mark.svg", "_static/favicon.svg", "_static/favicon.png")
_BUTTONS = ("sd-btn-primary", "sd-btn-outline-primary")


class Hero(SphinxDirective):
    """What a project does, its properties, and the pages to begin with.

    The links of a list become buttons, and its other entries labels. The block shows the mark
    of the project, ``_static/mark.svg``, or else the icon of the site.
    """

    optional_arguments = 1
    final_argument_whitespace = True
    has_content = True
    option_spec = {"class": directives.class_option, "name": directives.unchanged}

    def run(self) -> list[nodes.Node]:
        block = nodes.container(classes=["meerkat-hero", *self.options.get("class", [])])
        self.add_name(block)
        block += self._mark()
        if self.arguments:
            words, messages = self.parse_inline(self.arguments[0])
            block += [nodes.paragraph("", "", *words, classes=["meerkat-hero-line"]), *messages]
        for node in self.parse_content_to_nodes():
            block += _entries(node) if isinstance(node, nodes.bullet_list) else [node]
        return [block]

    def _mark(self) -> Iterable[nodes.Node]:
        for place in _MARKS:
            if Path(self.env.srcdir, place).is_file():
                return [nodes.image(uri=f"/{place}", alt="", classes=["meerkat-hero-mark"])]
        return []


def _entries(entries: nodes.bullet_list) -> Iterable[nodes.Node]:
    """The labels and the buttons of a list."""
    labels = nodes.bullet_list(classes=["meerkat-hero-labels"])
    buttons = nodes.paragraph(classes=["meerkat-hero-links"])
    for entry in entries:
        words = entry[0].children if len(entry) else []
        if len(words) == 1 and isinstance(words[0], nodes.reference | addnodes.pending_xref):
            words[0]["classes"] += ["sd-btn", _BUTTONS[len(buttons) > 0]]
            buttons += words[0]
        else:
            labels += entry
    return [node for node in (labels, buttons) if len(node)]
