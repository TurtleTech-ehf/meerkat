# Usage & Adoption Statistics

Public, aggregate adoption and distribution metrics for `meerkat`, refreshed automatically each week from public registry and scholarly APIs. Machine-readable snapshot (including longitudinal history): [stats.json](https://meerkat.turtletech.us/docs/_static/stats.json) / [stats.capnp.bin](https://meerkat.turtletech.us/docs/_static/stats.capnp.bin).

> **Privacy guarantee**: `meerkat` contains **zero** runtime telemetry and never phones home. All figures below come exclusively from public package registries, GitHub API, and cookieless Antics documentation aggregates.

![meerkat cumulative downloads](_static/adoption_summary.svg)

## Package Registries & Releases

| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |
|---|---|---|---:|---|
| [PyPI](https://pypi.org/project/meerkat-stats/) | `meerkat-stats` | `n/a` | 0 | 0 (30d), 0 releases |
| [GitHub Releases](https://github.com/TurtleTech-ehf/meerkat/releases) | `Release assets & installers` | `n/a` | 0 | 0 tagged releases |

## Codebase Composition (tokei)

Measured natively with `tokei`: **24,871** source lines of code across **84** files (228 comments, 1,883 blanks).

| Language | Files | Code | Comments | Blanks | Share |
|---|---:|---:|---:|---:|---:|
| Rust | 19 | 10,807 | 47 | 653 | 43.5% |
| JSON | 9 | 6,546 | 0 | 0 | 26.3% |
| Python | 17 | 3,547 | 13 | 341 | 14.3% |
| TypeScript | 5 | 2,621 | 44 | 723 | 10.5% |
| Svelte | 7 | 687 | 0 | 36 | 2.8% |
| SVG | 5 | 183 | 0 | 0 | 0.7% |
| ReStructuredText | 6 | 145 | 0 | 45 | 0.6% |
| TOML | 3 | 108 | 0 | 16 | 0.4% |
| Shell | 1 | 56 | 4 | 8 | 0.2% |
| HTML | 2 | 54 | 0 | 0 | 0.2% |

Repository health: **25** commits (25 in 90d, 25 in 365d), **1** authors, **7** tags (latest `v1`), **4** CI workflow(s), license `MIT`.

## CHAOSS Sustainability & Security

| Metric | Value | Source |
|---|---|---|
| CHAOSS Bus Factor (50% commit share) | 1 | Local git log |
| New Contributors (90d / 365d) | 1 / 1 | Local git log |
| Dependency Freshness (Libyears) | -1.00 libyears (0/11 outdated) | Cargo.lock + ecosyste.ms |

## FAIR4RS Readiness (7/8)

| Check | Status | Detail |
|---|---|---|
| FRSM-01 (Persistent Identifier (DOI / SWHID)) | MISSING | Add Zenodo/paper DOI or archive in Software Heritage |
| FRSM-02 (Citation Metadata (CITATION.cff / citations.toml)) | PASS | CITATION.cff present |
| FRSM-03 (Software Metadata (codemeta.json / package manifest)) | PASS | codemeta.json present |
| FRSM-04 (Open-Source License (SPDX)) | PASS | Detected license: MIT |
| FRSM-05 (Documentation (README & docs/)) | PASS | README and docs/ directory present |
| FRSM-06 (Versioned Releases (Git tags)) | PASS | 7 version tag(s) detected |
| FRSM-07 (Automated Testing / CI) | PASS | 4 GitHub Actions workflow(s) |
| FRSM-08 (Reproducible Lockfile / SBOM Readiness) | PASS | Present: Cargo.lock |

## Documentation Traffic

Documentation pages on `meerkat.turtletech.us` use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics. View the live read-only public dashboard: [Antics public dashboard](https://antics.turtletech.us).

## Updating These Statistics

This page and `docs/source/_static/stats.json` are regenerated automatically each week by `.github/workflows/update_stats.yml` using `TurtleTech-ehf/meerkat`. Last updated: **2026-12-14T10:20:10Z**.
