//! Native Rust CLI for `TurtleTech-ehf/meerkat`.

use anyhow::{Context, Result, bail};
use chrono::Utc;
use clap::{Parser, Subcommand, ValueEnum};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use meerkat::cite_codegen::{
    check_citations, generate_cpp_header, generate_python_module, generate_rust_module,
};
use meerkat::codebase::{collect_git_health, detect_license, scan_codebase};
use meerkat::config::{
    load_citations_config, load_contributions_config, load_project_config, load_rollup_config,
};
use meerkat::contributions::update_contributions;
use meerkat::coverage::Updated;
use meerkat::cv::{CvFormat, CvRenderOptions, contributions_from_rollup, render_cv};
use meerkat::fetch::update_stats;
use meerkat::http::UreqFetcher;
use meerkat::model::{ContributionsSnapshot, GitHealthMetrics, PortfolioRollup, StatsSnapshot};
use meerkat::render::render_citing_page;
use meerkat::rollup::update_rollup;
use meerkat::sbom::{Inventory, SbomInput, export_cyclonedx_sbom};
use meerkat::standards::{
    export_citation_cff, export_codemeta_json, export_rocrate_jsonld, format_biblatex_software,
    sha256_hex,
};
use meerkat::sustainability::evaluate_fair4rs;
use meerkat::svg::{format_commas, render_codebase_svg};
use meerkat::wire::{
    decode_contributions_packed, decode_rollup_packed, decode_snapshot_packed,
    decode_snapshot_unpacked, encode_citations_packed, encode_contributions_packed,
    encode_rollup_packed, encode_snapshot_packed, encode_snapshot_unpacked,
};

#[derive(Parser)]
#[command(
    name = "meerkat",
    version,
    about = "Zero-telemetry public adoption stats, tokei codebase analytics, Cap'n Proto snapshots, scoped rollups, and runtime citation codegen"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum CiteLang {
    Cpp,
    Rust,
    Python,
    Capnp,
}

#[derive(Clone, Copy, ValueEnum)]
enum CiteDocFmt {
    Org,
    Myst,
}

#[derive(Clone, Copy, ValueEnum)]
enum WireFormat {
    Json,
    CapnpPacked,
    CapnpFlat,
}

#[derive(Clone, Copy, ValueEnum)]
enum CvOutFmt {
    Latex,
    Typst,
    Org,
    Markdown,
    JsonResume,
    Html,
    Prose,
}

impl From<CvOutFmt> for CvFormat {
    fn from(v: CvOutFmt) -> Self {
        match v {
            CvOutFmt::Latex => CvFormat::Latex,
            CvOutFmt::Typst => CvFormat::Typst,
            CvOutFmt::Org => CvFormat::Org,
            CvOutFmt::Markdown => CvFormat::Markdown,
            CvOutFmt::JsonResume => CvFormat::JsonResume,
            CvOutFmt::Html => CvFormat::Html,
            CvOutFmt::Prose => CvFormat::Prose,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Fetch public adoption metrics, scan codebase via tokei, and write Cap'n Proto + JSON + SVG + docs artifacts.
    Fetch {
        #[arg(long, default_value = "meerkat.toml")]
        config: PathBuf,
    },
    /// Aggregate live per-project stats.capnp.bin / stats.json snapshots into a scoped portfolio rollup.
    Rollup {
        #[arg(long)]
        manifest: PathBuf,
        /// JSON file with the local report of a project under its repository
        /// (`github.com/owner/name`), or under its slug when no other project has that slug.
        #[arg(long)]
        local_map: Option<PathBuf>,
    },
    /// Fetch verified upstream open-source contributions (merged PRs, peer reviews, committer rank, ecosystem reach) and emit JSON/Cap'n Proto/SVG/CV artifacts.
    Contributions {
        #[arg(long, default_value = "contributions.toml")]
        manifest: PathBuf,
    },
    /// Render drop-in CV / Resume components (LaTeX, Typst, Org, Markdown, JSON Resume, HTML, Prose) from a contributions or rollup snapshot.
    RenderCv {
        /// Path to a contributions.json, contributions.capnp.bin, adoption_rollup.json, or adoption_rollup.capnp.bin snapshot.
        #[arg(long = "in", alias = "input")]
        input: PathBuf,
        #[arg(long, value_enum, default_value = "markdown")]
        format: CvOutFmt,
        /// Output file path (prints to stdout when omitted).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Maximum number of upstream projects to include.
        #[arg(long)]
        max_items: Option<usize>,
        /// Minimum merged PRs required to include a project.
        #[arg(long, default_value_t = 0)]
        min_prs: u64,
    },
    /// Run native tokei codebase composition + local git health telemetry.
    CodeStats {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        json: Option<PathBuf>,
        #[arg(long)]
        svg: Option<PathBuf>,
        #[arg(long, default_value = "Project")]
        name: String,
    },
    /// Inspect a packed Cap'n Proto stats.capnp.bin or adoption_rollup.capnp.bin snapshot.
    Inspect {
        /// Path to a packed `.capnp.bin` file.
        file: PathBuf,
    },
    /// Convert a StatsSnapshot or ContributionsSnapshot between JSON, packed Cap'n Proto, and flat stream-framed Cap'n Proto.
    Convert {
        #[arg(long = "in", alias = "input")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum)]
        from: WireFormat,
        #[arg(long, value_enum)]
        to: WireFormat,
    },
    /// Generate zero-dep runtime citation registry code (C++20, Rust, Python, or Cap'n Proto binary manifest).
    CodegenCite {
        #[arg(long, default_value = "citations.toml")]
        config: PathBuf,
        #[arg(long, value_enum)]
        lang: CiteLang,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "")]
        namespace: String,
    },
    /// Render docs 'How to Cite' page from citations.toml.
    RenderCiting {
        #[arg(long, default_value = "citations.toml")]
        config: PathBuf,
        #[arg(long, value_enum, default_value = "org")]
        format: CiteDocFmt,
        #[arg(long)]
        out: PathBuf,
    },
    /// Validate citations.toml schema, BibTeX, and DOIs.
    CheckCite {
        #[arg(long, default_value = "citations.toml")]
        config: PathBuf,
        #[arg(long)]
        online: bool,
    },
    /// Run automated FAIR4RS readiness checks (FAIR-IMPACT FRSM-01..08) on a repository.
    FairCheck {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, default_value = "meerkat.toml")]
        config: PathBuf,
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Export CITATION.cff, codemeta.json (JSON-LD), and BibLaTeX @software from citations.toml.
    ExportMetadata {
        #[arg(long, default_value = "citations.toml")]
        config: PathBuf,
        #[arg(long)]
        cff: Option<PathBuf>,
        #[arg(long)]
        codemeta: Option<PathBuf>,
        #[arg(long)]
        biblatex: Option<PathBuf>,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        license: Option<String>,
    },
    /// Export an RO-Crate 1.1 JSON-LD bundle combining a StatsSnapshot and optional citations.toml.
    ExportRocrate {
        #[arg(long)]
        snapshot: PathBuf,
        #[arg(long)]
        citations: Option<PathBuf>,
        #[arg(long, default_value = "ro-crate-metadata.json")]
        out: PathBuf,
    },
    /// Export a CycloneDX 1.6 SBOM of the project in the current directory. The same files give
    /// the same document.
    ExportSbom {
        /// Lock file or manifest of what goes into the release; can be repeated (default: the
        /// files that [sbom] in the manifest names, or every Cargo.lock, uv.lock or
        /// pyproject.toml, package-lock.json, bun.lock, pnpm-lock.yaml, build.zig.zon, fpm.toml,
        /// Project.toml and subprojects/*.wrap that is here)
        #[arg(long)]
        lockfile: Vec<PathBuf>,
        /// The same for what only builds, tests or documents the project (default: pixi.lock)
        #[arg(long)]
        dev_lockfile: Vec<PathBuf>,
        #[arg(long)]
        binary: Option<PathBuf>,
        /// Manifest that gives the name and the repository
        #[arg(long, default_value = "meerkat.toml")]
        config: PathBuf,
        #[arg(long)]
        name: Option<String>,
        /// (default: the last tag)
        #[arg(long)]
        version: Option<String>,
        /// OWNER/NAME on GitHub
        #[arg(long)]
        repo: Option<String>,
        /// SPDX identifier (default: that of the license file here, if it is known)
        #[arg(long)]
        license: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        commit: Option<String>,
        /// Compiler and version, as in "rustc 1.94.0" or "zig 0.17.1"
        #[arg(long)]
        toolchain: Option<String>,
        /// (default: NAME.cdx.json)
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(p) = path.parent()
        && !p.as_os_str().is_empty()
    {
        fs::create_dir_all(p)?;
    }
    Ok(())
}

/// The version that the last tag of a project names, or an empty text. It is never the version
/// of this program.
fn tagged_version(health: Option<&GitHealthMetrics>) -> String {
    let tag = health
        .map(|health| health.latest_tag.as_str())
        .unwrap_or_default();
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let tagged = tag.starts_with(|c: char| c.is_ascii_digit());
    tag.chars().filter(|_| tagged).collect()
}

/// The files are written, but a source did not answer for them.
const INCOMPLETE: u8 = 3;

/// Name what did not answer, and tell a script about it.
fn exit_code<T>(updated: &Updated<T>) -> ExitCode {
    if updated.gaps.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!("[warn] this run is incomplete, no answer for:");
    for gap in &updated.gaps {
        eprintln!("[warn]   {gap}");
    }
    ExitCode::from(INCOMPLETE)
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let fetcher = UreqFetcher::default();

    match cli.command {
        Commands::Fetch { mut config } => {
            if config == Path::new("meerkat.toml")
                && !config.exists()
                && Path::new("adoption-stats.toml").exists()
            {
                config = PathBuf::from("adoption-stats.toml");
            }
            let cfg = load_project_config(&config)?;
            let updated = update_stats(&cfg, &fetcher, None)?;
            let stats = &updated.document;
            let sloc = stats
                .codebase
                .as_ref()
                .map(|c| format!(", sloc={}", format_commas(c.total_code)))
                .unwrap_or_default();
            println!(
                "Updated {} ({}): downloads={}, citations={}{sloc}",
                cfg.name,
                stats.updated_utc,
                format_commas(stats.totals.all_downloads),
                format_commas(stats.totals.citations),
            );
            return Ok(exit_code(&updated));
        }
        Commands::Rollup {
            manifest,
            local_map,
        } => {
            let cfg = load_rollup_config(&manifest)?;
            let lmap: Option<HashMap<String, PathBuf>> = match local_map {
                Some(p) => {
                    let raw: HashMap<String, String> =
                        serde_json::from_str(&fs::read_to_string(&p)?)?;
                    Some(
                        raw.into_iter()
                            .map(|(k, v)| (k, PathBuf::from(v)))
                            .collect(),
                    )
                }
                None => None,
            };
            // A report can move with its site, whose address the manifest names
            let named = cfg.projects.iter().flat_map(|project| {
                [
                    &project.stats_json_url,
                    &project.stats_capnp_url,
                    &project.docs_url,
                ]
            });
            let fetcher = fetcher.allow_redirects_to(named.map(String::as_str));
            let updated = update_rollup(&cfg, &fetcher, None, lmap.as_ref())?;
            let rollup = &updated.document;
            let upstream_part = rollup
                .contributions_totals
                .as_ref()
                .map(|ct| {
                    format!(
                        ", upstream={} projects ({} merged PRs, {} reviews)",
                        ct.project_count,
                        format_commas(ct.merged_prs),
                        format_commas(ct.reviewed_prs)
                    )
                })
                .unwrap_or_default();
            println!(
                "Updated rollup '{}' ({}): {}/{} projects, downloads={}, citations={}{upstream_part}",
                cfg.scope,
                rollup.updated_utc,
                rollup.totals.ok_count,
                rollup.totals.project_count,
                format_commas(rollup.totals.all_downloads),
                format_commas(rollup.totals.citations),
            );
            return Ok(exit_code(&updated));
        }
        Commands::Contributions { manifest } => {
            let cfg = load_contributions_config(&manifest)?;
            let updated = update_contributions(&cfg, &fetcher, None)?;
            let snap = &updated.document;
            println!(
                "Updated upstream contributions for @{} ({}): {}/{} projects, merged_prs={}, reviewed_prs={}, maintainer_roles={}",
                snap.contributor.handle,
                snap.updated_utc,
                snap.totals.ok_count,
                snap.totals.project_count,
                format_commas(snap.totals.merged_prs),
                format_commas(snap.totals.reviewed_prs),
                snap.totals.maintainer_count,
            );
            return Ok(exit_code(&updated));
        }
        Commands::RenderCv {
            input,
            format,
            out,
            max_items,
            min_prs,
        } => {
            let bytes = fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let is_json = bytes
                .iter()
                .find(|b| !b.is_ascii_whitespace())
                .map(|&b| b == b'{')
                .unwrap_or(false);
            let snap: ContributionsSnapshot = if is_json {
                let val: serde_json::Value = serde_json::from_slice(&bytes)
                    .with_context(|| format!("parsing JSON {}", input.display()))?;
                if val.get("rollup").is_some() {
                    let r: PortfolioRollup = serde_json::from_value(val)?;
                    contributions_from_rollup(&r)
                } else {
                    serde_json::from_value(val)?
                }
            } else if let Some(c) = decode_contributions_packed(&bytes)
                .ok()
                .filter(|c| !c.contributor.handle.is_empty() || !c.contributions.is_empty())
            {
                c
            } else if let Ok(r) = decode_rollup_packed(&bytes) {
                contributions_from_rollup(&r)
            } else {
                bail!(
                    "{} is not a recognized ContributionsSnapshot or PortfolioRollup (JSON or packed Cap'n Proto)",
                    input.display()
                );
            };
            let opts = CvRenderOptions {
                max_items,
                min_merged_prs: min_prs,
                include_header: true,
            };
            let rendered = render_cv(&snap, format.into(), &opts);
            if let Some(p) = out {
                ensure_parent(&p)?;
                fs::write(&p, &rendered)?;
                println!("Rendered CV component -> {}", p.display());
            } else {
                print!("{rendered}");
            }
        }
        Commands::CodeStats {
            path,
            json,
            svg,
            name,
        } => {
            let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let exclude = meerkat::config::CodebaseConfig::default().exclude;
            let (cb, gh) = rayon::join(
                || scan_codebase(&path, &[PathBuf::from(".")], &exclude, &now),
                || collect_git_health(&path),
            );
            println!(
                "{name} codebase (tokei): {} SLOC across {} files ({} languages)",
                format_commas(cb.total_code),
                format_commas(cb.total_files as u64),
                cb.languages.len()
            );
            for l in cb.languages.iter().take(8) {
                println!(
                    "  {:<18} {:>7} files  {:>10} code  {:>8} comments  {:>8} blanks",
                    l.name, l.files, l.code, l.comments, l.blanks
                );
            }
            if let Some(ref g) = gh {
                let history = if g.total_commits == 0 {
                    "no complete history, ".into()
                } else {
                    format!(
                        "{} commits ({} in 90d), {} authors, {} tags (latest {}), ",
                        g.total_commits, g.commits_90d, g.author_count, g.tag_count, g.latest_tag
                    )
                };
                println!(
                    "Git health: {history}{} CI workflow(s){}",
                    g.workflow_count,
                    if g.license.is_empty() {
                        String::new()
                    } else {
                        format!(", license {}", g.license)
                    }
                );
            }
            if let Some(jp) = json {
                let payload = serde_json::json!({ "codebase": cb, "git_health": gh });
                meerkat::fetch::atomic_write(
                    &jp,
                    (serde_json::to_string_pretty(&payload)? + "\n").as_bytes(),
                )?;
            }
            if let Some(sp) = svg {
                meerkat::fetch::atomic_write(&sp, render_codebase_svg(&name, &cb).as_bytes())?;
            }
        }
        Commands::Inspect { file } => {
            let bytes = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            if let Some(snap) = decode_snapshot_packed(&bytes)
                .ok()
                .filter(|s| !s.project.name.is_empty() || !s.project.slug.is_empty())
            {
                let json_bytes = serde_json::to_vec(&snap)?.len();
                let ratio = (bytes.len() as f64 / json_bytes.max(1) as f64) * 100.0;
                println!("Type: StatsSnapshot (schema v{})", snap.schema_version);
                println!("Project: {} ({})", snap.project.name, snap.project.slug);
                println!("Updated: {}", snap.updated_utc);
                println!(
                    "Totals: downloads={}, citations={}, history={} pts",
                    format_commas(snap.totals.all_downloads),
                    format_commas(snap.totals.citations),
                    snap.history.len()
                );
                if let Some(ref cb) = snap.codebase {
                    println!(
                        "Codebase (tokei): {} SLOC, {} files, {} languages",
                        format_commas(cb.total_code),
                        format_commas(cb.total_files as u64),
                        cb.languages.len()
                    );
                }
                if let Some(ref s) = snap.sustainability {
                    let score = if s.openssf_score >= 0.0 {
                        format!("{:.1}/10", s.openssf_score)
                    } else {
                        "n/a".into()
                    };
                    let ly = if s.libyears >= 0.0 {
                        format!("{:.2}", s.libyears)
                    } else {
                        "n/a".into()
                    };
                    let from_history = |count: u32| {
                        if s.bus_factor == 0 {
                            "n/a".into()
                        } else {
                            count.to_string()
                        }
                    };
                    println!(
                        "Sustainability (CHAOSS): bus_factor={}, new_90d={}, new_365d={}, openssf={score}, libyears={ly}",
                        from_history(s.bus_factor),
                        from_history(s.new_contributors_90d),
                        from_history(s.new_contributors_365d),
                    );
                }
                if let Some(ref f) = snap.fairness {
                    println!(
                        "FAIR4RS readiness: {}/{} checks passed",
                        f.passed_count, f.total_count
                    );
                }
                println!(
                    "Wire size: {} bytes (packed Cap'n Proto) vs {} bytes (compact JSON) = {:.1}%",
                    bytes.len(),
                    json_bytes,
                    ratio
                );
            } else if let Some(c) = decode_contributions_packed(&bytes)
                .ok()
                .filter(|c| !c.contributor.handle.is_empty() || !c.contributions.is_empty())
            {
                let json_bytes = serde_json::to_vec(&c)?.len();
                let ratio = (bytes.len() as f64 / json_bytes.max(1) as f64) * 100.0;
                println!("Type: ContributionsSnapshot (schema v{})", c.schema_version);
                println!(
                    "Contributor: {} (@{})",
                    c.contributor.name, c.contributor.handle
                );
                println!("Updated: {}", c.updated_utc);
                println!(
                    "Totals: {}/{} projects, merged_prs={}, reviewed_prs={}, upstream_stars={}, ecosystem_downloads={}",
                    c.totals.ok_count,
                    c.totals.project_count,
                    format_commas(c.totals.merged_prs),
                    format_commas(c.totals.reviewed_prs),
                    format_commas(c.totals.upstream_stars),
                    format_commas(c.totals.upstream_ecosystem_downloads),
                );
                println!(
                    "Wire size: {} bytes (packed Cap'n Proto) vs {} bytes (compact JSON) = {:.1}%",
                    bytes.len(),
                    json_bytes,
                    ratio
                );
            } else if let Ok(r) = decode_rollup_packed(&bytes) {
                println!("Type: PortfolioRollup (schema v{})", r.schema_version);
                println!("Title: {} [scope={}]", r.rollup.title, r.rollup.scope);
                println!(
                    "Totals: {}/{} ok, downloads={}, citations={}, unique_dois={}",
                    r.totals.ok_count,
                    r.totals.project_count,
                    format_commas(r.totals.all_downloads),
                    format_commas(r.totals.citations),
                    r.totals.unique_doi_count
                );
                if let Some(ref ct) = r.contributions_totals {
                    println!(
                        "Upstream contributions: {} projects, merged_prs={}, reviewed_prs={}, maintainer_roles={}",
                        ct.project_count,
                        format_commas(ct.merged_prs),
                        format_commas(ct.reviewed_prs),
                        ct.maintainer_count
                    );
                }
            } else {
                bail!(
                    "{} is not a recognized packed Meerkat Cap'n Proto message",
                    file.display()
                );
            }
        }
        Commands::Convert {
            input,
            out,
            from,
            to,
        } => {
            let bytes = fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let encoded = match from {
                WireFormat::Json => {
                    let val: serde_json::Value = serde_json::from_slice(&bytes)
                        .with_context(|| format!("parsing JSON {}", input.display()))?;
                    if val.get("contributions").is_some() && val.get("rollup").is_none() {
                        let csnap: ContributionsSnapshot = serde_json::from_value(val)?;
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&csnap)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_contributions_packed(&csnap)?,
                            WireFormat::CapnpFlat => {
                                bail!("CapnpFlat conversion is only supported for StatsSnapshot")
                            }
                        }
                    } else if val.get("rollup").is_some() {
                        let rollup: PortfolioRollup = serde_json::from_value(val)?;
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&rollup)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_rollup_packed(&rollup)?,
                            WireFormat::CapnpFlat => {
                                bail!("CapnpFlat conversion is only supported for StatsSnapshot")
                            }
                        }
                    } else if val.get("project").is_some() {
                        let snap: StatsSnapshot = serde_json::from_value(val)?;
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&snap)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_snapshot_packed(&snap)?,
                            WireFormat::CapnpFlat => encode_snapshot_unpacked(&snap)?,
                        }
                    } else {
                        bail!(
                            "{} is not a recognized Meerkat JSON snapshot (expected StatsSnapshot, ContributionsSnapshot, or PortfolioRollup)",
                            input.display()
                        );
                    }
                }
                WireFormat::CapnpPacked => {
                    if let Some(snap) = decode_snapshot_packed(&bytes)
                        .ok()
                        .filter(|s| !s.project.name.is_empty() || !s.project.slug.is_empty())
                    {
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&snap)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_snapshot_packed(&snap)?,
                            WireFormat::CapnpFlat => encode_snapshot_unpacked(&snap)?,
                        }
                    } else if let Some(csnap) = decode_contributions_packed(&bytes)
                        .ok()
                        .filter(|c| !c.contributor.handle.is_empty() || !c.contributions.is_empty())
                    {
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&csnap)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_contributions_packed(&csnap)?,
                            WireFormat::CapnpFlat => {
                                bail!("CapnpFlat conversion is only supported for StatsSnapshot")
                            }
                        }
                    } else if let Ok(rollup) = decode_rollup_packed(&bytes) {
                        match to {
                            WireFormat::Json => {
                                (serde_json::to_string_pretty(&rollup)? + "\n").into_bytes()
                            }
                            WireFormat::CapnpPacked => encode_rollup_packed(&rollup)?,
                            WireFormat::CapnpFlat => {
                                bail!("CapnpFlat conversion is only supported for StatsSnapshot")
                            }
                        }
                    } else {
                        bail!(
                            "{} is not a recognized packed Meerkat Cap'n Proto message",
                            input.display()
                        );
                    }
                }
                WireFormat::CapnpFlat => {
                    let snap = decode_snapshot_unpacked(&bytes)?;
                    match to {
                        WireFormat::Json => {
                            (serde_json::to_string_pretty(&snap)? + "\n").into_bytes()
                        }
                        WireFormat::CapnpPacked => encode_snapshot_packed(&snap)?,
                        WireFormat::CapnpFlat => encode_snapshot_unpacked(&snap)?,
                    }
                }
            };
            ensure_parent(&out)?;
            fs::write(&out, &encoded)?;
            println!(
                "Converted {} ({} B) -> {} ({} B)",
                input.display(),
                bytes.len(),
                out.display(),
                encoded.len()
            );
        }
        Commands::CodegenCite {
            config,
            lang,
            out,
            namespace,
        } => {
            let cfg = load_citations_config(&config)?;
            ensure_parent(&out)?;
            match lang {
                CiteLang::Cpp => {
                    let ns = if namespace.is_empty() {
                        None
                    } else {
                        Some(namespace.as_str())
                    };
                    fs::write(&out, generate_cpp_header(&cfg, ns)?)?;
                }
                CiteLang::Rust => {
                    fs::write(&out, generate_rust_module(&cfg)?)?;
                }
                CiteLang::Python => {
                    fs::write(&out, generate_python_module(&cfg)?)?;
                }
                CiteLang::Capnp => {
                    fs::write(&out, encode_citations_packed(&cfg)?)?;
                }
            }
            println!("Generated citation registry -> {}", out.display());
        }
        Commands::RenderCiting {
            config,
            format,
            out,
        } => {
            let cfg = load_citations_config(&config)?;
            let fmt = match format {
                CiteDocFmt::Org => "org",
                CiteDocFmt::Myst => "myst",
            };
            ensure_parent(&out)?;
            fs::write(&out, render_citing_page(&cfg, fmt))?;
            println!("Rendered citing page ({fmt}) -> {}", out.display());
        }
        Commands::CheckCite { config, online } => {
            let cfg = load_citations_config(&config)?;
            let errors = check_citations(&cfg, online, &fetcher);
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("[error] {e}");
                }
                std::process::exit(1);
            }
            println!(
                "citations.toml OK ({} entries, software={})",
                cfg.entries.len(),
                cfg.software
            );
        }
        Commands::FairCheck { path, config, json } => {
            let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let cfg_opt = if config.exists() {
                Some(load_project_config(&config)?)
            } else {
                None
            };
            let proj_name = cfg_opt
                .as_ref()
                .map(|c| c.name.as_str())
                .or_else(|| path.file_name().and_then(|s| s.to_str()))
                .unwrap_or("project");
            let gh = collect_git_health(&path);
            let report = evaluate_fair4rs(&path, cfg_opt.as_ref(), gh.as_ref(), &now);
            println!(
                "FAIR4RS Readiness for {proj_name}: {}/{} passed",
                report.passed_count, report.total_count
            );
            for item in &report.checks {
                let badge = if item.passed { "[PASS]" } else { "[MISS]" };
                println!("  {badge} {} ({}): {}", item.id, item.label, item.detail);
            }
            if let Some(jp) = json {
                ensure_parent(&jp)?;
                fs::write(&jp, serde_json::to_string_pretty(&report)? + "\n")?;
            }
        }
        Commands::ExportMetadata {
            config,
            cff,
            codemeta,
            biblatex,
            version,
            repo,
            license,
        } => {
            let (mut proj_cfg, cites) = if config.file_name().and_then(|s| s.to_str())
                == Some("meerkat.toml")
                || load_project_config(&config).is_ok()
            {
                let p = load_project_config(&config)?;
                let c = p
                    .citations_file
                    .as_ref()
                    .filter(|cf| cf.exists())
                    .map(|cf| load_citations_config(cf))
                    .transpose()?;
                (p, c)
            } else {
                let c = load_citations_config(&config)?;
                let p = meerkat::config::ProjectConfig {
                    name: c.software.clone(),
                    slug: c.slug.clone(),
                    docs_url: String::new(),
                    repo: repo.clone().unwrap_or_default(),
                    citations_file: Some(config.clone()),
                    crates: Vec::new(),
                    pypi: Vec::new(),
                    conda_forge: Vec::new(),
                    npm: Vec::new(),
                    cran: Vec::new(),
                    dois: c
                        .entries
                        .iter()
                        .filter(|e| e.own && !e.doi.is_empty())
                        .map(|e| meerkat::config::DoiSpec {
                            doi: e.doi.clone(),
                            label: e.label.clone(),
                            kind: "paper".into(),
                            own: true,
                        })
                        .collect(),
                    zenodo: Vec::new(),
                    ecosystems: Vec::new(),
                    antics: None,
                    codebase: meerkat::config::CodebaseConfig::default(),
                    sbom: meerkat::config::SbomConfig::default(),
                    output: meerkat::config::OutputConfig {
                        format: "org".into(),
                        json_path: PathBuf::from("stats.json"),
                        capnp_path: None,
                        svg_path: PathBuf::from("adoption_summary.svg"),
                        svg_doc_path: String::new(),
                        page_path: PathBuf::from("stats.org"),
                        history_limit: 365,
                        title: c.software.clone(),
                        author: String::new(),
                        privacy_note: String::new(),
                        workflow_path: String::new(),
                        stats_json_url: String::new(),
                        stats_capnp_url: String::new(),
                        sphinx_design: false,
                    },
                    root_dir: PathBuf::from("."),
                };
                (p, Some(c))
            };
            if let Some(ref r) = repo {
                proj_cfg.repo = r.clone();
            }
            let project_dir = config
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut gh = collect_git_health(project_dir).or_else(|| {
                Some(GitHealthMetrics {
                    license: detect_license(project_dir),
                    ..Default::default()
                })
            });
            let ver = version.unwrap_or_else(|| tagged_version(gh.as_ref()));
            let ver = ver.as_str();
            if let Some(ref lic) = license {
                if let Some(ref mut g) = gh {
                    g.license = lic.clone();
                } else {
                    gh = Some(GitHealthMetrics {
                        license: lic.clone(),
                        ..Default::default()
                    });
                }
            }
            let year = Utc::now().format("%Y").to_string();
            if let Some(p) = cff {
                ensure_parent(&p)?;
                fs::write(
                    &p,
                    export_citation_cff(&proj_cfg, cites.as_ref(), gh.as_ref(), ver),
                )?;
                println!("Wrote CITATION.cff -> {}", p.display());
            }
            if let Some(p) = codemeta {
                ensure_parent(&p)?;
                let cm = export_codemeta_json(&proj_cfg, cites.as_ref(), gh.as_ref(), None, ver);
                fs::write(&p, serde_json::to_string_pretty(&cm)? + "\n")?;
                println!("Wrote codemeta.json -> {}", p.display());
            }
            if let Some(p) = biblatex {
                ensure_parent(&p)?;
                fs::write(
                    &p,
                    format_biblatex_software(&proj_cfg, gh.as_ref(), ver, &year),
                )?;
                println!("Wrote BibLaTeX @software -> {}", p.display());
            }
        }
        Commands::ExportRocrate {
            snapshot,
            citations,
            out,
        } => {
            let bytes =
                fs::read(&snapshot).with_context(|| format!("reading {}", snapshot.display()))?;
            let snap: StatsSnapshot = if let Ok(s) = decode_snapshot_packed(&bytes) {
                s
            } else {
                serde_json::from_slice(&bytes)
                    .with_context(|| format!("parsing snapshot {}", snapshot.display()))?
            };
            let cites = match citations {
                Some(p) => Some(load_citations_config(&p)?),
                None => None,
            };
            let crate_json = export_rocrate_jsonld(&snap, cites.as_ref());
            ensure_parent(&out)?;
            fs::write(&out, serde_json::to_string_pretty(&crate_json)? + "\n")?;
            println!("Wrote RO-Crate 1.1 metadata -> {}", out.display());
        }
        Commands::ExportSbom {
            lockfile,
            dev_lockfile,
            binary,
            config,
            name,
            version,
            repo,
            license,
            target,
            commit,
            toolchain,
            out,
        } => {
            let here = Path::new(".");
            let project = if config.exists() {
                Some(load_project_config(&config)?)
            } else {
                None
            };
            let named = project.as_ref().map(|project| project.sbom.clone());
            let named = named.unwrap_or_default();
            let (found, found_dev) = Inventory::files_in(Path::new(""))?;
            let first = |lists: [Vec<PathBuf>; 3]| {
                let mut lists = lists.into_iter();
                lists.find(|files| !files.is_empty()).unwrap_or_default()
            };
            let release = first([lockfile, named.lockfiles, found]);
            let mut dev = first([dev_lockfile, named.dev_lockfiles, found_dev]);
            dev.retain(|file| !release.contains(file));
            let inventory = Inventory::read(&release, &dev)?;
            let name = name.or_else(|| project.as_ref().map(|project| project.slug.clone()));
            let name = name.with_context(|| {
                format!(
                    "{} is not there to name the project; give --name",
                    config.display()
                )
            })?;
            let repo = repo
                .or_else(|| project.map(|project| project.repo))
                .unwrap_or_default();
            let (bin_name, bin_sha) = match binary {
                Some(ref bp) => {
                    let bytes =
                        fs::read(bp).with_context(|| format!("reading {}", bp.display()))?;
                    let fname = bp.file_name().and_then(|s| s.to_str()).map(str::to_string);
                    (fname, Some(sha256_hex(&bytes)))
                }
                None => (None, None),
            };
            let version =
                version.unwrap_or_else(|| tagged_version(collect_git_health(here).as_ref()));
            let license = license.unwrap_or_else(|| detect_license(here));
            let sbom = export_cyclonedx_sbom(&SbomInput {
                app_name: &name,
                version: &version,
                repo: &repo,
                license: &license,
                binary_name: bin_name.as_deref(),
                binary_sha256: bin_sha.as_deref(),
                target: target.as_deref(),
                commit: commit.as_deref(),
                toolchain: toolchain.as_deref(),
                inventory: &inventory,
            });
            let out = out.unwrap_or_else(|| PathBuf::from(format!("{name}.cdx.json")));
            ensure_parent(&out)?;
            fs::write(&out, serde_json::to_string_pretty(&sbom)? + "\n")?;
            println!(
                "Wrote CycloneDX 1.6 SBOM ({} packages from {} files) -> {}",
                inventory.len(),
                release.len() + dev.len(),
                out.display()
            );
        }
    }

    Ok(ExitCode::SUCCESS)
}
