//! TOML configuration loaders for `meerkat.toml`, `citations.toml`, and rollup manifests.

use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::http::{is_path_segment, validate_remote_url};
use crate::model::{CitationEntry, CitationManifest, ContributorProfile, EcosystemNote};
use crate::paths::inside;

/// Upper bound of a citation manifest, far above any real one.
const MAX_CITATIONS_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DoiSpec {
    pub doi: String,
    pub label: String,
    pub kind: String,
    pub own: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ZenodoSpec {
    pub record_id: String,
    pub label: String,
    pub note: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnticsConfig {
    pub mode: String,
    pub share_token: String,
    pub api_base: String,
    pub dashboard_base: String,
    pub period: String,
    pub embed: bool,
    pub widget_url: String,
    pub dashboard_url: String,
    pub domain: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodebaseConfig {
    pub enabled: bool,
    pub paths: Vec<PathBuf>,
    pub exclude: Vec<String>,
    pub git_health: bool,
    pub svg_path: Option<PathBuf>,
    pub svg_doc_path: String,
}

impl Default for CodebaseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            paths: vec![PathBuf::from(".")],
            exclude: vec![
                "target".into(),
                "node_modules".into(),
                "dist".into(),
                "build".into(),
                ".git".into(),
                ".venv".into(),
                "__pycache__".into(),
                "docs/build".into(),
            ],
            git_health: true,
            svg_path: None,
            svg_doc_path: String::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutputConfig {
    pub format: String,
    pub json_path: PathBuf,
    pub capnp_path: Option<PathBuf>,
    pub svg_path: PathBuf,
    pub svg_doc_path: String,
    pub page_path: PathBuf,
    pub history_limit: usize,
    pub title: String,
    pub author: String,
    pub privacy_note: String,
    pub workflow_path: String,
    pub stats_json_url: String,
    pub stats_capnp_url: String,
    pub sphinx_design: bool,
}

/// The files that a bill of materials is read from. An empty list stands for the files that
/// `export-sbom` finds itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SbomConfig {
    pub lockfiles: Vec<PathBuf>,
    pub dev_lockfiles: Vec<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectConfig {
    pub name: String,
    pub slug: String,
    pub docs_url: String,
    pub repo: String,
    pub citations_file: Option<PathBuf>,
    pub crates: Vec<String>,
    pub pypi: Vec<String>,
    pub conda_forge: Vec<String>,
    pub npm: Vec<String>,
    pub cran: Vec<String>,
    pub dois: Vec<DoiSpec>,
    pub zenodo: Vec<ZenodoSpec>,
    pub ecosystems: Vec<EcosystemNote>,
    pub antics: Option<AnticsConfig>,
    pub codebase: CodebaseConfig,
    pub sbom: SbomConfig,
    pub output: OutputConfig,
    pub root_dir: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollupProjectRef {
    pub name: String,
    pub slug: String,
    pub stats_json_url: String,
    pub stats_capnp_url: String,
    pub docs_url: String,
    pub repo_url: String,
    pub category: String,
    pub role: String,
    pub area: String,
    pub since: String,
    pub note: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContributionSpec {
    pub name: String,
    pub slug: String,
    pub repo: String,
    pub forge: String,
    pub role: String,
    pub area: String,
    pub note: String,
    pub since: String,
    pub url: String,
    pub highlights: Vec<String>,
    pub crates: Vec<String>,
    pub pypi: Vec<String>,
    pub conda_forge: Vec<String>,
    pub npm: Vec<String>,
    pub cran: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveryConfig {
    pub enabled: bool,
    pub min_merged_prs: u64,
    pub min_reviewed_prs: u64,
    pub since_year: Option<u32>,
    pub max_discovered: usize,
    pub track_rank_limit: usize,
    pub exclude_owners: Vec<String>,
    pub exclude_repos: Vec<String>,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            min_merged_prs: 1,
            min_reviewed_prs: 1,
            since_year: None,
            max_discovered: 250,
            track_rank_limit: 25,
            exclude_owners: Vec::new(),
            exclude_repos: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CvOutputsConfig {
    pub latex: Option<PathBuf>,
    pub typst: Option<PathBuf>,
    pub org: Option<PathBuf>,
    pub markdown: Option<PathBuf>,
    pub json_resume: Option<PathBuf>,
    pub html: Option<PathBuf>,
    pub prose: Option<PathBuf>,
    pub max_items: Option<usize>,
    pub min_prs: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContributionsConfig {
    pub title: String,
    pub description: String,
    pub contributor: ContributorProfile,
    pub discovery: DiscoveryConfig,
    pub contributions: Vec<ContributionSpec>,
    pub format: String,
    pub json_path: PathBuf,
    pub capnp_path: Option<PathBuf>,
    pub svg_path: Option<PathBuf>,
    pub page_path: PathBuf,
    pub cv: CvOutputsConfig,
    pub root_dir: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollupConfig {
    pub title: String,
    pub scope: String,
    pub description: String,
    pub format: String,
    pub json_path: PathBuf,
    pub capnp_path: Option<PathBuf>,
    pub svg_path: Option<PathBuf>,
    pub contributions_svg_path: Option<PathBuf>,
    pub page_path: PathBuf,
    pub projects: Vec<RollupProjectRef>,
    pub contributor: Option<ContributorProfile>,
    pub discovery: DiscoveryConfig,
    pub contributions: Vec<ContributionSpec>,
    pub cv: CvOutputsConfig,
    pub root_dir: PathBuf,
}

fn require_schema_v1(raw: &toml::Table, path: &Path) -> Result<()> {
    if let Some(v) = raw.get("schema_version") {
        let ver = v.as_integer().unwrap_or(-1);
        if ver != 1 && ver != 2 {
            bail!(
                "{}: unsupported schema_version={} (expected 1 or 2)",
                path.display(),
                ver
            );
        }
    }
    Ok(())
}

fn str_field(table: &toml::Table, key: &str) -> String {
    table
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn bool_field(table: &toml::Table, key: &str, default: bool) -> bool {
    table.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn str_list(table: &toml::Table, key: &str) -> Result<Vec<String>> {
    let Some(val) = table.get(key) else {
        return Ok(Vec::new());
    };
    let arr = val
        .as_array()
        .with_context(|| format!("expected list for '{key}'"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let text = item
            .as_str()
            .with_context(|| format!("{key}[{idx}] must be a string"))?
            .trim();
        if !text.is_empty() {
            out.push(text.to_string());
        }
    }
    Ok(out)
}

pub fn load_citations_config(path: &Path) -> Result<CitationManifest> {
    if !path.exists() {
        bail!("citations config not found: {}", path.display());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_CITATIONS_BYTES + 1).read_to_end(&mut bytes))
        .with_context(|| format!("reading citations config {}", path.display()))?;
    if bytes.len() as u64 > MAX_CITATIONS_BYTES {
        bail!(
            "{}: larger than {MAX_CITATIONS_BYTES} bytes",
            path.display()
        );
    }
    let text = String::from_utf8(bytes)
        .with_context(|| format!("reading citations config {}", path.display()))?;
    let raw: toml::Table =
        toml::from_str(&text).with_context(|| format!("parsing TOML {}", path.display()))?;
    require_schema_v1(&raw, path)?;

    let meta = raw
        .get("meta")
        .and_then(|v| v.as_table())
        .with_context(|| format!("{}: missing [meta] table", path.display()))?;
    let software = str_field(meta, "software");
    if software.is_empty() {
        bail!("{}: [meta].software is required", path.display());
    }
    let slug = {
        let s = str_field(meta, "slug");
        if s.is_empty() {
            software.to_lowercase().replace(' ', "-")
        } else {
            s
        }
    };
    let env_disable = {
        let s = str_field(meta, "env_disable");
        if s.is_empty() {
            format!("{}_NO_CITE", slug.to_uppercase().replace('-', "_"))
        } else {
            s
        }
    };
    let bibtex_filename = {
        let s = str_field(meta, "bibtex_filename");
        if s.is_empty() {
            format!("{}_citations.bib", slug.replace('-', "_"))
        } else {
            s
        }
    };
    let banner_header = {
        let s = str_field(meta, "banner_header");
        if s.is_empty() {
            format!("Please cite the following works for the methods used in this {software} run:")
        } else {
            s
        }
    };

    let raw_entries = raw
        .get("entries")
        .and_then(|v| v.as_array())
        .with_context(|| {
            format!(
                "{}: at least one [[entries]] item is required",
                path.display()
            )
        })?;
    if raw_entries.is_empty() {
        bail!(
            "{}: at least one [[entries]] item is required",
            path.display()
        );
    }

    let mut seen_keys = HashSet::new();
    let mut entries = Vec::with_capacity(raw_entries.len());
    for (idx, item) in raw_entries.iter().enumerate() {
        let tbl = item
            .as_table()
            .with_context(|| format!("{}: entries[{idx}] must be a table", path.display()))?;
        let key = str_field(tbl, "key");
        let label = str_field(tbl, "label");
        let doi = str_field(tbl, "doi");
        let citation = str_field(tbl, "citation");
        let bibtex = str_field(tbl, "bibtex");
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!(
                "{}: entries[{idx}].key must be non-empty snake_case: {key:?}",
                path.display()
            );
        }
        if !seen_keys.insert(key.clone()) {
            bail!("{}: duplicate citation key {key:?}", path.display());
        }
        if label.is_empty() || citation.is_empty() || bibtex.is_empty() {
            bail!(
                "{}: entries[{idx}] ({key}) requires label, citation, and bibtex",
                path.display()
            );
        }
        entries.push(CitationEntry {
            key,
            label,
            doi,
            citation,
            bibtex,
            own: bool_field(tbl, "own", true),
            always: bool_field(tbl, "always", false),
            trigger: str_field(tbl, "trigger"),
        });
    }

    Ok(CitationManifest {
        schema_version: 1,
        software,
        slug,
        env_disable,
        bibtex_filename,
        banner_header,
        entries,
    })
}

/// Whether `url` is the widget page of one dashboard below one of the configured bases.
///
/// A share page is not: it polls, and its address gives access to the live figures.
fn is_widget_url(url: &str, bases: [&str; 2]) -> bool {
    let address = url
        .split_once(['?', '#'])
        .map_or(url, |(address, _)| address);
    let token = bases.into_iter().find_map(|base| {
        address
            .strip_prefix(base)?
            .strip_prefix("/d/")?
            .strip_suffix("/widget")
    });
    url.starts_with("https://")
        && validate_remote_url(url).is_ok()
        && token.is_some_and(is_path_segment)
}

/// Refuse a manifest that would write outside its own directory.
fn check_outputs<'a>(
    manifest: &Path,
    root_dir: &Path,
    outputs: impl IntoIterator<Item = &'a PathBuf>,
) -> Result<()> {
    for output in outputs {
        inside(root_dir, output).with_context(|| format!("{}: output path", manifest.display()))?;
    }
    Ok(())
}

/// The files that a list of the table `[sbom]` names, as paths from where the program runs.
fn sbom_files(
    table: &toml::Table,
    key: &str,
    manifest: &Path,
    root: &Path,
) -> Result<Vec<PathBuf>> {
    let folder = manifest.parent().unwrap_or(Path::new(""));
    let mut files = Vec::new();
    for file in str_list(table, key)? {
        inside(root, Path::new(&file))
            .with_context(|| format!("{}: [sbom].{key}", manifest.display()))?;
        files.push(folder.join(file));
    }
    Ok(files)
}

fn sbom_config(raw: &toml::Table, manifest: &Path, root: &Path) -> Result<SbomConfig> {
    let empty_table = toml::Table::new();
    let table = raw.get("sbom").and_then(|v| v.as_table());
    let table = table.unwrap_or(&empty_table);
    Ok(SbomConfig {
        lockfiles: sbom_files(table, "lockfiles", manifest, root)?,
        dev_lockfiles: sbom_files(table, "dev_lockfiles", manifest, root)?,
    })
}

/// The tables of a manifest and the folder that holds it.
fn read_manifest(path: &Path) -> Result<(toml::Table, PathBuf)> {
    if !path.exists() {
        bail!("config not found: {}", path.display());
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("reading config {}", path.display()))?;
    let raw: toml::Table =
        toml::from_str(&text).with_context(|| format!("parsing TOML {}", path.display()))?;
    require_schema_v1(&raw, path)?;

    let abs_path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root_dir = abs_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok((raw, root_dir))
}

/// The name of a project and the short one for files and addresses.
fn project_names(proj: &toml::Table, path: &Path) -> Result<(String, String)> {
    let name = str_field(proj, "name");
    if name.is_empty() {
        bail!("{}: [project].name is required", path.display());
    }
    let slug = str_field(proj, "slug");
    if slug.is_empty() {
        let slug = name.to_lowercase().replace(' ', "-");
        return Ok((name, slug));
    }
    Ok((name, slug))
}

/// What a manifest says about the bill of materials of its project. Each table is optional.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SbomManifest {
    pub slug: Option<String>,
    pub repo: String,
    pub files: SbomConfig,
}

pub fn load_sbom_manifest(path: &Path) -> Result<SbomManifest> {
    let (raw, root_dir) = read_manifest(path)?;
    let mut manifest = SbomManifest {
        files: sbom_config(&raw, path, &root_dir)?,
        ..Default::default()
    };
    if let Some(proj) = raw.get("project").and_then(|v| v.as_table()) {
        manifest.slug = Some(project_names(proj, path)?.1);
        manifest.repo = str_field(proj, "repo");
    }
    Ok(manifest)
}

pub fn load_project_config(path: &Path) -> Result<ProjectConfig> {
    let (raw, root_dir) = read_manifest(path)?;
    let proj = raw
        .get("project")
        .and_then(|v| v.as_table())
        .with_context(|| format!("{}: missing [project] table", path.display()))?;
    let (name, slug) = project_names(proj, path)?;
    let docs_url = str_field(proj, "docs_url")
        .trim_end_matches('/')
        .to_string();
    let repo = str_field(proj, "repo");

    let citations_rel = str_field(proj, "citations_file");
    let citations_file = if citations_rel.is_empty() {
        None
    } else {
        Some(
            inside(&root_dir, Path::new(&citations_rel))
                .with_context(|| format!("{}: [project].citations_file", path.display()))?,
        )
    };

    let empty_table = toml::Table::new();
    let sbom = sbom_config(&raw, path, &root_dir)?;
    let reg = raw
        .get("registries")
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);
    let schol = raw
        .get("scholarly")
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);

    let mut dois = Vec::new();
    let mut seen_dois = HashSet::new();
    if let Some(ref cf) = citations_file
        && cf.exists()
    {
        let cit_cfg = load_citations_config(cf)?;
        for entry in cit_cfg.entries {
            if entry.own && !entry.doi.is_empty() && seen_dois.insert(entry.doi.clone()) {
                dois.push(DoiSpec {
                    doi: entry.doi,
                    label: entry.label,
                    kind: "paper".to_string(),
                    own: true,
                });
            }
        }
    }

    if let Some(arr) = schol.get("dois").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                let d = s.trim().to_string();
                if !d.is_empty() && seen_dois.insert(d.clone()) {
                    dois.push(DoiSpec {
                        label: d.clone(),
                        doi: d,
                        kind: "paper".to_string(),
                        own: true,
                    });
                }
            } else if let Some(tbl) = item.as_table() {
                let d = str_field(tbl, "doi");
                if !d.is_empty() && seen_dois.insert(d.clone()) {
                    let label = {
                        let l = str_field(tbl, "label");
                        if l.is_empty() { d.clone() } else { l }
                    };
                    let kind = {
                        let k = str_field(tbl, "kind");
                        if k.is_empty() { "paper".to_string() } else { k }
                    };
                    dois.push(DoiSpec {
                        doi: d,
                        label,
                        kind,
                        own: bool_field(tbl, "own", true),
                    });
                }
            }
        }
    }

    let mut zenodo = Vec::new();
    if let Some(arr) = schol.get("zenodo_records").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                let rec = s.trim().to_string();
                if !rec.is_empty() {
                    zenodo.push(ZenodoSpec {
                        record_id: rec,
                        label: "Zenodo Archive".to_string(),
                        note: String::new(),
                    });
                }
            } else if let Some(n) = item.as_integer() {
                zenodo.push(ZenodoSpec {
                    record_id: n.to_string(),
                    label: "Zenodo Archive".to_string(),
                    note: String::new(),
                });
            } else if let Some(tbl) = item.as_table() {
                let rec = tbl
                    .get("record_id")
                    .map(|v| match v {
                        toml::Value::String(s) => s.trim().to_string(),
                        toml::Value::Integer(n) => n.to_string(),
                        _ => String::new(),
                    })
                    .unwrap_or_default();
                if !rec.is_empty() {
                    let label = {
                        let l = str_field(tbl, "label");
                        if l.is_empty() {
                            "Zenodo Archive".to_string()
                        } else {
                            l
                        }
                    };
                    zenodo.push(ZenodoSpec {
                        record_id: rec,
                        label,
                        note: str_field(tbl, "note"),
                    });
                }
            }
        }
    }

    let mut ecosystems = Vec::new();
    if let Some(arr) = raw.get("ecosystems").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(tbl) = item.as_table() {
                let channel = str_field(tbl, "channel");
                if !channel.is_empty() {
                    let latest = {
                        let s = str_field(tbl, "latest");
                        if s.is_empty() { "n/a".into() } else { s }
                    };
                    let downloads_label = {
                        let s = str_field(tbl, "downloads_label");
                        if s.is_empty() { "n/a".into() } else { s }
                    };
                    ecosystems.push(EcosystemNote {
                        channel,
                        artifact: str_field(tbl, "artifact"),
                        latest,
                        downloads_label,
                        notes: str_field(tbl, "notes"),
                        url: str_field(tbl, "url"),
                    });
                }
            }
        }
    }

    let antics = if let Some(tbl) = raw.get("antics").and_then(|v| v.as_table()) {
        let mode = {
            let m = str_field(tbl, "mode");
            if m.is_empty() { "dashboard".into() } else { m }
        };
        if mode != "dashboard" && mode != "share" {
            bail!(
                "{}: [antics].mode must be 'dashboard' or 'share'",
                path.display()
            );
        }
        let embed = bool_field(tbl, "embed", false);
        let widget_url = str_field(tbl, "widget_url");
        if embed && (mode != "dashboard" || widget_url.is_empty()) {
            bail!(
                "{}: [antics].embed=true requires mode='dashboard' with a signed widget_url (never iframe /share/{{token}})",
                path.display()
            );
        }
        let api_base: String = {
            let s = str_field(tbl, "api_base");
            if s.is_empty() {
                "https://antics-api.turtletech.us".into()
            } else {
                s.trim_end_matches('/').to_string()
            }
        };
        let dashboard_base: String = {
            let s = str_field(tbl, "dashboard_base");
            if s.is_empty() {
                "https://antics.turtletech.us".into()
            } else {
                s.trim_end_matches('/').to_string()
            }
        };
        if !widget_url.is_empty() && !is_widget_url(&widget_url, [&api_base, &dashboard_base]) {
            bail!(
                "{}: [antics].widget_url must be {api_base}/d/{{token}}/widget over https (never iframe /share/{{token}})",
                path.display()
            );
        }
        let period = {
            let s = str_field(tbl, "period");
            if s.is_empty() { "30d".into() } else { s }
        };
        Some(AnticsConfig {
            mode,
            share_token: str_field(tbl, "share_token"),
            api_base,
            dashboard_base,
            period,
            embed,
            widget_url,
            dashboard_url: str_field(tbl, "dashboard_url"),
            domain: str_field(tbl, "domain"),
        })
    } else {
        None
    };

    let mut codebase = CodebaseConfig::default();
    if let Some(tbl) = raw.get("codebase").and_then(|v| v.as_table()) {
        codebase.enabled = bool_field(tbl, "enabled", true);
        codebase.git_health = bool_field(tbl, "git_health", true);
        let paths = str_list(tbl, "paths")?;
        if !paths.is_empty() {
            codebase.paths = paths.into_iter().map(PathBuf::from).collect();
        }
        let extra_ex = str_list(tbl, "exclude")?;
        if !extra_ex.is_empty() {
            codebase.exclude = extra_ex;
        }
        let svg_s = str_field(tbl, "svg");
        if !svg_s.is_empty() {
            codebase.svg_path = Some(PathBuf::from(svg_s));
        }
        let svg_doc = str_field(tbl, "svg_doc_path");
        if !svg_doc.is_empty() {
            codebase.svg_doc_path = svg_doc;
        }
    }

    let out_tbl = raw
        .get("output")
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);
    let format = {
        let f = str_field(out_tbl, "format");
        if f.is_empty() { "org".into() } else { f }
    };
    if !matches!(format.as_str(), "org" | "myst" | "hugo" | "mkdocs") {
        bail!(
            "{}: [output].format must be 'org', 'myst', 'hugo', or 'mkdocs'",
            path.display()
        );
    }

    let json_path = {
        let s = str_field(out_tbl, "json");
        PathBuf::from(if s.is_empty() {
            "docs/source/_static/stats.json"
        } else {
            &s
        })
    };
    let capnp_path = match out_tbl.get("capnp") {
        Some(toml::Value::Boolean(false)) => None,
        Some(toml::Value::String(s)) if !s.trim().is_empty() => Some(PathBuf::from(s.trim())),
        _ => Some(json_path.with_extension("capnp.bin")),
    };
    let svg_path = {
        let s = str_field(out_tbl, "svg");
        PathBuf::from(if s.is_empty() {
            "docs/figures/adoption_summary.svg"
        } else {
            &s
        })
    };
    let svg_doc_path = {
        let s = str_field(out_tbl, "svg_doc_path");
        if s.is_empty() {
            "/_static/figures/adoption_summary.svg".into()
        } else {
            s
        }
    };
    let page_path = {
        let s = str_field(out_tbl, "page");
        PathBuf::from(if s.is_empty() {
            "docs/orgmode/stats.org"
        } else {
            &s
        })
    };
    check_outputs(
        path,
        &root_dir,
        [&json_path, &svg_path, &page_path]
            .into_iter()
            .chain(&capnp_path)
            .chain(&codebase.svg_path),
    )?;
    let history_limit = out_tbl
        .get("history_limit")
        .and_then(|v| v.as_integer())
        .map(|n| n.max(1) as usize)
        .unwrap_or(365);
    let title = {
        let s = str_field(out_tbl, "title");
        if s.is_empty() {
            "Usage & Adoption Statistics".into()
        } else {
            s
        }
    };
    let workflow_path = {
        let s = str_field(out_tbl, "workflow_path");
        if s.is_empty() {
            ".github/workflows/update_stats.yml".into()
        } else {
            s
        }
    };
    let stats_json_url = {
        let s = str_field(out_tbl, "stats_json_url");
        if !s.is_empty() {
            s
        } else if !docs_url.is_empty() {
            format!("{docs_url}/_static/stats.json")
        } else {
            String::new()
        }
    };
    let stats_capnp_url = {
        let s = str_field(out_tbl, "stats_capnp_url");
        if !s.is_empty() {
            s
        } else if stats_json_url.ends_with(".json") {
            format!("{}.capnp.bin", stats_json_url.trim_end_matches(".json"))
        } else {
            String::new()
        }
    };

    Ok(ProjectConfig {
        name,
        slug,
        docs_url,
        repo,
        citations_file,
        crates: str_list(reg, "crates")?,
        pypi: str_list(reg, "pypi")?,
        conda_forge: str_list(reg, "conda_forge")?,
        npm: str_list(reg, "npm")?,
        cran: str_list(reg, "cran")?,
        dois,
        zenodo,
        ecosystems,
        antics,
        codebase,
        sbom,
        output: OutputConfig {
            format,
            json_path,
            capnp_path,
            svg_path,
            svg_doc_path,
            page_path,
            history_limit,
            title,
            author: str_field(out_tbl, "author"),
            privacy_note: str_field(out_tbl, "privacy_note"),
            workflow_path,
            stats_json_url,
            stats_capnp_url,
            sphinx_design: bool_field(out_tbl, "sphinx_design", false),
        },
        root_dir,
    })
}

fn opt_path_field(table: &toml::Table, key: &str) -> Option<PathBuf> {
    let s = str_field(table, key);
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn parse_cv_outputs(raw: &toml::Table) -> CvOutputsConfig {
    let Some(tbl) = raw.get("cv").and_then(|v| v.as_table()) else {
        return CvOutputsConfig::default();
    };
    let max_items = tbl
        .get("max_items")
        .and_then(|v| v.as_integer())
        .and_then(|n| if n > 0 { Some(n as usize) } else { None });
    let min_prs = tbl
        .get("min_prs")
        .or_else(|| tbl.get("min_merged_prs"))
        .and_then(|v| v.as_integer())
        .map(|n| n.max(0) as u64)
        .unwrap_or(0);
    CvOutputsConfig {
        latex: opt_path_field(tbl, "latex"),
        typst: opt_path_field(tbl, "typst"),
        org: opt_path_field(tbl, "org"),
        markdown: opt_path_field(tbl, "markdown"),
        json_resume: opt_path_field(tbl, "json_resume"),
        html: opt_path_field(tbl, "html"),
        prose: opt_path_field(tbl, "prose"),
        max_items,
        min_prs,
    }
}

fn parse_discovery_table(
    tbl: &toml::Table,
    fallback: Option<&toml::Table>,
) -> Result<DiscoveryConfig> {
    let get_val = |keys: &[&str]| -> Option<&toml::Value> {
        for k in keys {
            if let Some(v) = tbl.get(*k) {
                return Some(v);
            }
        }
        if let Some(fb) = fallback {
            for k in keys {
                if let Some(v) = fb.get(*k) {
                    return Some(v);
                }
            }
        }
        None
    };

    let enabled = get_val(&["auto_discover", "enabled"])
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let min_merged_prs = get_val(&["min_merged_prs", "min_prs"])
        .and_then(|v| v.as_integer())
        .map(|n| n.max(0) as u64)
        .unwrap_or(1);
    let min_reviewed_prs = get_val(&["min_reviewed_prs", "min_reviews"])
        .and_then(|v| v.as_integer())
        .map(|n| n.max(0) as u64)
        .unwrap_or(1);
    let since_year = get_val(&["since_year"])
        .and_then(|v| v.as_integer())
        .and_then(|n| {
            if (2008..=2100).contains(&n) {
                Some(n as u32)
            } else {
                None
            }
        });
    let max_discovered = get_val(&["max_discovered", "max_repos"])
        .and_then(|v| v.as_integer())
        .map(|n| n.max(0) as usize)
        .unwrap_or(250);
    let track_rank_limit = get_val(&["track_rank_limit"])
        .and_then(|v| v.as_integer())
        .map(|n| n.max(0) as usize)
        .unwrap_or(25);

    let mut exclude_owners = str_list(tbl, "exclude_owners")?;
    if exclude_owners.is_empty()
        && let Some(fb) = fallback
    {
        exclude_owners = str_list(fb, "exclude_owners")?;
    }
    let mut exclude_repos = str_list(tbl, "exclude_repos")?;
    if exclude_repos.is_empty()
        && let Some(fb) = fallback
    {
        exclude_repos = str_list(fb, "exclude_repos")?;
    }

    Ok(DiscoveryConfig {
        enabled,
        min_merged_prs,
        min_reviewed_prs,
        since_year,
        max_discovered,
        track_rank_limit,
        exclude_owners,
        exclude_repos,
    })
}

fn parse_contributor_and_discovery(
    raw: &toml::Table,
    path: &Path,
) -> Result<(Option<ContributorProfile>, DiscoveryConfig)> {
    let Some(tbl) = raw.get("contributor").and_then(|v| v.as_table()) else {
        return Ok((None, DiscoveryConfig::default()));
    };
    let handle = str_field(tbl, "handle").trim_start_matches('@').to_string();
    if handle.is_empty() {
        bail!("{}: [contributor].handle is required", path.display());
    }
    let profile = ContributorProfile {
        handle,
        name: str_field(tbl, "name"),
        orcid: str_field(tbl, "orcid"),
        url: str_field(tbl, "url"),
        summary: str_field(tbl, "summary"),
    };
    let discovery = if let Some(disc_tbl) = raw.get("discovery").and_then(|v| v.as_table()) {
        parse_discovery_table(disc_tbl, Some(tbl))?
    } else {
        parse_discovery_table(tbl, None)?
    };
    Ok((Some(profile), discovery))
}

fn parse_contributions_list(raw: &toml::Table, path: &Path) -> Result<Vec<ContributionSpec>> {
    let Some(arr) = raw.get("contributions").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let tbl = item
            .as_table()
            .with_context(|| format!("{}: contributions[{idx}] must be a table", path.display()))?;
        let repo = str_field(tbl, "repo");
        let name_raw = str_field(tbl, "name");
        if name_raw.is_empty() && repo.is_empty() {
            bail!(
                "{}: contributions[{idx}] requires at least 'name' or 'repo'",
                path.display()
            );
        }
        let name = if name_raw.is_empty() {
            repo.rsplit('/').next().unwrap_or(&repo).to_string()
        } else {
            name_raw
        };
        let slug = {
            let s = str_field(tbl, "slug");
            if s.is_empty() {
                name.to_lowercase().replace(' ', "-")
            } else {
                s
            }
        };
        let forge = {
            let f = str_field(tbl, "forge");
            if f.is_empty() {
                "github".into()
            } else {
                f.to_lowercase()
            }
        };
        let role = {
            let r = str_field(tbl, "role");
            if r.is_empty() {
                "contributor".into()
            } else {
                r
            }
        };
        out.push(ContributionSpec {
            name,
            slug,
            repo,
            forge,
            role,
            area: str_field(tbl, "area"),
            note: str_field(tbl, "note"),
            since: str_field(tbl, "since"),
            url: str_field(tbl, "url"),
            highlights: str_list(tbl, "highlights")?,
            crates: str_list(tbl, "crates")?,
            pypi: str_list(tbl, "pypi")?,
            conda_forge: str_list(tbl, "conda_forge")?,
            npm: str_list(tbl, "npm")?,
            cran: str_list(tbl, "cran")?,
        });
    }
    Ok(out)
}

pub fn load_contributions_config(path: &Path) -> Result<ContributionsConfig> {
    if !path.exists() {
        bail!("contributions manifest not found: {}", path.display());
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("reading contributions manifest {}", path.display()))?;
    let raw: toml::Table =
        toml::from_str(&text).with_context(|| format!("parsing TOML {}", path.display()))?;
    require_schema_v1(&raw, path)?;

    let abs_path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root_dir = abs_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let (contributor_opt, discovery) = parse_contributor_and_discovery(&raw, path)?;
    let contributor = contributor_opt
        .with_context(|| format!("{}: missing [contributor] table", path.display()))?;
    let contributions = parse_contributions_list(&raw, path)?;
    if contributions.is_empty() && !discovery.enabled {
        bail!(
            "{}: at least one [[contributions]] entry is required (or set [contributor].auto_discover = true)",
            path.display()
        );
    }

    let empty_table = toml::Table::new();
    let meta = raw
        .get("meta")
        .or_else(|| raw.get("rollup"))
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);
    let title = {
        let s = str_field(meta, "title");
        if s.is_empty() {
            "Contributions to Other Projects".into()
        } else {
            s
        }
    };
    let description = str_field(meta, "description");

    let out = raw
        .get("output")
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);
    let format = {
        let f = str_field(out, "format");
        if f.is_empty() { "hugo".into() } else { f }
    };
    if !matches!(
        format.as_str(),
        "hugo"
            | "myst"
            | "org"
            | "mkdocs"
            | "json"
            | "latex"
            | "typst"
            | "json-resume"
            | "html"
            | "prose"
    ) {
        bail!(
            "{}: [output].format must be one of 'hugo', 'myst', 'org', 'mkdocs', 'json', 'latex', 'typst', 'json-resume', 'html', 'prose'",
            path.display()
        );
    }

    let json_path = {
        let s = str_field(out, "json");
        PathBuf::from(if s.is_empty() {
            "data/contributions.json"
        } else {
            &s
        })
    };
    let capnp_path = match out.get("capnp") {
        Some(toml::Value::Boolean(false)) => None,
        Some(toml::Value::String(s)) if !s.trim().is_empty() => Some(PathBuf::from(s.trim())),
        _ => Some(json_path.with_extension("capnp.bin")),
    };
    let svg_path = opt_path_field(out, "svg");
    let page_path = {
        let s = str_field(out, "page");
        PathBuf::from(if s.is_empty() {
            "content/software/contributions.md"
        } else {
            &s
        })
    };
    let cv = parse_cv_outputs(&raw);
    check_outputs(
        path,
        &root_dir,
        [&json_path, &page_path]
            .into_iter()
            .chain(&capnp_path)
            .chain(&svg_path)
            .chain(cv.targets().map(|(_, output)| output)),
    )?;

    Ok(ContributionsConfig {
        title,
        description,
        contributor,
        discovery,
        contributions,
        format,
        json_path,
        capnp_path,
        svg_path,
        page_path,
        cv,
        root_dir,
    })
}

pub fn load_rollup_config(path: &Path) -> Result<RollupConfig> {
    if !path.exists() {
        bail!("rollup manifest not found: {}", path.display());
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("reading rollup manifest {}", path.display()))?;
    let raw: toml::Table =
        toml::from_str(&text).with_context(|| format!("parsing TOML {}", path.display()))?;
    require_schema_v1(&raw, path)?;

    let abs_path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root_dir = abs_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let meta = raw
        .get("rollup")
        .and_then(|v| v.as_table())
        .with_context(|| format!("{}: missing [rollup] table", path.display()))?;
    let title = {
        let s = str_field(meta, "title");
        if s.is_empty() {
            "Software Adoption Overview".into()
        } else {
            s
        }
    };
    let scope = {
        let s = str_field(meta, "scope");
        if s.is_empty() { "fleet".into() } else { s }
    };
    let description = str_field(meta, "description");

    let empty_table = toml::Table::new();
    let out = raw
        .get("output")
        .and_then(|v| v.as_table())
        .unwrap_or(&empty_table);
    let format = {
        let f = str_field(out, "format");
        if f.is_empty() { "hugo".into() } else { f }
    };
    if !matches!(format.as_str(), "hugo" | "myst" | "org" | "json") {
        bail!(
            "{}: [output].format must be 'hugo', 'myst', 'org', or 'json'",
            path.display()
        );
    }

    let json_path = {
        let s = str_field(out, "json");
        PathBuf::from(if s.is_empty() {
            "data/adoption_rollup.json"
        } else {
            &s
        })
    };
    let capnp_path = match out.get("capnp") {
        Some(toml::Value::Boolean(false)) => None,
        Some(toml::Value::String(s)) if !s.trim().is_empty() => Some(PathBuf::from(s.trim())),
        _ => Some(json_path.with_extension("capnp.bin")),
    };
    let svg_path = opt_path_field(out, "svg");
    let contributions_svg_path = opt_path_field(out, "contributions_svg");
    let page_path = {
        let s = str_field(out, "page");
        PathBuf::from(if s.is_empty() {
            "content/software/stats.md"
        } else {
            &s
        })
    };
    let cv = parse_cv_outputs(&raw);
    check_outputs(
        path,
        &root_dir,
        [&json_path, &page_path]
            .into_iter()
            .chain(&capnp_path)
            .chain(&svg_path)
            .chain(&contributions_svg_path)
            .chain(cv.targets().map(|(_, output)| output)),
    )?;

    let raw_projects = raw
        .get("projects")
        .and_then(|v| v.as_array())
        .with_context(|| {
            format!(
                "{}: at least one [[projects]] entry is required",
                path.display()
            )
        })?;
    if raw_projects.is_empty() {
        bail!(
            "{}: at least one [[projects]] entry is required",
            path.display()
        );
    }

    let mut projects = Vec::with_capacity(raw_projects.len());
    for (idx, item) in raw_projects.iter().enumerate() {
        let tbl = item
            .as_table()
            .with_context(|| format!("{}: projects[{idx}] must be a table", path.display()))?;
        let name = str_field(tbl, "name");
        let stats_json_url = str_field(tbl, "stats_json_url");
        if name.is_empty() || stats_json_url.is_empty() {
            bail!(
                "{}: projects[{idx}] requires name and stats_json_url",
                path.display()
            );
        }
        let slug = {
            let s = str_field(tbl, "slug");
            if s.is_empty() {
                name.to_lowercase().replace(' ', "-")
            } else {
                s
            }
        };
        projects.push(RollupProjectRef {
            name,
            slug,
            stats_json_url,
            stats_capnp_url: str_field(tbl, "stats_capnp_url"),
            docs_url: str_field(tbl, "docs_url"),
            repo_url: str_field(tbl, "repo_url"),
            category: str_field(tbl, "category"),
            role: str_field(tbl, "role"),
            area: str_field(tbl, "area"),
            since: str_field(tbl, "since"),
            note: str_field(tbl, "note"),
        });
    }

    let (contributor, discovery) = parse_contributor_and_discovery(&raw, path)?;
    let contributions = parse_contributions_list(&raw, path)?;
    if !contributions.is_empty() && contributor.is_none() {
        bail!(
            "{}: [[contributions]] requires a [contributor] table with 'handle'",
            path.display()
        );
    }

    Ok(RollupConfig {
        title,
        scope,
        description,
        format,
        json_path,
        capnp_path,
        svg_path,
        contributions_svg_path,
        page_path,
        projects,
        contributor,
        discovery,
        contributions,
        cv,
        root_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn manifest(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join("manifest.toml");
        fs::write(&path, text).unwrap();
        path
    }

    fn with_antics(dir: &Path, antics: &str) -> Result<ProjectConfig> {
        let text = format!("[project]\nname = \"Demo\"\n[antics]\n{antics}\n");
        load_project_config(&manifest(dir, &text))
    }

    #[test]
    fn a_manifest_names_the_files_of_its_bill_of_materials() {
        let dir = TempDir::new().unwrap();
        let load = |lockfiles: &str| {
            let text = format!("[project]\nname = \"Demo\"\n[sbom]\nlockfiles = [{lockfiles}]\n");
            load_project_config(&manifest(dir.path(), &text))
        };
        let sbom = load("\"python/Cargo.lock\"").unwrap().sbom;
        assert_eq!(sbom.lockfiles, [dir.path().join("python/Cargo.lock")]);
        assert!(sbom.dev_lockfiles.is_empty());

        let err = load("\"../Cargo.lock\"").unwrap_err();
        assert!(format!("{err:#}").contains("[sbom].lockfiles"), "{err:#}");
    }

    #[test]
    fn a_bill_of_materials_needs_no_table_in_the_manifest() {
        let dir = TempDir::new().unwrap();
        let load = |text: &str| load_sbom_manifest(&manifest(dir.path(), text));
        let empty = SbomManifest::default();
        assert_eq!(load("[version]\nfiles = [\"README.md\"]\n").unwrap(), empty);

        let unnamed = load("[sbom]\ndev_lockfiles = [\"docs/uv.lock\"]\n").unwrap();
        assert_eq!(unnamed.slug, None);
        assert_eq!(
            unnamed.files.dev_lockfiles,
            [dir.path().join("docs/uv.lock")]
        );

        let named = load("[project]\nname = \"Big Demo\"\nrepo = \"acme/demo\"\n").unwrap();
        assert_eq!(named.slug.as_deref(), Some("big-demo"));
        assert_eq!(named.repo, "acme/demo");
        assert!(load("[project]\nslug = \"demo\"\n").is_err());
    }

    #[test]
    fn a_list_holds_strings_only() {
        let dir = TempDir::new().unwrap();
        let contributor = "[contributor]\nhandle = \"octocat\"\nauto_discover = true\n";
        let load = |owners: &str| {
            let text = format!("{contributor}exclude_owners = [{owners}]\n");
            load_contributions_config(&manifest(dir.path(), &text))
        };
        let cfg = load("\"octocat \", \" \", \"example\"").unwrap();
        assert_eq!(cfg.discovery.exclude_owners, ["octocat", "example"]);

        for owners in ["\"octocat\", { name = \"example\" }", "\"octocat\", 42"] {
            let err = load(owners).unwrap_err().to_string();
            assert_eq!(err, "exclude_owners[1] must be a string");
        }
    }

    #[test]
    fn a_widget_url_is_the_widget_page_of_a_configured_host() {
        let dir = TempDir::new().unwrap();
        for url in [
            "https://antics-api.turtletech.us/d/tok/widget?sig=abc",
            "https://antics.turtletech.us/d/4fe1.9c02/widget",
        ] {
            let antics = format!("embed = true\nwidget_url = \"{url}\"");
            let cfg = with_antics(dir.path(), &antics).unwrap();
            assert_eq!(cfg.antics.unwrap().widget_url, url);
        }
        let own_host = "dashboard_base = \"https://stats.example.org/antics/\"\n\
                        widget_url = \"https://stats.example.org/antics/d/tok/widget\"";
        assert!(with_antics(dir.path(), own_host).is_ok());

        for url in [
            "https://antics.turtletech.us/share/tok",
            "https://antics.turtletech.us/%73hare/tok/widget",
            "https://antics.turtletech.us/d/../share/tok/widget",
            "https://antics.turtletech.us.example.org/d/tok/widget",
            "https://antics.turtletech.us@example.org/d/tok/widget",
            "https://example.org/d/tok/widget",
            "http://antics.turtletech.us/d/tok/widget",
            "javascript:alert(1)",
        ] {
            let antics = format!("widget_url = \"{url}\"");
            let err = with_antics(dir.path(), &antics).unwrap_err().to_string();
            assert!(err.contains("over https (never iframe /share/"), "{err}");
        }
    }

    #[test]
    fn embedding_needs_the_widget_of_a_dashboard() {
        let dir = TempDir::new().unwrap();
        for antics in [
            "embed = true",
            "embed = true\nmode = \"share\"",
            "embed = true\nmode = \"share\"\n\
             widget_url = \"https://antics.turtletech.us/d/tok/widget\"",
        ] {
            let err = with_antics(dir.path(), antics).unwrap_err().to_string();
            assert!(err.contains("requires mode='dashboard'"), "{antics}: {err}");
        }
    }

    #[test]
    fn citations_come_from_a_file_of_the_project() {
        let dir = TempDir::new().unwrap();
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap();
        fs::write(dir.path().join("private.toml"), "token = s3cret").unwrap();

        for file in ["/etc/passwd", "../private.toml"] {
            let text = format!("[project]\nname = \"Demo\"\ncitations_file = \"{file}\"\n");
            let err = load_project_config(&manifest(&project, &text)).unwrap_err();
            let message = format!("{err:#}");
            assert!(message.contains("[project].citations_file"), "{message}");
            assert!(!message.contains("s3cret"), "{message}");
        }
    }

    #[test]
    fn a_citation_manifest_has_an_upper_size() {
        let dir = TempDir::new().unwrap();
        let size = usize::try_from(MAX_CITATIONS_BYTES).unwrap() + 1;
        let path = manifest(dir.path(), &"#".repeat(size));
        let err = load_citations_config(&path).unwrap_err().to_string();
        assert!(err.contains("larger than"), "{err}");
    }

    #[test]
    fn a_manifest_writes_only_below_its_own_directory() {
        type Load = fn(&Path) -> Result<()>;
        let cases: [(Load, &str, &[&str]); 3] = [
            (
                |path| load_project_config(path).map(drop),
                "[project]\nname = \"Demo\"\n",
                &[
                    "[output]\njson",
                    "[output]\ncapnp",
                    "[output]\nsvg",
                    "[output]\npage",
                    "[codebase]\nsvg",
                ],
            ),
            (
                |path| load_contributions_config(path).map(drop),
                "[contributor]\nhandle = \"octocat\"\n\
                 [[contributions]]\nrepo = \"example/widgets\"\n",
                &[
                    "[output]\njson",
                    "[output]\ncapnp",
                    "[output]\nsvg",
                    "[output]\npage",
                    "[cv]\nlatex",
                    "[cv]\nprose",
                ],
            ),
            (
                |path| load_rollup_config(path).map(drop),
                "[rollup]\n[[projects]]\nname = \"Demo\"\n\
                 stats_json_url = \"https://demo.example.org/stats.json\"\n",
                &[
                    "[output]\njson",
                    "[output]\ncapnp",
                    "[output]\nsvg",
                    "[output]\ncontributions_svg",
                    "[output]\npage",
                    "[cv]\nhtml",
                ],
            ),
        ];
        let dir = TempDir::new().unwrap();
        for (load, base, keys) in cases {
            for key in keys {
                let text = |path: &str| format!("{base}{key} = \"{path}\"\n");
                load(&manifest(dir.path(), &text("docs/out"))).unwrap();
                for path in ["/tmp/out", "../out", "docs/../../out"] {
                    let err = load(&manifest(dir.path(), &text(path))).unwrap_err();
                    let message = format!("{err:#}");
                    assert!(message.contains(path), "{key}: {message}");
                }
            }
        }
    }
}
