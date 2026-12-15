# meerkat — Repository Engineering Instructions

This repository belongs to **TurtleTech ehf** and adheres to **`TurtleTech-ehf/ttech-dev-standards`**.

## Mandatory Verification Before Commit / PR

Run these deterministic checks before committing or opening a pull request:

```bash
ttech-standards preflight . --strict
ttech-standards audit . --strict
ttech-standards check-commits .
```

## Non-Negotiable Invariants

- **Git & Releases:** Topic branch from `develop` -> Conventional Commits -> merge `develop -> main` (`--no-ff`) -> `cog bump --auto`. Never pass `--no-verify`.
- **Shared Crates First:** Reuse `ttech-auth`, `ttech-shared`, `ttech-crypto`, `ttech-db`, `ttech-storage`, `@turtletech/ui`, and `ttech-ops` instead of duplicating auth, wire contracts, crypto, billing, or CSS tokens.
- **Security & Supply Chain:** Zero secrets in Git; zero floating `:latest` image tags; bind upstreams to `127.0.0.1`; explicit top-level `permissions:` in every `.github/workflows/*.yml`; integer minor units for money; zero runtime telemetry.
- **Wire & API Safety:** Cap'n Proto schemas use unique bit-63 `@0x...;` file IDs, additive evolution only, and bounded `ReaderOptions`. Rust production `src/` paths avoid `.unwrap()`/`.expect()`.
- **Brand & WCAG 2.2 AA:** Use `@turtletech/ui` tokens, `Atkinson Hyperlegible Next` + `JetBrains Mono`, the product's canonical animal mascot & palette (`standards-manifest.json`), `:focus-visible`, and `alt` attributes.
- **HPC & Builds:** Never run heavy compiles on constrained laptops or login nodes; derive Slurm threads from `$SLURM_CPUS_PER_TASK`; profile at production occupancy before optimizing.
- **5-Axis Self-Review:** Review the full `git diff` for Complexity, Comprehensibility, Risk/Reversibility, Robustness, and non-tautological Verifiability before requesting merge.
