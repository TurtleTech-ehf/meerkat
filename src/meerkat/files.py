"""Published files: reading the last copy and replacing it in one step."""

from __future__ import annotations

import json
import os
import secrets
import sys
from pathlib import Path
from typing import Any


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
    """Replace ``path`` through a synced sibling file.

    An interrupted run leaves the old document or the new one, never a part of either.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{secrets.token_hex(4)}.meerkat-tmp")
    try:
        with tmp.open("x", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, path)
    except BaseException:
        tmp.unlink(missing_ok=True)
        raise
