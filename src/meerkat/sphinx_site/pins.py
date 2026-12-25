"""Files that a build downloads once, and checks against their digest each time.

A pin file names the place first, and then the SHA-256 and the path of each file. The place is
an address, or a data set on Hugging Face with its commit:

    HaoZeke/plot-docs 0cc7d58384298b6cac2f0075db8b708b24813ce3
    17a889f7d903cb310f40593ec714eb7ecbdff8442316d225cb30b7b7e4da56b2  atlas/cage-web.png
"""

from __future__ import annotations

import hashlib
import os
import re
import shutil
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path, PurePosixPath
from urllib.error import HTTPError

from sphinx.errors import ExtensionError

from meerkat.http import DEFAULT_USER_AGENT

_DATA_SET = re.compile(r"([\w-]+/[\w.-]+) ([0-9a-f]{40})")
_ADDRESS = re.compile(r"[a-z]+://\S+/")
_ATTEMPTS = 6


def write_pinned(pin: Path, output: Path) -> None:
    """Bring the files below ``output`` to what ``pin`` says."""
    lines = [line.strip() for line in pin.read_text(encoding="utf-8").splitlines()]
    place, *rows = [line for line in lines if line]
    if data_set := _DATA_SET.fullmatch(place):
        place = "https://huggingface.co/datasets/{}/resolve/{}/".format(*data_set.groups())
    elif not _ADDRESS.fullmatch(place):
        raise ExtensionError(f"{pin} begins with no address and no data set: {place}")
    files = [row.partition(" ") for row in rows]
    for digest, _, name in files:
        path = PurePosixPath(name.strip())
        if not re.fullmatch("[0-9a-f]{64}", digest) or path.is_absolute() or ".." in path.parts:
            raise ExtensionError(f"{pin} has a line that is no pin: {digest} {name}")

    def write(digest: str, name: str) -> None:
        path = output / name
        if not (path.is_file() and _digest(path) == digest):
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(pinned(place + name, digest), path)

    with ThreadPoolExecutor(max_workers=4) as pool:
        for task in [pool.submit(write, digest, name.strip()) for digest, _, name in files]:
            task.result()


def cache() -> Path:
    """The folder that the builds of all manuals share."""
    return Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "meerkat"


def pinned(address: str, digest: str) -> Path:
    """The path of the file at ``address``, in the shared cache."""
    path = cache() / f"{digest[:16]}-{address.rpartition('/')[2]}"
    if not path.is_file():
        text = _download(address)
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_name(f"{path.name}.{os.getpid()}")
        part.write_bytes(text)
        part.replace(path)
    found = _digest(path)
    if found != digest:
        path.unlink()
        raise ExtensionError(f"{address} has the SHA-256 {found}, expected {digest}")
    return path


def _download(address: str) -> bytes:
    request = urllib.request.Request(address, headers={"User-Agent": DEFAULT_USER_AGENT})
    for attempt in range(1, _ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                return bytes(answer.read())
        except OSError as reason:
            refused = isinstance(reason, HTTPError) and reason.code < 500
            if attempt == _ATTEMPTS or (refused and reason.code not in (408, 429)):
                raise ExtensionError(f"{address}: {reason}") from reason
            time.sleep(2**attempt)
    raise AssertionError("the last attempt returns or raises")


def _digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()
