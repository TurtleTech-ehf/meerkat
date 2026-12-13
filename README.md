# TurtleTech-ehf/adoption-stats

Zero-dependency Python 3.11+ CLI and composite GitHub Action for:

1. **Public software adoption statistics** (`crates.io`, `PyPI`/`pypistats`, `conda-forge`, `npm`, `CRAN`, GitHub Releases/stars, Crossref/OpenAlex citations, Zenodo downloads, and load-safe weekly snapshots from [Antics](https://antics.turtletech.us/) public dashboards).
2. **Scoped portfolio rollups** (`research.rgoswami.me`, `rgoswami.me`, `turtletech.us`) aggregating live per-project `stats.json` endpoints with unique-DOI citation deduplication.
3. **Method-aware runtime citations (`citations.toml` -> `please-cite`)**: zero-dependency compile-time codegen for C++20, Rust, and Python plus synced Sphinx/MyST "How to Cite" pages.

## Privacy & Load Guarantees

- **Zero runtime telemetry**: Generated binaries and libraries never phone home.
- **Load-safe Antics integration**: Weekly build-time snapshot (`1 HTTP GET/project/week`) into static `stats.json` + native HTML/SVG. Live embeds (`embed = true`) are strictly opt-in and restricted to Antics's zero-JS, non-polling, rollup-backed `/d/{token}/widget` endpoint (never the polling `/share/{token}` route).

## GitHub Action Usage

```yaml
- uses: TurtleTech-ehf/adoption-stats@v1
  with:
    config: .adoption-stats.toml
  env:
    GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```
