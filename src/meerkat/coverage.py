"""Which sources did not answer in a run, and how a page shows what is left of them.

A row that was not measured keeps its last figures and says of which day they are. A row that
never was measured has no figure, and a zero in its place would be a claim nobody made.
"""

from __future__ import annotations

from typing import Any

NO_ANSWER = "no answer so far"

# The files are written, but a source did not answer for them.
INCOMPLETE = 3

_REGISTRIES = {
    "crates": "crates.io",
    "pypi": "PyPI",
    "conda_forge": "conda-forge",
    "npm": "npm",
    "cran": "CRAN",
}


def day(stamp: Any) -> str:
    """The day of a time stamp."""
    return str(stamp or "")[:10] or "an unknown day"


def shown(row: dict[str, Any], figures: str) -> str:
    """``figures`` of a row, with their day when it is not that of the page, or ``n/a``."""
    status = row.get("status", "ok")
    if status == "error":
        return "n/a"
    return f"{figures} (as of {day(row.get('fetched_at'))})" if status == "cached" else figures


class Gaps:
    """The sources that did not answer, each with the day of the figures that are kept."""

    def __init__(self) -> None:
        self.found: list[tuple[str, str | None]] = []

    def add(self, source: str, row: dict[str, Any], stamp: str = "fetched_at") -> None:
        status = row.get("status", "ok")
        if status == "cached":
            self.found.append((source, day(row.get(stamp))))
        elif status == "error":
            self.found.append((source, None))

    def missing(self, source: str) -> None:
        self.found.append((source, None))

    def lines(self) -> list[str]:
        return [
            f"{source} (no figures so far)" if kept_from is None else f"{source} (kept from {kept_from})"
            for source, kept_from in self.found
        ]


def snapshot_gaps(stats: dict[str, Any], antics_polled: bool) -> Gaps:
    """The sources of a project page that did not answer.

    Without a token nobody asks for the Antics dashboard, so its last figures are no gap.
    """
    gaps = Gaps()
    for key, registry in _REGISTRIES.items():
        for name, row in stats.get(key, {}).items():
            gaps.add(f"{registry} {name}", row)
    if github := stats.get("github"):
        gaps.add(f"GitHub {github.get('repo', '')}", github)
    scholarly = stats.get("scholarly", {})
    for work in scholarly.get("works", []):
        gaps.add(f"citations of {work['doi']}", work)
    for record in scholarly.get("zenodo", []):
        gaps.add(f"Zenodo {record.get('record_id', '')}", record)
    if antics_polled:
        gaps.add("Antics", stats.get("antics") or {})
    return gaps


def add_contribution_gaps(gaps: Gaps, rows: list[dict[str, Any]]) -> None:
    """The upstream projects and packages that did not answer."""
    for row in rows:
        gaps.add(str(row["name"]), row)
        for package in row.get("packages", []):
            source = f"{package['registry']} {package['name']}"
            gaps.add(source, package | {"fetched_at": row.get("fetched_at")})
