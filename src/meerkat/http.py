"""Stdlib HTTP JSON client with injectable transport for testing."""

from __future__ import annotations

import json
import sys
import urllib.error
import urllib.request
from typing import Any, Callable

DEFAULT_USER_AGENT = (
    "turtletech-meerkat/0.2 (+https://meerkat.turtletech.us) (+https://github.com/TurtleTech-ehf/meerkat)"
)

JsonFetcher = Callable[[str, dict[str, str] | None, int], Any | None]


def fetch_json(
    url: str,
    extra_headers: dict[str, str] | None = None,
    timeout: int = 20,
    user_agent: str = DEFAULT_USER_AGENT,
) -> Any | None:
    """Fetch JSON from a public HTTPS endpoint, returning ``None`` on error."""
    headers = {"User-Agent": user_agent, "Accept": "application/json"}
    if extra_headers:
        headers.update(extra_headers)
    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, OSError) as exc:
        print(f"[warn] failed to fetch {url}: {exc}", file=sys.stderr)
        return None
