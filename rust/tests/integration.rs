use meerkat::cite_codegen::{
    check_citations, generate_cpp_header, generate_python_module, generate_rust_module,
};
use meerkat::codebase::{collect_git_health, scan_codebase};
use meerkat::config::{
    load_citations_config, load_contributions_config, load_project_config, load_rollup_config,
};
use meerkat::contributions::run_contributions;
use meerkat::cv::{CvFormat, CvRenderOptions, render_cv};
use meerkat::fetch::run_fetch;
use meerkat::http::HttpFetcher;
use meerkat::model::{
    AnticsBreakdownRow, AnticsMetrics, CodebaseMetrics, CollectorStatus, ContributionsSnapshot,
    ContributionsTotals, ContributorProfile, GitHealthMetrics, GitHubMetrics, HistoryPoint,
    LanguageStat, PackageMetrics, PortfolioRollup, ProjectMeta, RollupMeta, RollupProject,
    RollupTotals, ScholarlyMetrics, ScholarlyWork, SnapshotTotals, StatsSnapshot,
    UpstreamContribution, UpstreamPackageReach, ZenodoRecord,
};
use meerkat::render::{render_citing_page, render_project_page};
use meerkat::rollup::run_rollup;
use meerkat::svg::{
    render_codebase_svg, render_contributions_svg, render_project_svg, render_rollup_svg,
};
use meerkat::wire::{
    decode_citations_packed, decode_contributions_packed, decode_rollup_packed,
    decode_snapshot_packed, decode_snapshot_unpacked, encode_citations_packed,
    encode_contributions_packed, encode_rollup_packed, encode_snapshot_packed,
    encode_snapshot_unpacked,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

type GraphqlHandler = Box<dyn Fn(&Value) -> Option<Value> + Sync>;

struct MockFetcher {
    json_routes: HashMap<String, Value>,
    byte_routes: HashMap<String, Vec<u8>>,
    graphql_handler: Option<GraphqlHandler>,
}

impl MockFetcher {
    fn new() -> Self {
        Self {
            json_routes: HashMap::new(),
            byte_routes: HashMap::new(),
            graphql_handler: None,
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
    #[allow(dead_code)]
    fn with_graphql<F>(mut self, f: F) -> Self
    where
        F: Fn(&Value) -> Option<Value> + Sync + 'static,
    {
        self.graphql_handler = Some(Box::new(f));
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
    fn post_json(&self, _url: &str, body: &Value, _auth_bearer: Option<&str>) -> Option<Value> {
        self.graphql_handler.as_ref().and_then(|f| f(body))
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
                ..Default::default()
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
            citing_fields: vec![],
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
            ..Default::default()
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
            ..Default::default()
        }),
        sustainability: None,
        fairness: None,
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

    assert!(
        packed.len() < unpacked.len(),
        "packed should be smaller than unpacked"
    );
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
            citations_by_doi: BTreeMap::from([("10.1021/acs.jctc.5c00866".into(), 18)]),
            antics_visitor_days: 420,
            antics_pageviews: 1_337,
            antics_dashboard_url: "https://antics.turtletech.us/d/tok123".into(),
            updated_utc: "2026-12-13T18:00:00Z".into(),
            total_code: 4_850,
            total_files: 34,
            primary_language: "Rust".into(),
            ..Default::default()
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
            ..Default::default()
        },
        ..Default::default()
    };
    let packed = encode_rollup_packed(&rollup).expect("encode rollup");
    let decoded = decode_rollup_packed(&packed).expect("decode rollup");
    assert_eq!(rollup, decoded);
    let svg = render_rollup_svg(&decoded);
    assert!(svg.contains("<svg") && svg.contains("Meerkat"));
}

#[test]
fn rollup_omitted_contribution_totals_stay_absent() {
    let rollup = PortfolioRollup {
        contributions: vec![UpstreamContribution {
            name: "one".into(),
            slug: "one".into(),
            ..Default::default()
        }],
        contributions_totals: None,
        ..Default::default()
    };
    let decoded = decode_rollup_packed(&encode_rollup_packed(&rollup).unwrap()).unwrap();
    assert_eq!(decoded, rollup);
}

#[test]
fn rollup_zero_project_contribution_totals_roundtrip() {
    let rollup = PortfolioRollup {
        contributions_totals: Some(ContributionsTotals {
            project_count: 0,
            merged_prs: 7,
            commits: 3,
            ..Default::default()
        }),
        ..Default::default()
    };
    let decoded = decode_rollup_packed(&encode_rollup_packed(&rollup).unwrap()).unwrap();
    assert_eq!(decoded, rollup);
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
    assert_eq!(
        rollup.totals.citations, 25,
        "shared DOI must be deduplicated at max(18, 25)"
    );
    assert_eq!(rollup.totals.all_downloads, 44_000);
    assert_eq!(rollup.totals.total_code, 9_700);
    assert!(root.join("rollup.capnp.bin").exists());
    assert!(root.join("rollup.md").exists());
}

#[test]
fn rollup_keeps_the_last_report_of_a_project_that_does_not_answer() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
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

[[projects]]
name = "Silent"
slug = "silent"
stats_json_url = "https://example.org/c/stats.json"
docs_url = "https://example.org/c/"
"#,
    )
    .unwrap();
    let cfg = load_rollup_config(&root.join("rollup.toml")).unwrap();
    let report = |citations: u64| {
        let mut snap = sample_snapshot();
        snap.scholarly.works[0].citations = citations;
        snap
    };
    let meerkat = |citations: u64| {
        MockFetcher::new().with_bytes(
            "example.org/a/stats.capnp.bin",
            encode_snapshot_packed(&report(citations)).unwrap(),
        )
    };
    let run =
        |fetcher: &MockFetcher, now: &str| run_rollup(&cfg, fetcher, Some(now), None).unwrap();
    let statuses = |rollup: &PortfolioRollup| -> Vec<&'static str> {
        let rows = rollup.projects.iter();
        rows.map(|row| row.status.as_str()).collect()
    };
    let kept = |row: &RollupProject| RollupProject {
        status: CollectorStatus::Cached,
        ..row.clone()
    };

    let both = meerkat(20).with_json(
        "example.org/b/stats.json",
        serde_json::to_value(report(25)).unwrap(),
    );
    let first = run(&both, "2026-12-14T06:00:00Z");
    let first_capnp = fs::read(root.join("rollup.capnp.bin")).unwrap();
    assert_eq!(statuses(&first), ["ok", "ok", "error"]);
    assert_eq!((first.totals.ok_count, first.totals.citations), (2, 25));

    // The sibling publishes an empty document: its figures stay and a shared DOI counts once
    let one = meerkat(30).with_json("example.org/b/stats.json", json!({}));
    let second = run(&one, "2026-12-21T06:00:00Z");
    assert_eq!(statuses(&second), ["ok", "cached", "error"]);
    assert_eq!(second.projects[1], kept(&first.projects[1]));
    assert_eq!((second.totals.ok_count, second.totals.citations), (1, 30));
    assert_eq!(second.totals.unique_doi_count, 1);
    assert_eq!(second.totals.all_downloads, 44_000);
    let packed = fs::read(root.join("rollup.capnp.bin")).unwrap();
    assert_eq!(decode_rollup_packed(&packed).unwrap(), second);

    let page = fs::read_to_string(root.join("rollup.md")).unwrap();
    assert!(
        page.contains(
            "1 of 3 projects reporting on 2026-12-21 UTC, 1 more from an earlier report."
        )
    );
    assert!(page.contains("Figures kept from the report of 2026-12-13 UTC."));
    let (_, unavailable) = page.split_once("Report unavailable").unwrap();
    assert!(unavailable.contains("Silent") && !unavailable.contains("SiblingTool"));
    let chart = fs::read_to_string(root.join("rollup.svg")).unwrap();
    assert!(chart.contains("1 of 3 projects reporting, 1 more from an earlier report"));

    // Nobody answers, and an older Cap'n Proto copy does not bring its figures back
    fs::write(root.join("rollup.capnp.bin"), first_capnp).unwrap();
    let third = run(&MockFetcher::new(), "2026-12-28T06:00:00Z");
    assert_eq!(statuses(&third), ["cached", "cached", "error"]);
    assert_eq!(third.projects[0], kept(&second.projects[0]));
    assert_eq!(third.projects[1], second.projects[1]);
    assert_eq!((third.totals.ok_count, third.totals.citations), (0, 30));
}

#[test]
fn rollup_continues_contributions_from_the_newest_copy() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("rollup.toml"),
        r#"
[rollup]
title = "Portfolio"

[contributor]
handle = "octocat"

[output]
format = "json"
json = "rollup.json"
capnp = "rollup.capnp.bin"

[[projects]]
name = "Meerkat"
slug = "meerkat"
stats_json_url = "https://example.org/a/stats.json"

[[contributions]]
name = "Widgets"
repo = "acme/widgets"
"#,
    )
    .unwrap();
    let cfg = load_rollup_config(&root.join("rollup.toml")).unwrap();
    let published = |updated_utc: &str, merged_prs: u64| PortfolioRollup {
        updated_utc: updated_utc.into(),
        contributions: vec![UpstreamContribution {
            slug: "widgets".into(),
            repo: "acme/widgets".into(),
            merged_prs,
            ..Default::default()
        }],
        ..Default::default()
    };
    let newer = published("2026-12-14T06:00:00Z", 9);
    let older = published("2026-12-07T06:00:00Z", 4);
    for (json, capnp) in [(&newer, &older), (&older, &newer)] {
        fs::write(root.join("rollup.json"), serde_json::to_vec(json).unwrap()).unwrap();
        fs::write(
            root.join("rollup.capnp.bin"),
            encode_rollup_packed(capnp).unwrap(),
        )
        .unwrap();
        let offline = MockFetcher::new();
        let rollup = run_rollup(&cfg, &offline, Some("2026-12-21T06:00:00Z"), None).unwrap();
        assert_eq!(rollup.contributions.len(), 1);
        let row = &rollup.contributions[0];
        assert_eq!((row.status, row.merged_prs), (CollectorStatus::Cached, 9));
    }
}

#[test]
fn rollup_takes_only_reports_with_figures() {
    let dir = TempDir::new().unwrap();
    let replies = [
        ("empty", json!({})),
        ("refused", json!({ "error": "not found" })),
        ("garbled", json!({ "totals": { "all_downloads": "many" } })),
        ("zero", json!({ "totals": { "all_downloads": 0 } })),
    ];
    let mut manifest = String::from(
        "[rollup]\ntitle = \"Portfolio\"\n[output]\nformat = \"json\"\njson = \"rollup.json\"\ncapnp = false\n",
    );
    let mut fetcher = MockFetcher::new().with_bytes(
        "example.org/blank.capnp.bin",
        encode_snapshot_packed(&StatsSnapshot::default()).unwrap(),
    );
    for (name, reply) in replies {
        manifest.push_str(&format!(
            "[[projects]]\nname = \"{name}\"\nstats_json_url = \"https://example.org/{name}.json\"\n"
        ));
        fetcher = fetcher.with_json(&format!("example.org/{name}.json"), reply);
    }
    manifest.push_str(
        "[[projects]]\nname = \"blank\"\nstats_json_url = \"https://example.org/blank.json\"\nstats_capnp_url = \"https://example.org/blank.capnp.bin\"\n",
    );
    let path = dir.path().join("rollup.toml");
    fs::write(&path, manifest).unwrap();

    let cfg = load_rollup_config(&path).unwrap();
    let rollup = run_rollup(&cfg, &fetcher, Some("2026-12-21T06:00:00Z"), None).unwrap();
    let reported: Vec<&str> = rollup
        .projects
        .iter()
        .filter(|row| row.status == CollectorStatus::Ok)
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(reported, ["zero"]);
    assert_eq!(rollup.totals.ok_count, 1);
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

    let cpp = generate_cpp_header(&cfg, Some("eon::cite")).unwrap();
    assert!(cpp.contains("namespace eon::cite") && cpp.contains("GprDimer"));
    let rs = generate_rust_module(&cfg).unwrap();
    assert!(rs.contains("AtomicU64") && rs.contains("pub fn please_cite"));
    let py = generate_python_module(&cfg).unwrap();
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
    assert!(
        cb.total_code > 1_000,
        "expected >1000 SLOC, got {}",
        cb.total_code
    );
    assert!(
        cb.languages.iter().any(|l| l.name == "Rust"),
        "expected Rust in language list: {:?}",
        cb.languages
    );
    let gh = collect_git_health(&repo_root).expect("git repo should report health");
    assert!(gh.total_commits >= 1);
    assert!(gh.workflow_count >= 1);
}

#[test]
fn capnp_contributions_snapshot_roundtrip() {
    let snap = ContributionsSnapshot {
        schema_version: 2,
        updated_utc: "2026-12-14T03:00:00Z".into(),
        title: "Contributions to Other Projects".into(),
        description: "Verified upstream open-source work".into(),
        contributor: ContributorProfile {
            handle: "HaoZeke".into(),
            name: "Rohit Goswami".into(),
            orcid: "0000-0002-2393-8056".into(),
            url: "https://rgoswami.me".into(),
            summary: String::new(),
        },
        contributions: vec![
            UpstreamContribution {
                name: "NumPy".into(),
                slug: "numpy".into(),
                repo: "numpy/numpy".into(),
                forge: "github".into(),
                repo_url: "https://github.com/numpy/numpy".into(),
                role: "maintainer".into(),
                area: "f2py".into(),
                note: "Fortran-to-Python interface generator & Meson build integration".into(),
                since: "2021".into(),
                highlights: vec!["Maintained f2py across NumPy 2.0 transition".into()],
                merged_prs: 88,
                reviewed_prs: 86,
                commits: 92,
                contributor_rank: 0,
                total_contributors: 100,
                stars: 33_648,
                forks: 11_200,
                primary_language: "Python".into(),
                ecosystem_downloads: 0,
                packages: vec![],
                merged_prs_url: "https://github.com/numpy/numpy/pulls?q=is%3Apr+is%3Amerged+author%3AHaoZeke".into(),
                reviewed_prs_url: "https://github.com/numpy/numpy/pulls?q=is%3Apr+reviewed-by%3AHaoZeke+-author%3AHaoZeke".into(),
                latest_merged_utc: "2026-12-01T12:00:00Z".into(),
                status: CollectorStatus::Ok,
                fetched_at: "2026-12-14T03:00:00Z".into(),
            },
            UpstreamContribution {
                name: "dlpk".into(),
                slug: "dlpk".into(),
                repo: "metatensor/dlpk".into(),
                forge: "github".into(),
                repo_url: "https://github.com/metatensor/dlpk".into(),
                role: "contributor".into(),
                area: "Rust crate".into(),
                note: "DLPack tensor exchange in Rust".into(),
                since: "2024".into(),
                highlights: vec![],
                merged_prs: 10,
                reviewed_prs: 9,
                commits: 18,
                contributor_rank: 2,
                total_contributors: 4,
                stars: 2,
                forks: 1,
                primary_language: "Rust".into(),
                ecosystem_downloads: 607_151,
                packages: vec![UpstreamPackageReach {
                    registry: "crates.io".into(),
                    name: "dlpk".into(),
                    url: "https://crates.io/crates/dlpk".into(),
                    latest_version: "0.1.3".into(),
                    downloads: 607_151,
                    dependent_packages: 12,
                    status: CollectorStatus::Ok,
                }],
                merged_prs_url: "https://github.com/metatensor/dlpk/pulls?q=is%3Apr+is%3Amerged+author%3AHaoZeke".into(),
                reviewed_prs_url: "https://github.com/metatensor/dlpk/pulls?q=is%3Apr+reviewed-by%3AHaoZeke+-author%3AHaoZeke".into(),
                latest_merged_utc: "2026-11-15T10:00:00Z".into(),
                status: CollectorStatus::Ok,
                fetched_at: "2026-12-14T03:00:00Z".into(),
            },
        ],
        totals: ContributionsTotals {
            project_count: 2,
            ok_count: 2,
            merged_prs: 98,
            reviewed_prs: 95,
            commits: 110,
            upstream_stars: 33_650,
            upstream_ecosystem_downloads: 607_151,
            maintainer_count: 1,
        },
    };

    let packed = encode_contributions_packed(&snap).expect("encode contributions");
    let json_bytes = serde_json::to_vec(&snap).expect("encode json");
    assert!(
        packed.len() < json_bytes.len(),
        "packed Cap'n Proto ({}) should be smaller than compact JSON ({})",
        packed.len(),
        json_bytes.len()
    );
    let decoded = decode_contributions_packed(&packed).expect("decode contributions");
    assert_eq!(snap, decoded);
    let svg = render_contributions_svg(&decoded);
    assert!(svg.contains("<svg") && svg.contains("NumPy") && svg.contains("607,151 dl"));
}

#[test]
fn end_to_end_contributions_fetch_cached_fallback_and_cv_formats() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    fs::write(
        root.join("contributions.toml"),
        r#"
schema_version = 1

[meta]
title = "Contributions to Other Projects"
description = "Verified upstream pull requests and peer reviews."

[contributor]
handle = "HaoZeke"
name = "Rohit Goswami"
orcid = "0000-0002-2393-8056"
url = "https://rgoswami.me"
auto_discover = true
min_merged_prs = 1
exclude_owners = ["HaoZeke"]

[output]
format = "hugo"
json = "contributions.json"
capnp = "contributions.capnp.bin"
svg = "contributions.svg"
page = "contributions.md"

[cv]
latex = "cv/contributions.tex"
typst = "cv/contributions.typ"
org = "cv/contributions.org"
markdown = "cv/contributions.md"
json_resume = "cv/resume_projects.json"
html = "cv/contributions.html"
prose = "cv/contributions.txt"

[[contributions]]
name = "NumPy"
repo = "numpy/numpy"
role = "maintainer"
area = "f2py"
note = "Fortran-to-Python interface generator"
highlights = ["Led f2py Meson build migration"]

[[contributions]]
name = "Airspeed Velocity"
repo = "airspeed-velocity/asv"
role = "co-maintainer"

[[contributions]]
name = "metatensor"
repo = "metatensor/metatensor"
role = "contributor"

[[contributions]]
name = "metatomic"
repo = "metatensor/metatomic"
role = "contributor"

[[contributions]]
name = "dlpk"
repo = "metatensor/dlpk"
role = "contributor"
crates = ["dlpk"]
"#,
    )
    .unwrap();

    let fetcher = MockFetcher::new()
        // Auto-discovery finds QMCPACK/qmcpack plus an already-curated repo and an excluded own repo
        .with_json(
            "q=is:pr+is:merged+author:HaoZeke+-user:HaoZeke",
            json!({
                "total_count": 3,
                "items": [
                    { "repository_url": "https://api.github.com/repos/QMCPACK/qmcpack" },
                    { "repository_url": "https://api.github.com/repos/numpy/numpy" },
                    { "repository_url": "https://api.github.com/repos/HaoZeke/ignored-repo" }
                ]
            }),
        )
        // NumPy
        .with_json("api.github.com/repos/numpy/numpy", json!({ "stargazers_count": 33648, "forks_count": 11000, "language": "Python", "html_url": "https://github.com/numpy/numpy" }))
        .with_json("repo:numpy/numpy+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 88, "items": [{ "closed_at": "2026-12-01T00:00:00Z" }] }))
        .with_json("repo:numpy/numpy+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 86 }))
        .with_json("api.github.com/repos/numpy/numpy/contributors", json!([{ "login": "charris", "contributions": 5000 }]))
        // Airspeed Velocity
        .with_json("api.github.com/repos/airspeed-velocity/asv", json!({ "stargazers_count": 1022, "forks_count": 260, "language": "Python" }))
        .with_json("repo:airspeed-velocity/asv+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 85 }))
        .with_json("repo:airspeed-velocity/asv+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 43 }))
        .with_json("api.github.com/repos/airspeed-velocity/asv/contributors", json!([{ "login": "mdboom", "contributions": 600 }, { "login": "HaoZeke", "contributions": 210 }]))
        // metatensor
        .with_json("api.github.com/repos/metatensor/metatensor", json!({ "stargazers_count": 110, "forks_count": 30, "language": "Rust" }))
        .with_json("repo:metatensor/metatensor+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 39 }))
        .with_json("repo:metatensor/metatensor+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 56 }))
        .with_json("api.github.com/repos/metatensor/metatensor/contributors", json!([{ "login": "Luthaf", "contributions": 900 }, { "login": "HaoZeke", "contributions": 64 }]))
        // metatomic
        .with_json("api.github.com/repos/metatensor/metatomic", json!({ "stargazers_count": 54, "forks_count": 12, "language": "Rust" }))
        .with_json("repo:metatensor/metatomic+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 11 }))
        .with_json("repo:metatensor/metatomic+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 29 }))
        .with_json("api.github.com/repos/metatensor/metatomic/contributors", json!([{ "login": "Luthaf", "contributions": 300 }]))
        // dlpk + crates.io
        .with_json("api.github.com/repos/metatensor/dlpk", json!({ "stargazers_count": 2, "forks_count": 1, "language": "Rust" }))
        .with_json("repo:metatensor/dlpk+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 10 }))
        .with_json("repo:metatensor/dlpk+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 9 }))
        .with_json("api.github.com/repos/metatensor/dlpk/contributors", json!([{ "login": "Luthaf", "contributions": 45 }, { "login": "HaoZeke", "contributions": 18 }]))
        .with_json("crates.io/api/v1/crates/dlpk", json!({ "crate": { "downloads": 607151, "recent_downloads": 85000, "newest_version": "0.1.3" }, "versions": [1, 2, 3] }))
        // Auto-discovered QMCPACK
        .with_json("api.github.com/repos/QMCPACK/qmcpack", json!({ "stargazers_count": 620, "forks_count": 270, "language": "C++" }))
        .with_json("repo:QMCPACK/qmcpack+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 3 }))
        .with_json("repo:QMCPACK/qmcpack+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 0 }))
        .with_json("api.github.com/repos/QMCPACK/qmcpack/contributors", json!([{ "login": "ye-luo", "contributions": 1200 }]));

    let cfg = load_contributions_config(&root.join("contributions.toml")).unwrap();
    let snap = run_contributions(&cfg, &fetcher, Some("2026-12-14T03:00:00Z")).unwrap();

    assert_eq!(snap.contributions.len(), 6);
    assert_eq!(snap.contributions[0].name, "NumPy");
    assert_eq!(snap.contributions[0].merged_prs, 88);
    assert_eq!(snap.contributions[0].reviewed_prs, 86);
    assert_eq!(snap.contributions[1].name, "Airspeed Velocity");
    assert_eq!(snap.contributions[2].name, "metatensor");
    assert_eq!(snap.contributions[3].name, "metatomic");
    assert_eq!(snap.contributions[4].name, "dlpk");
    assert_eq!(snap.contributions[4].contributor_rank, 2);
    assert_eq!(snap.contributions[4].ecosystem_downloads, 607_151);
    assert_eq!(snap.contributions[5].repo, "QMCPACK/qmcpack");

    assert_eq!(snap.totals.merged_prs, 88 + 85 + 39 + 11 + 10 + 3);
    assert_eq!(snap.totals.reviewed_prs, 86 + 43 + 56 + 29 + 9);
    assert_eq!(snap.totals.maintainer_count, 2);
    assert_eq!(snap.totals.upstream_ecosystem_downloads, 607_151);

    // Verify all artifacts exist and contain expected verified provenance & honest framing
    let latex = fs::read_to_string(root.join("cv/contributions.tex")).unwrap();
    assert!(latex.contains(r"\newcommand{\meerkatContribTable}"));
    assert!(latex.contains("88") && latex.contains("607,151") && latex.contains("#2 committer"));

    let typst = fs::read_to_string(root.join("cv/contributions.typ")).unwrap();
    assert!(typst.contains("#let contributions-table()") && typst.contains("merged_prs: 88"));

    let org = fs::read_to_string(root.join("cv/contributions.org")).unwrap();
    assert!(
        org.contains("* Contributions to Other Projects")
            && org.contains("reviewed-by:HaoZeke -author:HaoZeke")
    );

    let md = fs::read_to_string(root.join("cv/contributions.md")).unwrap();
    assert!(
        md.contains("https://github.com/numpy/numpy/pulls?q=is%3Apr+is%3Amerged+author%3AHaoZeke")
    );

    let json_resume: Value =
        serde_json::from_str(&fs::read_to_string(root.join("cv/resume_projects.json")).unwrap())
            .unwrap();
    assert_eq!(json_resume["projects"].as_array().unwrap().len(), 6);
    assert_eq!(
        json_resume["meta"]["meerkat"]["orcid"],
        "0000-0002-2393-8056"
    );

    let html = fs::read_to_string(root.join("cv/contributions.html")).unwrap();
    assert!(html.contains("meerkat-contributions") && html.contains("#2 committer"));

    let prose = fs::read_to_string(root.join("cv/contributions.txt")).unwrap();
    assert!(
        prose.contains("NumPy's f2py")
            && prose.contains("88 merged PRs")
            && prose.contains("Airspeed Velocity")
    );
    assert!(
        !prose.to_lowercase().contains("million users"),
        "must never equate downloads with users"
    );

    let svg = fs::read_to_string(root.join("contributions.svg")).unwrap();
    assert!(svg.contains("<svg") && svg.contains("NumPy") && svg.contains("607,151 dl"));

    // Verify Cap'n Proto roundtrip from written file
    let packed = fs::read(root.join("contributions.capnp.bin")).unwrap();
    let decoded = decode_contributions_packed(&packed).unwrap();
    assert_eq!(snap, decoded);

    // Verify graceful cached fallback when GitHub API is offline / rate-limited
    let empty_fetcher = MockFetcher::new();
    let cached_snap =
        run_contributions(&cfg, &empty_fetcher, Some("2026-12-15T03:00:00Z")).unwrap();
    let numpy_cached = cached_snap
        .contributions
        .iter()
        .find(|c| c.name == "NumPy")
        .unwrap();
    assert_eq!(numpy_cached.merged_prs, 88);
    assert_eq!(numpy_cached.reviewed_prs, 86);
    assert_eq!(numpy_cached.status, CollectorStatus::Cached);

    // Verify max_items & min_merged_prs CV filtering
    let compact = render_cv(
        &snap,
        CvFormat::Prose,
        &CvRenderOptions {
            max_items: Some(2),
            min_merged_prs: 50,
            include_header: true,
        },
    );
    assert!(compact.contains("NumPy") && compact.contains("Airspeed Velocity"));
    assert!(!compact.contains("dlpk"));
}

#[test]
fn rollup_embeds_upstream_contributions_without_polluting_owned_totals() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let snap_owned = sample_snapshot();
    let bytes_owned = encode_snapshot_packed(&snap_owned).unwrap();

    fs::write(
        root.join("rollup.toml"),
        r#"
[rollup]
title = "Research Software Portfolio"
scope = "personal"

[output]
format = "hugo"
json = "rollup.json"
capnp = "rollup.capnp.bin"
svg = "rollup.svg"
contributions_svg = "contributions.svg"
page = "stats.md"

[contributor]
handle = "HaoZeke"
name = "Rohit Goswami"

[cv]
latex = "cv_contributions.tex"

[[projects]]
name = "Meerkat"
slug = "meerkat"
stats_json_url = "https://example.org/meerkat/stats.json"
stats_capnp_url = "https://example.org/meerkat/stats.capnp.bin"

[[contributions]]
name = "dlpk"
repo = "metatensor/dlpk"
role = "contributor"
crates = ["dlpk"]
"#,
    )
    .unwrap();

    let fetcher = MockFetcher::new()
        .with_bytes("example.org/meerkat/stats.capnp.bin", bytes_owned)
        .with_json("api.github.com/repos/metatensor/dlpk", json!({ "stargazers_count": 2, "forks_count": 1, "language": "Rust" }))
        .with_json("repo:metatensor/dlpk+is:pr+is:merged+author:HaoZeke", json!({ "total_count": 10 }))
        .with_json("repo:metatensor/dlpk+is:pr+reviewed-by:HaoZeke+-author:HaoZeke", json!({ "total_count": 9 }))
        .with_json("api.github.com/repos/metatensor/dlpk/contributors", json!([{ "login": "Luthaf", "contributions": 45 }, { "login": "HaoZeke", "contributions": 18 }]))
        .with_json("crates.io/api/v1/crates/dlpk", json!({ "crate": { "downloads": 607151, "recent_downloads": 85000, "newest_version": "0.1.3" }, "versions": [1, 2, 3] }));

    let cfg = load_rollup_config(&root.join("rollup.toml")).unwrap();
    let rollup = run_rollup(&cfg, &fetcher, Some("2026-12-14T03:00:00Z"), None).unwrap();

    // Owned totals MUST NOT include dlpk's 607,151 crates.io downloads or upstream stars
    assert_eq!(rollup.totals.all_downloads, 22_000);
    assert_eq!(rollup.totals.stars, 87);

    // Upstream contributions live separately with full provenance
    let ct = rollup.contributions_totals.as_ref().unwrap();
    assert_eq!(ct.project_count, 1);
    assert_eq!(ct.merged_prs, 10);
    assert_eq!(ct.reviewed_prs, 9);
    assert_eq!(ct.upstream_ecosystem_downloads, 607_151);

    let packed = fs::read(root.join("rollup.capnp.bin")).unwrap();
    let decoded = decode_rollup_packed(&packed).unwrap();
    assert_eq!(rollup, decoded);

    let page = fs::read_to_string(root.join("stats.md")).unwrap();
    assert!(page.contains("## Projects by downloads"));
    assert!(page.contains("## Contributions to Other Projects"));
    assert!(page.contains("607,151 crates.io downloads"));
    assert!(root.join("contributions.svg").exists());
    assert!(root.join("cv_contributions.tex").exists());
}

#[test]
fn v040_downstream_datacite_field_radar_chaoss_fair_sbom_and_standards_roundtrip() {
    use meerkat::model::{CitationEntry, CitationManifest};
    use meerkat::standards::{
        SbomInput, export_citation_cff, export_codemeta_json, export_cyclonedx_sbom,
        export_rocrate_jsonld, format_biblatex_software, sha256_hex,
    };
    use meerkat::sustainability::{compute_bus_factor_from_counts, evaluate_fair4rs};
    use meerkat::svg::render_field_radar_svg;

    // SHA-256 NIST test vector ("abc")
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // T3: Bus factor algorithm verification
    assert_eq!(compute_bus_factor_from_counts(&[100]), 1);
    assert_eq!(compute_bus_factor_from_counts(&[50, 30, 20]), 1);
    assert_eq!(compute_bus_factor_from_counts(&[40, 35, 25]), 2);
    assert_eq!(compute_bus_factor_from_counts(&[20, 20, 20, 20, 20]), 3);

    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("LICENSE"),
        "MIT License\nPermission is hereby granted",
    )
    .unwrap();
    fs::write(root.join("README.md"), "# DemoRSE\n").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"demorse\"\nversion = \"0.4.0\"\n",
    )
    .unwrap();
    fs::write(
        root.join("CITATION.cff"),
        "cff-version: 1.2.0\ntitle: Demo\n",
    )
    .unwrap();
    fs::write(root.join("codemeta.json"), "{}\n").unwrap();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    fs::write(root.join(".github/workflows/ci.yml"), "name: CI\n").unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn demo() -> u32 { 42 }\n").unwrap();
    fs::write(
        root.join("meerkat.toml"),
        r#"[project]
name = "DemoRSE"
slug = "demorse"
repo = "org/demorse"
docs_url = "https://demorse.example.org"

[registries]
crates = ["demorse"]
pypi = ["demorse"]

[[scholarly.dois]]
doi = "10.5281/zenodo.1234567"
label = "DemoRSE Software Archive"
kind = "software"
own = true

[output]
json = "out/stats.json"
capnp = "out/stats.capnp.bin"
svg = "out/stats.svg"
page = "out/stats.md"
format = "myst"
"#,
    )
    .unwrap();

    let fetcher = MockFetcher::new()
        .with_json(
            "crates.io/api/v1/crates/demorse",
            json!({
                "crate": { "downloads": 12000, "recent_downloads": 1400, "max_stable_version": "0.4.0" },
                "versions": [1, 2, 3, 4]
            }),
        )
        .with_json(
            "packages.ecosyste.ms/api/v1/registries/crates.io/packages/demorse",
            json!({ "dependent_packages_count": 37, "dependent_repos_count": 142 }),
        )
        .with_json(
            "api.deps.dev/v3alpha/systems/CARGO/packages/demorse/versions/0.4.0:dependents",
            json!({ "directDependentCount": 19, "dependentCount": 41 }),
        )
        .with_json(
            "pypi.org/pypi/demorse/json",
            json!({ "info": { "version": "0.4.0" }, "releases": { "0.4.0": [] } }),
        )
        .with_json(
            "pypistats.org/api/packages/demorse/recent",
            json!({ "data": { "last_day": 10, "last_week": 70, "last_month": 300 } }),
        )
        .with_json(
            "pypistats.org/api/packages/demorse/overall",
            json!({ "data": [{ "category": "without_mirrors", "downloads": 5000 }] }),
        )
        .with_json(
            "packages.ecosyste.ms/api/v1/registries/pypi.org/packages/demorse",
            json!({ "dependent_packages_count": 12, "dependent_repos_count": 64 }),
        )
        .with_json(
            "api.github.com/repos/org/demorse",
            json!({ "stargazers_count": 88, "forks_count": 14, "open_issues_count": 3, "html_url": "https://github.com/org/demorse" }),
        )
        .with_json(
            "api.github.com/repos/org/demorse/releases",
            json!([{ "tag_name": "v0.4.0", "assets": [{ "download_count": 90 }] }]),
        )
        .with_json(
            "api.crossref.org/works/10.5281/zenodo.1234567",
            json!({ "message": { "is-referenced-by-count": 11 } }),
        )
        .with_json(
            "api.openalex.org/works/https://doi.org/10.5281/zenodo.1234567",
            json!({ "id": "https://openalex.org/W999999", "cited_by_count": 14 }),
        )
        .with_json(
            "api.openalex.org/works?filter=cites:W999999",
            json!({
                "group_by": [
                    { "key_display_name": "Physics and Astronomy", "count": 9 },
                    { "key_display_name": "Chemistry", "count": 6 },
                    { "key_display_name": "Computer Science", "count": 5 },
                    { "key_display_name": "Materials Science", "count": 4 }
                ]
            }),
        )
        .with_json(
            "api.datacite.org/dois/10.5281/zenodo.1234567",
            json!({ "data": { "attributes": { "citationCount": 18 } } }),
        )
        .with_json(
            "archive.softwareheritage.org/api/1/origin/https://github.com/org/demorse/visit/latest/",
            json!({ "snapshot": "0123456789abcdef0123456789abcdef01234567" }),
        )
        .with_json(
            "api.securityscorecards.dev/projects/github.com/org/demorse",
            json!({ "score": 8.4, "date": "2026-12-10" }),
        );

    let cfg = load_project_config(&root.join("meerkat.toml")).unwrap();
    let snap = run_fetch(&cfg, &fetcher, Some("2026-12-14T03:00:00Z")).unwrap();

    // T1: ecosyste.ms + deps.dev downstream dependents
    let cr = &snap.crates["demorse"];
    assert_eq!(cr.dependent_packages, 41);
    assert_eq!(cr.dependent_repos, 142);
    assert_eq!(cr.direct_dependents, 19);
    assert_eq!(snap.totals.dependent_packages, 53);
    assert_eq!(snap.totals.dependent_repos, 206);

    // T5: DataCite citation max + OpenAlex citing fields + field radar SVG
    assert_eq!(snap.scholarly.works[0].datacite_citations, 18);
    assert_eq!(snap.scholarly.works[0].citations, 18);
    assert_eq!(snap.scholarly.citing_fields.len(), 4);
    assert_eq!(
        snap.scholarly.citing_fields[0].field,
        "Physics and Astronomy"
    );
    let radar = render_field_radar_svg("DemoRSE", &snap.scholarly.citing_fields);
    assert!(radar.contains("<polygon") && radar.contains("Physics and Astronomy"));
    assert!(root.join("out/stats_fields.svg").exists());

    // T3: CHAOSS + OpenSSF Scorecard
    let sust = snap.sustainability.as_ref().unwrap();
    assert!((sust.openssf_score - 8.4).abs() < 1e-6);
    assert_eq!(sust.openssf_date, "2026-12-10");

    // T4: FAIR4RS automated checks
    let fair = snap.fairness.as_ref().unwrap();
    assert_eq!(fair.total_count, 8);
    assert!(fair.passed_count >= 5);
    let standalone_fair = evaluate_fair4rs(root, Some(&cfg), None, "2026-12-14T03:00:00Z");
    assert_eq!(standalone_fair.total_count, 8);

    // Wire roundtrip for ALL new v0.4.0 fields (packed Cap'n Proto)
    let packed = fs::read(root.join("out/stats.capnp.bin")).unwrap();
    let decoded = decode_snapshot_packed(&packed).unwrap();
    assert_eq!(decoded.totals.dependent_packages, 53);
    assert_eq!(decoded.totals.dependent_repos, 206);
    assert_eq!(decoded.scholarly.works[0].datacite_citations, 18);
    assert_eq!(decoded.scholarly.citing_fields.len(), 4);
    assert!((decoded.sustainability.as_ref().unwrap().openssf_score - 8.4).abs() < 1e-6);
    assert_eq!(decoded.fairness.as_ref().unwrap().total_count, 8);

    // T2 + T6: Standards exports (CITATION.cff, codemeta.json, BibLaTeX @software, RO-Crate 1.1, CycloneDX 1.6 SBOM)
    let cite_manifest = CitationManifest {
        schema_version: 1,
        software: "DemoRSE".into(),
        slug: "demorse".into(),
        env_disable: "DEMORSE_NO_CITE".into(),
        bibtex_filename: "demorse.bib".into(),
        banner_header: "Please cite DemoRSE".into(),
        entries: vec![CitationEntry {
            key: "demorse2026".into(),
            label: "DemoRSE".into(),
            doi: "10.5281/zenodo.1234567".into(),
            citation: "Goswami, R. (2026). DemoRSE.".into(),
            bibtex: "@software{demorse2026, author={Goswami, Rohit}, title={DemoRSE}, year={2026}, doi={10.5281/zenodo.1234567}}".into(),
            own: true,
            always: true,
            trigger: String::new(),
        }],
    };
    let gh_swh = GitHealthMetrics {
        license: "MIT".into(),
        swhid: "swh:1:snp:0123456789abcdef0123456789abcdef01234567".into(),
        ..Default::default()
    };
    let archived = evaluate_fair4rs(root, None, Some(&gh_swh), "2026-12-14T03:00:00Z");
    assert!(archived.checks[0].passed);
    assert_eq!(
        archived.checks[0].detail,
        "Software Heritage SWHID (swh:1:snp:0123456789abcdef0123456789abcdef01234567)"
    );

    let cff = export_citation_cff(&cfg, Some(&cite_manifest), Some(&gh_swh), "0.4.0");
    assert!(
        cff.contains("cff-version: 1.2.0")
            && cff.contains("swh:1:snp:")
            && cff.contains("10.5281/zenodo.1234567")
    );

    let cm = export_codemeta_json(
        &cfg,
        Some(&cite_manifest),
        Some(&gh_swh),
        snap.codebase.as_ref(),
        "0.4.0",
    );
    assert_eq!(cm["@type"], "SoftwareSourceCode");
    assert_eq!(cm["version"], "0.4.0");
    assert_eq!(cm["codeRepository"], "https://github.com/org/demorse");
    assert_eq!(cm["issueTracker"], "https://github.com/org/demorse/issues");
    assert_eq!(cm["url"], "https://demorse.example.org");
    assert_eq!(
        cm["identifier"],
        json!(["https://doi.org/10.5281/zenodo.1234567", gh_swh.swhid])
    );
    assert_eq!(cm["referencePublication"][0]["name"], "DemoRSE");

    let bib = format_biblatex_software(&cfg, Some(&gh_swh), "0.4.0", "2026");
    assert!(bib.contains("@software{") && bib.contains("swhid"));

    let rocrate = export_rocrate_jsonld(&snap, Some(&cite_manifest));
    assert_eq!(rocrate["@context"], "https://w3id.org/ro/crate/1.1/context");
    assert!(rocrate["@graph"].as_array().unwrap().len() >= 3);
    assert_eq!(
        rocrate["@graph"][1]["codeRepository"],
        "https://github.com/org/demorse"
    );

    // Deterministic CycloneDX 1.6 SBOM (stackhands/attest-sbom format)
    let lock = r#"
[[package]]
name = "capnp"
version = "0.28.6"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "deadbeef"

[[package]]
name = "tokei"
version = "15.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "cafebabe"
"#;
    let sbom1 = export_cyclonedx_sbom(&SbomInput {
        app_name: "meerkat",
        version: "0.4.0",
        repo: "TurtleTech-ehf/meerkat",
        license: "MIT",
        binary_name: Some("meerkat-0.4.0-x86_64-unknown-linux-gnu"),
        binary_sha256: Some("0000"),
        target: Some("x86_64-unknown-linux-gnu"),
        commit: Some("abcdef0"),
        toolchain_version: Some("rustc 1.94.0"),
        cargo_lock_text: Some(lock),
    });
    let sbom2 = export_cyclonedx_sbom(&SbomInput {
        app_name: "meerkat",
        version: "0.4.0",
        repo: "TurtleTech-ehf/meerkat",
        license: "MIT",
        binary_name: Some("meerkat-0.4.0-x86_64-unknown-linux-gnu"),
        binary_sha256: Some("0000"),
        target: Some("x86_64-unknown-linux-gnu"),
        commit: Some("abcdef0"),
        toolchain_version: Some("rustc 1.94.0"),
        cargo_lock_text: Some(lock),
    });
    assert_eq!(sbom1, sbom2); // deterministic: no clock/RNG drift
    assert_eq!(sbom1["bomFormat"], "CycloneDX");
    assert_eq!(sbom1["specVersion"], "1.6");
    assert_eq!(sbom1["components"].as_array().unwrap().len(), 2);
    assert_eq!(
        sbom1["components"][0]["hashes"],
        json!([{ "alg": "SHA-256", "content": "deadbeef" }])
    );
    assert_eq!(
        sbom1["components"][0]["externalReferences"][0]["url"],
        "registry+https://github.com/rust-lang/crates.io-index"
    );
    let app = &sbom1["metadata"]["component"];
    assert_eq!(
        app["hashes"],
        json!([{ "alg": "SHA-256", "content": "0000" }])
    );
    assert_eq!(
        app["externalReferences"][0]["url"],
        "https://github.com/TurtleTech-ehf/meerkat"
    );
    assert_eq!(app["properties"].as_array().unwrap().len(), 3);
}

#[test]
fn hardening_url_validation_wire_dos_guards_atomic_write_and_git_parsers() {
    use meerkat::codebase::parse_git_log_stats;
    use meerkat::fetch::atomic_write;
    use meerkat::http::{UreqFetcher, validate_remote_url};
    use meerkat::sustainability::parse_git_chaoss_log;
    use meerkat::wire::MAX_WIRE_BYTES;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // 1. URL scheme / SSRF / header-injection hardening
    assert!(validate_remote_url("https://crates.io/api/v1/crates/meerkat-stats").is_ok());
    assert!(validate_remote_url("http://127.0.0.1:8080/stats.json").is_ok());
    assert!(validate_remote_url("http://localhost:3000/test").is_ok());
    assert!(validate_remote_url("http://[::1]:9000/test").is_ok());

    for bad in [
        "",
        "file:///etc/passwd",
        "ftp://example.org/data",
        "http://example.org/insecure",
        "http://169.254.169.254/latest/meta-data/",
        "https://example.org/a\r\nX-Injected: 1",
        "https://example.org/has space",
        "javascript:alert(1)",
    ] {
        assert!(
            validate_remote_url(bad).is_err(),
            "expected validate_remote_url to reject {bad:?}"
        );
    }
    let giant_url = format!("https://example.org/{}", "a".repeat(9000));
    assert!(validate_remote_url(&giant_url).is_err());

    // 2. Cap'n Proto wire DoS & corruption guards (empty, truncated, corrupt, oversized)
    assert!(decode_snapshot_packed(&[]).is_err());
    assert!(decode_snapshot_unpacked(&[]).is_err());
    assert!(decode_rollup_packed(&[]).is_err());
    assert!(decode_contributions_packed(&[]).is_err());
    assert!(decode_citations_packed(&[]).is_err());

    let corrupt = [0xffu8, 0x01, 0x02, 0xfe, 0x00, 0x99, 0x42];
    assert!(decode_snapshot_packed(&corrupt).is_err());
    assert!(decode_rollup_packed(&corrupt).is_err());
    assert!(decode_contributions_packed(&corrupt).is_err());
    assert!(decode_citations_packed(&corrupt).is_err());

    // Truncated valid packed snapshot must fail cleanly without panicking
    let valid_packed = encode_snapshot_packed(&sample_snapshot()).unwrap();
    for cut in [1usize, 4, valid_packed.len() / 2] {
        assert!(decode_snapshot_packed(&valid_packed[..cut]).is_err());
    }

    // Oversized wire buffer must fail fast before Cap'n Proto allocates
    let oversized = vec![0u8; MAX_WIRE_BYTES + 1];
    assert!(decode_snapshot_packed(&oversized).is_err());
    assert!(decode_rollup_packed(&oversized).is_err());

    // 3. Atomic write-then-rename leaves no temp siblings and overwrites cleanly
    let tmp = TempDir::new().unwrap();
    let target = tmp.path().join("nested/dir/stats.json");
    atomic_write(&target, b"{\"v\":1}\n").unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "{\"v\":1}\n");
    atomic_write(&target, b"{\"v\":2}\n").unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "{\"v\":2}\n");
    let entries: Vec<String> = fs::read_dir(target.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(entries, vec!["stats.json".to_string()]);

    // 4. Single-pass git log parsers (codebase.rs + sustainability.rs)
    let now_ts: i64 = 1_765_000_000;
    let d10 = now_ts - 10 * 86_400;
    let d120 = now_ts - 120 * 86_400;
    let d500 = now_ts - 500 * 86_400;
    let sample_log = format!(
        "{d10}\t2026-12-01T10:00:00Z\tAlice@Example.org\n\
         {d10}\t2026-11-30T10:00:00Z\talice@example.org\n\
         {d120}\t2026-08-01T10:00:00Z\tbob@example.org\n\
         {d500}\t2025-07-01T10:00:00Z\tcarol@example.org\n"
    );
    let (total, c90, c365, authors, first, last) = parse_git_log_stats(&sample_log, now_ts);
    assert_eq!(total, 4);
    assert_eq!(c90, 2);
    assert_eq!(c365, 3);
    assert_eq!(
        authors, 3,
        "Alice/alice emails should deduplicate case-insensitively"
    );
    assert_eq!(last, "2026-12-01T10:00:00Z");
    assert_eq!(first, "2025-07-01T10:00:00Z");

    let (t0, _, _, a0, f0, l0) = parse_git_log_stats("", now_ts);
    assert_eq!((t0, a0, f0.as_str(), l0.as_str()), (0, 0, "", ""));

    let chaoss_log = format!(
        "{d10}\tAlice@Example.org\n\
         {d10}\talice@example.org\n\
         {d120}\tbob@example.org\n\
         {d500}\tcarol@example.org\n"
    );
    let (bus, new90, new365) = parse_git_chaoss_log(&chaoss_log, now_ts);
    assert_eq!(bus, 1, "alice has 2/3 commits in trailing 365d");
    assert_eq!(new90, 1, "alice first appeared within 90d");
    assert_eq!(new365, 2, "alice + bob first appeared within 365d");

    // 5. Loopback HTTP test: persistent agent retry on 503 + in-memory URL dedup cache
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = Arc::clone(&hits);
    let srv = std::thread::spawn(move || {
        for _ in 0..2 {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let n = hits_srv.fetch_add(1, Ordering::SeqCst);
                let resp = if n == 0 {
                    "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 0\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 10\r\nConnection: close\r\n\r\n{\"ok\":123}"
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        }
    });

    let fetcher = UreqFetcher::with_timeout(5);
    let url = format!("http://{addr}/probe.json");
    let first = fetcher
        .get_json(&url, None)
        .expect("503 should retry and succeed");
    assert_eq!(first["ok"], 123);
    // Second call must hit the in-memory URL dedup cache (no 3rd TCP request)
    let second = fetcher.get_json(&url, None).expect("cached response");
    assert_eq!(second["ok"], 123);
    srv.join().unwrap();
    assert_eq!(
        hits.load(Ordering::SeqCst),
        2,
        "expected 1 retry + 0 cache-miss requests"
    );

    // Non-HTTPS remote URL must be blocked locally before hitting network
    assert!(
        fetcher
            .get_bytes("http://example.org/blocked", None)
            .is_none()
    );
}

#[test]
fn graphql_multi_year_discovery_and_batched_verification_in_rollup() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let manifest = root.join("rollup.toml");
    fs::write(
        &manifest,
        r#"schema_version = 2

[rollup]
title = "Research Portfolio"
scope = "personal"

[contributor]
handle = "@HaoZeke"
name = "Rohit Goswami"

[discovery]
auto_discover = true
since_year = 2024
min_prs = 1
min_reviews = 1
max_repos = 50
track_rank_limit = 5
exclude_owners = ["OwnOrg"]
exclude_repos = ["ignored/repo"]

[[projects]]
name = "OwnProj"
slug = "ownproj"
stats_json_url = "https://example.org/ownproj/stats.json"

[[contributions]]
name = "NumPy"
repo = "numpy/numpy"
role = "maintainer"
area = "f2py"

[output]
format = "hugo"
json = "out/rollup.json"
capnp = "out/rollup.capnp.bin"
contributions_svg = "out/upstream.svg"
page = "out/stats.md"

[cv]
latex = "out/cv.tex"
prose = "out/cv.txt"
max_items = 2
"#,
    )
    .unwrap();

    let own_snap = sample_snapshot();
    let fetcher = MockFetcher::new()
        .with_json(
            "example.org/ownproj/stats.json",
            serde_json::to_value(&own_snap).unwrap(),
        )
        .with_json(
            "/repos/numpy/numpy/contributors",
            json!([
                { "login": "core", "contributions": 500 },
                { "login": "HaoZeke", "contributions": 140 }
            ]),
        )
        .with_graphql(|body| {
            let q = body["query"].as_str().unwrap_or("");
            if q.contains("contributionsCollection") {
                let year = body["variables"]["from"]
                    .as_str()
                    .and_then(|s| s.get(..4))
                    .unwrap_or("");
                return match year {
                    "2024" => Some(json!({
                        "data": {
                            "user": {
                                "contributionsCollection": {
                                    "pullRequestContributionsByRepository": [
                                        { "repository": { "nameWithOwner": "scipy/scipy", "isPrivate": false, "owner": { "login": "scipy" } } },
                                        { "repository": { "nameWithOwner": "OwnOrg/internal", "isPrivate": false, "owner": { "login": "OwnOrg" } } },
                                        { "repository": { "nameWithOwner": "ext/secret", "isPrivate": true, "owner": { "login": "ext" } } },
                                        { "repository": { "nameWithOwner": "pytorch/pytorch", "isPrivate": false, "owner": { "login": "pytorch" } } }
                                    ],
                                    "pullRequestReviewContributionsByRepository": [
                                        { "repository": { "nameWithOwner": "swcarpentry/r-novice-inflammation", "isPrivate": false, "owner": { "login": "swcarpentry" } } }
                                    ]
                                }
                            }
                        }
                    })),
                    "2025" => Some(json!({
                        "data": {
                            "user": {
                                "contributionsCollection": {
                                    "pullRequestContributionsByRepository": [
                                        { "repository": { "nameWithOwner": "ERGO-Code/HiGHS", "isPrivate": false, "owner": { "login": "ERGO-Code" } } },
                                        { "repository": { "nameWithOwner": "scipy/HiGHS", "isPrivate": false, "owner": { "login": "scipy" } } },
                                        { "repository": { "nameWithOwner": "ignored/repo", "isPrivate": false, "owner": { "login": "ignored" } } }
                                    ],
                                    "pullRequestReviewContributionsByRepository": []
                                }
                            }
                        }
                    })),
                    _ => Some(json!({
                        "data": {
                            "user": {
                                "contributionsCollection": {
                                    "pullRequestContributionsByRepository": [],
                                    "pullRequestReviewContributionsByRepository": []
                                }
                            }
                        }
                    })),
                };
            }

            let stats: [(&str, u64, u64, &str, u64, u64, &str); 6] = [
                ("numpy/numpy", 33649, 11200, "Python", 88, 86, "2026-12-01T00:00:00Z"),
                ("scipy/scipy", 15303, 5000, "Python", 7, 1, "2025-05-01T00:00:00Z"),
                ("ERGO-Code/HiGHS", 1993, 220, "C++", 16, 2, "2025-08-01T00:00:00Z"),
                ("scipy/HiGHS", 1, 0, "C++", 5, 0, "2025-07-01T00:00:00Z"),
                ("swcarpentry/r-novice-inflammation", 175, 400, "R", 0, 26, ""),
                ("pytorch/pytorch", 90000, 24000, "Python", 0, 0, ""),
            ];

            let mut data = serde_json::Map::new();
            for line in q.lines() {
                let s = line.trim();
                if let Some(rest) = s.strip_prefix('m')
                    && let Some((idx, tail)) = rest.split_once(": search(query:")
                {
                    for &(slug, stars, forks, lang, m, v, latest) in &stats {
                        if tail.contains(&format!("repo:{slug} ")) {
                            data.insert(
                                format!("r{idx}"),
                                json!({
                                    "url": format!("https://github.com/{slug}"),
                                    "stargazerCount": stars,
                                    "forkCount": forks,
                                    "primaryLanguage": { "name": lang }
                                }),
                            );
                            let nodes = if latest.is_empty() {
                                json!([])
                            } else {
                                json!([{ "mergedAt": latest }])
                            };
                            data.insert(
                                format!("m{idx}"),
                                json!({ "issueCount": m, "nodes": nodes }),
                            );
                            data.insert(format!("v{idx}"), json!({ "issueCount": v }));
                            break;
                        }
                    }
                }
            }
            Some(json!({ "data": Value::Object(data) }))
        });

    let cfg = load_rollup_config(&manifest).unwrap();
    assert_eq!(cfg.contributor.as_ref().unwrap().handle, "HaoZeke");
    assert!(cfg.discovery.enabled);
    assert_eq!(cfg.cv.max_items, Some(2));

    let rollup = run_rollup(&cfg, &fetcher, Some("2026-12-14T03:00:00Z"), None).unwrap();
    let repos: Vec<&str> = rollup
        .contributions
        .iter()
        .map(|c| c.repo.as_str())
        .collect();
    assert!(repos.contains(&"numpy/numpy"));
    assert!(repos.contains(&"ERGO-Code/HiGHS"));
    assert!(repos.contains(&"scipy/HiGHS"));
    assert!(repos.contains(&"scipy/scipy"));
    assert!(repos.contains(&"swcarpentry/r-novice-inflammation"));
    // Unmerged 0/0 repo, owned org, private repo, excluded repo dropped!
    assert!(!repos.contains(&"pytorch/pytorch"));
    assert!(!repos.contains(&"OwnOrg/internal"));
    assert!(!repos.contains(&"ext/secret"));
    assert!(!repos.contains(&"ignored/repo"));

    // Unique slugs & disambiguated names for HiGHS collision
    let mut slugs: Vec<&str> = rollup
        .contributions
        .iter()
        .map(|c| c.slug.as_str())
        .collect();
    slugs.sort_unstable();
    slugs.dedup();
    assert_eq!(slugs.len(), 5);
    let highs_names: Vec<&str> = rollup
        .contributions
        .iter()
        .filter(|c| c.repo.ends_with("/HiGHS"))
        .map(|c| c.name.as_str())
        .collect();
    assert!(highs_names.contains(&"ERGO-Code/HiGHS"));
    assert!(highs_names.contains(&"scipy/HiGHS"));

    let ctot = rollup.contributions_totals.as_ref().unwrap();
    assert_eq!(ctot.project_count, 5);
    assert_eq!(ctot.merged_prs, 88 + 16 + 7 + 5);
    assert_eq!(ctot.reviewed_prs, 86 + 2 + 1 + 26);

    // Committer rank collected for NumPy
    let numpy = rollup
        .contributions
        .iter()
        .find(|c| c.repo == "numpy/numpy")
        .unwrap();
    assert_eq!(numpy.contributor_rank, 2);
    assert_eq!(numpy.commits, 140);

    // Cap'n Proto roundtrip preserves all 5 discovered + curated contributions
    let packed = fs::read(root.join("out/rollup.capnp.bin")).unwrap();
    let decoded = decode_rollup_packed(&packed).unwrap();
    assert_eq!(decoded.contributions.len(), 5);

    // CV max_items=2 keeps table compact while citing full 5-project totals
    let tex = fs::read_to_string(root.join("out/cv.tex")).unwrap();
    assert!(tex.contains("5 projects; top 2 shown"));
    assert!(tex.contains("116"));
    let prose = fs::read_to_string(root.join("out/cv.txt")).unwrap();
    assert!(prose.contains("Across 5 tracked upstream open-source projects"));
}

#[test]
fn rollup_preserves_owned_project_roles_and_capnp_roundtrip() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let manifest = root.join("rollup.toml");
    fs::write(
        &manifest,
        r#"
schema_version = 2

[rollup]
title = "Owned Roles Test"
scope = "research"

[output]
format = "myst"
json = "out/rollup.json"
capnp = "out/rollup.capnp.bin"
page = "out/rollup.md"

[[projects]]
name = "d-SEAMS"
slug = "seams-core"
category = "structure-analysis"
role = "creator & maintainer"
area = "C++ / Lua / Python"
since = "2019"
note = "Deferred structural elucidation engine for molecular simulations"
stats_json_url = "https://example.org/seams/stats.json"
docs_url = "https://docs.dseams.info"
repo_url = "https://github.com/d-SEAMS/seams-core"

[[projects]]
name = "eOn"
slug = "eon"
category = "kinetics"
role = "co-maintainer"
area = "C++ / Meson / AKMC"
since = "2021"
note = "Long-timescale atomistic kinetics and saddle-point searches"
stats_json_url = "https://example.org/eon/stats.json"
docs_url = "https://eondocs.org"
repo_url = "https://github.com/TheochemUI/eOn"
"#,
    )
    .unwrap();

    let mock = MockFetcher::new()
        .with_json(
            "seams/stats.json",
            json!({
                "schema_version": 2,
                "updated_utc": "2026-12-14T00:00:00Z",
                "project": { "name": "d-SEAMS", "slug": "seams-core" },
                "totals": { "all_downloads": 4200, "citations": 50 },
                "github": { "stars": 95 }
            }),
        )
        .with_json(
            "eon/stats.json",
            json!({
                "schema_version": 2,
                "updated_utc": "2026-12-14T00:00:00Z",
                "project": { "name": "eOn", "slug": "eon" },
                "totals": { "all_downloads": 1800, "citations": 120 },
                "github": { "stars": 110 }
            }),
        );

    let cfg = load_rollup_config(&manifest).unwrap();
    let rollup = run_rollup(&cfg, &mock, Some("2026-12-14T00:00:00Z"), None).unwrap();

    assert_eq!(rollup.totals.maintainer_count, 2);
    assert_eq!(rollup.totals.citations, 170, "neither report names a DOI");
    assert_eq!(rollup.projects[0].role, "creator & maintainer");
    assert_eq!(rollup.projects[0].area, "C++ / Lua / Python");
    assert_eq!(rollup.projects[0].since, "2019");
    assert_eq!(rollup.projects[1].role, "co-maintainer");

    let packed = fs::read(root.join("out/rollup.capnp.bin")).unwrap();
    let decoded = decode_rollup_packed(&packed).unwrap();
    assert_eq!(decoded.totals.maintainer_count, 2);
    assert_eq!(decoded.projects[0].role, "creator & maintainer");
    assert_eq!(decoded.projects[0].area, "C++ / Lua / Python");
    assert_eq!(decoded.projects[0].since, "2019");
    assert_eq!(
        decoded.projects[0].note,
        "Deferred structural elucidation engine for molecular simulations"
    );
    assert_eq!(decoded.projects[1].role, "co-maintainer");

    let page = fs::read_to_string(root.join("out/rollup.md")).unwrap();
    assert!(page.contains("Creator & maintainer (C++ / Lua / Python)"));
    assert!(page.contains("since 2019"));
    assert!(page.contains("Co-maintainer (C++ / Meson / AKMC)"));
}

#[test]
fn a_withdrawn_name_leaves_every_file() {
    let cv = [
        ("latex", "cv.tex"),
        ("typst", "cv.typ"),
        ("org", "cv.org"),
        ("markdown", "cv.md"),
        ("json_resume", "cv.json"),
        ("html", "cv.html"),
        ("prose", "cv.txt"),
    ];
    for command in ["contributions", "rollup"] {
        let dir = TempDir::new().unwrap();
        let file = |name: &str| dir.path().join(name);
        let (projects, chart) = if command == "rollup" {
            (
                "[[projects]]\nname = 'Own'\nstats_json_url = 'https://own.example/stats.json'\n",
                "contributions_svg",
            )
        } else {
            ("", "svg")
        };
        let targets: String = cv
            .iter()
            .map(|(key, name)| format!("{key} = '{name}'\n"))
            .collect();
        let manifest = format!(
            "schema_version = 2\n[rollup]\ntitle = 'Projects'\n[contributor]\nhandle = 'octocat'\n\
             [discovery]\nauto_discover = true\nsince_year = 2026\n{projects}\
             [output]\nformat = 'myst'\njson = 'all.json'\npage = 'all.md'\n{chart} = 'all.svg'\n\
             [cv]\n{targets}"
        );
        fs::write(file("manifest.toml"), manifest).unwrap();
        let contributions = vec![UpstreamContribution {
            name: "private-name".into(),
            slug: "acme-private-name".into(),
            repo: "acme/private-name".into(),
            merged_prs: 9,
            ..Default::default()
        }];
        let (json, capnp) = if command == "rollup" {
            let rollup = PortfolioRollup {
                contributions,
                ..Default::default()
            };
            (
                serde_json::to_vec(&rollup).unwrap(),
                encode_rollup_packed(&rollup).unwrap(),
            )
        } else {
            let snap = ContributionsSnapshot {
                contributions,
                ..Default::default()
            };
            (
                serde_json::to_vec(&snap).unwrap(),
                encode_contributions_packed(&snap).unwrap(),
            )
        };
        fs::write(file("all.json"), json).unwrap();
        fs::write(file("all.capnp.bin"), capnp).unwrap();
        for name in cv
            .iter()
            .map(|(_, name)| *name)
            .chain(["all.md", "all.svg"])
        {
            fs::write(file(name), "private-name").unwrap();
        }

        let offline = MockFetcher::new();
        if command == "rollup" {
            let cfg = load_rollup_config(&file("manifest.toml")).unwrap();
            run_rollup(&cfg, &offline, None, None).unwrap();
            let copy = decode_rollup_packed(&fs::read(file("all.capnp.bin")).unwrap()).unwrap();
            assert_eq!(copy.contributions, []);
        } else {
            let cfg = load_contributions_config(&file("manifest.toml")).unwrap();
            run_contributions(&cfg, &offline, None).unwrap();
            let copy =
                decode_contributions_packed(&fs::read(file("all.capnp.bin")).unwrap()).unwrap();
            assert_eq!(copy.contributions, []);
        }
        for entry in fs::read_dir(dir.path()).unwrap() {
            let path = entry.unwrap().path();
            let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).to_string();
            assert!(!text.contains("private-name"), "{command}: {path:?}");
        }
    }
}

/// A project whose sources all fail in one way or another, except for npm.
fn half_answered(format: &str) -> (TempDir, StatsSnapshot, String, String) {
    let dir = TempDir::new().unwrap();
    let manifest = format!(
        "[project]\nname = 'demo'\nrepo = 'acme/demo'\n\
         [registries]\ncrates = ['kept']\npypi = ['half']\nconda_forge = ['never']\nnpm = ['fresh']\n\
         [scholarly]\ndois = ['10.1000/silent']\nzenodo_records = ['42']\n\
         [codebase]\nenabled = false\ngit_health = false\n\
         [output]\nformat = '{format}'\njson = 'stats.json'\nsvg = 'chart.svg'\npage = 'page.txt'\n"
    );
    fs::write(dir.path().join("meerkat.toml"), manifest).unwrap();
    let kept = PackageMetrics {
        name: "kept".into(),
        downloads: 900,
        recent_downloads: 40,
        versions: 3,
        fetched_at: "2020-01-02T03:04:05Z".into(),
        ..Default::default()
    };
    let earlier = StatsSnapshot {
        crates: BTreeMap::from([("kept".to_string(), kept)]),
        ..Default::default()
    };
    fs::write(
        dir.path().join("stats.json"),
        serde_json::to_vec(&earlier).unwrap(),
    )
    .unwrap();
    let fetcher = MockFetcher::new()
        .with_json("registry.npmjs.org", json!({"version": "2.0.0"}))
        .with_json("api.npmjs.org", json!({"downloads": 70}))
        // The package is known, but the service that counts its downloads is away.
        .with_json(
            "pypi.org/pypi/half",
            json!({"info": {"version": "0.3.0"}, "releases": {"0.3.0": []}}),
        )
        // The releases are known, but nothing else about the repository is.
        .with_json(
            "/repos/acme/demo/releases",
            json!([{"tag_name": "v1", "assets": [{"download_count": 5}]}]),
        );
    let cfg = load_project_config(&dir.path().join("meerkat.toml")).unwrap();
    let stats = run_fetch(&cfg, &fetcher, Some("2026-12-15T06:00:00Z")).unwrap();
    let page = fs::read_to_string(dir.path().join("page.txt")).unwrap();
    let chart = fs::read_to_string(dir.path().join("chart.svg")).unwrap();
    (dir, stats, page, chart)
}

#[test]
fn a_source_that_does_not_answer_is_no_zero() {
    use CollectorStatus::{Cached, Error, Ok};
    for (format, tag) in [("org", "=v1="), ("myst", "`v1`")] {
        let (_dir, stats, page, chart) = half_answered(format);
        assert_eq!(stats.crates["kept"].status, Cached);
        assert_eq!(stats.crates["kept"].fetched_at, "2020-01-02T03:04:05Z");
        assert_eq!(stats.pypi["half"].status, Error);
        assert_eq!(stats.conda_forge["never"].status, Error);
        assert_eq!(stats.npm["fresh"].status, Ok);
        assert_eq!(stats.github.as_ref().unwrap().status, Error);
        assert_eq!(stats.scholarly.works[0].status, Error);

        for part in [
            "| 900 (as of 2020-01-02) | 40 (90d), 3 versions |",
            "| 70 (30d) |",
            &format!("| {tag} | n/a | no answer so far |"),
            "**n/a**",
            "Not every source answered on 2026-12-15 UTC.",
            "Kept from an earlier run: crates.io kept (2020-01-02).",
            "Without complete figures so far, so the totals are too low: PyPI half, conda-forge never, ",
        ] {
            assert!(page.contains(part), "{part}\n{page}");
        }
        assert_eq!(page.matches("| n/a | no answer so far |").count(), 3);
        for wrong in ["0 stars", "(Crossref)", "unique downloads"] {
            assert!(!page.contains(wrong), "{wrong}\n{page}");
        }
        assert!(chart.contains(">900 (*)</text>") && chart.contains("(*) from an earlier run"));
        assert_eq!(chart.matches(">n/a</text>").count(), 3);
    }
}

/// Run the program without a way to any service.
fn offline(dir: &TempDir, args: &[&str]) -> (Option<i32>, String) {
    let unreachable = "http://127.0.0.1:1";
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_meerkat"))
        .args(args)
        .current_dir(dir.path())
        .env("https_proxy", unreachable)
        .env("HTTPS_PROXY", unreachable)
        .env("ALL_PROXY", unreachable)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr).to_string();
    (run.status.code(), said)
}

#[test]
fn an_incomplete_run_ends_with_its_own_exit_code() {
    let (dir, _, _, _) = half_answered("org");
    let manifest = "[project]\nname = 'demo'\n[registries]\ncrates = ['kept']\n\
                    [codebase]\nenabled = false\ngit_health = false\n\
                    [output]\njson = 'stats.json'\n";
    fs::write(dir.path().join("meerkat.toml"), manifest).unwrap();
    let (code, said) = offline(&dir, &["fetch"]);
    assert_eq!(code, Some(3), "{said}");
    assert!(
        said.contains("crates.io kept (kept from 2020-01-02)"),
        "{said}"
    );

    let nothing_to_ask = "[project]\nname = 'demo'\n[output]\njson = 'stats.json'\n";
    fs::write(dir.path().join("meerkat.toml"), nothing_to_ask).unwrap();
    assert_eq!(offline(&dir, &["fetch"]).0, Some(0));

    let kept = json!({
        "name": "kept", "slug": "kept", "repo": "acme/kept", "merged_prs": 9,
        "fetched_at": "2020-01-02T03:04:05Z",
    });
    fs::write(
        dir.path().join("all.json"),
        json!({ "contributions": [kept] }).to_string(),
    )
    .unwrap();
    let projects =
        "[[contributions]]\nrepo = 'acme/kept'\n[[contributions]]\nrepo = 'acme/ghost'\n";
    let outputs =
        "[output]\nformat = 'myst'\njson = 'all.json'\npage = 'all.md'\nsvg = 'all.svg'\n";
    fs::write(
        dir.path().join("contributions.toml"),
        format!("[contributor]\nhandle = 'octocat'\n{projects}{outputs}"),
    )
    .unwrap();
    let (code, said) = offline(&dir, &["contributions"]);
    assert_eq!(code, Some(3), "{said}");
    assert!(said.contains("kept (kept from 2020-01-02)") && said.contains("ghost (no figures"));
    let page = fs::read_to_string(dir.path().join("all.md")).unwrap();
    assert!(page.contains("as of 2020-01-02 |"), "{page}");
    assert!(page.contains("Without figures so far, and not listed: ghost."));
    let snapshot: ContributionsSnapshot =
        serde_json::from_slice(&fs::read(dir.path().join("all.json")).unwrap()).unwrap();
    for format in [
        CvFormat::Latex,
        CvFormat::Typst,
        CvFormat::Org,
        CvFormat::Markdown,
        CvFormat::JsonResume,
        CvFormat::Html,
        CvFormat::Prose,
    ] {
        let text = render_cv(&snapshot, format, &CvRenderOptions::default());
        assert!(text.contains("as of 2020-01-02"), "{format:?}: {text}");
        assert!(!text.contains("ghost"), "{format:?}: {text}");
    }
    let chart = render_contributions_svg(&snapshot);
    assert!(chart.contains("as of 2020-01-02") && !chart.contains(">ghost<"));

    fs::write(
        dir.path().join("rollup.toml"),
        "[rollup]\ntitle = 'All'\n[[projects]]\nname = 'Demo'\n\
         stats_json_url = 'https://demo.example/stats.json'\n[output]\njson = 'rollup.json'\n",
    )
    .unwrap();
    let (code, said) = offline(&dir, &["rollup", "--manifest", "rollup.toml"]);
    assert_eq!(code, Some(3), "{said}");
    assert!(said.contains("Demo (no figures so far)"), "{said}");
}

#[test]
fn projects_with_the_same_slug_keep_their_own_figures() {
    let dir = TempDir::new().unwrap();
    let project = |name: &str, address: &str, repo: &str| {
        let repo = if repo.is_empty() {
            String::new()
        } else {
            format!("repo_url = 'https://{repo}'\n")
        };
        format!(
            "[[projects]]\nname = '{name}'\nslug = 'widgets'\n{repo}\
             stats_json_url = 'https://{address}/stats.json'\n"
        )
    };
    let run =
        |fetcher: &MockFetcher, projects: &[&String], local: Option<&HashMap<String, PathBuf>>| {
            let list: String = projects.iter().map(|project| project.as_str()).collect();
            let manifest = dir.path().join("rollup.toml");
            let head = "[rollup]\ntitle = 'All'\n[output]\nformat = 'json'\njson = 'rollup.json'\n";
            fs::write(&manifest, format!("{head}{list}")).unwrap();
            let cfg = load_rollup_config(&manifest).unwrap();
            let rollup = run_rollup(&cfg, fetcher, None, local).unwrap();
            rollup
                .projects
                .iter()
                .map(|row| (row.status.as_str(), row.all_downloads))
                .collect::<Vec<_>>()
        };

    let acme = project("Acme", "acme.example", "github.com/acme/widgets");
    let other = project("Other", "other.example", "github.com/other/widgets");
    let lab = project("Lab", "lab.example", "gitlab.com/acme/widgets");
    let plain = project("Plain", "plain.example", "");
    let mut everybody = MockFetcher::new();
    for (name, count) in [("acme", 1), ("other", 20), ("lab", 300), ("plain", 4000)] {
        let report = json!({"totals": {"all_downloads": count}});
        everybody = everybody.with_json(&format!("{name}.example"), report);
    }
    let nobody = MockFetcher::new();
    assert_eq!(
        run(&everybody, &[&acme, &other, &lab, &plain], None),
        [("ok", 1), ("ok", 20), ("ok", 300), ("ok", 4000)]
    );
    assert_eq!(
        run(&nobody, &[&plain, &lab, &other, &acme], None),
        [
            ("cached", 4000),
            ("cached", 300),
            ("cached", 20),
            ("cached", 1)
        ]
    );
    // A project that is new under a known slug has no figures yet
    let new = project("New", "new.example", "github.com/new/widgets");
    assert_eq!(
        run(&nobody, &[&new, &acme], None),
        [("error", 0), ("cached", 1)]
    );
    // The report moved, and the repository tells whose it is
    let moved = project("Acme", "moved.example", "www.github.com/Acme/widgets.git");
    assert_eq!(
        run(&nobody, &[&moved, &new], None),
        [("cached", 1), ("error", 0)]
    );
    // One repository can hold several projects, and then it tells nothing
    let part = project("Part", "part.example", "github.com/acme/widgets");
    assert_eq!(
        run(&nobody, &[&moved, &part], None),
        [("cached", 1), ("error", 0)]
    );

    let report = json!({"totals": {"all_downloads": 7}});
    let file = dir.path().join("local.json");
    fs::write(&file, report.to_string()).unwrap();
    let by_slug = HashMap::from([("widgets".to_string(), file.clone())]);
    assert_eq!(
        run(&nobody, &[&other, &new], Some(&by_slug)),
        [("error", 0), ("error", 0)]
    );
    assert_eq!(run(&nobody, &[&other], Some(&by_slug)), [("ok", 7)]);
    for copy in ["rollup.json", "rollup.capnp.bin"] {
        fs::remove_file(dir.path().join(copy)).unwrap();
    }
    let by_repo = HashMap::from([("github.com/new/widgets".to_string(), file)]);
    assert_eq!(
        run(&nobody, &[&other, &new], Some(&by_repo)),
        [("error", 0), ("ok", 7)]
    );
}

#[test]
fn exported_metadata_names_only_a_license_that_is_known() {
    let export = |license: Option<&str>, extra: &[&str]| {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("meerkat.toml"),
            "[project]\nname = 'Widgets'\n",
        )
        .unwrap();
        fs::write(dir.path().join("Cargo.lock"), "version = 4\n").unwrap();
        if let Some(text) = license {
            fs::write(dir.path().join("LICENSE"), text).unwrap();
        }
        let metadata = [
            "export-metadata",
            "--config",
            "meerkat.toml",
            "--cff",
            "CITATION.cff",
            "--codemeta",
            "codemeta.json",
            "--biblatex",
            "software.bib",
        ];
        let (code, said) = offline(&dir, &[&metadata, extra].concat());
        assert_eq!(code, Some(0), "{said}");
        let sbom = ["export-sbom", "--name", "widgets", "--out", "sbom.json"];
        let (code, said) = offline(&dir, &[&sbom, extra].concat());
        assert_eq!(code, Some(0), "{said}");
        ["CITATION.cff", "codemeta.json", "software.bib", "sbom.json"]
            .map(|name| fs::read_to_string(dir.path().join(name)).unwrap())
    };

    let agpl = "GNU AFFERO GENERAL PUBLIC LICENSE\nVersion 3, 19 November 2007\n";
    let [cff, codemeta, bib, sbom] = export(Some(agpl), &[]);
    assert!(cff.contains("license: \"AGPL-3.0\""), "{cff}");
    assert!(codemeta.contains("\"license\": \"https://spdx.org/licenses/AGPL-3.0\""));
    assert!(bib.contains("license      = {AGPL-3.0}"), "{bib}");
    assert!(sbom.contains("\"id\": \"AGPL-3.0\""), "{sbom}");
    for text in [&cff, &codemeta, &bib] {
        // There is no tag to take a version from, and the one of this program is not it
        let mut fields = text.lines().map(|line| line.trim_start_matches([' ', '"']));
        assert!(!fields.any(|field| field.starts_with("version")), "{text}");
        assert!(!text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    }

    for license in [None, Some("You may use this on Tuesdays.\n")] {
        for text in export(license, &[]) {
            assert!(!text.contains("license"), "{license:?}: {text}");
        }
    }
    for text in export(None, &["--license", "MPL-2.0"]) {
        assert!(text.contains("MPL-2.0") && !text.contains("MIT"), "{text}");
    }

    let snapshot = |license: &str| {
        let mut snap = sample_snapshot();
        snap.git_health = Some(GitHealthMetrics {
            license: license.into(),
            ..Default::default()
        });
        let dataset = meerkat::standards::export_rocrate_jsonld(&snap, None);
        dataset["@graph"][1]["license"].clone()
    };
    assert_eq!(snapshot("Custom"), Value::Null);
    assert_eq!(
        snapshot("GPL-2.0"),
        json!("https://spdx.org/licenses/GPL-2.0")
    );
}

#[test]
fn exported_metadata_keeps_every_value_in_its_field() {
    let dir = TempDir::new().unwrap();
    let manifest = r#"
[project]
name = "R&D {tool\n- type: x"
slug = "a,b c"
[output]
author = "50% \"Lab\"\\"
"#;
    fs::write(dir.path().join("meerkat.toml"), manifest).unwrap();
    let args = ["export-metadata", "--cff", "a.cff", "--biblatex", "a.bib"];
    let config = ["--config", "meerkat.toml", "--version", "1_0"];
    let (code, said) = offline(&dir, &[&args[..], &config[..]].concat());
    assert_eq!(code, Some(0), "{said}");

    let bib = fs::read_to_string(dir.path().join("a.bib")).unwrap();
    assert!(bib.starts_with("@software{a_b_c20"), "{bib}");
    for field in [
        r"title        = {R\&D \{tool - type: x},",
        r#"author       = {{50\% "Lab"\textbackslash{}}},"#,
        r"version      = {1\_0},",
    ] {
        assert!(bib.contains(field), "{field}\n{bib}");
    }
    let cff = fs::read_to_string(dir.path().join("a.cff")).unwrap();
    assert!(
        cff.contains(r#"title: "R&D {tool\n- type: x""#),
        "every value stays on one line: {cff}"
    );
    assert!(!cff.lines().any(|line| line.starts_with("- type")));
}
