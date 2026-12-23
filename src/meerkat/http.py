"""Stdlib HTTP JSON client with injectable transport and security hardening."""

from __future__ import annotations

import codecs
import http.client
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterable, Iterator
from typing import Any

from meerkat import __version__

DEFAULT_USER_AGENT = (
    f"turtletech-meerkat/{__version__} (+https://meerkat.turtletech.us)"
    " (+https://github.com/TurtleTech-ehf/meerkat)"
)

MAX_RESPONSE_BYTES = 16 * 1024 * 1024
# A document that is read item by item. Only the items a caller keeps stay in memory.
MAX_STREAM_BYTES = 256 * 1024 * 1024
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


def _for_log(url: str) -> str:
    """``url`` as a log may show it.

    A lookup on GitHub can name a private repository, and the log of a public workflow is public.
    """
    parts = urllib.parse.urlsplit(url)
    return "https://api.github.com/..." if parts.hostname == "api.github.com" else url


def _is_loopback(url: str) -> bool:
    return urllib.parse.urlsplit(url).hostname in _LOOPBACK_HOSTS


def _origin(url: str) -> tuple[str, str | None, int]:
    parts = urllib.parse.urlsplit(url)
    return parts.scheme, parts.hostname, parts.port or (443 if parts.scheme == "https" else 80)


# Hosts that a redirect may lead to from everywhere.
_REDIRECT_HOSTS: set[str] = set()


def allow_redirects_to(urls: Iterable[str]) -> None:
    """Also follow redirects to the hosts of ``urls``, such as those a manifest names."""
    for url in urls:
        try:
            host = urllib.parse.urlsplit(validate_remote_url(url)).hostname
        except ValueError:
            continue
        if host:
            _REDIRECT_HOSTS.add(host)


def _may_follow(current: str, target: str) -> bool:
    """Whether a redirect stays within one site, or leads to a host that the manifest names."""
    source, host = (urllib.parse.urlsplit(url).hostname or "" for url in (current, target))
    return (
        source == host
        or source.endswith(f".{host}")
        or host.endswith(f".{source}")
        or (_is_loopback(current) and _is_loopback(target))
        or host in _REDIRECT_HOSTS
    )


class _PolicyRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Hold every redirect hop to the URL policy and keep credentials on their origin."""

    max_redirections = 5

    def redirect_request(
        self, req: urllib.request.Request, fp: Any, code: int, msg: str, headers: Any, newurl: str
    ) -> urllib.request.Request | None:
        validate_remote_url(newurl)
        if _is_loopback(newurl) and not _is_loopback(req.full_url):
            raise ValueError("Blocked redirect from a public host to a loopback address")
        if not _may_follow(req.full_url, newurl):
            hosts = [urllib.parse.urlsplit(url).hostname for url in (req.full_url, newurl)]
            raise ValueError(
                f"Blocked redirect from {hosts[0]} to {hosts[1]}: "
                "name the final address in the manifest"
            )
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


class _JsonStream:
    """The values of a JSON document, read one after the other from a response."""

    def __init__(self, resp: Any) -> None:
        self._resp = resp
        self._utf8 = codecs.getincrementaldecoder("utf-8")()
        self._json = json.JSONDecoder()
        self._text = ""
        self._pos = 0
        self._size = 0

    def _read_more(self) -> None:
        """Double the text ahead, so that a long value is not started over too often."""
        self._text = self._text[self._pos :]
        self._pos = 0
        if len(self._text) > MAX_RESPONSE_BYTES:
            raise ValueError(f"Response has a value of more than {MAX_RESPONSE_BYTES} characters")
        chunk = self._resp.read(max(65536, len(self._text)))
        if not chunk:
            raise http.client.IncompleteRead(b"")
        self._size += len(chunk)
        if self._size > MAX_STREAM_BYTES:
            raise ValueError(f"Response exceeded {MAX_STREAM_BYTES} byte limit")
        self._text += self._utf8.decode(chunk)

    def peek(self) -> str:
        """The next character that is not white space."""
        while True:
            while self._pos < len(self._text):
                if self._text[self._pos] not in " \t\r\n":
                    return self._text[self._pos]
                self._pos += 1
            self._read_more()

    def take(self, expected: str) -> str:
        """Step over the next character, which has to be one of ``expected``."""
        char = self.peek()
        if char not in expected:
            raise ValueError(f"Response has {char!r} where one of {expected!r} belongs")
        self._pos += 1
        return char

    def value(self) -> Any:
        self.peek()
        while True:
            try:
                value, end = self._json.raw_decode(self._text, self._pos)
            except json.JSONDecodeError:
                end = len(self._text)
            # What ends with the text may go on in the next part of the response.
            if end < len(self._text):
                self._pos = end
                return value
            self._read_more()

    def items(self) -> Iterator[Any]:
        """The items of a list, or the names and values of an object."""
        end = "]" if self.take("[{") == "[" else "}"
        if self.peek() == end:
            self.take(end)
            return
        while True:
            item = self.value()
            if end == "}":
                self.take(":")
                item = (item, self.value())
            yield item
            if self.take("," + end) == end:
                return


def _read_folded(resp: Any, key: str, fold: Callable[[Iterator[Any]], Any]) -> dict[str, Any]:
    stream = _JsonStream(resp)
    members: dict[str, Any] = {}
    stream.take("{")
    if stream.peek() == "}":
        return members
    while True:
        name = stream.value()
        stream.take(":")
        if name == key and stream.peek() in "[{":
            items = stream.items()
            members[name] = fold(items)
            for _ in items:
                pass
        else:
            members[name] = stream.value()
        if stream.take(",}") == "}":
            return members


def _get(
    url: str,
    extra_headers: dict[str, str] | None,
    timeout: int,
    user_agent: str,
    max_retries: int,
    read: Callable[[Any], Any],
) -> Any | None:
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
                return read(resp)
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
            print(f"[warn] failed to fetch {_for_log(url)}: {exc}", file=sys.stderr)
            return None
    return None


def fetch_json(
    url: str,
    extra_headers: dict[str, str] | None = None,
    timeout: int = 20,
    user_agent: str = DEFAULT_USER_AGENT,
    max_retries: int = 2,
) -> Any | None:
    """Fetch JSON from a validated public HTTPS endpoint with bounded retries."""

    def read(resp: Any) -> Any:
        return json.loads(_read_bounded(resp).decode("utf-8"))

    return _get(url, extra_headers, timeout, user_agent, max_retries, read)


def fetch_folded_json(
    url: str,
    key: str,
    fold: Callable[[Iterator[Any]], Any],
    timeout: int = 20,
) -> dict[str, Any] | None:
    """Fetch a JSON object whose member ``key`` is too long to hold.

    ``fold`` gets the items of that list or object one by one, and its result takes their place.
    """

    def read(resp: Any) -> dict[str, Any]:
        return _read_folded(resp, key, fold)

    return _get(url, None, timeout, DEFAULT_USER_AGENT, 2, read)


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
            print(f"[warn] failed to post {_for_log(url)}: {exc}", file=sys.stderr)
            return None
    return None
