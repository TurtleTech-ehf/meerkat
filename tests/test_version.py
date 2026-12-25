"""Every file that names the version names the version of the package."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from meerkat import __version__

_REPO = Path(__file__).resolve().parents[1]
_PLACES = {
    "Cargo.toml": r'^version = "([^"]+)"',
    "Cargo.lock": r'^name = "meerkat-stats"\nversion = "([^"]+)"',
    "pyproject.toml": r'^version = "([^"]+)"',
    "CITATION.cff": r'^version: "([^"]+)"',
    "codemeta.json": r'^  "version": "([^"]+)"',
    "site-svelte/package.json": r'^  "version": "([^"]+)"',
    "src/meerkat/__init__.py": r'^__version__ = "([^"]+)"',
}
# Pages that tell people which release to install or to use as an action.
_PAGES = (
    "README.md",
    "docs/source/quickstart.rst",
    "docs/source/sbom.rst",
    "docs/source/sphinx-site.rst",
    "site-svelte/src/routes/+page.svelte",
)
_RELEASE = re.compile(
    r"TurtleTech-ehf/meerkat(?:\.git|/setup|/\.github/workflows/stats\.yml)?@([0-9A-Za-z.+-]*[0-9A-Za-z])"
)


def _version_in(root: Path, rel: str) -> str:
    match = re.search(_PLACES[rel], (root / rel).read_text(encoding="utf-8"), re.MULTILINE)
    assert match is not None, f"{rel} names no version"
    return match.group(1)


def _releases_in(root: Path) -> dict[str, set[str]]:
    """The releases that each page of the repository recommends."""
    files = [root / "README.md", root / "action.yml", root / "setup/action.yml"]
    for folder in ("docs", "examples", "site-svelte/src"):
        files += (path for path in (root / folder).rglob("*") if path.is_file())
    found = {}
    written = root / "docs/source/changelog.md"  # by the build of the manual, from CHANGELOG.md
    for path in files:
        if path != written and path.suffix in {".md", ".org", ".rst", ".svelte", ".toml", ".ts", ".yml"} and path.exists():
            releases = set(_RELEASE.findall(path.read_text(encoding="utf-8")))
            if releases:
                found[path.relative_to(root).as_posix()] = releases
    return found


@pytest.mark.parametrize("rel", _PLACES)
def test_every_file_names_the_version_of_the_package(rel: str) -> None:
    assert _version_in(_REPO, rel) == __version__


def test_every_page_recommends_this_release() -> None:
    assert _releases_in(_REPO) == {page: {f"v{__version__}"} for page in _PAGES}
