"""A picture for the light theme and one for the dark theme."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from docutils import nodes

_OTHER = {"dark": "light", "light": "dark"}


def pair_pictures(app: Any, doctree: nodes.document) -> None:
    """Put the picture for the other theme beside a picture that has one.

    ``map.png`` is the light one when ``map-dark.png`` lies beside it, and the dark one when
    ``map-light.png`` does. Shibuya shows the one that fits.
    """
    for picture in list(doctree.findall(nodes.image)):
        stem, dot, kind = picture["uri"].rpartition(".")
        names = picture.get("classes", [])
        if "://" in stem or not dot or any("dark" in name or "light" in name for name in names):
            continue
        for theme, other in _OTHER.items():
            uri = f"{stem}-{theme}.{kind}"
            if Path(app.env.relfn2path(uri, app.env.docname)[1]).is_file():
                twin = picture.deepcopy()
                twin["uri"], twin["classes"] = uri, [*names, f"{theme}-only"]
                picture["classes"] = [*names, f"{other}-only"]
                picture.parent.insert(picture.parent.index(picture) + 1, twin)
                break
