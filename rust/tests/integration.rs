use meerkat::cite_codegen::{
    check_citations, generate_cpp_header, generate_python_module, generate_rust_module,
};
use meerkat::codebase::{collect_git_health, scan_codebase};
use meerkat::config::{load_citations_config, load_project_config, load_rollup_config};
use meerkat::fetch::run_fetch;
use meerkat::http::HttpFetcher;
use meerkat::model::{
    AnticsBreakdownRow, AnticsMetrics, CodebaseMetrics, CollectorStatus, GitHealthMetrics,
    GitHubMetrics, HistoryPoint, LanguageStat, PackageMetrics, PortfolioRollup, ProjectMeta,
    RollupMeta, RollupProject, RollupTotals, ScholarlyMetrics, ScholarlyWork, SnapshotTotals,
    StatsSnapshot, ZenodoRecord,
};
use meerkat::render::{render_citing_page, render_project_page};
use meerkat::rollup::run_rollup;
use meerkat::svg::{render_codebase_svg, render_project_svg, render_rollup_svg};
use meerkat::wire::{
    decode_citations_packed, decode_rollup_packed, decode_snapshot_packed,
    decode_snapshot_unpacked, encode_citations_packed, encode_rollup_packed,
    encode_snapshot_packed, encode_snapshot_unpacked,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

struct MockFetcher {
    json_routes: HashMap<String, Value>,
    byte_routes: HashMap<String, Vec<u8>>,
}

impl MockFetcher {
    fn new() -> Self {
        Self {
            json_routes: HashMap::new(),
            byte_routes: HashMap::new(),
        }
    }
    fn with_json(mut self, substr: &str, val: Value) -> Self {
        self.json_routes.insert(substr.to_string(), val);
        self
    }
    fn with_bytes(mut self, substr: &str, bytes: Vec<u8>) -> Self {
        self.byte_routes.insert(substr.to_string(), bytes);
        self
    }
}

impl HttpFetcher for MockFetcher {
    fn get_json(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Value> {
        self.json_routes
            .iter()
            .filter(|(k, _)| url.contains(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, v)| v.clone())
    }
    fn get_bytes(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Vec<u8>> {
        self.byte_routes
            .iter()
            .filter(|(k, _)| url.contains(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, v)| v.clone())
    }
}

fn sample_snapshot() -> StatsSnapshot {
    let mut crates = BTreeMap::new();
    crates.insert(
        "meerkat-stats".into(),
        PackageMetrics {
            name: "meerkat-stats".into(),
            status: CollectorStatus::Ok,
            fetched_at: "2026-12-13T18:00:00Z".into(),
            url: "https://crates.io/crates/meerkat-stats".into(),
            latest_version: "0.3.0".into(),
            downloads: 12_345,
            recent_downloads: 2_100,
            versions: 4,
            ..Default::default()
        },
    );
    let mut pypi = BTreeMap::new();
    pypi.insert(
        "meerkat-stats".into(),
        PackageMetrics {
            name: "meerkat-stats".into(),
            status: CollectorStatus::Ok,
            fetched_at: "2026-12-13T18:00:00Z".into(),
            url: "https://pypi.org/project/meerkat-stats/".into(),
            latest_version: "0.3.0".into(),
            downloads: 8_500,
            last_day: 42,
            last_week: 310,
            last_month: 1_250,
            releases: 6,
            ..Default::default()
        },
    );
    StatsSnapshot {
        schema_version: 2,
        updated_utc: "2026-12-13T18:00:00Z".into(),
        project: ProjectMeta {
            name: "Meerkat".into(),
            slug: "meerkat".into(),
            docs_url: "https://meerkat.turtletech.us/".into(),
            repo: "TurtleTech-ehf/meerkat".into(),
        },
        crates,
        pypi,
        conda_forge: BTreeMap::new(),
        npm: BTreeMap::new(),
        cran: BTreeMap::new(),
        github: Some(GitHubMetrics {
            status: CollectorStatus::Ok,
            fetched_at: "2026-12-13T18:00:00Z".into(),
            repo: "TurtleTech-ehf/meerkat".into(),
            url: "https://github.com/TurtleTech-ehf/meerkat".into(),
            stars: 87,
            forks: 12,
            watchers: 87,
            open_issues: 3,
            release_count: 5,
            contributors: 4,
            latest_tag: "v0.3.0".into(),
            release_downloads: 940,
        }),
        scholarly: ScholarlyMetrics {
            status: CollectorStatus::Ok,
            fetched_at: "2026-12-13T18:00:00Z".into(),
            works: vec![ScholarlyWork {
                doi: "10.1021/acs.jctc.5c00866".into(),
                label: "GPR-Dimer".into(),
                kind: "journal-article".into(),
                own: true,
                crossref_citations: 14,
                openalex_citations: 18,
                citations: 18,
                status: CollectorStatus::Ok,
                fetched_at: "2026-12-13T18:00:00Z".into(),
            }],
            zenodo: vec![ZenodoRecord {
                doi: "10.5281/zenodo.12345".into(),
                record_id: "12345".into(),
                label: "Zenodo Archive".into(),
                note: "v0.3.0".into(),
                unique_downloads: 215,
                unique_views: 500,
                status: CollectorStatus::Ok,
                fetched_at: "2026-12-13T18:00:00Z".into(),
            }],
            total_citations: 18,
            zenodo_downloads: 215,
            zenodo_views: 500,
        },
        antics: Some(AnticsMetrics {
            status: CollectorStatus::Ok,
            fetched_at: "2026-12-13T18:00:00Z".into(),
            mode: "dashboard".into(),
            domain: "meerkat.turtletech.us".into(),
            title: "Meerkat Docs".into(),
            dashboard_url: "https://antics.turtletech.us/d/tok123".into(),
            widget_url: "https://antics.turtletech.us/d/tok123/widget".into(),
            period: "30d".into(),
            start: "2026-11-13".into(),
            end: "2026-12-13".into(),
            embed: false,
            visitor_days: 420,
            pageviews: 1_337,
            top_pages: vec![AnticsBreakdownRow {
                label: "/".into(),
                visitors: 300,
                pageviews: 900,
            }],
            top_sources: vec![AnticsBreakdownRow {
                label: "github.com".into(),
                visitors: 95,
                pageviews: 180,
            }],
            top_countries: vec![],
        }),
        ecosystems: vec![],
        totals: SnapshotTotals {
            all_downloads: 12_345 + 8_500 + 940 + 215,
            crates_downloads: 12_345,
            pypi_downloads: 8_500,
            conda_forge_downloads: 0,
            npm_downloads: 0,
            cran_downloads: 0,
            github_release_downloads: 940,
            zenodo_downloads: 215,
            citations: 18,
        },
        history: vec![HistoryPoint {
            date: "2026-12-13".into(),
            all_downloads: 22_000,
            crates_downloads: 12_345,
            pypi_downloads: 8_500,
            conda_forge_downloads: 0,
            github_releases: 940,
            github_stars: 87,
            citations: 18,
            antics_visitor_days: 420,
            antics_pageviews: 1_337,
        }],
        codebase: Some(CodebaseMetrics {
            scanned_at: "2026-12-13T18:00:00Z".into(),
            total_files: 34,
            total_lines: 6_200,
            total_code: 4_850,
            total_comments: 650,
            total_blanks: 700,
            languages: vec![
                LanguageStat {
                    name: "Rust".into(),
                    files: 13,
                    code: 2_800,
                    comments: 210,
                    blanks: 320,
                    lines: 3_330,
                    inaccurate: false,
                },
                LanguageStat {
                    name: "Python".into(),
                    files: 12,
                    code: 1_450,
                    comments: 310,
                    blanks: 260,
                    lines: 2_020,
                    inaccurate: false,
                },
                LanguageStat {
                    name: "TypeScript".into(),
                    files: 9,
                    code: 600,
                    comments: 130,
                    blanks: 120,
                    lines: 850,
                    inaccurate: false,
                },
            ],
        }),
        git_health: Some(GitHealthMetrics {
            total_commits: 48,
            commits_90d: 48,
            commits_365d: 48,
            author_count: 2,
            first_commit_utc: "2026-04-01T12:00:00Z".into(),
            last_commit_utc: "2026-12-13T17:55:00Z".into(),
            tag_count: 3,
            latest_tag: "v0.3.0".into(),
            license: "MIT".into(),
            workflow_count: 3,
            has_ci: true,
        }),
    }
}

#[test]
fn capnp_snapshot_packed_and_unpacked_roundtrip() {
    let orig = sample_snapshot();
    let packed = encode_snapshot_packed(&orig).expect("encode packed");
    let unpacked = encode_snapshot_unpacked(&orig).expect("encode unpacked");
    let json_bytes = serde_json::to_vec(&orig).expect("encode json");

    println!(
        "Wire sizes: packed={} B, unpacked={} B, compact JSON={} B ({:.1}% of JSON)",
        packed.len(),
        unpacked.len(),
        json_bytes.len(),
        (packed.len() as f64 / json_bytes.len() as f64) * 100.0
    );

    assert!(packed.len() < unpacked.len(), "packed should be smaller than unpacked");
    assert!(
        packed.len() < json_bytes.len(),
        "packed Cap'n Proto ({}) should beat compact JSON ({})",
        packed.len(),
        json_bytes.len()
    );

    let decoded_packed = decode_snapshot_packed(&packed).expect("decode packed");
    let decoded_unpacked = decode_snapshot_unpacked(&unpacked).expect("decode unpacked");

    assert_eq!(orig, decoded_packed);
    assert_eq!(orig, decoded_unpacked);
}

#[test]
fn capnp_rollup_roundtrip() {
    let rollup = PortfolioRollup {
        schema_version: 2,
        updated_utc: "2026-12-13T18:00:00Z".into(),
        rollup: RollupMeta {
            title: "TurtleTech Portfolio".into(),
            scope: "turtletech".into(),
            description: "All public TurtleTech research tools".into(),
        },
        projects: vec![RollupProject {
            name: "Meerkat".into(),
            slug: "meerkat".into(),
            category: "tooling".into(),
            status: CollectorStatus::Ok,
            stats_json_url: "https://meerkat.turtletech.us/stats.json".into(),
            stats_capnp_url: "https://meerkat.turtletech.us/stats.capnp.bin".into(),
            docs_url: "https://meerkat.turtletech.us/".into(),
            repo_url: "https://github.com/TurtleTech-ehf/meerkat".into(),
            all_downloads: 22_000,
            stars: 87,
            citations: 18,
            antics_visitor_days: 420,
            antics_pageviews: 1_337,
            antics_dashboard_url: "https://antics.turtletech.us/d/tok123".into(),
            updated_utc: "2026-12-13T18:00:00Z".into(),
            total_code: 4_850,
            total_files: 34,
            primary_language: "Rust".into(),
        }],
        totals: RollupTotals {
            project_count: 1,
            ok_count: 1,
            all_downloads: 22_000,
            stars: 87,
            unique_doi_count: 1,
            citations: 18,
            antics_visitor_days: 420,
            antics_pageviews: 1_337,
            total_code: 4_850,
            total_files: 34,
        },
    };
    let packed = encode_rollup_packed(&rollup).expect("encode rollup");
    let decoded = decode_rollup_packed(&packed).expect("decode rollup");
    assert_eq!(rollup, decoded);
    let svg = render_rollup_svg(&decoded);
    assert!(svg.contains("<svg") && svg.contains("Meerkat"));
}

#[test]
fn end_to_end_fetch_writes_json_capnp_svg_and_docs() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/lib.rs"),
        "// sample rust file\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("meerkat.toml"),
        r#"
schema_version = 1

[project]
name = "DemoTool"
slug = "demotool"
repo = "example/demotool"
docs_url = "https://demotool.example.org/"

[registries]
crates = ["demotool"]

[output]
format = "org"
json = "stats.json"
capnp = "stats.capnp.bin"
svg = "adoption_summary.svg"
page = "adoption.org"

[codebase]
enabled = true
git_health = false
svg = "codebase_languages.svg"
"#,
    )
    .unwrap();

    let fetcher = MockFetcher::new()
        .with_json(
            "crates.io/api/v1/crates/demotool",
            json!({
                "crate": { "downloads": 5000, "recent_downloads": 800, "newest_version": "1.2.3" },
                "versions": [1, 2, 3]
            }),
        )
        .with_json(
            "api.github.com/repos/example/demotool/releases",
            json!([
                { "tag_name": "v1.2.3", "assets": [{ "download_count": 120 }] }
            ]),
        )
        .with_json(
            "api.github.com/repos/example/demotool",
            json!({
                "stargazers_count": 42,
                "forks_count": 7,
                "subscribers_count": 42,
                "open_issues_count": 2,
                "html_url": "https://github.com/example/demotool"
            }),
        );

    let cfg = load_project_config(&root.join("meerkat.toml")).unwrap();
    let snap = run_fetch(&cfg, &fetcher, Some("2026-12-13T18:00:00Z")).unwrap();

    assert_eq!(snap.totals.all_downloads, 5120);
    let cb = snap.codebase.as_ref().unwrap();
    let rust_stat = cb.languages.iter().find(|l| l.name == "Rust").unwrap();
    assert_eq!(rust_stat.code, 3);
    assert!(cb.total_code >= 3);
    assert!(root.join("stats.json").exists());
    assert!(root.join("stats.capnp.bin").exists());
    assert!(root.join("adoption_summary.svg").exists());
    assert!(root.join("codebase_languages.svg").exists());
    assert!(root.join("adoption.org").exists());

    let packed = fs::read(root.join("stats.capnp.bin")).unwrap();
    let decoded = decode_snapshot_packed(&packed).unwrap();
    assert_eq!(snap, decoded);

    let org = fs::read_to_string(root.join("adoption.org")).unwrap();
    assert!(org.contains(".. list-table:: Adoption Summary"));
    assert!(org.contains("Codebase Composition (tokei)"));
    assert!(org.contains("Rust"));

    let cb_svg = render_codebase_svg("DemoTool", snap.codebase.as_ref().unwrap());
    assert!(cb_svg.contains("Rust"));
    let proj_svg = render_project_svg(&snap);
    assert!(proj_svg.contains("5,120"));
    let page = render_project_page(&cfg, &snap);
    assert!(page.contains("DemoTool"));
}

#[test]
fn rollup_consumes_capnp_feeds_and_deduplicates_shared_dois() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let snap_a = sample_snapshot();
    let mut snap_b = sample_snapshot();
    snap_b.project.name = "SiblingTool".into();
    snap_b.project.slug = "sibling".into();
    snap_b.scholarly.works[0].openalex_citations = 25;
    snap_b.scholarly.works[0].citations = 25;
    snap_b.totals.citations = 25;

    let bytes_a = encode_snapshot_packed(&snap_a).unwrap();
    let bytes_b = encode_snapshot_packed(&snap_b).unwrap();

    fs::write(
        root.join("rollup.toml"),
        r#"
[rollup]
title = "Shared Paper Portfolio"
scope = "test-lab"

[output]
format = "myst"
json = "rollup.json"
capnp = "rollup.capnp.bin"
svg = "rollup.svg"
page = "rollup.md"

[[projects]]
name = "Meerkat"
slug = "meerkat"
stats_json_url = "https://example.org/a/stats.json"
stats_capnp_url = "https://example.org/a/stats.capnp.bin"

[[projects]]
name = "SiblingTool"
slug = "sibling"
stats_json_url = "https://example.org/b/stats.json"
stats_capnp_url = "https://example.org/b/stats.capnp.bin"
"#,
    )
    .unwrap();

    let fetcher = MockFetcher::new()
        .with_bytes("example.org/a/stats.capnp.bin", bytes_a)
        .with_bytes("example.org/b/stats.capnp.bin", bytes_b);

    let cfg = load_rollup_config(&root.join("rollup.toml")).unwrap();
    let rollup = run_rollup(&cfg, &fetcher, Some("2026-12-13T18:00:00Z"), None).unwrap();

    assert_eq!(rollup.totals.ok_count, 2);
    assert_eq!(rollup.totals.unique_doi_count, 1);
    assert_eq!(rollup.totals.citations, 25, "shared DOI must be deduplicated at max(18, 25)");
    assert_eq!(rollup.totals.all_downloads, 44_000);
    assert_eq!(rollup.totals.total_code, 9_700);
    assert!(root.join("rollup.capnp.bin").exists());
    assert!(root.join("rollup.md").exists());
}

#[test]
fn citation_codegen_and_capnp_manifest_roundtrip() {
    let dir = TempDir::new().unwrap();
    let cpath = dir.path().join("citations.toml");
    fs::write(
        &cpath,
        r#"
schema_version = 1

[meta]
software = "eOn"
slug = "eon"
env_disable = "EON_NO_CITE"
bibtex_filename = "eon_citations.bib"

[[entries]]
key = "eon_base"
label = "eOn"
doi = "10.1016/j.commatsci.2014.05.039"
citation = "Chill et al., Comput. Mater. Sci. 93 (2014)"
own = true
always = true
bibtex = """
@article{chill2014eon,
  author = {Chill, S. T.},
  year = {2014},
  doi = {10.1016/j.commatsci.2014.05.039}
}
"""

[[entries]]
key = "gpr_dimer"
label = "GPR-Dimer"
doi = "10.1021/acs.jctc.5c00866"
citation = "Goswami et al., JCTC (2025)"
own = true
trigger = "saddle_search = gprdimer"
bibtex = """
@article{goswami2025,
  author = {Goswami, R.},
  year = {2025},
  doi = {10.1021/acs.jctc.5c00866}
}
"""
"#,
    )
    .unwrap();

    let cfg = load_citations_config(&cpath).unwrap();
    let errs = check_citations(&cfg, false, &MockFetcher::new());
    assert!(errs.is_empty(), "unexpected errors: {errs:?}");

    let cpp = generate_cpp_header(&cfg, Some("eon::cite"));
    assert!(cpp.contains("namespace eon::cite") && cpp.contains("GprDimer"));
    let rs = generate_rust_module(&cfg).unwrap();
    assert!(rs.contains("AtomicU64") && rs.contains("pub fn please_cite"));
    let py = generate_python_module(&cfg);
    assert!(py.contains("please_cite = cite") && py.contains("enable_atexit_citations"));
    let org = render_citing_page(&cfg, "org");
    assert!(org.contains("#+TITLE: Citing eOn"));

    let packed = encode_citations_packed(&cfg).unwrap();
    let decoded = decode_citations_packed(&packed).unwrap();
    assert_eq!(cfg, decoded);
}

#[test]
fn self_repo_tokei_and_git_health_scan() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let exclude = meerkat::config::CodebaseConfig::default().exclude;
    let cb = scan_codebase(
        &repo_root,
        &[PathBuf::from(".")],
        &exclude,
        "2026-12-13T18:00:00Z",
    );
    assert!(cb.total_code > 1_000, "expected >1000 SLOC, got {}", cb.total_code);
    assert!(
        cb.languages.iter().any(|l| l.name == "Rust"),
        "expected Rust in language list: {:?}",
        cb.languages
    );
    let gh = collect_git_health(&repo_root).expect("git repo should report health");
    assert!(gh.total_commits >= 1);
    assert!(gh.workflow_count >= 1);
}
