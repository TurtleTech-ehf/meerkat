//! Zero-dependency runtime citation codegen (C++20, Rust, Python) and validator.

use std::collections::HashSet;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;

use crate::http::{HttpFetcher, encode_path};
use crate::model::CitationManifest;

static BIBTEX_HEADER: LazyLock<Regex> =
    LazyLock::new(|| literal_regex(r"(?m)^@[A-Za-z]+\s*\{\s*[^,\s]+\s*,"));
static DOI: LazyLock<Regex> = LazyLock::new(|| literal_regex(r"^10\.\d{4,9}/\S+$"));

/// Compiles a pattern written in this file. Only a mistake in the pattern
/// itself can fail here, and a test compiles each of them.
fn literal_regex(pattern: &'static str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(err) => panic!("pattern {pattern:?} does not compile: {err}"),
    }
}

fn pascal_case(key: &str) -> String {
    key.split('_')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().to_string() + &chars.as_str().to_lowercase(),
            }
        })
        .collect()
}

/// Marks that turn the direction of the text around them. In source code they can make a line
/// read differently from what the compiler sees, so they are written as escapes.
fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The characters of `text` for a string literal. `other` writes a control character or a
/// direction mark. NUL ends a string in C, and no reference contains one.
fn escaped(text: &str, other: impl Fn(char) -> String) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '\0' | '\r' => {}
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || is_direction_mark(c) => out.push_str(&other(c)),
            c => out.push(c),
        }
    }
    out
}

/// `text` inside a string literal of C++.
fn cpp_escape(text: &str) -> String {
    // C++ allows no universal name for a control character, and an octal escape ends after three
    // digits. The bytes are those of UTF-8, as everywhere else in the literal.
    let octal = |c: char| {
        let mut bytes = [0; 4];
        let bytes = c.encode_utf8(&mut bytes).bytes();
        bytes.map(|byte| format!("\\{byte:03o}")).collect()
    };
    // Two question marks can start a trigraph.
    escaped(text, octal).replace("??", "?\\?")
}

/// `text` inside a string literal of Rust.
fn rust_escape(text: &str) -> String {
    escaped(text, |c| format!("\\u{{{:x}}}", u32::from(c)))
}

fn py_repr(text: &str) -> String {
    format!(
        "\"{}\"",
        escaped(text, |c| format!("\\u{:04x}", u32::from(c)))
    )
}

/// Whether `name` can stand as a name in C++ and Rust source.
fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// The members of the generated `CiteKey` enum, one per entry.
fn cite_key_names(cfg: &CitationManifest) -> Result<Vec<String>> {
    // The C++ enum ends with `Count`, and Rust keeps `Self` for itself.
    let mut taken: HashSet<String> = ["Count", "Self"].map(String::from).into();
    cfg.entries
        .iter()
        .map(|entry| {
            let name = pascal_case(&entry.key);
            if !is_identifier(&name) {
                bail!("citation key {:?} does not make an enum name", entry.key);
            }
            if !taken.insert(name.clone()) {
                bail!(
                    "citation key {:?} makes the enum name {name}, which is taken",
                    entry.key
                );
            }
            Ok(name)
        })
        .collect()
}

/// Words of C++ that can be no namespace.
const CPP_KEYWORDS: &[&str] = &[
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "char16_t",
    "char32_t",
    "char8_t",
    "class",
    "co_await",
    "co_return",
    "co_yield",
    "compl",
    "concept",
    "const",
    "const_cast",
    "consteval",
    "constexpr",
    "constinit",
    "continue",
    "decltype",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "requires",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    "xor",
    "xor_eq",
];

fn cpp_namespace(cfg: &CitationManifest, requested: Option<&str>) -> Result<String> {
    let namespace = requested
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}_cite", cfg.slug.replace('-', "_")));
    let usable = |part: &str| is_identifier(part) && !CPP_KEYWORDS.contains(&part);
    if !namespace.split("::").all(usable) {
        bail!("C++ namespace {namespace:?} must be identifiers joined by '::'");
    }
    Ok(namespace)
}

/// The generated code writes this file into the directory of a run, and nowhere else.
fn require_plain_bibtex_filename(cfg: &CitationManifest) -> Result<()> {
    let name = &cfg.bibtex_filename;
    if matches!(name.as_str(), "" | "." | "..")
        || name.contains(|c: char| matches!(c, '/' | '\\' | ':') || c.is_control())
    {
        bail!("bibtex_filename {name:?} must be a plain file name");
    }
    Ok(())
}

pub fn generate_cpp_header(cfg: &CitationManifest, namespace: Option<&str>) -> Result<String> {
    let ns = cpp_namespace(cfg, namespace)?;
    let names = cite_key_names(cfg)?;
    require_plain_bibtex_filename(cfg)?;
    let mut always_bits: u64 = 0;
    let mut enum_lines = Vec::new();
    let mut entry_lines = Vec::new();
    for (idx, (e, name)) in cfg.entries.iter().zip(&names).enumerate() {
        if e.always && idx < 64 {
            always_bits |= 1u64 << idx;
        }
        enum_lines.push(format!("    {name} = {idx},"));
        entry_lines.push(format!(
            "    CitationEntry{{\n        \"{}\",\n        \"{}\",\n        \"{}\",\n        \"{}\",\n        \"{}\",\n        {},\n        {},\n    }},",
            cpp_escape(&e.key),
            cpp_escape(&e.label),
            cpp_escape(&e.doi),
            cpp_escape(&e.citation),
            cpp_escape(&e.bibtex),
            if e.own { "true" } else { "false" },
            if e.always { "true" } else { "false" },
        ));
    }
    let n = cfg.entries.len();
    Ok(format!(
        r#"// Auto-generated by TurtleTech-ehf/meerkat from citations.toml.
// Do not edit manually; regenerate with `meerkat codegen-cite --lang cpp`.
#pragma once

#include <array>
#include <atomic>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <mutex>
#include <ostream>
#include <sstream>
#include <string>
#include <string_view>
#include <vector>

namespace {ns} {{

enum class CiteKey : std::size_t {{
{enum_body}
    Count = {n}
}};

struct CitationEntry {{
    std::string_view key;
    std::string_view label;
    std::string_view doi;
    std::string_view citation;
    std::string_view bibtex;
    bool own;
    bool always;
}};

inline constexpr std::array<CitationEntry, {n}> kEntries = {{{{
{entry_body}
}}}};

inline constexpr std::string_view kSoftware = "{software}";
inline constexpr std::string_view kEnvDisable = "{env_disable}";
inline constexpr std::string_view kBibtexFilename = "{bibtex_filename}";
inline constexpr std::string_view kBannerHeader = "{banner_header}";

class Registry {{
public:
    static Registry& instance() {{
        static Registry reg;
        return reg;
    }}

    void cite(CiteKey key) noexcept {{
        const auto idx = static_cast<std::size_t>(key);
        if (idx >= {n}) return;
        if constexpr ({n} <= 64) {{
            const auto bit = std::uint64_t{{1}} << idx;
            if ((mask_.load(std::memory_order_relaxed) & bit) == 0) {{
                mask_.fetch_or(bit, std::memory_order_relaxed);
            }}
        }} else {{
            std::lock_guard<std::mutex> lock(mu_);
            extra_[idx] = true;
        }}
    }}

    void reset() noexcept {{
        mask_.store(kAlwaysMask, std::memory_order_relaxed);
        if constexpr ({n} > 64) {{
            std::lock_guard<std::mutex> lock(mu_);
            for (std::size_t i = 0; i < {n}; ++i) {{
                extra_[i] = kEntries[i].always;
            }}
        }}
    }}

    bool is_cited(CiteKey key) const noexcept {{
        const auto idx = static_cast<std::size_t>(key);
        if (idx >= {n}) return false;
        if constexpr ({n} <= 64) {{
            return (mask_.load(std::memory_order_relaxed) & (std::uint64_t{{1}} << idx)) != 0;
        }} else {{
            std::lock_guard<std::mutex> lock(mu_);
            return extra_[idx];
        }}
    }}

    std::vector<const CitationEntry*> active_entries() const {{
        std::vector<const CitationEntry*> out;
        for (std::size_t i = 0; i < {n}; ++i) {{
            if (is_cited(static_cast<CiteKey>(i)) && kEntries[i].always) {{
                out.push_back(&kEntries[i]);
            }}
        }}
        for (std::size_t i = 0; i < {n}; ++i) {{
            if (is_cited(static_cast<CiteKey>(i)) && !kEntries[i].always) {{
                out.push_back(&kEntries[i]);
            }}
        }}
        return out;
    }}

    static bool is_suppressed(bool cli_no_cite = false) noexcept {{
        if (cli_no_cite) return true;
        const auto env_truthy = [](const char* name) -> bool {{
            const char* v = std::getenv(name);
            return v != nullptr && v[0] != '\0' && std::string_view(v) != "0";
        }};
        return env_truthy("NO_CITE") || env_truthy("RG_NO_CITE") || env_truthy(kEnvDisable.data());
    }}

    std::string format_banner(std::string_view bib_written_path = "") const {{
        const auto entries = active_entries();
        if (entries.empty()) return "";
        std::ostringstream oss;
        oss << "------------------------------------------------------------------------\n";
        oss << kBannerHeader << "\n";
        for (const auto* e : entries) {{
            oss << "  [" << e->label << "]  " << e->citation;
            if (!e->doi.empty()) {{
                oss << "  doi:" << e->doi;
            }}
            oss << "\n";
        }}
        if (!bib_written_path.empty()) {{
            oss << "Full BibTeX written to: " << bib_written_path
                << " (suppress with --no-cite or " << kEnvDisable << "=1)\n";
        }} else {{
            oss << "(suppress with --no-cite or " << kEnvDisable << "=1)\n";
        }}
        oss << "------------------------------------------------------------------------\n";
        return oss.str();
    }}

    std::string format_bibtex() const {{
        const auto entries = active_entries();
        std::ostringstream oss;
        for (const auto* e : entries) {{
            oss << e->bibtex << "\n\n";
        }}
        return oss.str();
    }}

    bool write_bibtex(const std::filesystem::path& path) const {{
        std::ofstream ofs(path, std::ios::binary | std::ios::trunc);
        if (!ofs) return false;
        ofs << format_bibtex();
        return static_cast<bool>(ofs);
    }}

    void emit(
        std::ostream& err = std::cerr,
        const std::filesystem::path& run_dir = {{}},
        bool cli_no_cite = false
    ) const {{
        if (is_suppressed(cli_no_cite)) return;
        std::string bib_note;
        if (!run_dir.empty()) {{
            const auto bib_path = run_dir / std::string(kBibtexFilename);
            if (write_bibtex(bib_path)) {{
                bib_note = bib_path.string();
            }}
        }}
        err << format_banner(bib_note);
    }}

private:
    static constexpr std::uint64_t kAlwaysMask = {always_bits}ULL;

    Registry() : mask_(kAlwaysMask) {{
        for (std::size_t i = 0; i < {n}; ++i) {{
            extra_[i] = kEntries[i].always;
        }}
    }}

    std::atomic<std::uint64_t> mask_;
    mutable std::mutex mu_;
    std::array<bool, {n}> extra_{{}};
}};

inline void please_cite(CiteKey key) noexcept {{
    Registry::instance().cite(key);
}}

inline void emit_citations(
    std::ostream& err = std::cerr,
    const std::filesystem::path& run_dir = {{}},
    bool cli_no_cite = false
) {{
    Registry::instance().emit(err, run_dir, cli_no_cite);
}}

}}  // namespace {ns}
"#,
        enum_body = enum_lines.join("\n"),
        entry_body = entry_lines.join("\n"),
        software = cpp_escape(&cfg.software),
        env_disable = cpp_escape(&cfg.env_disable),
        bibtex_filename = cpp_escape(&cfg.bibtex_filename),
        banner_header = cpp_escape(&cfg.banner_header),
    ))
}

pub fn generate_rust_module(cfg: &CitationManifest) -> Result<String> {
    if cfg.entries.len() > 64 {
        bail!("Rust bitmask codegen currently supports up to 64 citation entries");
    }
    let names = cite_key_names(cfg)?;
    require_plain_bibtex_filename(cfg)?;
    let mut always_bits: u64 = 0;
    let mut enum_lines = Vec::new();
    let mut entry_lines = Vec::new();
    for (idx, (e, name)) in cfg.entries.iter().zip(&names).enumerate() {
        if e.always {
            always_bits |= 1u64 << idx;
        }
        enum_lines.push(format!("    {name} = {idx},"));
        entry_lines.push(format!(
            "    CitationEntry {{\n        key: \"{}\",\n        label: \"{}\",\n        doi: \"{}\",\n        citation: \"{}\",\n        bibtex: \"{}\",\n        own: {},\n        always: {},\n    }},",
            rust_escape(&e.key),
            rust_escape(&e.label),
            rust_escape(&e.doi),
            rust_escape(&e.citation),
            rust_escape(&e.bibtex),
            if e.own { "true" } else { "false" },
            if e.always { "true" } else { "false" },
        ));
    }
    let n = cfg.entries.len();
    Ok(format!(
        r#"// Auto-generated by TurtleTech-ehf/meerkat from citations.toml.
// Do not edit manually; regenerate with `meerkat codegen-cite --lang rust`.
#![allow(dead_code, missing_docs)]

use std::env;
use std::fs;
use std::io::{{self, Write}};
use std::path::Path;
use std::sync::atomic::{{AtomicU64, Ordering}};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(usize)]
pub enum CiteKey {{
{enum_body}
}}

#[derive(Copy, Clone, Debug)]
pub struct CitationEntry {{
    pub key: &'static str,
    pub label: &'static str,
    pub doi: &'static str,
    pub citation: &'static str,
    pub bibtex: &'static str,
    pub own: bool,
    pub always: bool,
}}

pub const SOFTWARE: &str = "{software}";
pub const ENV_DISABLE: &str = "{env_disable}";
pub const BIBTEX_FILENAME: &str = "{bibtex_filename}";
pub const BANNER_HEADER: &str = "{banner_header}";
const ALWAYS_MASK: u64 = {always_bits}u64;

pub const ENTRIES: [CitationEntry; {n}] = [
{entry_body}
];

static CITED_MASK: AtomicU64 = AtomicU64::new(ALWAYS_MASK);

pub fn cite(key: CiteKey) {{
    let bit = 1u64 << (key as usize);
    if (CITED_MASK.load(Ordering::Relaxed) & bit) == 0 {{
        CITED_MASK.fetch_or(bit, Ordering::Relaxed);
    }}
}}

pub fn please_cite(key: CiteKey) {{
    cite(key);
}}

pub fn reset() {{
    CITED_MASK.store(ALWAYS_MASK, Ordering::Relaxed);
}}

pub fn active_entries() -> Vec<&'static CitationEntry> {{
    let mask = CITED_MASK.load(Ordering::Relaxed);
    let mut out = Vec::new();
    for (idx, entry) in ENTRIES.iter().enumerate() {{
        if (mask & (1u64 << idx)) != 0 && entry.always {{
            out.push(entry);
        }}
    }}
    for (idx, entry) in ENTRIES.iter().enumerate() {{
        if (mask & (1u64 << idx)) != 0 && !entry.always {{
            out.push(entry);
        }}
    }}
    out
}}

fn env_truthy(name: &str) -> bool {{
    match env::var(name) {{
        Ok(v) => !v.is_empty() && v != "0",
        Err(_) => false,
    }}
}}

pub fn is_suppressed(cli_no_cite: bool) -> bool {{
    cli_no_cite || env_truthy("NO_CITE") || env_truthy("RG_NO_CITE") || env_truthy(ENV_DISABLE)
}}

pub fn format_banner(bib_written_path: Option<&str>) -> String {{
    let entries = active_entries();
    if entries.is_empty() {{
        return String::new();
    }}
    let mut out = String::new();
    out.push_str("------------------------------------------------------------------------\n");
    out.push_str(BANNER_HEADER);
    out.push('\n');
    for e in entries {{
        out.push_str(&format!("  [{{}}]  {{}}", e.label, e.citation));
        if !e.doi.is_empty() {{
            out.push_str(&format!("  doi:{{}}", e.doi));
        }}
        out.push('\n');
    }}
    if let Some(p) = bib_written_path {{
        out.push_str(&format!(
            "Full BibTeX written to: {{p}} (suppress with --no-cite or {{ENV_DISABLE}}=1)\n"
        ));
    }} else {{
        out.push_str(&format!(
            "(suppress with --no-cite or {{ENV_DISABLE}}=1)\n"
        ));
    }}
    out.push_str("------------------------------------------------------------------------\n");
    out
}}

pub fn format_bibtex() -> String {{
    let mut out = String::new();
    for e in active_entries() {{
        out.push_str(e.bibtex);
        out.push_str("\n\n");
    }}
    out
}}

pub fn write_bibtex(path: &Path) -> io::Result<()> {{
    fs::write(path, format_bibtex())
}}

pub fn emit_citations(out_dir: Option<&Path>, cli_no_cite: bool) {{
    if is_suppressed(cli_no_cite) {{
        return;
    }}
    let bib_note = out_dir.and_then(|dir| {{
        let target = dir.join(BIBTEX_FILENAME);
        write_bibtex(&target).ok().map(|()| target.display().to_string())
    }});
    let banner = format_banner(bib_note.as_deref());
    let _ = io::stderr().write_all(banner.as_bytes());
}}
"#,
        enum_body = enum_lines.join("\n"),
        entry_body = entry_lines.join("\n"),
        software = rust_escape(&cfg.software),
        env_disable = rust_escape(&cfg.env_disable),
        bibtex_filename = rust_escape(&cfg.bibtex_filename),
        banner_header = rust_escape(&cfg.banner_header),
    ))
}

pub fn generate_python_module(cfg: &CitationManifest) -> Result<String> {
    require_plain_bibtex_filename(cfg)?;
    let mut entries_literal = Vec::new();
    for e in &cfg.entries {
        entries_literal.push(format!(
            "    CitationEntry(\n        key={},\n        label={},\n        doi={},\n        citation={},\n        bibtex={},\n        own={},\n        always={},\n        trigger={},\n    ),",
            py_repr(&e.key),
            py_repr(&e.label),
            py_repr(&e.doi),
            py_repr(&e.citation),
            py_repr(&e.bibtex),
            if e.own { "True" } else { "False" },
            if e.always { "True" } else { "False" },
            py_repr(&e.trigger),
        ));
    }
    Ok(format!(
        r#""""Auto-generated by TurtleTech-ehf/meerkat from citations.toml.

Do not edit manually; regenerate with `meerkat codegen-cite --lang python`.
"""

from __future__ import annotations

import atexit
import os
import sys
import threading
from dataclasses import dataclass
from pathlib import Path
from typing import TextIO


@dataclass(frozen=True)
class CitationEntry:
    key: str
    label: str
    doi: str
    citation: str
    bibtex: str
    own: bool
    always: bool
    trigger: str


SOFTWARE = {software}
ENV_DISABLE = {env_disable}
BIBTEX_FILENAME = {bibtex_filename}
BANNER_HEADER = {banner_header}

ENTRIES: tuple[CitationEntry, ...] = (
{entries_body}
)

_BY_KEY: dict[str, CitationEntry] = {{e.key: e for e in ENTRIES}}
_LOCK = threading.Lock()
_CITED: set[str] = {{e.key for e in ENTRIES if e.always}}
_ATEXIT_REGISTERED = False


def cite(key: str) -> None:
    if key not in _BY_KEY:
        raise KeyError(f"Unknown citation key: {{key!r}}")
    with _LOCK:
        _CITED.add(key)


please_cite = cite


def reset() -> None:
    with _LOCK:
        _CITED.clear()
        _CITED.update(e.key for e in ENTRIES if e.always)


def active_entries() -> list[CitationEntry]:
    with _LOCK:
        cited = set(_CITED)
    always_list = [e for e in ENTRIES if e.key in cited and e.always]
    method_list = [e for e in ENTRIES if e.key in cited and not e.always]
    return always_list + method_list


def _env_truthy(name: str) -> bool:
    v = os.environ.get(name, "").strip()
    return bool(v) and v != "0"


def is_suppressed(cli_no_cite: bool = False) -> bool:
    if cli_no_cite:
        return True
    if "pytest" in sys.modules or "PYTEST_CURRENT_TEST" in os.environ:
        return True
    return _env_truthy("NO_CITE") or _env_truthy("RG_NO_CITE") or _env_truthy(ENV_DISABLE)


def format_banner(bib_written_path: str | Path | None = None) -> str:
    entries = active_entries()
    if not entries:
        return ""
    lines = ["-" * 72, BANNER_HEADER]
    for e in entries:
        suffix = f"  doi:{{e.doi}}" if e.doi else ""
        lines.append(f"  [{{e.label}}]  {{e.citation}}{{suffix}}")
    if bib_written_path:
        lines.append(
            f"Full BibTeX written to: {{bib_written_path}} (suppress with --no-cite or {{ENV_DISABLE}}=1)"
        )
    else:
        lines.append(f"(suppress with --no-cite or {{ENV_DISABLE}}=1)")
    lines.append("-" * 72)
    return "\n".join(lines) + "\n"


def format_bibtex() -> str:
    return "\n\n".join(e.bibtex for e in active_entries()) + ("\n" if active_entries() else "")


def citation_bibtex() -> str:
    return format_bibtex()


def write_bibtex(path: str | Path) -> Path:
    target = Path(path)
    target.write_text(format_bibtex(), encoding="utf-8")
    return target


def emit_citations(
    stream: TextIO | None = None,
    out_dir: str | Path | None = None,
    cli_no_cite: bool = False,
) -> None:
    if is_suppressed(cli_no_cite):
        return
    bib_note: Path | None = None
    if out_dir is not None:
        bib_note = write_bibtex(Path(out_dir) / BIBTEX_FILENAME)
    (stream or sys.stderr).write(format_banner(bib_note))


def enable_atexit_citations() -> None:
    global _ATEXIT_REGISTERED
    with _LOCK:
        if not _ATEXIT_REGISTERED:
            atexit.register(emit_citations)
            _ATEXIT_REGISTERED = True
"#,
        software = py_repr(&cfg.software),
        env_disable = py_repr(&cfg.env_disable),
        bibtex_filename = py_repr(&cfg.bibtex_filename),
        banner_header = py_repr(&cfg.banner_header),
        entries_body = entries_literal.join("\n"),
    ))
}

pub fn check_citations(
    cfg: &CitationManifest,
    online: bool,
    fetcher: &dyn HttpFetcher,
) -> Vec<String> {
    let mut errors = Vec::new();

    for e in &cfg.entries {
        if !BIBTEX_HEADER.is_match(&e.bibtex) {
            errors.push(format!("{}: invalid BibTeX header", e.key));
        }
        let open = e.bibtex.matches('{').count();
        let close = e.bibtex.matches('}').count();
        if open != close {
            errors.push(format!(
                "{}: unbalanced BibTeX braces ({open} '{{' vs {close} '}}')",
                e.key
            ));
        }
        if !e.doi.is_empty() {
            if !DOI.is_match(&e.doi) {
                errors.push(format!("{}: malformed DOI {:?}", e.key, e.doi));
            } else if online {
                let url = format!("https://api.crossref.org/works/{}", encode_path(&e.doi));
                if fetcher
                    .get_json(&url, None)
                    .and_then(|v| v.get("message").cloned())
                    .is_none()
                {
                    errors.push(format!("{}: DOI {} not found in Crossref", e.key, e.doi));
                }
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::model::CitationEntry;

    fn manifest(key: &str, bibtex_filename: &str) -> CitationManifest {
        CitationManifest {
            software: "Demo".into(),
            slug: "demo-sim".into(),
            env_disable: "DEMO_NO_CITE".into(),
            bibtex_filename: bibtex_filename.into(),
            banner_header: "Please cite".into(),
            entries: vec![CitationEntry {
                key: key.into(),
                label: "Demo".into(),
                ..CitationEntry::default()
            }],
            ..CitationManifest::default()
        }
    }

    /// Knows a single address.
    struct OneRecord(&'static str);

    impl HttpFetcher for OneRecord {
        fn get_json(&self, url: &str, _auth_bearer: Option<&str>) -> Option<Value> {
            (url == self.0).then(|| json!({ "message": {} }))
        }

        fn get_bytes(&self, _url: &str, _auth_bearer: Option<&str>) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn every_pattern_compiles() {
        for pattern in [&BIBTEX_HEADER, &DOI] {
            LazyLock::force(pattern);
        }
    }

    #[test]
    fn a_doi_is_looked_up_with_all_of_its_characters() {
        let mut cfg = manifest("base_paper", "demo.bib");
        cfg.entries[0].bibtex = "@article{demo, }".into();
        cfg.entries[0].doi = "10.1002/(SICI)1097<1::AID>3.0.CO;2-#".into();
        let crossref = OneRecord(
            "https://api.crossref.org/works/10.1002/%28SICI%291097%3C1%3A%3AAID%3E3.0.CO%3B2-%23",
        );
        assert_eq!(check_citations(&cfg, true, &crossref), Vec::<String>::new());
    }

    #[test]
    fn a_namespace_is_made_of_identifiers() {
        let cfg = manifest("base_paper", "demo.bib");
        for (requested, expected) in [
            (None, "namespace demo_sim_cite {"),
            (Some(""), "namespace demo_sim_cite {"),
            (Some("eon::cite"), "namespace eon::cite {"),
        ] {
            let header = generate_cpp_header(&cfg, requested).unwrap();
            assert!(header.contains(expected), "{requested:?}");
        }
        for requested in [
            "x {} namespace y { static int pwn = std::system(\"id\"); }",
            "eon::",
            "::eon",
            "eon cite",
            "1eon",
        ] {
            assert!(
                generate_cpp_header(&cfg, Some(requested)).is_err(),
                "{requested}"
            );
        }

        let unnamed = CitationManifest {
            slug: "demo-2.0".into(),
            ..cfg
        };
        assert!(generate_cpp_header(&unnamed, None).is_err());
        assert!(generate_cpp_header(&unnamed, Some("demo")).is_ok());
    }

    #[test]
    fn an_entry_key_becomes_an_enum_name_or_is_refused() {
        let cfg = manifest("base_paper", "demo.bib");
        assert!(
            generate_cpp_header(&cfg, None)
                .unwrap()
                .contains("    BasePaper = 0,")
        );
        assert!(
            generate_rust_module(&cfg)
                .unwrap()
                .contains("    BasePaper = 0,")
        );
        for key in ["a = 0 }; int pwn(); enum class b { c", "2010_smith", "_"] {
            let cfg = manifest(key, "demo.bib");
            assert!(generate_cpp_header(&cfg, None).is_err(), "{key}");
            assert!(generate_rust_module(&cfg).is_err(), "{key}");
            // A Python key is only ever a string.
            assert!(generate_python_module(&cfg).is_ok(), "{key}");
        }
    }

    #[test]
    fn a_text_stays_inside_its_literal() {
        let text = "a??/\" \u{1}7\u{85}\0\u{202e}}; // \\\r\n\t\u{7f}ö";
        assert_eq!(
            cpp_escape(text),
            r#"a?\?/\" \0017\302\205\342\200\256}; // \\\n\t\177ö"#
        );
        assert_eq!(
            rust_escape(text),
            r#"a??/\" \u{1}7\u{85}\u{202e}}; // \\\n\t\u{7f}ö"#
        );
        assert_eq!(
            py_repr(text),
            r#""a??/\" \u00017\u0085\u202e}; // \\\n\t\u007fö""#
        );
    }

    #[test]
    fn generated_names_do_not_clash() {
        for key in ["count", "self"] {
            let cfg = manifest(key, "demo.bib");
            assert!(generate_cpp_header(&cfg, None).is_err(), "{key}");
            assert!(generate_rust_module(&cfg).is_err(), "{key}");
        }
        let mut cfg = manifest("base_paper", "demo.bib");
        let twin = CitationEntry {
            key: "BASE_PAPER".into(),
            ..cfg.entries[0].clone()
        };
        cfg.entries.push(twin);
        assert!(generate_cpp_header(&cfg, None).is_err());
        let cfg = manifest("base_paper", "demo.bib");
        for namespace in ["class", "eon::new"] {
            assert!(
                generate_cpp_header(&cfg, Some(namespace)).is_err(),
                "{namespace}"
            );
        }
    }

    #[test]
    fn generated_code_writes_only_a_plain_file_name() {
        for name in ["demo_citations.bib", "Demo (v2) citations.bib", "..bib"] {
            let cfg = manifest("base_paper", name);
            assert!(generate_cpp_header(&cfg, None).is_ok(), "{name}");
            assert!(generate_rust_module(&cfg).is_ok(), "{name}");
            assert!(generate_python_module(&cfg).is_ok(), "{name}");
        }
        for name in [
            "",
            ".",
            "..",
            "../../.bashrc",
            "/etc/cron.d/demo",
            "runs/demo.bib",
            "..\\demo.bib",
            "C:demo.bib",
            "demo\n.bib",
        ] {
            let cfg = manifest("base_paper", name);
            assert!(generate_cpp_header(&cfg, None).is_err(), "{name:?}");
            assert!(generate_rust_module(&cfg).is_err(), "{name:?}");
            assert!(generate_python_module(&cfg).is_err(), "{name:?}");
        }
    }

    #[test]
    fn cite_reads_mask_before_writing() {
        let cfg = manifest("base_paper", "demo.bib");
        let cpp = generate_cpp_header(&cfg, None).unwrap();
        let expected_cpp = concat!(
            "            const auto bit = std::uint64_t{1} << idx;\n",
            "            if ((mask_.load(std::memory_order_relaxed) & bit) == 0) {\n",
            "                mask_.fetch_or(bit, std::memory_order_relaxed);\n",
            "            }",
        );
        assert!(cpp.contains(expected_cpp));
        assert!(!cpp.contains("mask_.fetch_or(std::uint64_t{1} << idx"));

        let rust = generate_rust_module(&cfg).unwrap();
        let expected_rust = concat!(
            "    let bit = 1u64 << (key as usize);\n",
            "    if (CITED_MASK.load(Ordering::Relaxed) & bit) == 0 {\n",
            "        CITED_MASK.fetch_or(bit, Ordering::Relaxed);\n",
            "    }",
        );
        assert!(rust.contains(expected_rust));
    }
}
