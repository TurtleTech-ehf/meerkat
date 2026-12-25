"""Write the Org pages of a manual as reStructuredText, so that Sphinx can read them."""

from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import urllib.request
from pathlib import Path

from sphinx.errors import ExtensionError
from sphinx.util import logging

_EXPORTER = Path(__file__).with_name("export.el")
# The converter has another license than this package, so it is fetched when it is needed.
_OX_RST = (
    "https://raw.githubusercontent.com/msnoigrs/ox-rst/"
    "b73eff187eebac24b457688bfd27f09eff434860/ox-rst.el"
)
_OX_RST_SHA256 = "17ac300861f22e62166785a8ac1b97d32bb8a131ee5ba1b7a9db8977b07e7ede"
# The first words of every page that export.el writes.
_MARK = b".. Written by meerkat from "

_log = logging.getLogger(__name__)


def write_pages(source: Path, output: Path) -> None:
    """Bring the pages below ``output`` up to date with the Org files below ``source``.

    Other files, such as images, are copied to the same place. A page that was written here
    and has no Org file any more is removed. Files that begin with a dot are left out.
    """
    files = [
        path.relative_to(source)
        for path in sorted(source.rglob("*"))
        if path.is_file()
        and not any(part.startswith(".") for part in path.relative_to(source).parts)
    ]
    pages = [path for path in files if path.suffix == ".org"]
    for path in files:
        if path.suffix != ".org" and _older(output / path, source / path):
            (output / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source / path, output / path)
    written = {output / page.with_suffix(".rst") for page in pages}
    for path in output.rglob("*.rst"):
        if path not in written and _is_written_here(path):
            path.unlink()
    stale = [
        page
        for page in pages
        if _older(output / page.with_suffix(".rst"), source / page, _EXPORTER)
        # What such a page includes may be newer than the page.
        or b"#+include:" in (source / page).read_bytes().lower()
    ]
    if stale:
        _export(source, output, stale)


def _export(source: Path, output: Path, pages: list[Path]) -> None:
    emacs = shutil.which("emacs")
    if emacs is None:
        raise ExtensionError(f"Emacs is needed to read the {len(pages)} Org pages in {source}")
    command = [emacs, "-Q", "--batch", "--load", _EXPORTER, "--funcall", "meerkat-export"]
    run = subprocess.run(
        [*command, _converter(), source, output, *pages],
        check=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if run.returncode != 0:
        raise ExtensionError(f"Org pages in {source} could not be written:\n{run.stderr.strip()}")
    _log.info("wrote %d Org pages (%s)", len(pages), run.stderr.partition("\n")[0])


def _converter() -> Path:
    """The path of ox-rst, which is downloaded once and checked each time."""
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    path = cache / "meerkat" / f"ox-rst-{_OX_RST_SHA256[:12]}.el"
    if not path.is_file():
        with urllib.request.urlopen(_OX_RST, timeout=60) as answer:
            text = answer.read()
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(f".{os.getpid()}")
        part.write_bytes(text)
        part.replace(path)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != _OX_RST_SHA256:
        path.unlink()
        raise ExtensionError(f"{_OX_RST} has the SHA-256 {digest}, expected {_OX_RST_SHA256}")
    return path


def _older(path: Path, *sources: Path) -> bool:
    """Whether ``path`` is missing, or older than one of its ``sources``."""
    if not path.is_file():
        return True
    return path.stat().st_mtime < max(source.stat().st_mtime for source in sources)


def _is_written_here(path: Path) -> bool:
    with path.open("rb") as page:
        return page.read(len(_MARK)) == _MARK
