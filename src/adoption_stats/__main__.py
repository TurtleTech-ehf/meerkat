"""Module entrypoint for ``python3 -m adoption_stats``."""

from __future__ import annotations

from adoption_stats.cli import main

if __name__ == "__main__":
    raise SystemExit(main())
