<p align="center">
  <img src="branding/meerkat_logo.png" alt="Meerkat mascot logo" width="220" />
</p>

<h1 align="center">meerkat</h1>

<p align="center">
  <strong>Zero-telemetry adoption statistics &amp; method-aware runtime citations for open-source and scientific software.</strong>
</p>

<p align="center">
  <a href="https://meerkat.turtletech.us"><img src="branding/meerkat-badge.svg" alt="Tracked with Meerkat" /></a>
</p>

**Meerkat** stands lookout over your open-source ecosystem -- aggregating public download counts, GitHub community metrics, scholarly citations, Zenodo downloads, and cookieless [Antics](https://antics.turtletech.us) documentation traffic without putting a single line of telemetry in your binaries or libraries.

Pair it with a single `citations.toml` to generate **zero-dependency C++20, Rust, and Python** runtime citation registries (`please_cite`) so users automatically receive exact BibTeX for the methods they actually invoked.

- Website: **https://meerkat.turtletech.us**
- Documentation: **https://meerkat.turtletech.us/docs/**
- Built by **[TurtleTech ehf.](https://turtletech.us)** (Reykjavik, Iceland)

## Why Meerkat?

- **Zero runtime telemetry**: Binaries and libraries never phone home. All figures come exclusively from public aggregate APIs (`crates.io`, `PyPI` / `pypistats`, `conda-forge`, `npm`, `CRAN`, GitHub Releases, Crossref, OpenAlex, Zenodo, and Antics public rollups).
- **Load-safe Antics integration**: Weekly build-time snapshots (`1 HTTP GET/project/week`) into static `stats.json` + native HTML/SVG by default; optional embeds only accept zero-JS, non-polling `/d/{token}/widget` endpoints.
- **Single-source `citations.toml`**: Drives compile-time C++20/Rust/Python codegen, synced docs "How to Cite" pages, and automatic `own = true` DOI citation tracking without inflating counts with upstream method references (`own = false`).
- **Scoped portfolio rollups**: Combine per-project `stats.json` snapshots into lab, personal, or company overview pages with automatic DOI deduplication across shared papers.
- **Zero third-party Python dependencies**: Pure Python 3.11+ stdlib (`tomllib`, `urllib.request`, `json`, `argparse`).

## Quickstart (GitHub Action)

Create `meerkat.toml` in your repository root:

```toml
schema_version = 1

[project]
name = "MyProject"
slug = "myproject"
docs_url = "https://myproject.example.org"
repo = "org/myproject"
citations_file = "citations.toml"

[registries]
pypi = ["myproject"]
crates = ["myproject-core"]
conda_forge = ["myproject"]

[antics]
mode = "dashboard"
share_token = ""
domain = "myproject.example.org"
embed = false

[output]
format = "org" # org | myst | hugo | mkdocs
json = "docs/source/_static/stats.json"
svg = "docs/source/_static/adoption_summary.svg"
svg_doc_path = "/_static/adoption_summary.svg"
page = "docs/orgmode/stats.org"
```

Add `.github/workflows/update_stats.yml`:

```yaml
- uses: TurtleTech-ehf/meerkat@v1
  with:
    config: meerkat.toml
  env:
    GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

## Method-Aware Runtime Citations (`citations.toml`)

```bash
meerkat check-cite --config citations.toml
meerkat codegen-cite --config citations.toml --lang cpp    --out include/CitationsRegistry.hpp
meerkat codegen-cite --config citations.toml --lang rust   --out src/citations.rs
meerkat codegen-cite --config citations.toml --lang python --out src/pkg/_citations.py
meerkat render-citing --config citations.toml --format org --out docs/orgmode/citing.org
```

Universal user opt-outs work everywhere: `--no-cite`, `NO_CITE=1`, `RG_NO_CITE=1`, `<TOOL>_NO_CITE=1`, and automatic silence under `PYTEST_CURRENT_TEST`.

## Part of the TurtleTech Research Stack

- **[Antics](https://antics.turtletech.us)** -- Cookieless, privacy-respecting web analytics for your documentation sites.
- **[OokCite](https://ookcite.turtletech.us)** -- Instant DOI resolution, BibTeX formatting, and bibliography auditing.
- **[Snapper](https://snapper.turtletech.us)** -- Format-aware semantic line breaks for clean academic git diffs.
- **[Ridley](https://ridley.turtletech.us)** -- Local-first research paper library and PDF annotator.

## License

MIT License -- Copyright (c) TurtleTech ehf.
