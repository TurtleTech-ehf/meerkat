//! Native Rust codebase analytics via the `tokei` library + local Git health metrics.

use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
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
            .map(|p| {
                if p.is_absolute() {
                    p.clone()
                } else {
                    root_dir.join(p)
                }
            })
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

/// The lowercased start of a license file, where the license is named. A checkout can keep
/// anything under that name, so a device or pipe is skipped and a long file is not read whole.
fn license_head(path: &Path) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut start = Vec::new();
    let mut file = fs::File::open(path).ok()?.take(4096);
    file.read_to_end(&mut start).ok()?;
    let text = String::from_utf8_lossy(&start);
    Some(text.chars().take(1200).collect::<String>().to_lowercase())
}

fn detect_license(root_dir: &Path) -> String {
    for candidate in ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"] {
        if let Some(head) = license_head(&root_dir.join(candidate)) {
            if head.contains("mit license")
                || head.contains("permission is hereby granted, free of charge")
            {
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
            p.is_file() && matches!(p.extension().and_then(|s| s.to_str()), Some("yml" | "yaml"))
        })
        .count() as u32
}

/// Pure single-pass parser for `git log --format=%ct\t%cI\t%ae` output.
/// Returns `(total_commits, commits_90d, commits_365d, author_count, first_commit_utc, last_commit_utc)`.
pub fn parse_git_log_stats(log_output: &str, now_ts: i64) -> (u64, u32, u32, u32, String, String) {
    let cut_90 = now_ts - 90 * 86_400;
    let cut_365 = now_ts - 365 * 86_400;
    let mut total_commits = 0u64;
    let mut commits_90d = 0u32;
    let mut commits_365d = 0u32;
    let mut authors: HashSet<String> = HashSet::new();
    let mut last_commit_utc = String::new();
    let mut first_commit_utc = String::new();

    for line in log_output.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let Some(ts_str) = parts.next() else { continue };
        let Some(iso_str) = parts.next() else {
            continue;
        };
        let email = parts.next().unwrap_or("");
        let Ok(ts) = ts_str.trim().parse::<i64>() else {
            continue;
        };

        total_commits = total_commits.saturating_add(1);
        if ts >= cut_90 {
            commits_90d = commits_90d.saturating_add(1);
        }
        if ts >= cut_365 {
            commits_365d = commits_365d.saturating_add(1);
        }
        let norm_email = email.trim().to_lowercase();
        if !norm_email.is_empty() {
            authors.insert(norm_email);
        }
        let iso = iso_str.trim();
        if last_commit_utc.is_empty() && !iso.is_empty() {
            last_commit_utc = iso.to_string();
        }
        if !iso.is_empty() {
            first_commit_utc = iso.to_string();
        }
    }

    (
        total_commits,
        commits_90d,
        commits_365d,
        authors.len() as u32,
        first_commit_utc,
        last_commit_utc,
    )
}

/// Inspect local git repository health signals (commits, velocity, tags, CI, license).
/// Uses a single `git log` pass in parallel with `git tag` (no redundant upfront rev-parse).
pub fn collect_git_health(root_dir: &Path) -> Option<GitHealthMetrics> {
    let now_ts = Utc::now().timestamp();
    let (log_opt, tags_raw) = rayon::join(
        || git_output(root_dir, &["log", "--format=%ct\t%cI\t%ae"]),
        || git_output(root_dir, &["tag", "--sort=-creatordate"]).unwrap_or_default(),
    );
    let log_raw = match log_opt {
        Some(s) => s,
        None => {
            // Only fall back to rev-parse when `git log` fails (non-repo vs. empty unborn repo).
            let inside = git_output(root_dir, &["rev-parse", "--is-inside-work-tree"])?;
            if inside != "true" {
                return None;
            }
            String::new()
        }
    };
    let (total_commits, commits_90d, commits_365d, author_count, first_commit_utc, last_commit_utc) =
        parse_git_log_stats(&log_raw, now_ts);

    let tags: Vec<&str> = tags_raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let tag_count = tags.len() as u32;
    let latest_tag = tags
        .first()
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| "n/a".into());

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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn a_license_is_recognised_from_its_start_alone() {
        let dir = TempDir::new().unwrap();
        let mut text = b"MIT License\n".to_vec();
        text.resize(1 << 20, 0xff);
        fs::write(dir.path().join("LICENSE"), text).unwrap();
        assert_eq!(detect_license(dir.path()), "MIT");
    }

    #[cfg(unix)]
    #[test]
    fn a_license_has_to_be_a_regular_file() {
        let dir = TempDir::new().unwrap();
        std::os::unix::fs::symlink("/dev/null", dir.path().join("LICENSE")).unwrap();
        fs::write(dir.path().join("COPYING"), "BSD 2-Clause License").unwrap();
        assert_eq!(detect_license(dir.path()), "BSD-2-Clause");
    }
}
