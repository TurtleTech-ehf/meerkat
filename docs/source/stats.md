# Usage & Adoption Statistics

Public, aggregate adoption and distribution metrics for `meerkat`, refreshed automatically each week from public registry and scholarly APIs. Machine-readable snapshot (including longitudinal history): [stats.json](https://meerkat.turtletech.us/docs/_static/stats.json) / [stats.capnp.bin](https://meerkat.turtletech.us/docs/_static/stats.capnp.bin).

> **Privacy guarantee**: `meerkat` contains **zero** runtime telemetry and never phones home. All figures below come exclusively from public package registries, GitHub API, and cookieless Antics documentation aggregates.

![meerkat cumulative downloads](_static/adoption_summary.svg)

## Package Registries & Releases

| Channel | Package / Artifact | Latest | Total Downloads | Recent / Notes |
|---|---|---|---:|---|
| [GitHub Releases](https://github.com/TurtleTech-ehf/meerkat/releases) | `Release assets & installers` | `v0.10.3` | 907 | 17 tagged releases |

## Codebase Composition (tokei)

Measured natively with `tokei`: **38,803** source lines of code across **132** files (887 comments, 4,208 blanks).

| Language | Files | Code | Comments | Blanks | Share |
|---|---:|---:|---:|---:|---:|
| Rust | 23 | 19,537 | 144 | 1,252 | 50.3% |
| Python | 40 | 12,968 | 131 | 1,779 | 33.4% |
| TypeScript | 5 | 2,674 | 44 | 738 | 6.9% |
| Svelte | 7 | 940 | 0 | 32 | 2.4% |
| JSON | 7 | 810 | 0 | 0 | 2.1% |
| ReStructuredText | 9 | 573 | 0 | 164 | 1.5% |
| CSS | 4 | 384 | 16 | 11 | 1.0% |
| TOML | 8 | 283 | 20 | 43 | 0.7% |
| Emacs Lisp | 1 | 178 | 35 | 19 | 0.5% |
| SVG | 6 | 150 | 0 | 0 | 0.4% |

Repository health: **228** commits (228 in 90d, 228 in 365d), **2** authors, **25** tags (latest `v0.10.3`), **6** CI workflow(s), license `MIT`.

## CHAOSS Sustainability & Security

| Metric | Value | Source |
|---|---|---|
| CHAOSS Bus Factor (50% commit share) | 1 | Local git log |
| New Contributors (90d / 365d) | 2 / 2 | Local git log |
| Dependency Freshness (Libyears) | 1.57 libyears (3/12 outdated) | Cargo.lock + crates.io index |

## FAIR4RS Readiness (7/8)

| Check | Status | Detail |
|---|---|---|
| FRSM-01 (Persistent Identifier (DOI / SWHID)) | MISSING | Add Zenodo/paper DOI or archive in Software Heritage |
| FRSM-02 (Citation Metadata (CITATION.cff / citations.toml)) | PASS | CITATION.cff present |
| FRSM-03 (Software Metadata (codemeta.json / package manifest)) | PASS | codemeta.json present |
| FRSM-04 (Open-Source License (SPDX)) | PASS | Detected license: MIT |
| FRSM-05 (Documentation (README & docs/)) | PASS | README and docs/ directory present |
| FRSM-06 (Versioned Releases (Git tags)) | PASS | 25 version tag(s) detected |
| FRSM-07 (Automated Testing / CI) | PASS | 6 GitHub Actions workflow(s) |
| FRSM-08 (Reproducible Lockfile / SBOM Readiness) | PASS | Present: Cargo.lock |

## Documentation Traffic

Documentation pages on `meerkat.turtletech.us` use cookieless, privacy-respecting [Antics](https://antics.turtletech.us/) analytics. View the live read-only public dashboard: [Antics public dashboard](https://antics.turtletech.us).

## Updating These Statistics

This page and `docs/source/_static/stats.json` are regenerated automatically each week by `.github/workflows/update_stats.yml` using `TurtleTech-ehf/meerkat`. Last updated: **2026-12-27T11:48:13Z**.
