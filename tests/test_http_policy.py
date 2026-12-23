"""Remote URL policy and redirect handling of the HTTP client."""

from __future__ import annotations

import io
import json
import threading
import urllib.request
from email.message import Message
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from meerkat import __version__
from meerkat import http as client
from meerkat.collectors import collect_conda_forge, collect_pypi
from meerkat.http import (
    _PolicyRedirectHandler,
    fetch_folded_json,
    fetch_json,
    post_json,
    validate_remote_url,
)


class Probe:
    """Loopback server that answers from ``routes`` and records what it receives."""

    def __init__(self) -> None:
        self.routes: dict[str, tuple[int, dict[str, str], bytes]] = {}
        self.requests: list[tuple[str, str, dict[str, str], bytes]] = []
        probe = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self) -> None:
                body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
                sent = {name.lower(): value for name, value in self.headers.items()}
                probe.requests.append((self.command, self.path, sent, body))
                status, headers, payload = probe.routes.get(self.path, (404, {}, b""))
                self.send_response(status)
                for name, value in ({"Content-Length": str(len(payload))} | headers).items():
                    self.send_header(name, value)
                self.end_headers()
                self.wfile.write(payload)

            do_POST = do_GET

            def log_message(self, format: str, *args: object) -> None:
                return

        self._server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(target=self._server.serve_forever, args=(0.05,), daemon=True)

    def __enter__(self) -> Probe:
        self._thread.start()
        return self

    def __exit__(self, *_exc: object) -> None:
        self._server.shutdown()
        self._server.server_close()
        self._thread.join()

    def url(self, path: str) -> str:
        return f"http://127.0.0.1:{self._server.server_address[1]}{path}"

    def paths(self) -> list[str]:
        return [request[1] for request in self.requests]


@pytest.fixture(autouse=True)
def _without_proxies(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("no_proxy", "*")


CREDENTIALS = {"Authorization": "Bearer SECRET", "X-Api-Key": "super-key"}


@pytest.mark.parametrize(
    "url",
    [
        "http://127.0.0.1:x@169.254.169.254/latest/meta-data/",
        "http://localhost:9@attacker.example/",
        "https://user:secret@example.org/private",
        "http://user@127.0.0.1/secret",
        "http://127.0.0.1.evil.example/",
        "https://example.org:port/",
        "https://example.org:65536/",
        "ftp://127.0.0.1/file",
    ],
)
def test_unsafe_urls_are_rejected(url: str) -> None:
    with pytest.raises(ValueError):
        validate_remote_url(url)


@pytest.mark.parametrize(
    "url",
    [
        "http://127.0.0.1:9/ok",
        "http://[::1]:9000/test",
        "https://example.org:8443/a@b",
        "https://example.org/path?q=@ok",
    ],
)
def test_public_and_loopback_urls_are_accepted(url: str) -> None:
    assert validate_remote_url(url) == url


def test_userinfo_never_reaches_the_network_or_the_log(capsys: pytest.CaptureFixture[str]) -> None:
    with Probe() as probe:
        probe.routes["/private"] = (200, {}, b"{}")
        smuggled = probe.url("/private").replace("//", "//user:hunter2@")
        assert fetch_json(smuggled, CREDENTIALS, timeout=2) is None
        assert post_json(smuggled, {"q": 1}, CREDENTIALS, timeout=2) is None
        assert probe.requests == []
    warnings = capsys.readouterr().err
    assert warnings.count("userinfo is not allowed") == 2
    assert "hunter2" not in warnings


def test_every_request_names_the_version_of_the_package() -> None:
    with Probe() as probe:
        probe.routes["/"] = (200, {}, b'{"items": [1]}')
        assert fetch_json(probe.url("/"), timeout=2) == {"items": [1]}
        assert fetch_folded_json(probe.url("/"), "items", sum, timeout=2) == {"items": 1}
        assert post_json(probe.url("/"), {}, timeout=2) == {"items": [1]}
    assert [method for method, _path, _headers, _body in probe.requests] == ["GET", "GET", "POST"]
    for _method, _path, headers, _body in probe.requests:
        assert headers["user-agent"].startswith(f"turtletech-meerkat/{__version__} ")


def test_credentials_follow_redirects_only_within_their_origin() -> None:
    with Probe() as gate, Probe() as land:
        gate.routes["/same"] = (302, {"Location": "/secret"}, b"")
        gate.routes["/secret"] = (200, {}, b'{"secret": true}')
        gate.routes["/cross"] = (302, {"Location": land.url("/land")}, b"")
        gate.routes["/cross-permanent"] = (308, {"Location": land.url("/land")}, b"")
        land.routes["/land"] = (200, {}, b'{"land": true}')

        assert fetch_json(gate.url("/same"), CREDENTIALS, timeout=2) == {"secret": True}
        assert gate.paths() == ["/same", "/secret"]
        for _method, _path, headers, _body in gate.requests:
            assert headers["authorization"] == "Bearer SECRET"
            assert headers["x-api-key"] == "super-key"

        assert fetch_json(gate.url("/cross"), CREDENTIALS, timeout=2) == {"land": True}
        assert post_json(gate.url("/cross"), {"q": 1}, CREDENTIALS, timeout=2) == {"land": True}
        assert gate.requests[-1][3] == b'{"q": 1}'
        assert len(land.requests) == 2
        for method, _path, headers, body in land.requests:
            assert (method, body) == ("GET", b"")
            assert "authorization" not in headers
            assert "x-api-key" not in headers
            assert headers["user-agent"].startswith("turtletech-meerkat/")

        # A payload is not replayed to wherever the redirect points.
        assert post_json(gate.url("/cross-permanent"), {"q": 1}, timeout=2) is None
        assert len(land.requests) == 2


def test_redirect_hops_are_held_to_the_url_policy() -> None:
    with Probe() as gate:
        gate.routes["/meta"] = (302, {"Location": "http://169.254.169.254/latest/meta-data/"}, b"")
        gate.routes["/userinfo"] = (302, {"Location": "http://127.0.0.1:x@169.254.169.254/"}, b"")
        gate.routes["/ftp"] = (302, {"Location": "ftp://127.0.0.1/file"}, b"")
        gate.routes["/loop"] = (302, {"Location": "/loop"}, b"")
        for path in ("/meta", "/userinfo", "/ftp"):
            assert fetch_json(gate.url(path), CREDENTIALS, timeout=2) is None
        assert gate.paths() == ["/meta", "/userinfo", "/ftp"]

        assert fetch_json(gate.url("/loop"), timeout=2) is None
        assert gate.paths().count("/loop") <= 6


def test_a_public_host_cannot_redirect_to_a_loopback_service() -> None:
    handler = _PolicyRedirectHandler()
    request = urllib.request.Request("https://example.org/start", headers=CREDENTIALS)

    def follow(target: str) -> urllib.request.Request | None:
        return handler.redirect_request(request, io.BytesIO(), 302, "Found", Message(), target)

    for target in ("http://127.0.0.1:9000/", "https://localhost/", "http://[::1]/"):
        with pytest.raises(ValueError, match="loopback"):
            follow(target)
    moved = follow("https://cdn.example.org/start")
    assert moved is not None and moved.full_url == "https://cdn.example.org/start"
    assert moved.headers == {}


def test_a_redirect_stays_on_its_site_or_goes_where_the_manifest_points(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(client, "_REDIRECT_HOSTS", set())
    handler = _PolicyRedirectHandler()

    def follows(start: str, target: str) -> bool:
        request = urllib.request.Request(start)
        try:
            handler.redirect_request(request, io.BytesIO(), 302, "Found", Message(), target)
        except ValueError:
            return False
        return True

    docs = "https://acme.github.io/widgets/stats.json"
    assert follows(docs, "https://acme.github.io/widgets/latest/stats.json")
    assert follows("https://example.org/a", "https://www.example.org/a")
    assert follows("https://www.example.org/a", "https://Example.org/a")
    for start, target in (
        (docs, "https://widgets.example/stats.json"),
        ("https://example.org/a", "https://badexample.org/a"),
        ("https://example.org/a", "https://169.254.169.254/latest"),
        ("https://api.example.org/a", "https://cdn.example.org/a"),
        ("http://127.0.0.1:8080/a", "https://example.org/a"),
    ):
        assert not follows(start, target), (start, target)

    client.allow_redirects_to(["https://Widgets.example/docs", "", "not a url"])
    assert follows(docs, "https://widgets.example/stats.json")
    assert not follows(docs, "https://other.example/stats.json")
    assert not follows(docs, "http://widgets.example/stats.json")


def test_a_redirect_is_followed_without_reading_its_body() -> None:
    with Probe() as gate:
        endless = {"Location": "/stats.json", "Content-Length": str(1 << 40)}
        gate.routes["/endless"] = (302, endless, b"")
        gate.routes["/stats.json"] = (200, {}, b'{"ok": 1}')
        assert fetch_json(gate.url("/endless"), timeout=2) == {"ok": 1}


@pytest.mark.parametrize(
    "reply",
    [
        pytest.param((200, {"Transfer-Encoding": "chunked"}, b"40\r\n{"), id="cut-short"),
        pytest.param((200, {}, b"[" * 100_000 + b"]" * 100_000), id="nested-too-deep"),
        pytest.param((429, {"Retry-After": "-1"}, b""), id="negative-retry-after"),
    ],
)
def test_a_bad_reply_is_a_miss_and_not_a_crash(reply: tuple[int, dict[str, str], bytes]) -> None:
    with Probe() as gate:
        gate.routes["/bad"] = reply
        assert fetch_json(gate.url("/bad"), timeout=2, max_retries=1) is None
        assert post_json(gate.url("/bad"), {}, timeout=2, max_retries=1) is None


def test_a_conda_package_with_a_very_long_file_list_is_counted(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The list of ``gdal`` is longer than a response that is held as a whole may be."""
    padding = "ä" * (1 << 19)
    files = [
        {"ndownloads": 2, "attrs": {"subdir": subdir}, "description": padding}
        for subdir in ("linux-64", "osx-64") * 9
    ]
    package = {
        "latest_version": "3.13.4",
        "versions": ["3.13.3", "3.13.4"],
        "ndownloads": 40,
        "files": [*files, {"attrs": None}, None],
        "watchers": 1,
    }
    body = json.dumps(package, ensure_ascii=False).encode()
    assert len(body) > client.MAX_RESPONSE_BYTES
    bodies = [body]
    monkeypatch.setattr(client, "_open", lambda _req, _timeout: io.BytesIO(bodies.pop(0)))
    monkeypatch.setattr("time.sleep", lambda _seconds: None)

    row = collect_conda_forge("gdal", {}, "now")
    assert (row["status"], row["downloads"], row["versions"]) == ("ok", 36, 2)
    assert (row["latest_version"], row["platforms"]) == ("3.13.4", ["linux-64", "osx-64"])

    # A list that breaks off is asked for again, and is no measurement when it stays that way.
    bodies = [body[:-20], body]
    assert collect_conda_forge("gdal", {}, "now")["downloads"] == 36
    bodies = [body[:-20]] * 3
    assert collect_conda_forge("gdal", {}, "now")["status"] == "error"
    for broken in (b"[]", b'{"files": [1 2]}', b'{"files": [}', b'{"files" 1}'):
        bodies = [broken] * 3
        assert collect_conda_forge("gdal", {}, "now")["status"] == "error", broken


def test_a_pypi_project_with_very_many_files_shows_its_version(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    files = [{"filename": "x" * (1 << 20)}]
    releases = {f"4.{minor}.0": files for minor in range(17)}
    project = {"info": {"version": "4.16.0"}, "releases": releases, "urls": files}
    body = json.dumps(project).encode()
    assert len(body) > client.MAX_RESPONSE_BYTES
    answers = {
        "https://pypi.org/pypi/ddtrace/json": body,
        "https://pypi.org/pypi/empty/json": b'{"info": {"version": "1"}, "releases": {}}',
    }

    def opened(request: urllib.request.Request, _timeout: int) -> io.BytesIO:
        return io.BytesIO(answers.get(request.full_url, b"{}"))

    monkeypatch.setattr(client, "_open", opened)
    row = collect_pypi("ddtrace", {}, "now")
    assert (row["latest_version"], row["releases"]) == ("4.16.0", 17)
    assert collect_pypi("empty", {}, "now")["releases"] == 0
