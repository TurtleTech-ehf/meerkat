"""Every file that names the version names the version of the package."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from meerkat import __version__

_REPO = Path(__file__).resolve().parents[1]


@pytest.mark.parametrize(
    ("rel", "pattern"),
    [
        ("Cargo.toml", r'^version = "([^"]+)"'),
        ("Cargo.lock", r'^name = "meerkat-stats"\nversion = "([^"]+)"'),
        ("pyproject.toml", r'^version = "([^"]+)"'),
        ("CITATION.cff", r'^version: "([^"]+)"'),
        ("codemeta.json", r'^  "version": "([^"]+)"'),
        ("docs/source/quickstart.rst", r"TurtleTech-ehf/meerkat\.git@v(\S+)"),
    ],
)
def test_every_file_names_the_version_of_the_package(rel: str, pattern: str) -> None:
    match = re.search(pattern, (_REPO / rel).read_text(encoding="utf-8"), re.MULTILINE)
    assert match is not None, f"{rel} names no version"
    assert match.group(1) == __version__
