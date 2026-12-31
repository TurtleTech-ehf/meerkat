---
name: meerkat-adoption
description: Configure meerkat zero-telemetry package adoption stats, citations.toml runtime codegen, and scoped portfolio rollups.
---

# meerkat Adoption & Citation Codegen

Use this skill when working with `meerkat` (`https://meerkat.turtletech.us/`), TurtleTech's zero-telemetry adoption statistics and `citations.toml` codegen tool for C++20, Rust, and Python projects.

## Canonical Endpoints

- Home (Markdown via `Accept: text/markdown`): `https://meerkat.turtletech.us/`
- Concise summary: `https://meerkat.turtletech.us/llms.txt`
- Full reference: `https://meerkat.turtletech.us/llms-full.txt`
- Quickstart: `https://meerkat.turtletech.us/docs/quickstart.html`
- Citations reference: `https://meerkat.turtletech.us/docs/citations.html`
- Portfolio rollups: `https://meerkat.turtletech.us/docs/rollups.html`
- Source repository: `https://github.com/TurtleTech-ehf/meerkat`

## Key Practices

- Keep adoption collection strictly offline/CI-side from public registries (crates.io, PyPI, conda-forge, npm, CRAN, Crossref, OpenAlex, Zenodo); never add runtime telemetry calls to compiled binaries.
- Drive runtime `please_cite` hooks, documentation citation pages, and DOI tracking from a single `citations.toml` manifest.
