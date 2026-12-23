"""Command-line interface for meerkat."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from meerkat.cite_codegen import (
    check_citations,
    generate_cpp_header,
    generate_python_module,
    generate_rust_module,
)
from meerkat.config import (
    ConfigError,
    load_citations_config,
    load_contributions_config,
    load_project_config,
    load_rollup_config,
)
from meerkat.contributions import contributions_from_rollup, render_cv, run_contributions
from meerkat.coverage import INCOMPLETE, Gaps, snapshot_gaps
from meerkat.fetch import run_fetch
from meerkat.render import render_citing_page
from meerkat.rollup import run_rollup


def _exit_code(gaps: Gaps) -> int:
    """Name what did not answer, and tell a script about it."""
    if not gaps.found:
        return 0
    print("[warn] this run is incomplete, no answer for:", file=sys.stderr)
    for line in gaps.lines():
        print(f"[warn]   {line}", file=sys.stderr)
    return INCOMPLETE


def _cmd_fetch(args: argparse.Namespace) -> int:
    cfg_path = Path(args.config)
    if args.config == "meerkat.toml" and not cfg_path.exists() and Path("adoption-stats.toml").exists():
        cfg_path = Path("adoption-stats.toml")
    cfg = load_project_config(cfg_path)
    stats = run_fetch(cfg)
    tot = stats["totals"]
    print(
        f"Updated {cfg.name} ({stats['updated_utc']}): "
        f"downloads={tot['all_downloads']:,}, citations={tot['citations']:,}"
    )
    polled = cfg.antics is not None and bool(cfg.antics.share_token)
    return _exit_code(snapshot_gaps(stats, antics_polled=polled))


def _cmd_rollup(args: argparse.Namespace) -> int:
    import json

    cfg = load_rollup_config(Path(args.manifest))
    local_map: dict[str, Path] | None = None
    if getattr(args, "local_map", ""):
        raw = json.loads(Path(args.local_map).read_text(encoding="utf-8"))
        local_map = {str(k): Path(str(v)) for k, v in raw.items()}
    gaps = Gaps()
    rollup = run_rollup(cfg, local_map=local_map, gaps=gaps)
    tot = rollup["totals"]
    print(
        f"Updated rollup '{cfg.scope}' ({rollup['updated_utc']}): "
        f"{tot['ok_count']}/{tot['project_count']} projects, "
        f"downloads={tot['all_downloads']:,}, citations={tot['citations']:,}"
    )
    return _exit_code(gaps)


def _cmd_codegen_cite(args: argparse.Namespace) -> int:
    cfg = load_citations_config(Path(args.config))
    if args.lang == "cpp":
        code = generate_cpp_header(cfg, namespace=args.namespace or None)
    elif args.lang == "rust":
        code = generate_rust_module(cfg)
    elif args.lang == "python":
        code = generate_python_module(cfg)
    else:
        raise ConfigError(f"unsupported language {args.lang!r}")
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(code, encoding="utf-8")
    print(f"Generated {args.lang} citation registry -> {out_path}")
    return 0


def _cmd_render_citing(args: argparse.Namespace) -> int:
    cfg = load_citations_config(Path(args.config))
    content = render_citing_page(cfg, fmt=args.format)
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(content, encoding="utf-8")
    print(f"Rendered citing page ({args.format}) -> {out_path}")
    return 0


def _cmd_contributions(args: argparse.Namespace) -> int:
    cfg = load_contributions_config(Path(args.manifest))
    gaps = Gaps()
    snap = run_contributions(cfg, gaps=gaps)
    tot = snap["totals"]
    print(
        f"Updated contributions for @{cfg.contributor.handle} ({snap['updated_utc']}): "
        f"{tot['ok_count']}/{tot['project_count']} projects, "
        f"merged_prs={tot['merged_prs']:,}, reviewed_prs={tot['reviewed_prs']:,}"
    )
    return _exit_code(gaps)


def _cmd_render_cv(args: argparse.Namespace) -> int:
    import json

    try:
        raw = json.loads(Path(args.input).read_bytes())
    except ValueError as exc:
        raise ConfigError(
            f"{args.input} is not JSON. Use the .json copy of a Cap'n Proto snapshot"
        ) from exc
    if not isinstance(raw, dict) or not raw.keys() & {"contributions", "rollup"}:
        raise ConfigError(f"{args.input} is neither a contributions nor a rollup snapshot")
    snap = raw if "contributions" in raw and "totals" in raw and "rollup" not in raw else contributions_from_rollup(raw)
    rendered = render_cv(
        snap,
        fmt=args.format,
        max_items=args.max_items,
        min_prs=args.min_prs,
    )
    if args.out:
        out_path = Path(args.out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8")
        print(f"Rendered CV ({args.format}) -> {out_path}")
    else:
        sys.stdout.write(rendered)
    return 0


def _cmd_check_cite(args: argparse.Namespace) -> int:
    cfg = load_citations_config(Path(args.config))
    errors = check_citations(cfg, online=bool(args.online))
    if errors:
        for err in errors:
            print(f"[error] {err}", file=sys.stderr)
        return 1
    print(f"citations.toml OK ({len(cfg.entries)} entries, software={cfg.software})")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="meerkat",
        description="Public adoption statistics, Antics snapshots, scoped rollups, and runtime citation codegen.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_fetch = sub.add_parser("fetch", help="Fetch public adoption metrics and render /stats artifacts.")
    p_fetch.add_argument("--config", default="meerkat.toml", help="Path to meerkat.toml")
    p_fetch.set_defaults(func=_cmd_fetch)

    p_rollup = sub.add_parser("rollup", help="Aggregate live per-project stats.json snapshots.")
    p_rollup.add_argument("--manifest", required=True, help="Path to rollup TOML manifest")
    p_rollup.add_argument(
        "--local-map",
        default="",
        help="JSON file with the local stats.json of a project under its repository "
        "(github.com/owner/name), or under its slug when no other project has that slug",
    )
    p_rollup.set_defaults(func=_cmd_rollup)

    p_gen = sub.add_parser("codegen-cite", help="Generate zero-dep runtime citation registry code.")
    p_gen.add_argument("--config", default="citations.toml", help="Path to citations.toml")
    p_gen.add_argument("--lang", required=True, choices=("cpp", "rust", "python"))
    p_gen.add_argument("--out", required=True, help="Output file path")
    p_gen.add_argument("--namespace", default="", help="Optional C++ namespace override")
    p_gen.set_defaults(func=_cmd_codegen_cite)

    p_cite = sub.add_parser("render-citing", help="Render docs 'How to Cite' page from citations.toml.")
    p_cite.add_argument("--config", default="citations.toml", help="Path to citations.toml")
    p_cite.add_argument("--format", default="org", choices=("org", "myst"))
    p_cite.add_argument("--out", required=True, help="Output docs file path")
    p_cite.set_defaults(func=_cmd_render_citing)

    p_chk = sub.add_parser("check-cite", help="Validate citations.toml schema, BibTeX, and DOIs.")
    p_chk.add_argument("--config", default="citations.toml", help="Path to citations.toml")
    p_chk.add_argument("--online", action="store_true", help="Verify DOIs against Crossref API")
    p_chk.set_defaults(func=_cmd_check_cite)

    p_contrib = sub.add_parser(
        "contributions",
        help="Collect upstream open-source contributions (merged PRs, peer reviews, rank, reach) and CV outputs.",
    )
    p_contrib.add_argument("--manifest", required=True, help="Path to contributions TOML manifest")
    p_contrib.set_defaults(func=_cmd_contributions)

    p_cv = sub.add_parser(
        "render-cv",
        help="Render a contributions.json or rollup.json snapshot into a CV/resume artifact.",
    )
    p_cv.add_argument("--in", dest="input", required=True, help="Input JSON snapshot path")
    p_cv.add_argument(
        "--format",
        required=True,
        choices=("latex", "typst", "org", "markdown", "json-resume", "html", "prose"),
    )
    p_cv.add_argument("--out", default="", help="Optional output path (defaults to stdout)")
    p_cv.add_argument("--max-items", type=int, default=None, help="Limit number of projects")
    p_cv.add_argument("--min-prs", type=int, default=0, help="Filter projects with at least N merged PRs")
    p_cv.set_defaults(func=_cmd_render_cv)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except (ConfigError, OSError, RuntimeError, ValueError) as exc:
        print(f"[error] {exc}", file=sys.stderr)
        return 1
