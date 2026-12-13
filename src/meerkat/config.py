"""Configuration loaders and validators for meerkat, citations, and rollups."""

from __future__ import annotations

import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


class ConfigError(ValueError):
    """Raised when a TOML configuration file fails schema validation."""


@dataclass(frozen=True)
class DoiSpec:
    doi: str
    label: str
    kind: str = "paper"
    own: bool = True


@dataclass(frozen=True)
class ZenodoSpec:
    record_id: str
    label: str = "Zenodo Archive"
    note: str = ""


@dataclass(frozen=True)
class EcosystemNote:
    channel: str
    artifact: str
    latest: str = "n/a"
    downloads_label: str = "n/a"
    notes: str = ""
    url: str = ""


@dataclass(frozen=True)
class AnticsConfig:
    mode: str = "dashboard"  # "dashboard" (/api/d/{token}) | "share" (/share/{token}/overview)
    share_token: str = ""
    api_base: str = "https://antics-api.turtletech.us"
    dashboard_base: str = "https://antics.turtletech.us"
    period: str = "30d"
    embed: bool = False
    widget_url: str = ""
    dashboard_url: str = ""
    domain: str = ""


@dataclass(frozen=True)
class OutputConfig:
    format: str = "org"  # "org" | "myst" | "hugo"
    json_path: Path = Path("docs/source/_static/stats.json")
    svg_path: Path = Path("docs/figures/adoption_summary.svg")
    svg_doc_path: str = "/_static/figures/adoption_summary.svg"
    page_path: Path = Path("docs/orgmode/stats.org")
    history_limit: int = 365
    title: str = "Usage & Adoption Statistics"
    author: str = ""
    privacy_note: str = ""
    workflow_path: str = ".github/workflows/update_stats.yml"
    stats_json_url: str = ""
    sphinx_design: bool = False


@dataclass(frozen=True)
class ProjectConfig:
    name: str
    slug: str
    docs_url: str = ""
    repo: str = ""
    citations_file: Path | None = None
    crates: tuple[str, ...] = ()
    pypi: tuple[str, ...] = ()
    conda_forge: tuple[str, ...] = ()
    npm: tuple[str, ...] = ()
    cran: tuple[str, ...] = ()
    dois: tuple[DoiSpec, ...] = ()
    zenodo: tuple[ZenodoSpec, ...] = ()
    ecosystems: tuple[EcosystemNote, ...] = ()
    antics: AnticsConfig | None = None
    output: OutputConfig = field(default_factory=OutputConfig)
    root_dir: Path = Path(".")


@dataclass(frozen=True)
class CitationEntry:
    key: str
    label: str
    doi: str
    citation: str
    bibtex: str
    own: bool = True
    always: bool = False
    trigger: str = ""


@dataclass(frozen=True)
class CitationsConfig:
    software: str
    slug: str
    env_disable: str
    bibtex_filename: str
    banner_header: str
    entries: tuple[CitationEntry, ...]


@dataclass(frozen=True)
class RollupProjectRef:
    name: str
    slug: str
    stats_json_url: str
    docs_url: str = ""
    repo_url: str = ""
    category: str = ""


@dataclass(frozen=True)
class RollupConfig:
    title: str
    scope: str
    description: str
    format: str
    json_path: Path
    svg_path: Path | None
    page_path: Path
    projects: tuple[RollupProjectRef, ...]
    root_dir: Path = Path(".")


def _require_schema_v1(raw: dict[str, Any], path: Path) -> None:
    version = raw.get("schema_version", 1)
    if version != 1:
        raise ConfigError(f"{path}: unsupported schema_version={version!r} (expected 1)")


def load_citations_config(path: Path) -> CitationsConfig:
    if not path.exists():
        raise ConfigError(f"citations config not found: {path}")
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    _require_schema_v1(raw, path)
    meta = raw.get("meta")
    if not isinstance(meta, dict):
        raise ConfigError(f"{path}: missing [meta] table")
    software = str(meta.get("software", "")).strip()
    slug = str(meta.get("slug", "")).strip() or software.lower().replace(" ", "-")
    if not software:
        raise ConfigError(f"{path}: [meta].software is required")
    env_disable = str(
        meta.get("env_disable") or f"{slug.upper().replace('-', '_')}_NO_CITE"
    ).strip()
    bibtex_filename = str(
        meta.get("bibtex_filename") or f"{slug.replace('-', '_')}_citations.bib"
    ).strip()
    banner_header = str(
        meta.get("banner_header")
        or f"Please cite the following works for the methods used in this {software} run:"
    ).strip()

    raw_entries = raw.get("entries", [])
    if not isinstance(raw_entries, list) or not raw_entries:
        raise ConfigError(f"{path}: at least one [[entries]] item is required")

    seen_keys: set[str] = set()
    entries: list[CitationEntry] = []
    for idx, item in enumerate(raw_entries):
        if not isinstance(item, dict):
            raise ConfigError(f"{path}: entries[{idx}] must be a table")
        key = str(item.get("key", "")).strip()
        label = str(item.get("label", "")).strip()
        doi = str(item.get("doi", "")).strip()
        citation = str(item.get("citation", "")).strip()
        bibtex = str(item.get("bibtex", "")).strip()
        if not key or not key.replace("_", "").isalnum():
            raise ConfigError(f"{path}: entries[{idx}].key must be non-empty snake_case: {key!r}")
        if key in seen_keys:
            raise ConfigError(f"{path}: duplicate citation key {key!r}")
        seen_keys.add(key)
        if not label or not citation or not bibtex:
            raise ConfigError(f"{path}: entries[{idx}] ({key}) requires label, citation, and bibtex")
        entries.append(
            CitationEntry(
                key=key,
                label=label,
                doi=doi,
                citation=citation,
                bibtex=bibtex,
                own=bool(item.get("own", True)),
                always=bool(item.get("always", False)),
                trigger=str(item.get("trigger", "")).strip(),
            )
        )

    return CitationsConfig(
        software=software,
        slug=slug,
        env_disable=env_disable,
        bibtex_filename=bibtex_filename,
        banner_header=banner_header,
        entries=tuple(entries),
    )


def _str_list(table: dict[str, Any], key: str) -> tuple[str, ...]:
    val = table.get(key, [])
    if not isinstance(val, list):
        raise ConfigError(f"expected list for {key!r}")
    return tuple(str(x).strip() for x in val if str(x).strip())


def load_project_config(path: Path) -> ProjectConfig:
    if not path.exists():
        raise ConfigError(f"config not found: {path}")
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    _require_schema_v1(raw, path)
    root_dir = path.resolve().parent

    proj = raw.get("project")
    if not isinstance(proj, dict):
        raise ConfigError(f"{path}: missing [project] table")
    name = str(proj.get("name", "")).strip()
    if not name:
        raise ConfigError(f"{path}: [project].name is required")
    slug = str(proj.get("slug", "")).strip() or name.lower().replace(" ", "-")
    docs_url = str(proj.get("docs_url", "")).strip().rstrip("/")
    repo = str(proj.get("repo", "")).strip()

    citations_rel = str(proj.get("citations_file", "")).strip()
    citations_file = (root_dir / citations_rel) if citations_rel else None

    reg = raw.get("registries", {})
    if not isinstance(reg, dict):
        raise ConfigError(f"{path}: [registries] must be a table")

    schol = raw.get("scholarly", {})
    if not isinstance(schol, dict):
        raise ConfigError(f"{path}: [scholarly] must be a table")

    dois: list[DoiSpec] = []
    seen_dois: set[str] = set()
    if citations_file is not None and citations_file.exists():
        cit_cfg = load_citations_config(citations_file)
        for entry in cit_cfg.entries:
            if entry.own and entry.doi and entry.doi not in seen_dois:
                seen_dois.add(entry.doi)
                dois.append(DoiSpec(doi=entry.doi, label=entry.label, kind="paper", own=True))

    for item in schol.get("dois", []):
        if isinstance(item, str):
            doi_str = item.strip()
            if doi_str and doi_str not in seen_dois:
                seen_dois.add(doi_str)
                dois.append(DoiSpec(doi=doi_str, label=doi_str))
        elif isinstance(item, dict):
            doi_str = str(item.get("doi", "")).strip()
            if doi_str and doi_str not in seen_dois:
                seen_dois.add(doi_str)
                dois.append(
                    DoiSpec(
                        doi=doi_str,
                        label=str(item.get("label", doi_str)).strip(),
                        kind=str(item.get("kind", "paper")).strip(),
                        own=bool(item.get("own", True)),
                    )
                )

    zenodo_list: list[ZenodoSpec] = []
    for item in schol.get("zenodo_records", []):
        if isinstance(item, (str, int)):
            rec = str(item).strip()
            if rec:
                zenodo_list.append(ZenodoSpec(record_id=rec))
        elif isinstance(item, dict):
            rec = str(item.get("record_id", "")).strip()
            if rec:
                zenodo_list.append(
                    ZenodoSpec(
                        record_id=rec,
                        label=str(item.get("label", "Zenodo Archive")).strip(),
                        note=str(item.get("note", "")).strip(),
                    )
                )

    ecosystems: list[EcosystemNote] = []
    for item in raw.get("ecosystems", []):
        if isinstance(item, dict) and item.get("channel"):
            ecosystems.append(
                EcosystemNote(
                    channel=str(item.get("channel", "")).strip(),
                    artifact=str(item.get("artifact", "")).strip(),
                    latest=str(item.get("latest", "n/a")).strip(),
                    downloads_label=str(item.get("downloads_label", "n/a")).strip(),
                    notes=str(item.get("notes", "")).strip(),
                    url=str(item.get("url", "")).strip(),
                )
            )

    antics_cfg: AnticsConfig | None = None
    raw_antics = raw.get("antics")
    if isinstance(raw_antics, dict):
        token = str(raw_antics.get("share_token", "")).strip()
        mode = str(raw_antics.get("mode", "dashboard")).strip()
        if mode not in ("dashboard", "share"):
            raise ConfigError(f"{path}: [antics].mode must be 'dashboard' or 'share'")
        embed = bool(raw_antics.get("embed", False))
        widget_url = str(raw_antics.get("widget_url", "")).strip()
        if embed and mode != "dashboard" and not widget_url:
            raise ConfigError(
                f"{path}: [antics].embed=true requires mode='dashboard' with a signed widget_url "
                "(never iframe /share/{token})"
            )
        antics_cfg = AnticsConfig(
            mode=mode,
            share_token=token,
            api_base=str(raw_antics.get("api_base", "https://antics-api.turtletech.us")).rstrip("/"),
            dashboard_base=str(
                raw_antics.get("dashboard_base", "https://antics.turtletech.us")
            ).rstrip("/"),
            period=str(raw_antics.get("period", "30d")).strip(),
            embed=embed,
            widget_url=widget_url,
            dashboard_url=str(raw_antics.get("dashboard_url", "")).strip(),
            domain=str(raw_antics.get("domain", "")).strip(),
        )

    out_raw = raw.get("output", {})
    if not isinstance(out_raw, dict):
        raise ConfigError(f"{path}: [output] must be a table")
    fmt = str(out_raw.get("format", "org")).strip()
    if fmt not in ("org", "myst", "hugo", "mkdocs"):
        raise ConfigError(f"{path}: [output].format must be 'org', 'myst', 'hugo', or 'mkdocs'")

    default_json_url = f"{docs_url}/_static/stats.json" if docs_url else ""
    output_cfg = OutputConfig(
        format=fmt,
        json_path=Path(str(out_raw.get("json", "docs/source/_static/stats.json"))),
        svg_path=Path(str(out_raw.get("svg", "docs/figures/adoption_summary.svg"))),
        svg_doc_path=str(out_raw.get("svg_doc_path", "/_static/figures/adoption_summary.svg")),
        page_path=Path(str(out_raw.get("page", "docs/orgmode/stats.org"))),
        history_limit=int(out_raw.get("history_limit", 365)),
        title=str(out_raw.get("title", "Usage & Adoption Statistics")),
        author=str(out_raw.get("author", "")),
        privacy_note=str(out_raw.get("privacy_note", "")),
        workflow_path=str(out_raw.get("workflow_path", ".github/workflows/update_stats.yml")),
        stats_json_url=str(out_raw.get("stats_json_url", default_json_url)),
        sphinx_design=bool(out_raw.get("sphinx_design", False)),
    )

    return ProjectConfig(
        name=name,
        slug=slug,
        docs_url=docs_url,
        repo=repo,
        citations_file=citations_file,
        crates=_str_list(reg, "crates"),
        pypi=_str_list(reg, "pypi"),
        conda_forge=_str_list(reg, "conda_forge"),
        npm=_str_list(reg, "npm"),
        cran=_str_list(reg, "cran"),
        dois=tuple(dois),
        zenodo=tuple(zenodo_list),
        ecosystems=tuple(ecosystems),
        antics=antics_cfg,
        output=output_cfg,
        root_dir=root_dir,
    )


def load_rollup_config(path: Path) -> RollupConfig:
    if not path.exists():
        raise ConfigError(f"rollup manifest not found: {path}")
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    _require_schema_v1(raw, path)
    root_dir = path.resolve().parent

    meta = raw.get("rollup")
    if not isinstance(meta, dict):
        raise ConfigError(f"{path}: missing [rollup] table")
    title = str(meta.get("title", "Software Adoption Overview")).strip()
    scope = str(meta.get("scope", "fleet")).strip()
    description = str(meta.get("description", "")).strip()

    out = raw.get("output", {})
    if not isinstance(out, dict):
        raise ConfigError(f"{path}: [output] must be a table")
    fmt = str(out.get("format", "hugo")).strip()
    if fmt not in ("hugo", "myst", "org", "json"):
        raise ConfigError(f"{path}: [output].format must be 'hugo', 'myst', 'org', or 'json'")
    svg_raw = str(out.get("svg", "")).strip()

    raw_projects = raw.get("projects", [])
    if not isinstance(raw_projects, list) or not raw_projects:
        raise ConfigError(f"{path}: at least one [[projects]] entry is required")
    projects: list[RollupProjectRef] = []
    for idx, item in enumerate(raw_projects):
        if not isinstance(item, dict):
            raise ConfigError(f"{path}: projects[{idx}] must be a table")
        name = str(item.get("name", "")).strip()
        url = str(item.get("stats_json_url", "")).strip()
        if not name or not url:
            raise ConfigError(f"{path}: projects[{idx}] requires name and stats_json_url")
        slug = str(item.get("slug", "")).strip() or name.lower().replace(" ", "-")
        projects.append(
            RollupProjectRef(
                name=name,
                slug=slug,
                stats_json_url=url,
                docs_url=str(item.get("docs_url", "")).strip(),
                repo_url=str(item.get("repo_url", "")).strip(),
                category=str(item.get("category", "")).strip(),
            )
        )

    return RollupConfig(
        title=title,
        scope=scope,
        description=description,
        format=fmt,
        json_path=Path(str(out.get("json", "data/adoption_rollup.json"))),
        svg_path=Path(svg_raw) if svg_raw else None,
        page_path=Path(str(out.get("page", "content/software/stats.md"))),
        projects=tuple(projects),
        root_dir=root_dir,
    )
