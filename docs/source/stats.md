# Usage & Adoption Statistics

Public, aggregate adoption and distribution metrics for `meerkat`, refreshed automatically each week from public registry and scholarly APIs. Machine-readable snapshot (including longitudinal history): [stats.json](https://meerkat.turtletech.us/docs/_static/stats.json) / [stats.capnp.bin](https://meerkat.turtletech.us/docs/_static/stats.capnp.bin).

> **Privacy guarantee**: `meerkat` contains **zero** runtime telemetry and never phones home. All figures below come exclusively from public package registries, GitHub API, and cookieless Antics documentation aggregates.

![meerkat cumulative downloads](_static/adoption_summary.svg)

## Package Registries & Releases

| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |
|---|---|---|---:|---|
| [PyPI](https://pypi.org/project/meerkat-stats/) | `meerkat-stats` | `n/a` | 0 | 0 (30d), 0 releases |
| [GitHub Releases](https://github.com/TurtleTech-ehf/meerkat/releases) | `Release assets & installers` | `v0.7.0` | 47 | 8 tagged releases |

## Codebase Composition (tokei)

Measured natively with `tokei`: **36,558** source lines of code across **108** files (545 comments, 3,313 blanks).

| Language | Files | Code | Comments | Blanks | Share |
|---|---:|---:|---:|---:|---:|
| Rust | 21 | 15,552 | 100 | 1,024 | 42.5% |
| Python | 29 | 9,778 | 68 | 1,257 | 26.7% |
| JSON | 9 | 6,546 | 0 | 0 | 17.9% |
| TypeScript | 5 | 2,674 | 44 | 738 | 7.3% |
| Svelte | 7 | 940 | 0 | 32 | 2.6% |
| ReStructuredText | 7 | 296 | 0 | 83 | 0.8% |
| TOML | 8 | 263 | 19 | 41 | 0.7% |
| SVG | 5 | 183 | 0 | 0 | 0.5% |
| Shell | 2 | 151 | 8 | 19 | 0.4% |
| HTML | 2 | 54 | 0 | 0 | 0.1% |

Repository health: **114** commits (114 in 90d, 114 in 365d), **1** authors, **14** tags (latest `v0.7.0`), **5** CI workflow(s), license `MIT`.

## CHAOSS Sustainability & Security

| Metric | Value | Source |
|---|---|---|
| CHAOSS Bus Factor (50% commit share) | 1 | Local git log |
| New Contributors (90d / 365d) | 1 / 1 | Local git log |
| Dependency Freshness (Libyears) | 0.34 libyears (1/11 outdated) | Cargo.lock + ecosyste.ms |

## FAIR4RS Readiness (7/8)

| Check | Status | Detail |
|---|---|---|
| FRSM-01 (Persistent Identifier (DOI / SWHID)) | MISSING | Add Zenodo/paper DOI or archive in Software Heritage |
| FRSM-02 (Citation Metadata (CITATION.cff / citations.toml)) | PASS | CITATION.cff present |
| FRSM-03 (Software Metadata (codemeta.json / package manifest)) | PASS | codemeta.json present |
| FRSM-04 (Open-Source License (SPDX)) | PASS | Detected license: MIT |
| FRSM-05 (Documentation (README & docs/)) | PASS | README and docs/ directory present |
| FRSM-06 (Versioned Releases (Git tags)) | PASS | 14 version tag(s) detected |
| FRSM-07 (Automated Testing / CI) | PASS | 5 GitHub Actions workflow(s) |
| FRSM-08 (Reproducible Lockfile / SBOM Readiness) | PASS | Present: Cargo.lock |

## Documentation Traffic

Documentation pages on `meerkat.turtletech.us` use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics. View the live read-only public dashboard: [Antics public dashboard](https://antics.turtletech.us).

## Updating These Statistics

This page and `docs/source/_static/stats.json` are regenerated automatically each week by `.github/workflows/update_stats.yml` using `TurtleTech-ehf/meerkat`. Last updated: **2026-12-23T00:01:52Z**.
