//! Native Rust CLI for `TurtleTech-ehf/meerkat`.

use anyhow::{Context, Result, bail};
use chrono::Utc;
use clap::{Parser, Subcommand, ValueEnum};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use meerkat::cite_codegen::{
    check_citations, generate_cpp_header, generate_python_module, generate_rust_module,
};
use meerkat::codebase::{collect_git_health, scan_codebase};
use meerkat::config::{load_citations_config, load_project_config, load_rollup_config};
use meerkat::fetch::run_fetch;
use meerkat::http::UreqFetcher;
use meerkat::model::StatsSnapshot;
use meerkat::render::render_citing_page;
use meerkat::rollup::run_rollup;
use meerkat::svg::{format_commas, render_codebase_svg};
use meerkat::wire::{
    decode_rollup_packed, decode_snapshot_packed, decode_snapshot_unpacked,
    encode_citations_packed, encode_snapshot_packed, encode_snapshot_unpacked,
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
        #[arg(long)]
        local_map: Option<PathBuf>,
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
    /// Convert a StatsSnapshot between JSON, packed Cap'n Proto, and flat stream-framed Cap'n Proto.
    Convert {
        #[arg(long, name = "in")]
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
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(p) = path.parent() {
        if !p.as_os_str().is_empty() {
            fs::create_dir_all(p)?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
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
            let stats = run_fetch(&cfg, &fetcher, None)?;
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
        }
        Commands::Rollup { manifest, local_map } => {
            let cfg = load_rollup_config(&manifest)?;
            let lmap: Option<HashMap<String, PathBuf>> = match local_map {
                Some(p) => {
                    let raw: HashMap<String, String> =
                        serde_json::from_str(&fs::read_to_string(&p)?)?;
                    Some(raw.into_iter().map(|(k, v)| (k, PathBuf::from(v))).collect())
                }
                None => None,
            };
            let rollup = run_rollup(&cfg, &fetcher, None, lmap.as_ref())?;
            println!(
                "Updated rollup '{}' ({}): {}/{} projects, downloads={}, citations={}",
                cfg.scope,
                rollup.updated_utc,
                rollup.totals.ok_count,
                rollup.totals.project_count,
                format_commas(rollup.totals.all_downloads),
                format_commas(rollup.totals.citations),
            );
        }
        Commands::CodeStats {
            path,
            json,
            svg,
            name,
        } => {
            let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let exclude = meerkat::config::CodebaseConfig::default().exclude;
            let cb = scan_codebase(&path, &[PathBuf::from(".")], &exclude, &now);
            let gh = collect_git_health(&path);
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
                println!(
                    "Git health: {} commits ({} in 90d), {} authors, {} tags (latest {}), {} CI workflow(s){}",
                    g.total_commits,
                    g.commits_90d,
                    g.author_count,
                    g.tag_count,
                    g.latest_tag,
                    g.workflow_count,
                    if g.license.is_empty() {
                        String::new()
                    } else {
                        format!(", license {}", g.license)
                    }
                );
            }
            if let Some(jp) = json {
                ensure_parent(&jp)?;
                let payload = serde_json::json!({ "codebase": cb, "git_health": gh });
                fs::write(&jp, serde_json::to_string_pretty(&payload)? + "\n")?;
            }
            if let Some(sp) = svg {
                ensure_parent(&sp)?;
                fs::write(&sp, render_codebase_svg(&name, &cb))?;
            }
        }
        Commands::Inspect { file } => {
            let bytes = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            if let Ok(snap) = decode_snapshot_packed(&bytes) {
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
            } else {
                bail!("{} is not a recognized packed Meerkat Cap'n Proto message", file.display());
            }
        }
        Commands::Convert {
            input,
            out,
            from,
            to,
        } => {
            let bytes = fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let snap: StatsSnapshot = match from {
                WireFormat::Json => serde_json::from_slice(&bytes)?,
                WireFormat::CapnpPacked => decode_snapshot_packed(&bytes)?,
                WireFormat::CapnpFlat => decode_snapshot_unpacked(&bytes)?,
            };
            let encoded = match to {
                WireFormat::Json => (serde_json::to_string_pretty(&snap)? + "\n").into_bytes(),
                WireFormat::CapnpPacked => encode_snapshot_packed(&snap)?,
                WireFormat::CapnpFlat => encode_snapshot_unpacked(&snap)?,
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
                    let ns = if namespace.is_empty() { None } else { Some(namespace.as_str()) };
                    fs::write(&out, generate_cpp_header(&cfg, ns))?;
                }
                CiteLang::Rust => {
                    fs::write(&out, generate_rust_module(&cfg)?)?;
                }
                CiteLang::Python => {
                    fs::write(&out, generate_python_module(&cfg))?;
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
    }

    Ok(())
}
