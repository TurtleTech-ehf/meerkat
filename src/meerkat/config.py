"""Configuration loaders and validators for meerkat, citations, and rollups."""

from __future__ import annotations

import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from meerkat.files import inside
from meerkat.http import is_path_segment, validate_remote_url

# Upper bound of a citation manifest, far above any real one.
MAX_CITATIONS_BYTES = 4 * 1024 * 1024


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
class ContributorProfileSpec:
    handle: str
    name: str = ""
    orcid: str = ""
    url: str = ""
    summary: str = ""


@dataclass(frozen=True)
class ContributionSpec:
    name: str
    slug: str
    repo: str
    forge: str = "github"
    role: str = "contributor"
    area: str = ""
    note: str = ""
    since: str = ""
    highlights: tuple[str, ...] = ()
    crates: tuple[str, ...] = ()
    pypi: tuple[str, ...] = ()
    conda_forge: tuple[str, ...] = ()
    npm: tuple[str, ...] = ()
    cran: tuple[str, ...] = ()
    track_rank: bool = True
    url: str = ""


@dataclass(frozen=True)
class DiscoveryConfig:
    enabled: bool = False
    min_merged_prs: int = 1
    min_reviewed_prs: int = 1
    since_year: int | None = None
    max_discovered: int = 250
    track_rank_limit: int = 25
    exclude_owners: tuple[str, ...] = ()
    exclude_repos: tuple[str, ...] = ()


@dataclass(frozen=True)
class CvOutputsConfig:
    latex: Path | None = None
    typst: Path | None = None
    org: Path | None = None
    markdown: Path | None = None
    json_resume: Path | None = None
    html: Path | None = None
    prose: Path | None = None
    max_items: int | None = None
    min_prs: int = 0

    def targets(self) -> list[tuple[str, Path]]:
        """Every configured file with the format it receives."""
        files = {
            "latex": self.latex,
            "typst": self.typst,
            "org": self.org,
            "markdown": self.markdown,
            "json-resume": self.json_resume,
            "html": self.html,
            "prose": self.prose,
        }
        return [(fmt, path) for fmt, path in files.items() if path is not None]


@dataclass(frozen=True)
class ContributionsConfig:
    title: str
    description: str
    contributor: ContributorProfileSpec
    contributions: tuple[ContributionSpec, ...]
    format: str
    json_path: Path
    svg_path: Path | None
    page_path: Path | None
    discovery: DiscoveryConfig = field(default_factory=DiscoveryConfig)
    cv: CvOutputsConfig | None = None
    root_dir: Path = Path(".")
    capnp_path: Path | None = None


@dataclass(frozen=True)
class RollupProjectRef:
    name: str
    slug: str
    stats_json_url: str
    docs_url: str = ""
    repo_url: str = ""
    category: str = ""
    role: str = ""
    area: str = ""
    since: str = ""
    note: str = ""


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
    contributor: ContributorProfileSpec | None = None
    discovery: DiscoveryConfig = field(default_factory=DiscoveryConfig)
    contributions: tuple[ContributionSpec, ...] = ()
    contributions_svg_path: Path | None = None
    cv: CvOutputsConfig | None = None
    capnp_path: Path | None = None


def _require_schema_v1(raw: dict[str, Any], path: Path) -> None:
    version = raw.get("schema_version", 1)
    if version != 1:
        raise ConfigError(f"{path}: unsupported schema_version={version!r} (expected 1)")


def load_citations_config(path: Path) -> CitationsConfig:
    if not path.exists():
        raise ConfigError(f"citations config not found: {path}")
    with path.open("rb") as handle:
        data = handle.read(MAX_CITATIONS_BYTES + 1)
    if len(data) > MAX_CITATIONS_BYTES:
        raise ConfigError(f"{path}: larger than {MAX_CITATIONS_BYTES} bytes")
    raw = tomllib.loads(data.decode("utf-8"))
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
    for idx, item in enumerate(val):
        if not isinstance(item, str):
            raise ConfigError(f"{key}[{idx}] must be a string")
    return tuple(item.strip() for item in val if item.strip())


def _own_file(manifest: Path, root_dir: Path, what: str, configured: Path) -> Path:
    """Join a path of the manifest, which has to stay below its own directory."""
    try:
        return inside(root_dir, configured)
    except ValueError as exc:
        raise ConfigError(f"{manifest}: {what}: {exc}") from exc


def _check_outputs(manifest: Path, root_dir: Path, *outputs: Path | None) -> None:
    """Refuse a manifest that would write outside its own directory."""
    for output in outputs:
        if output is not None:
            _own_file(manifest, root_dir, "output path", output)


def _is_widget_url(url: str, bases: tuple[str, str]) -> bool:
    """Whether ``url`` is the widget page of one dashboard below one of the configured bases.

    A share page is not: it polls, and its address gives access to the live figures.
    """
    below = "|".join(re.escape(base) for base in bases)
    page = re.fullmatch(rf"(?:{below})/d/([^/?#]+)/widget(?:[?#].*)?", url)
    if page is None or not is_path_segment(page[1]) or not url.startswith("https://"):
        return False
    try:
        validate_remote_url(url)
    except ValueError:
        return False
    return True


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
    citations_file = (
        _own_file(path, root_dir, "[project].citations_file", Path(citations_rel))
        if citations_rel
        else None
    )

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
        if embed and (mode != "dashboard" or not widget_url):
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
        bases = (antics_cfg.api_base, antics_cfg.dashboard_base)
        if widget_url and not _is_widget_url(widget_url, bases):
            raise ConfigError(
                f"{path}: [antics].widget_url must be {bases[0]}/d/{{token}}/widget over https "
                "(never iframe /share/{token})"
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
    _check_outputs(
        path, root_dir, output_cfg.json_path, output_cfg.svg_path, output_cfg.page_path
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


def _parse_contributor(raw: dict[str, Any], path: Path) -> ContributorProfileSpec | None:
    prof = raw.get("contributor")
    if prof is None:
        return None
    if not isinstance(prof, dict):
        raise ConfigError(f"{path}: [contributor] must be a table")
    handle = str(prof.get("handle", "")).strip().lstrip("@")
    if not handle:
        raise ConfigError(f"{path}: [contributor].handle is required")
    return ContributorProfileSpec(
        handle=handle,
        name=str(prof.get("name", "")).strip() or handle,
        orcid=str(prof.get("orcid", "")).strip(),
        url=str(prof.get("url", "")).strip(),
        summary=str(prof.get("summary", "")).strip(),
    )


def _parse_contributions(raw: dict[str, Any], path: Path) -> tuple[ContributionSpec, ...]:
    items = raw.get("contributions", [])
    if not isinstance(items, list):
        raise ConfigError(f"{path}: [[contributions]] must be an array of tables")
    out: list[ContributionSpec] = []
    for idx, item in enumerate(items):
        if not isinstance(item, dict):
            raise ConfigError(f"{path}: contributions[{idx}] must be a table")
        repo = str(item.get("repo", "")).strip().strip("/")
        if not repo or "/" not in repo:
            raise ConfigError(f"{path}: contributions[{idx}].repo must be 'owner/repo': {repo!r}")
        name = str(item.get("name", "")).strip() or repo.split("/")[-1]
        slug = (
            str(item.get("slug", "")).strip()
            or repo.split("/")[-1].lower().replace(" ", "-").replace("_", "-")
        )
        out.append(
            ContributionSpec(
                name=name,
                slug=slug,
                repo=repo,
                forge=str(item.get("forge", "github")).strip().lower() or "github",
                role=str(item.get("role", "contributor")).strip() or "contributor",
                area=str(item.get("area", "")).strip(),
                note=str(item.get("note", "")).strip(),
                since=str(item.get("since", "")).strip(),
                highlights=_str_list(item, "highlights"),
                crates=_str_list(item, "crates"),
                pypi=_str_list(item, "pypi"),
                conda_forge=_str_list(item, "conda_forge"),
                npm=_str_list(item, "npm"),
                cran=_str_list(item, "cran"),
                track_rank=bool(item.get("track_rank", True)),
                url=str(item.get("url", "")).strip(),
            )
        )
    return tuple(out)


def _parse_cv_outputs(raw: dict[str, Any], path: Path) -> CvOutputsConfig | None:
    cv = raw.get("cv")
    if cv is None:
        return None
    if not isinstance(cv, dict):
        raise ConfigError(f"{path}: [cv] must be a table")

    def _opt_path(k: str) -> Path | None:
        v = str(cv.get(k, "")).strip()
        return Path(v) if v else None

    max_items_raw = cv.get("max_items")
    max_items = int(max_items_raw) if max_items_raw is not None else None
    return CvOutputsConfig(
        latex=_opt_path("latex"),
        typst=_opt_path("typst"),
        org=_opt_path("org"),
        markdown=_opt_path("markdown"),
        json_resume=_opt_path("json_resume"),
        html=_opt_path("html"),
        prose=_opt_path("prose"),
        max_items=max_items,
        min_prs=int(cv.get("min_prs", 0)),
    )


def _parse_discovery(raw: dict[str, Any], path: Path) -> DiscoveryConfig:
    disc = raw.get("discovery")
    prof = raw.get("contributor")
    if disc is not None and not isinstance(disc, dict):
        raise ConfigError(f"{path}: [discovery] must be a table")
    primary: dict[str, Any] = disc if isinstance(disc, dict) else (prof if isinstance(prof, dict) else {})
    fallback: dict[str, Any] = prof if isinstance(disc, dict) and isinstance(prof, dict) else {}

    def _get(*keys: str) -> Any:
        for k in keys:
            if k in primary:
                return primary[k]
        for k in keys:
            if k in fallback:
                return fallback[k]
        return None

    enabled = bool(_get("auto_discover", "enabled") or False)
    min_merged_raw = _get("min_merged_prs", "min_prs")
    min_merged_prs = max(0, int(min_merged_raw)) if min_merged_raw is not None else 1
    min_rev_raw = _get("min_reviewed_prs", "min_reviews")
    min_reviewed_prs = max(0, int(min_rev_raw)) if min_rev_raw is not None else 1
    since_raw = _get("since_year")
    since_year = int(since_raw) if since_raw is not None and 2008 <= int(since_raw) <= 2100 else None
    max_raw = _get("max_discovered", "max_repos")
    max_discovered = max(0, int(max_raw)) if max_raw is not None else 250
    rank_raw = _get("track_rank_limit")
    track_rank_limit = max(0, int(rank_raw)) if rank_raw is not None else 25

    excl_owners = _str_list(primary, "exclude_owners") or _str_list(fallback, "exclude_owners")
    excl_repos = _str_list(primary, "exclude_repos") or _str_list(fallback, "exclude_repos")

    return DiscoveryConfig(
        enabled=enabled,
        min_merged_prs=min_merged_prs,
        min_reviewed_prs=min_reviewed_prs,
        since_year=since_year,
        max_discovered=max_discovered,
        track_rank_limit=track_rank_limit,
        exclude_owners=excl_owners,
        exclude_repos=excl_repos,
    )


def _capnp_path(out: dict[str, Any], json_path: Path) -> Path | None:
    """Where the Rust client keeps its copy of the document."""
    configured = out.get("capnp")
    if configured is False:
        return None
    if isinstance(configured, str) and configured.strip():
        return Path(configured.strip())
    return json_path.with_suffix(".capnp.bin")


def load_contributions_config(path: Path) -> ContributionsConfig:
    if not path.exists():
        raise ConfigError(f"contributions manifest not found: {path}")
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    version = raw.get("schema_version", 1)
    if version not in (1, 2):
        raise ConfigError(f"{path}: unsupported schema_version={version!r} (expected 1 or 2)")
    root_dir = path.resolve().parent

    contributor = _parse_contributor(raw, path)
    if contributor is None:
        raise ConfigError(f"{path}: missing [contributor] table")
    discovery = _parse_discovery(raw, path)
    contributions = _parse_contributions(raw, path)
    if not contributions and not discovery.enabled:
        raise ConfigError(
            f"{path}: at least one [[contributions]] entry is required (or set [discovery].auto_discover = true)"
        )

    meta = raw.get("meta", {})
    if not isinstance(meta, dict):
        raise ConfigError(f"{path}: [meta] must be a table")
    title = str(meta.get("title", "Contributions to Other Projects")).strip()
    description = str(meta.get("description", "")).strip()

    out = raw.get("output", {})
    if not isinstance(out, dict):
        raise ConfigError(f"{path}: [output] must be a table")
    fmt = str(out.get("format", "myst")).strip()
    if fmt not in ("hugo", "myst", "org", "json"):
        raise ConfigError(f"{path}: [output].format must be 'hugo', 'myst', 'org', or 'json'")
    svg_raw = str(out.get("svg", "")).strip()
    page_raw = str(out.get("page", "")).strip()

    cfg = ContributionsConfig(
        title=title,
        description=description,
        contributor=contributor,
        contributions=contributions,
        format=fmt,
        json_path=(json_path := Path(str(out.get("json", "contributions.json")))),
        capnp_path=_capnp_path(out, json_path),
        svg_path=Path(svg_raw) if svg_raw else None,
        page_path=Path(page_raw) if page_raw else None,
        discovery=discovery,
        cv=_parse_cv_outputs(raw, path),
        root_dir=root_dir,
    )
    cv_paths = [output for _, output in cfg.cv.targets()] if cfg.cv else []
    _check_outputs(
        path, root_dir, cfg.json_path, cfg.capnp_path, cfg.svg_path, cfg.page_path, *cv_paths
    )
    return cfg


def load_rollup_config(path: Path) -> RollupConfig:
    if not path.exists():
        raise ConfigError(f"rollup manifest not found: {path}")
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    version = raw.get("schema_version", 1)
    if version not in (1, 2):
        raise ConfigError(f"{path}: unsupported schema_version={version!r} (expected 1 or 2)")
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
    c_svg_raw = str(out.get("contributions_svg", "")).strip()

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
                role=str(item.get("role", "")).strip(),
                area=str(item.get("area", "")).strip(),
                since=str(item.get("since", "")).strip(),
                note=str(item.get("note", "")).strip(),
            )
        )

    contributor = _parse_contributor(raw, path)
    discovery = _parse_discovery(raw, path)
    contributions = _parse_contributions(raw, path)
    if (contributions or discovery.enabled) and contributor is None:
        raise ConfigError(f"{path}: [[contributions]] / [discovery] requires a [contributor] table")

    cfg = RollupConfig(
        title=title,
        scope=scope,
        description=description,
        format=fmt,
        json_path=(json_path := Path(str(out.get("json", "data/adoption_rollup.json")))),
        capnp_path=_capnp_path(out, json_path),
        svg_path=Path(svg_raw) if svg_raw else None,
        page_path=Path(str(out.get("page", "content/software/stats.md"))),
        projects=tuple(projects),
        root_dir=root_dir,
        contributor=contributor,
        discovery=discovery,
        contributions=contributions,
        contributions_svg_path=Path(c_svg_raw) if c_svg_raw else None,
        cv=_parse_cv_outputs(raw, path),
    )
    cv_paths = [output for _, output in cfg.cv.targets()] if cfg.cv else []
    _check_outputs(
        path,
        root_dir,
        cfg.json_path,
        cfg.capnp_path,
        cfg.svg_path,
        cfg.contributions_svg_path,
        cfg.page_path,
        *cv_paths,
    )
    return cfg
