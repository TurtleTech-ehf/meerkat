"""Stdlib HTTP JSON client with injectable transport and security hardening."""

from __future__ import annotations

import http.client
import json
import re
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
_PATH_SEGMENT = re.compile(r"[A-Za-z0-9._-]+")
# Everything else a caller sets may be a credential and stays on the origin it was set for.
_ORIGIN_FREE_HEADERS = {"user-agent", "accept"}


def validate_remote_url(url: str) -> str:
    """Validate that a remote URL uses HTTPS (or loopback HTTP for tests).

    Prevents ``file://`` local reads, userinfo (``user:pass@host``) host confusion,
    control-character/CRLF header injection, and unintended plaintext remote requests.
    """
    if not url or len(url) > MAX_URL_LENGTH:
        raise ValueError("URL is empty or exceeds maximum length")
    if any(ord(ch) < 0x21 or ord(ch) == 0x7F for ch in url):
        raise ValueError("URL contains whitespace or control characters")
    parsed = urllib.parse.urlparse(url)
    if "@" in parsed.netloc:
        raise ValueError("URL userinfo is not allowed")
    # Reading the port raises ValueError unless it is a number in range.
    if parsed.port == 0:
        raise ValueError("URL port is not valid")
    scheme = parsed.scheme.lower()
    host = (parsed.hostname or "").lower()
    if scheme == "https" and host:
        return url
    if scheme == "http" and host in _LOOPBACK_HOSTS:
        return url
    raise ValueError(f"Blocked disallowed URL scheme/host: {scheme}://{host}")


def is_path_segment(value: str) -> bool:
    """Whether ``value`` is one plain path segment, so that no server reads it as another route."""
    return value not in {".", ".."} and _PATH_SEGMENT.fullmatch(value) is not None


def _redact_userinfo(url: str) -> str:
    return re.sub(r"//[^/?#]*@", "//***@", url)


def _is_loopback(url: str) -> bool:
    return urllib.parse.urlsplit(url).hostname in _LOOPBACK_HOSTS


def _origin(url: str) -> tuple[str, str | None, int]:
    parts = urllib.parse.urlsplit(url)
    return parts.scheme, parts.hostname, parts.port or (443 if parts.scheme == "https" else 80)


class _PolicyRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Hold every redirect hop to the URL policy and keep credentials on their origin."""

    max_redirections = 5

    def redirect_request(
        self, req: urllib.request.Request, fp: Any, code: int, msg: str, headers: Any, newurl: str
    ) -> urllib.request.Request | None:
        validate_remote_url(newurl)
        if _is_loopback(newurl) and not _is_loopback(req.full_url):
            raise ValueError("Blocked redirect from a public host to a loopback address")
        redirected = super().redirect_request(req, fp, code, msg, headers, newurl)
        if redirected is None:
            return None
        if _origin(newurl) != _origin(req.full_url):
            for name in list(redirected.headers):
                if name.lower() not in _ORIGIN_FREE_HEADERS:
                    redirected.remove_header(name)
        # The base class would read the redirect's own body without a size limit.
        fp.close()
        return redirected


def _open(req: urllib.request.Request, timeout: int) -> Any:
    return urllib.request.build_opener(_PolicyRedirectHandler).open(req, timeout=timeout)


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
        print(f"[warn] rejected URL {_redact_userinfo(url)!r}: {exc}", file=sys.stderr)
        return None

    headers = {"User-Agent": user_agent, "Accept": "application/json"}
    if extra_headers:
        headers.update(extra_headers)

    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers)
        try:
            with _open(req, timeout) as resp:
                return json.loads(_read_bounded(resp).decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code in _RETRYABLE_STATUSES and attempt < max_retries:
                retry_after = exc.headers.get("Retry-After") if exc.headers else None
                try:
                    wait = max(0, min(int(retry_after), 5)) if retry_after else 0.3 * (2**attempt)
                except ValueError:
                    wait = 0.3 * (2**attempt)
                time.sleep(wait)
                continue
            return None
        except (http.client.HTTPException, OSError, RecursionError, ValueError) as exc:
            if attempt < max_retries and not isinstance(exc, (RecursionError, ValueError)):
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
        print(f"[warn] rejected URL {_redact_userinfo(url)!r}: {exc}", file=sys.stderr)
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
            with _open(req, timeout) as resp:
                return json.loads(_read_bounded(resp).decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code in _RETRYABLE_STATUSES and attempt < max_retries:
                retry_after = exc.headers.get("Retry-After") if exc.headers else None
                try:
                    wait = max(0, min(int(retry_after), 10)) if retry_after else 0.4 * (2**attempt)
                except ValueError:
                    wait = 0.4 * (2**attempt)
                time.sleep(wait)
                continue
            return None
        except (http.client.HTTPException, OSError, RecursionError, ValueError) as exc:
            if attempt < max_retries and not isinstance(exc, (RecursionError, ValueError)):
                time.sleep(0.25 * (2**attempt))
                continue
            print(f"[warn] failed to post {url}: {exc}", file=sys.stderr)
            return None
    return None
