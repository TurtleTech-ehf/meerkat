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

/// One line in `format` for every commit, or `None` when the checkout does not hold all of them. A
/// shallow clone has only the last ones, and counting those makes a project look new.
pub(crate) fn full_history(root_dir: &Path, format: &str) -> Option<String> {
    if git_output(root_dir, &["rev-parse", "--is-shallow-repository"])? == "true" {
        return None;
    }
    git_output(root_dir, &["log", &format!("--format={format}")])
}

/// The start of a license file in lowercase, with every run of white space as one space. A checkout
/// can keep anything under that name, so a device or pipe is skipped and a long file is not read
/// whole.
fn license_head(path: &Path) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut start = Vec::new();
    let mut file = fs::File::open(path).ok()?.take(8192);
    file.read_to_end(&mut start).ok()?;
    let text = String::from_utf8_lossy(&start).to_lowercase();
    Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Licenses that name themselves. The GNU licenses mention each other further down, so only a
/// title at the start of the text counts, or one with its date.
const LICENSE_TITLES: [(&str, &str); 25] = [
    ("mit license", "MIT"),
    ("the mit license", "MIT"),
    ("mit no attribution", "MIT-0"),
    ("apache license version 2.0", "Apache-2.0"),
    (
        "gnu affero general public license version 3, 19 november 2007",
        "AGPL-3.0",
    ),
    ("gnu affero general public license version 3", "AGPL-3.0"),
    (
        "gnu lesser general public license version 3, 29 june 2007",
        "LGPL-3.0",
    ),
    ("gnu lesser general public license version 3", "LGPL-3.0"),
    (
        "gnu lesser general public license version 2.1, february 1999",
        "LGPL-2.1",
    ),
    ("gnu lesser general public license version 2.1", "LGPL-2.1"),
    (
        "gnu general public license version 3, 29 june 2007",
        "GPL-3.0",
    ),
    ("gnu general public license version 3", "GPL-3.0"),
    ("gnu general public license version 2, june 1991", "GPL-2.0"),
    ("gnu general public license version 2", "GPL-2.0"),
    ("bsd 2-clause license", "BSD-2-Clause"),
    ("bsd 3-clause license", "BSD-3-Clause"),
    ("isc license", "ISC"),
    ("boost software license - version 1.0", "BSL-1.0"),
    ("mozilla public license version 1.1", "MPL-1.1"),
    ("mozilla public license version 2.0", "MPL-2.0"),
    ("mozilla public license, version 2.0", "MPL-2.0"),
    ("eclipse public license - v 2.0", "EPL-2.0"),
    ("european union public licence v. 1.2", "EUPL-1.2"),
    ("cc0 1.0 universal", "CC0-1.0"),
    ("creative commons legal code cc0 1.0 universal", "CC0-1.0"),
];

/// The SPDX identifier of a license text, or `None` when it is not one of the well-known ones.
fn identify_license(text: &str) -> Option<&'static str> {
    let has = |part: &str| text.contains(part);
    let title = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    let at_start = LICENSE_TITLES
        .iter()
        .find(|(name, _)| title.starts_with(name));
    let dated = || {
        let mut found = LICENSE_TITLES
            .iter()
            .filter(|(name, _)| name.contains(", ") && name.ends_with(char::is_numeric))
            .filter(|(name, _)| has(name));
        // Two of them are two licenses, and the choice between those is not made here.
        found.next().filter(|_| found.next().is_none())
    };
    if let Some((_, id)) = at_start.or_else(dated) {
        return Some(id);
    }

    // Without a title the terms decide. Similar licenses differ in one condition.
    if has(
        "permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files",
    ) {
        let keeps_notice = has("the above copyright notice and this permission notice");
        return keeps_notice.then_some("MIT");
    }
    if has("redistribution and use in source and binary forms, with or without modification")
        && has("this software is provided by")
    {
        return match (has("all advertising materials"), has("neither the name")) {
            (true, _) => Some("BSD-4-Clause"),
            (false, true) => Some("BSD-3-Clause"),
            (false, false) => Some("BSD-2-Clause"),
        };
    }
    if has("this is free and unencumbered software released into the public domain") {
        return Some("Unlicense");
    }
    None
}

/// The license of a project by its license file: an SPDX identifier, `Custom` for a text that is
/// not recognised, and nothing without a file.
pub fn detect_license(root_dir: &Path) -> String {
    // The terms of the LGPL come as an addition to those of the GPL, in a file of their own.
    for candidate in [
        "COPYING.LESSER",
        "LICENSE",
        "LICENSE.md",
        "LICENSE.txt",
        "LICENCE",
        "COPYING",
    ] {
        if let Some(head) = license_head(&root_dir.join(candidate)) {
            return identify_license(&head).unwrap_or("Custom").into();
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
        || full_history(root_dir, "%ct\t%cI\t%ae"),
        || git_output(root_dir, &["tag", "--sort=-creatordate"]).unwrap_or_default(),
    );
    let log_raw = match log_opt {
        Some(s) => s,
        None => {
            // No repository at all, or one whose commits cannot be counted.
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

    /// Run Git without the settings of the account, and return what it prints.
    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.org"])
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    #[test]
    fn a_shallow_clone_shows_no_history() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        git(root, &["init", "--quiet"]);
        let tree = git(root, &["write-tree"]);
        let first = git(root, &["commit-tree", "-m", "first", &tree]);
        let last = git(root, &["commit-tree", "-m", "last", "-p", &first, &tree]);
        git(root, &["update-ref", "HEAD", &last]);
        fs::write(root.join("LICENSE"), "MIT License").unwrap();

        let whole = collect_git_health(root).unwrap();
        assert_eq!((whole.total_commits, whole.author_count), (2, 1));
        assert_eq!(full_history(root, "%ae").unwrap().lines().count(), 2);

        // What `git clone --depth 1` leaves: the last commit, and a note that its parent is missing.
        fs::write(root.join(".git/shallow"), format!("{last}\n")).unwrap();
        assert_eq!(git(root, &["rev-list", "--count", "HEAD"]), "1");
        assert_eq!(full_history(root, "%ae"), None);
        let part = collect_git_health(root).unwrap();
        assert_eq!((part.total_commits, part.author_count), (0, 0));
        assert_eq!(part.license, "MIT");
    }

    #[test]
    fn a_license_is_recognised_from_its_start_alone() {
        let dir = TempDir::new().unwrap();
        let mut text = b"MIT License\n".to_vec();
        text.resize(1 << 20, 0xff);
        fs::write(dir.path().join("LICENSE"), text).unwrap();
        assert_eq!(detect_license(dir.path()), "MIT");
    }

    #[test]
    fn a_license_is_named_only_when_it_is_known() {
        let mit = "Permission is hereby granted, free of charge, to any person obtaining a copy\nof this software and associated documentation files (the \"Software\"), to deal\nin the Software without restriction";
        let notice = "The above copyright notice and this permission notice shall be included";
        let bsd = "Redistribution and use in source and binary forms, with or without\nmodification, are permitted";
        let warranty = "THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS";
        let name = "Neither the name of the project";
        for (text, expected) in [
            (format!("Copyright (c) 2026 Acme\n\n{mit}\n{notice}"), "MIT"),
            (format!("# The MIT License (MIT)\n\n{mit}"), "MIT"),
            ("                    GNU AFFERO GENERAL PUBLIC LICENSE\n                       Version 3, 19 November 2007\n".into(), "AGPL-3.0"),
            ("GNU GENERAL PUBLIC LICENSE\n   Version 2, June 1991\n".into(), "GPL-2.0"),
            ("Widgets is free.\n\nGNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n".into(), "GPL-3.0"),
            ("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n\nThis version incorporates version 3 of the GNU General Public License".into(), "LGPL-3.0"),
            ("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1, February 1999".into(), "LGPL-2.1"),
            ("Apache License\n  Version 2.0, January 2004".into(), "Apache-2.0"),
            (format!("Boost Software License - Version 1.0\n\n{mit}"), "BSL-1.0"),
            (format!("{bsd}\n{name}\n{warranty}"), "BSD-3-Clause"),
            (format!("{bsd}\n{warranty}"), "BSD-2-Clause"),
            (format!("{bsd}\nAll advertising materials\n{name}\n{warranty}"), "BSD-4-Clause"),
            // Texts that only mention a license, or change its terms
            (format!("{mit}, except for commercial use"), "Custom"),
            ("Dual licensed under the MIT License or the Apache License, Version 2.0".into(), "Custom"),
            ("All rights reserved. This is not the MIT License.".into(), "Custom"),
            ("GNU GENERAL PUBLIC LICENSE\nVersion 4, 1 May 2030".into(), "Custom"),
        ] {
            let dir = TempDir::new().unwrap();
            fs::write(dir.path().join("LICENSE"), &text).unwrap();
            assert_eq!(detect_license(dir.path()), expected, "{text}");
        }

        let dir = TempDir::new().unwrap();
        assert_eq!(detect_license(dir.path()), "");
        fs::write(
            dir.path().join("COPYING"),
            "GNU GENERAL PUBLIC LICENSE Version 3",
        )
        .unwrap();
        assert_eq!(detect_license(dir.path()), "GPL-3.0");
        fs::write(
            dir.path().join("COPYING.LESSER"),
            "GNU LESSER GENERAL PUBLIC LICENSE Version 3",
        )
        .unwrap();
        assert_eq!(detect_license(dir.path()), "LGPL-3.0");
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
