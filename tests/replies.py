"""A scripted service for the collector tests."""

from __future__ import annotations

import json
from typing import Any

BEFORE = "2026-12-08T06:00:00Z"
NOW = "2026-12-15T06:00:00Z"


class Replies:
    """Answers a request with the first route its URL or its body contains.

    It refuses the others and records what was asked for. The instance is a fetcher and its
    ``post`` method a poster.
    """

    def __init__(self, *routes: tuple[str, Any]) -> None:
        self.routes = routes
        self.asked: list[str] = []

    def _answer(self, request: str) -> Any | None:
        self.asked.append(request)
        return next((reply for part, reply in self.routes if part in request), None)

    def __call__(self, url: str, _headers: Any = None, _timeout: int = 20) -> Any | None:
        return self._answer(url)

    def post(
        self, _url: str, body: dict[str, Any], _headers: Any = None, _timeout: int = 30
    ) -> Any | None:
        return self._answer(json.dumps(body))
