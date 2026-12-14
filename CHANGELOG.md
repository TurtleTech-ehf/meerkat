# Changelog

All notable changes to `TurtleTech-ehf/meerkat` are documented here.

## 0.4.1 - 2026-12-14

### Added

- **Upstream open-source contributions & CV components (full cross-stack parity)**:
  - Rust & Python parity for `meerkat contributions --manifest <path>` and `meerkat render-cv --in <json|capnp.bin> --format <latex|typst|org|markdown|json-resume|html|prose>`, plus embedded `"Contributions to Other Projects"` sections inside `meerkat rollup` that keep upstream project stars and package downloads strictly separate from owned-project totals.
  - Self-reviews explicitly excluded (`reviewed-by:{handle} -author:{handle}`), clickable GitHub provenance links, committer rank (`#N committer`), attached upstream package reach (`crates`, `pypi`, `conda_forge`, `npm`, `cran`), grouped dual-bar SVG chart, and resilient cached fallback.
  - Interactive Svelte 5 `<ContributionsCard />` component and `"Upstream & CV"` demo tab in `site-svelte`, plus `decodeContributionsSnapshotPacked()` in `@haozeke/capnp` with 3-way Rust / C++ `capnp` / TypeScript wire parity (`site-svelte/static/contributions.capnp.bin`).
  - `meerkat convert` and `meerkat inspect` auto-discrimination for `StatsSnapshot`, `ContributionsSnapshot`, and `PortfolioRollup`, plus `mode: contributions` in `action.yml`, `examples/contributions.toml`, and `docs/source/contributions.rst`.

### Changed & Hardened

- **Hardened pooled HTTP client & parallel collection**: single persistent `ureq::Agent` with connection pooling and TLS reuse, `rayon` parallel fetching, and size-optimized release profile (`lto = "thin"`, `strip = "symbols"`, `panic = "abort"`).
- **CI & linting**: SHA-pinned GitHub Actions across `ci.yml`, `ci_docs.yml`, and `update_stats.yml`, and zero-warning `cargo clippy --locked --all-targets -- -D warnings`.

## 0.4.0 - 2026-12-14

### Added

- **Downstream dependency impact** (`ecosyste.ms` + `deps.dev`): `dependent_packages`, `dependent_repos`, and `direct_dependents` collected for crates.io, PyPI, and npm and aggregated into `SnapshotTotals` and `PortfolioRollup`.
- **FAIR4RS standards interop** (`meerkat export-metadata`): export CFF 1.2.0 (`CITATION.cff`), CodeMeta v3.1 JSON-LD (`codemeta.json`), BibLaTeX `@software`, and Software Heritage archival snapshot `SWHID` (`archive.softwareheritage.org`).
- **CHAOSS sustainability & supply-chain security** (`SustainabilityMetrics`): local Git Bus Factor (50% commit share), new contributors (90d / 365d), OpenSSF Scorecard (`api.securityscorecards.dev`), and Cargo dependency freshness in Libyears.
- **Automated FAIR4RS readiness checklist** (`meerkat fair-check`): 8 transparent FAIR-IMPACT FRSM-01..FRSM-08 checks encoded directly in `FairnessReport` (`stats.capnp.bin` & `stats.json`).
- **Interdisciplinary scholarly impact**: DataCite software DOI citation counts (`api.datacite.org`) merged with Crossref & OpenAlex, plus OpenAlex citing-work research fields and FAIRSECO-style pure-SVG field radar (`*_fields.svg`).
- **RO-Crate 1.1 & deterministic CycloneDX 1.6 SBOMs** (`meerkat export-rocrate`, `meerkat export-sbom`): export W3C RO-Crate 1.1 JSON-LD bundles and reproducible CycloneDX 1.6 SBOMs (`Cargo.lock` PURLs + binary SHA-256 + `actions/attest-sbom` compatibility, modelled on `stackhands/eb-local`).
- **Upstream open-source contributions & academic CV generator** (`meerkat contributions`, `meerkat cv`): track merged/reviewed PRs and committer rank on external repos without polluting owned-project download totals, and export LaTeX, Typst, Org-mode, Markdown, or JSON CV sections.
- **Hardened cross-platform release workflow** (`.github/workflows/release.yml`): SHA-pinned actions, `origin/main` ancestry guard, `x86_64-unknown-linux-gnu` / `aarch64-unknown-linux-gnu` / `aarch64-apple-darwin` release binaries, `SHA256SUMS`, SLSA build provenance (`actions/attest-build-provenance`), and per-binary CycloneDX 1.6 SBOM attestations (`actions/attest-sbom`).
- **Wire-compatible Cap'n Proto v0.4.0 schema extension** (`schemas/meerkat.capnp`) + regenerated `@haozeke/capnpc-ts` browser decoder (`site-svelte`) displaying live CHAOSS Bus Factor, OpenSSF Scorecard, Libyears, SWHID, and FAIR4RS score from `/stats.capnp.bin`.

## 0.3.0 - 2026-12-13

### Added

- Native Rust CLI & library (`meerkat-stats`) with embedded `tokei` codebase analytics, Git repository health, packed Cap'n Proto binary snapshots (`stats.capnp.bin`), and pure-TypeScript `@haozeke/capnp` live browser decoding in `site-svelte`.
