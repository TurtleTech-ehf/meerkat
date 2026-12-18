# Changelog

All notable changes to `TurtleTech-ehf/meerkat` are documented here.

- - -
## [v0.6.0](https://github.com/TurtleTech-ehf/meerkat/compare/cb49a79507947fb6a3983b5b3de17855f439b73e..v0.6.0) - 2026-12-18
#### Features
- (**sphinx**) add Antics, Snapper, and expanded ecosystem discoverability - ([cb49a79](https://github.com/TurtleTech-ehf/meerkat/commit/cb49a79507947fb6a3983b5b3de17855f439b73e)) - [@HaoZeke](https://github.com/HaoZeke)

- - -

## [v0.5.0](https://github.com/TurtleTech-ehf/meerkat/compare/6c42b8f833bedfc86825c36135bbb10c1cbadae2..v0.5.0) - 2026-12-17
#### Features
- (**sphinx**) add reusable sphinx_discoverability extension and test suite - ([0963623](https://github.com/TurtleTech-ehf/meerkat/commit/0963623e8f2371829f1fff3cfbe81ea313786e5d)) - [@HaoZeke](https://github.com/HaoZeke)
#### Documentation
- (**changelog**) add Cocogitto release delimiter - ([d289f6e](https://github.com/TurtleTech-ehf/meerkat/commit/d289f6e49b8093c71cd15c342eacba5868dfe8a6)) - [@HaoZeke](https://github.com/HaoZeke)

- - -


## 0.4.2 - 2026-12-14

### Performance & Hardening

- **Single-pass Git & parallel codebase analytics**: collapsed `collect_git_health` into a single `git log` pass overlapped via `rayon::join` with `git tag` and `tokei::Languages::get_statistics` (eliminating upfront `git rev-parse` overhead on normal repos). Local `meerkat code-stats --path .` median latency dropped from **2,655.0 ms → 465.3 ms** (**5.71x faster**).
- **Release binary optimization**: thin-LTO, single codegen unit, symbol stripping, and `panic = "abort"` reduced the `x86_64-unknown-linux-gnu` release binary from **14.21 MB (13.55 MiB) → 9.90 MB (9.44 MiB)** (**30.3% smaller**).
- **Cross-stack HTTP & wire security hardening**:
  - Rust (`rust/src/http.rs`) & Python (`src/meerkat/http.py`) parity for `validate_remote_url` (HTTPS-only remote guard with loopback exception for tests; blocks `file://`, `ftp://`, plaintext remote HTTP, control/CRLF injection, and oversized URLs), 16 MiB response body cap, bounded `429`/`5xx` retries respecting `Retry-After`, and in-memory URL dedup cache in Rust.
  - Explicit Cap'n Proto `ReaderOptions` DoS limits (`traversal_limit_in_words`, `nesting_limit`) + 32 MiB `MAX_WIRE_BYTES` guard before buffer allocation across all 5 decoders (`rust/src/wire.rs`).
  - Atomic sibling-temp write-then-rename (`atomic_write`) across CLI/fetch/rollup artifact writers.
- **Multi-year GraphQL contribution discovery & batched verification**: Rust + Python parity for multi-year GitHub GraphQL auto-discovery, batched repository PR/review verification, selective committer-rank fetching, and rich CV / Svelte `<ContributionsCard />` updates.
- **Adversarial verification**: added Rust integration test (`hardening_url_validation_wire_dos_guards_atomic_write_and_git_parsers`) and Python test (`test_http_url_validation_and_rejection`); zero warnings under `cargo clippy --locked --all-targets -- -D warnings`.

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
