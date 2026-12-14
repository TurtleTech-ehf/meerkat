//! Native Rust codebase analytics via the `tokei` library + local Git health metrics.

use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokei::{Config as TokeiConfig, Languages};

use crate::model::{CodebaseMetrics, GitHealthMetrics, LanguageStat};

/// Scan one or more paths using the `tokei` crate directly (no subprocess).
pub fn scan_codebase(
    root_dir: &Path,
    rel_paths: &[PathBuf],
    exclude: &[String],
    scanned_at: &str,
) -> CodebaseMetrics {
    let resolved: Vec<PathBuf> = if rel_paths.is_empty() {
        vec![root_dir.to_path_buf()]
    } else {
        rel_paths
            .iter()
            .map(|p| if p.is_absolute() { p.clone() } else { root_dir.join(p) })
            .filter(|p| p.exists())
            .collect()
    };

    let mut languages = Languages::new();
    let cfg = TokeiConfig::default();
    let ignored: Vec<&str> = exclude.iter().map(String::as_str).collect();

    if !resolved.is_empty() {
        languages.get_statistics(&resolved, &ignored, &cfg);
    }

    let mut stats: Vec<LanguageStat> = Vec::new();
    let mut total_files: u32 = 0;
    let mut total_code: u64 = 0;
    let mut total_comments: u64 = 0;
    let mut total_blanks: u64 = 0;

    for (lang_type, lang) in languages.iter() {
        if lang.is_empty() {
            continue;
        }
        let files = lang.reports.len() as u32;
        let code = lang.code as u64;
        let comments = lang.comments as u64;
        let blanks = lang.blanks as u64;
        let lines = code + comments + blanks;
        total_files = total_files.saturating_add(files);
        total_code = total_code.saturating_add(code);
        total_comments = total_comments.saturating_add(comments);
        total_blanks = total_blanks.saturating_add(blanks);

        stats.push(LanguageStat {
            name: lang_type.name().to_string(),
            files,
            code,
            comments,
            blanks,
            lines,
            inaccurate: lang.inaccurate,
        });
    }

    stats.sort_by(|a, b| b.code.cmp(&a.code).then_with(|| a.name.cmp(&b.name)));

    CodebaseMetrics {
        total_files,
        total_code,
        total_comments,
        total_blanks,
        total_lines: total_code + total_comments + total_blanks,
        languages: stats,
        scanned_at: if scanned_at.is_empty() {
            Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
        } else {
            scanned_at.to_string()
        },
    }
}

fn git_output(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn detect_license(root_dir: &Path) -> String {
    for candidate in ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"] {
        let p = root_dir.join(candidate);
        if let Ok(content) = fs::read_to_string(&p) {
            let head = content.chars().take(1200).collect::<String>().to_lowercase();
            if head.contains("mit license") || head.contains("permission is hereby granted, free of charge") {
                return "MIT".into();
            }
            if head.contains("apache license") && head.contains("version 2.0") {
                return "Apache-2.0".into();
            }
            if head.contains("gnu general public license") && head.contains("version 3") {
                return "GPL-3.0".into();
            }
            if head.contains("bsd 3-clause") || head.contains("neither the name of") {
                return "BSD-3-Clause".into();
            }
            if head.contains("bsd 2-clause") {
                return "BSD-2-Clause".into();
            }
            if head.contains("mozilla public license") {
                return "MPL-2.0".into();
            }
            return "Custom".into();
        }
    }
    String::new()
}

fn count_workflows(root_dir: &Path) -> u32 {
    let wf_dir = root_dir.join(".github/workflows");
    let Ok(entries) = fs::read_dir(wf_dir) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("yml" | "yaml")
                )
        })
        .count() as u32
}

/// Inspect local git repository health signals (commits, velocity, tags, CI, license).
pub fn collect_git_health(root_dir: &Path) -> Option<GitHealthMetrics> {
    let inside = git_output(root_dir, &["rev-parse", "--is-inside-work-tree"])?;
    if inside != "true" {
        return None;
    }

    let total_commits = git_output(root_dir, &["rev-list", "--count", "HEAD"])
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let commits_90d = git_output(root_dir, &["rev-list", "--count", "--since=90 days ago", "HEAD"])
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let commits_365d = git_output(root_dir, &["rev-list", "--count", "--since=365 days ago", "HEAD"])
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);

    let author_count = git_output(root_dir, &["log", "--format=%ae"])
        .map(|s| {
            s.lines()
                .map(|l| l.trim().to_lowercase())
                .filter(|l| !l.is_empty())
                .collect::<HashSet<_>>()
                .len() as u32
        })
        .unwrap_or(0);

    let last_commit_utc = git_output(root_dir, &["log", "-1", "--format=%cI"]).unwrap_or_default();
    let first_commit_utc = git_output(root_dir, &["log", "--reverse", "--format=%cI"])
        .and_then(|s| s.lines().next().map(str::to_string))
        .unwrap_or_default();

    let tags_raw = git_output(root_dir, &["tag", "--sort=-creatordate"]).unwrap_or_default();
    let tags: Vec<&str> = tags_raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let tag_count = tags.len() as u32;
    let latest_tag = tags.first().map(|s| (*s).to_string()).unwrap_or_else(|| "n/a".into());

    let workflow_count = count_workflows(root_dir);
    let has_ci = workflow_count > 0 || root_dir.join(".gitlab-ci.yml").exists();
    let license = detect_license(root_dir);

    Some(GitHealthMetrics {
        total_commits,
        commits_90d,
        commits_365d,
        author_count,
        first_commit_utc,
        last_commit_utc,
        latest_tag,
        tag_count,
        license,
        workflow_count,
        has_ci,
        swhid: String::new(),
    })
}
