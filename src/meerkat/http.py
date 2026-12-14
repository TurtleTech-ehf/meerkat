"""Stdlib HTTP JSON client with injectable transport and security hardening."""

from __future__ import annotations

import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Callable

DEFAULT_USER_AGENT = (
    "turtletech-meerkat/0.4 (+https://meerkat.turtletech.us) (+https://github.com/TurtleTech-ehf/meerkat)"
)

MAX_RESPONSE_BYTES = 16 * 1024 * 1024
MAX_URL_LENGTH = 8192

JsonFetcher = Callable[[str, dict[str, str] | None, int], Any | None]
JsonPoster = Callable[[str, dict[str, Any], dict[str, str] | None, int], Any | None]

_RETRYABLE_STATUSES = {429, 502, 503, 504}
_LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1"}


def validate_remote_url(url: str) -> str:
    """Validate that a remote URL uses HTTPS (or loopback HTTP for tests).

    Prevents ``file://`` local reads, control-character/CRLF header injection,
    and unintended plaintext remote requests.
    """
    if not url or len(url) > MAX_URL_LENGTH:
        raise ValueError("URL is empty or exceeds maximum length")
    if any(ord(ch) < 0x21 or ord(ch) == 0x7F for ch in url):
        raise ValueError("URL contains whitespace or control characters")
    parsed = urllib.parse.urlparse(url)
    scheme = parsed.scheme.lower()
    host = (parsed.hostname or "").lower()
    if scheme == "https" and host:
        return url
    if scheme == "http" and host in _LOOPBACK_HOSTS:
        return url
    raise ValueError(f"Blocked disallowed URL scheme/host: {scheme}://{host}")


def _read_bounded(resp: Any) -> bytes:
    data: bytes = resp.read(MAX_RESPONSE_BYTES + 1)
    if len(data) > MAX_RESPONSE_BYTES:
        raise ValueError(f"Response exceeded {MAX_RESPONSE_BYTES} byte limit")
    return data


def fetch_json(
    url: str,
    extra_headers: dict[str, str] | None = None,
    timeout: int = 20,
    user_agent: str = DEFAULT_USER_AGENT,
    max_retries: int = 2,
) -> Any | None:
    """Fetch JSON from a validated public HTTPS endpoint with bounded retries."""
    try:
        validate_remote_url(url)
    except ValueError as exc:
        print(f"[warn] rejected URL {url!r}: {exc}", file=sys.stderr)
        return None

    headers = {"User-Agent": user_agent, "Accept": "application/json"}
    if extra_headers:
        headers.update(extra_headers)

    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return json.loads(_read_bounded(resp).decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code in _RETRYABLE_STATUSES and attempt < max_retries:
                retry_after = exc.headers.get("Retry-After") if exc.headers else None
                try:
                    wait = min(int(retry_after), 5) if retry_after else 0.3 * (2**attempt)
                except ValueError:
                    wait = 0.3 * (2**attempt)
                time.sleep(wait)
                continue
            return None
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, ValueError, OSError) as exc:
            if attempt < max_retries and not isinstance(exc, (json.JSONDecodeError, ValueError)):
                time.sleep(0.25 * (2**attempt))
                continue
            print(f"[warn] failed to fetch {url}: {exc}", file=sys.stderr)
            return None
    return None


def post_json(
    url: str,
    body: dict[str, Any],
    extra_headers: dict[str, str] | None = None,
    timeout: int = 30,
    user_agent: str = DEFAULT_USER_AGENT,
    max_retries: int = 2,
) -> Any | None:
    """POST JSON to a validated public HTTPS endpoint with bounded retry on 429/5xx."""
    try:
        validate_remote_url(url)
    except ValueError as exc:
        print(f"[warn] rejected URL {url!r}: {exc}", file=sys.stderr)
        return None

    headers = {
        "User-Agent": user_agent,
        "Accept": "application/json",
        "Content-Type": "application/json",
    }
    if extra_headers:
        headers.update(extra_headers)
    payload = json.dumps(body).encode("utf-8")

    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, data=payload, headers=headers, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return json.loads(_read_bounded(resp).decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code in _RETRYABLE_STATUSES and attempt < max_retries:
                retry_after = exc.headers.get("Retry-After") if exc.headers else None
                try:
                    wait = min(int(retry_after), 10) if retry_after else 0.4 * (2**attempt)
                except ValueError:
                    wait = 0.4 * (2**attempt)
                time.sleep(wait)
                continue
            return None
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, ValueError, OSError) as exc:
            if attempt < max_retries and not isinstance(exc, (json.JSONDecodeError, ValueError)):
                time.sleep(0.25 * (2**attempt))
                continue
            print(f"[warn] failed to post {url}: {exc}", file=sys.stderr)
            return None
    return None
