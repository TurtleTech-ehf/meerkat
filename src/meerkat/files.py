"""Files of a project: where a manifest may point, reading the last copy, replacing it in one step."""

from __future__ import annotations

import json
import os
import re
import secrets
import shutil
import sys
from pathlib import Path
from typing import Any

_GITHUB_REPOSITORY = re.compile(rb"https://github\.com/([a-z0-9._-]+/[a-z0-9._-]+)")


def inside(root: Path, configured: Path) -> Path:
    """Join a configured path to the directory of its manifest.

    A manifest names files of its own project. An absolute path, ``..``, or a symbolic link on
    the way that leads out of ``root`` is an error. The file itself does not have to exist yet.
    """
    if configured.is_absolute() or ".." in configured.parts:
        raise ValueError(f"{configured} is not a relative path below the directory of the manifest")
    if not configured.name:
        # This is the directory itself, and a temporary file would land next to it.
        raise ValueError(f"{str(configured)!r} names no file")
    joined = root / configured
    if not joined.resolve().is_relative_to(root.resolve()):
        raise ValueError(f"{configured} leads outside {root}")
    return joined


def read_json_object(path: Path) -> dict[str, Any] | None:
    """Read one published document, or return ``None`` when there is none yet.

    A file that is there but cannot be used is named, because the next write replaces it.
    """
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return None
    except (OSError, ValueError) as exc:
        print(f"[warn] ignoring {path}: {exc}", file=sys.stderr)
        return None
    if not isinstance(data, dict):
        print(f"[warn] ignoring {path}: not a JSON object", file=sys.stderr)
        return None
    return data


def atomic_write_text(path: Path, text: str) -> None:
    """Replace ``path`` as :func:`atomic_write_bytes` does, in UTF-8 on every system."""
    atomic_write_bytes(path, text.encode("utf-8"))


def atomic_write_bytes(path: Path, data: bytes) -> None:
    """Replace ``path`` through a synced sibling file with the permissions of the old one.

    An interrupted run leaves the old document or the new one, never a part of either.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{secrets.token_hex(4)}.meerkat-tmp")
    try:
        with tmp.open("xb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        if path.exists():
            shutil.copymode(path, tmp)
        os.replace(tmp, path)
    except BaseException:
        tmp.unlink(missing_ok=True)
        raise


def _unpacked(data: bytes) -> bytes:
    """Undo the packing of a Cap'n Proto message, which leaves out the zero bytes."""
    out = bytearray()
    pos = 0
    while pos < len(data):
        tag = data[pos]
        pos += 1
        for bit in range(8):
            if tag >> bit & 1:
                out += data[pos : pos + 1]
                pos += 1
            else:
                out.append(0)
        if tag in (0x00, 0xFF) and pos < len(data):
            words = data[pos] * 8
            pos += 1
            if tag:
                out += data[pos : pos + words]
                pos += words
            else:
                out += bytes(words)
    return bytes(out)


def drop_outdated_names(capnp_path: Path, document: str) -> None:
    """Remove a Cap'n Proto copy that names a repository the new JSON ``document`` does not.

    Only the Rust client writes that copy, so it would publish the withdrawn name on.
    """
    try:
        packed = capnp_path.read_bytes()
    except FileNotFoundError:
        return
    published = set(_GITHUB_REPOSITORY.findall(document.lower().encode()))
    if set(_GITHUB_REPOSITORY.findall(_unpacked(packed).lower())) <= published:
        return
    capnp_path.unlink()
    print(
        f"[warn] removed {capnp_path}: it names projects that are no longer published, "
        "and only the Rust client can write it anew",
        file=sys.stderr,
    )
