"""Command-line interface for adoption-stats."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from adoption_stats.cite_codegen import (
    check_citations,
    generate_cpp_header,
    generate_python_module,
    generate_rust_module,
)
from adoption_stats.config import (
    ConfigError,
    load_citations_config,
    load_project_config,
    load_rollup_config,
)
from adoption_stats.fetch import run_fetch
from adoption_stats.render import render_citing_page
from adoption_stats.rollup import run_rollup


def _cmd_fetch(args: argparse.Namespace) -> int:
    cfg = load_project_config(Path(args.config))
    stats = run_fetch(cfg)
    tot = stats["totals"]
    print(
        f"Updated {cfg.name} ({stats['updated_utc']}): "
        f"downloads={tot['all_downloads']:,}, citations={tot['citations']:,}"
    )
    return 0


def _cmd_rollup(args: argparse.Namespace) -> int:
    cfg = load_rollup_config(Path(args.manifest))
    rollup = run_rollup(cfg)
    tot = rollup["totals"]
    print(
        f"Updated rollup '{cfg.scope}' ({rollup['updated_utc']}): "
        f"{tot['ok_count']}/{tot['project_count']} projects, "
        f"downloads={tot['all_downloads']:,}, citations={tot['citations']:,}"
    )
    return 0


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
        prog="adoption-stats",
        description="Public adoption statistics, Antics snapshots, scoped rollups, and runtime citation codegen.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_fetch = sub.add_parser("fetch", help="Fetch public adoption metrics and render /stats artifacts.")
    p_fetch.add_argument("--config", default=".adoption-stats.toml", help="Path to .adoption-stats.toml")
    p_fetch.set_defaults(func=_cmd_fetch)

    p_rollup = sub.add_parser("rollup", help="Aggregate live per-project stats.json snapshots.")
    p_rollup.add_argument("--manifest", required=True, help="Path to rollup TOML manifest")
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

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except (ConfigError, RuntimeError, ValueError) as exc:
        print(f"[error] {exc}", file=sys.stderr)
        return 1
