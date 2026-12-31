<p align="center">
  <img src="branding/meerkat_logo.png" alt="Meerkat mascot logo" width="220" />
</p>

<h1 align="center">meerkat</h1>

<p align="center">
  <strong>Zero-telemetry adoption statistics &amp; method-aware runtime citations for open-source and scientific software.</strong>
</p>

<p align="center">
  <a href="https://meerkat.turtletech.us"><img src="src/meerkat/sphinx_site/static/badges/meerkat-badge.svg" alt="Tracked with Meerkat" /></a>
</p>

**Meerkat** stands lookout over your open-source ecosystem. It aggregates public download counts, GitHub community metrics, scholarly citations, Zenodo downloads, and cookieless [Antics](https://antics.turtletech.us) documentation traffic, and puts no telemetry in your binaries or libraries.

Pair it with a single `citations.toml` to generate **zero-dependency C++20, Rust, and Python** runtime citation registries (`please_cite`) so users automatically receive exact BibTeX for the methods they actually invoked.

- Website: **https://meerkat.turtletech.us**
- Documentation: **https://meerkat.turtletech.us/docs/**
- Built by **[TurtleTech ehf.](https://turtletech.us)** (Reykjavik, Iceland)

## Why Meerkat?

- **Zero runtime telemetry**: Binaries and libraries never phone home. All figures come exclusively from public aggregate APIs (`crates.io`, `PyPI` / `pypistats`, `conda-forge`, `npm`, `CRAN`, GitHub Releases, Crossref, OpenAlex, Zenodo, and Antics public rollups).
- **Load-safe Antics integration**: Weekly build-time snapshots (`1 HTTP GET/project/week`) into static `stats.json` + native HTML/SVG by default; optional embeds only accept zero-JS, non-polling `/d/{token}/widget` endpoints.
- **Single-source `citations.toml`**: Drives compile-time C++20/Rust/Python codegen, synced docs "How to Cite" pages, and automatic `own = true` DOI citation tracking without inflating counts with upstream method references (`own = false`).
- **Scoped portfolio rollups**: Combine per-project `stats.json` snapshots into lab, personal, or company overview pages with automatic DOI deduplication across shared papers.
- **Upstream contributions & verifiable CV components**: Track merged PRs authored, peer reviews of others' PRs (self-reviews excluded via `reviewed-by:{handle} -author:{handle}`), committer rank (`#N committer`), and upstream package reach, kept strictly separate from owned totals. Export drop-in LaTeX, Typst, Org-mode, Markdown, JSON Resume, HTML5, prose, and grouped dual-bar SVG artifacts.
- **Zero third-party Python dependencies + Native Rust / Cap'n Proto engine**: Pure Python 3.11+ stdlib (`tomllib`, `urllib.request`, `json`, `argparse`) alongside a native Rust CLI (`meerkat`) with packed Cap'n Proto snapshots, `tokei` codebase analytics, FAIR4RS checks, CHAOSS sustainability metrics, and CycloneDX 1.6 SBOMs.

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

Save this as `.github/workflows/update_stats.yml`. Each week it refreshes the files named under `[output]` and commits them. With `pull-request: true` under `with:` it opens a pull request instead, for a main branch that takes no push.

```yaml
name: statistics
on:
  schedule:
    - cron: "0 6 * * 1"
  workflow_dispatch:
permissions:
  contents: read
jobs:
  statistics:
    permissions:
      contents: write
      pull-requests: write
    uses: TurtleTech-ehf/meerkat/.github/workflows/stats.yml@v0.12.1
```

When a source does not answer, its last figures stay on the page with the date they are from, and one that never answered shows `n/a` instead of a zero. `meerkat fetch`, `rollup` and `contributions` then write all files and end with exit code 3. The workflow commits the files and fails after that, so that the gap is seen.

Another job can run meerkat as a step with `uses: TurtleTech-ehf/meerkat@v0.12.1`. That action writes the files and commits nothing. A source that did not answer is a warning there, and sets the output `complete` to `false`.

## Method-Aware Runtime Citations (`citations.toml`)

```bash
meerkat check-cite --config citations.toml
meerkat codegen-cite --config citations.toml --lang cpp    --out include/CitationsRegistry.hpp
meerkat codegen-cite --config citations.toml --lang rust   --out src/citations.rs
meerkat codegen-cite --config citations.toml --lang python --out src/pkg/_citations.py
meerkat render-citing --config citations.toml --format org --out docs/orgmode/citing.org
```

Universal user opt-outs work everywhere: `--no-cite`, `NO_CITE=1`, `RG_NO_CITE=1`, `<TOOL>_NO_CITE=1`, and automatic silence under `PYTEST_CURRENT_TEST`.

## Upstream Open-Source Contributions & CV Components

Track contributions to external projects you maintain or contribute to (merged PRs, peer reviews of others' PRs, committer rank, and attached upstream package downloads) either standalone (`examples/contributions.toml`) or embedded inside `rollup.toml`:

```bash
GITHUB_TOKEN=$(gh auth token) meerkat contributions --manifest examples/contributions.toml
meerkat render-cv --in examples/dist/contributions.json --format latex --out cv_oss.tex
meerkat render-cv --in examples/dist/contributions.json --format prose
```

Paths in a manifest are relative to the manifest, so its files are in `examples/dist/`. The Rust client also reads the Cap'n Proto copy `examples/dist/contributions.capnp.bin`.

Live example: [research.rgoswami.me/software/stats/#upstream-contributions](https://research.rgoswami.me/software/stats/#upstream-contributions) · Guide: [meerkat.turtletech.us/docs/contributions.html](https://meerkat.turtletech.us/docs/contributions.html).

## Part of the TurtleTech Research Stack

- **[Antics](https://antics.turtletech.us)**: Cookieless, privacy-respecting web analytics for your documentation sites.
- **[OokCite](https://ookcite.turtletech.us)**: Instant DOI resolution, BibTeX formatting, and bibliography auditing.
- **[Snapper](https://snapper.turtletech.us)**: Format-aware semantic line breaks for clean academic git diffs.
- **[Ridley](https://ridley.turtletech.us)**: Local-first research paper library and PDF annotator.

## Documentation sites

`meerkat.sphinx_site` sets up a whole Sphinx manual from `CITATION.cff` and `meerkat.toml`: the theme, the navigation bar, links to the sources, the badges at the foot, an error page, `llms.txt`, and pages written in Org. `conf.py` keeps only what is special to the project.

```python
extensions = ["meerkat.sphinx_site"]
```

Install it with the extra `site`. Guide: [meerkat.turtletech.us/docs/sphinx-site.html](https://meerkat.turtletech.us/docs/sphinx-site.html).

## Bills of materials

`meerkat export-sbom` writes one CycloneDX 1.6 document from the lock files and manifests of Rust, Python, JavaScript, conda, Zig, Fortran, Julia, R, Nim, Ruby, Emacs Lisp and Meson projects. The action `TurtleTech-ehf/meerkat/setup` puts the program of a release on the `PATH` of a workflow. Guide: [meerkat.turtletech.us/docs/sbom.html](https://meerkat.turtletech.us/docs/sbom.html).

## Sphinx discoverability

`meerkat.sphinx_discoverability` is a zero-dependency Sphinx extension. It adds a page description, a canonical URL, Open Graph and Twitter tags, and Schema.org JSON-LD through Sphinx's `metatags` context, and puts them into the page itself for a theme that does not print that, such as Shibuya. An HTML build also writes `robots.txt` and stamps missing sitemap `<lastmod>` values from git. The rest of the sitemap stays as it is, with other languages, images and the entries of a sitemap index.

```python
extensions = ["meerkat.sphinx_discoverability"]

html_baseurl = "https://project.example/"
meerkat_site_description = "One sentence about the project."
meerkat_author_id = "https://research.rgoswami.me/#person"
meerkat_programming_languages = ["Python", "Rust"]
```

`index` resolves to the site root (`https://project.example/`). The `dirhtml` builder maps other pages to `pagename/`, whereas `html` writes `pagename.html` unless `meerkat_clean_urls` is true. Sitemap `<loc>` entries follow the same rule when they fall under `html_baseurl` without a query or fragment.

Antics and Snapper stay out of `metatags` until you opt in, so the default HTML head is unchanged. A non-empty `meerkat_antics_token` turns the Antics tags on even when `meerkat_antics_enable` is false.

```python
meerkat_antics_enable = True
meerkat_antics_host = "https://antics-api.turtletech.us"
meerkat_antics_token = ""
meerkat_antics_errors = True
meerkat_antics_outbound = True
meerkat_snapper_enable = True
meerkat_snapper_src = "https://snapper.turtletech.us/sembr.js"
meerkat_snapper_default = ""  # "on" or "off"
meerkat_snapper_engine = ""  # "wasm" or "js"
```

`antics_head_tags()` and `snapper_head_tags()` build those snippets. `antics_share_url_from_meerkat_toml()` reads `[antics].dashboard_url`, or `https://antics.turtletech.us/share/{share_token}` when that URL is empty and `share_token` is set. Each HTML page exposes the result as `meerkat_antics_share_url` (empty when `meerkat.toml` does not name one).

Shibuya's Ecosystem menu comes from `ecosystem_nav_links()`. Pass `exclude` to drop the current site:

```python
from meerkat.sphinx_discoverability import ecosystem_nav_links

html_theme_options = {
    "nav_links": [ecosystem_nav_links(exclude={"https://project.example/"})],
}
```

## License

MIT License. Copyright (c) TurtleTech ehf.
