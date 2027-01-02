"""Zero-dependency runtime citation codegen (C++20, Rust, Python) and validator."""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any
from urllib.parse import quote

from meerkat.config import CitationsConfig
from meerkat.http import JsonFetcher, fetch_json

_BIBTEX_HEAD_RE = re.compile(r"^@[A-Za-z]+\s*\{\s*[^,\s]+\s*,", re.MULTILINE)
_DOI_RE = re.compile(r"^10\.\d{4,9}/\S+$")
# Control characters, and marks that turn the direction of the text around them.
_NOT_PLAIN_RE = re.compile("[\x00-\x1f\x7f-\x9f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]")
_CPP_KEYWORDS = frozenset(
    """
    alignas alignof and and_eq asm auto bitand bitor bool break case catch char char16_t char32_t
    char8_t class co_await co_return co_yield compl concept const const_cast consteval constexpr
    constinit continue decltype default delete do double dynamic_cast else enum explicit export
    extern false float for friend goto if inline int long mutable namespace new noexcept not not_eq
    nullptr operator or or_eq private protected public register reinterpret_cast requires return
    short signed sizeof static static_assert static_cast struct switch template this thread_local
    throw true try typedef typeid typename union unsigned using virtual void volatile wchar_t while
    xor xor_eq
    """.split()
)
_IDENTIFIER_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
_PLAIN_FILE_NAME_RE = re.compile(r"[^/\\:\x00-\x1f\x7f-\x9f]+")


def _pascal_case(key: str) -> str:
    return "".join(part.capitalize() for part in key.split("_") if part)


def _escape(text: str, other: Callable[[str], str]) -> str:
    """The characters of ``text`` for a string literal.

    ``other`` writes a control character, or a mark that turns the direction of the text around
    it, which can make a line of source code read differently from what the compiler sees. NUL
    ends a string in C, and no reference contains one.
    """
    plain = {"\0": "", "\r": "", "\\": "\\\\", '"': '\\"', "\n": "\\n", "\t": "\\t"}
    return "".join(
        plain[c] if c in plain else other(c) if _NOT_PLAIN_RE.match(c) else c for c in text
    )


def _c_escape(text: str) -> str:
    # C++ allows no universal name for a control character, and an octal escape ends after three
    # digits. The bytes are those of UTF-8, as everywhere else in the literal. Two question marks
    # can start a trigraph.
    escaped = _escape(text, lambda c: "".join(f"\\{byte:03o}" for byte in c.encode()))
    return escaped.replace("??", "?\\?")


def _rust_escape(text: str) -> str:
    return _escape(text, lambda c: f"\\u{{{ord(c):x}}}")


def _cite_key_names(cfg: CitationsConfig) -> list[str]:
    """Return the members of the generated ``CiteKey`` enum, one per entry."""
    # The C++ enum ends with ``Count``, and Rust keeps ``Self`` for itself.
    names: list[str] = []
    for entry in cfg.entries:
        name = _pascal_case(entry.key)
        if not _IDENTIFIER_RE.fullmatch(name):
            raise ValueError(f"citation key {entry.key!r} does not make an enum name")
        if name in {"Count", "Self", *names}:
            raise ValueError(f"citation key {entry.key!r} makes the enum name {name}, which is taken")
        names.append(name)
    return names


def _cpp_namespace(cfg: CitationsConfig, requested: str | None) -> str:
    namespace = requested or f"{cfg.slug.replace('-', '_')}_cite"
    parts = namespace.split("::")
    if not all(_IDENTIFIER_RE.fullmatch(p) and p not in _CPP_KEYWORDS for p in parts):
        raise ValueError(f"C++ namespace {namespace!r} must be identifiers joined by '::'")
    return namespace


def _require_plain_bibtex_filename(cfg: CitationsConfig) -> None:
    """The generated code writes this file into the directory of a run, and nowhere else."""
    name = cfg.bibtex_filename
    if name in (".", "..") or not _PLAIN_FILE_NAME_RE.fullmatch(name):
        raise ValueError(f"bibtex_filename {name!r} must be a plain file name")


def generate_cpp_header(cfg: CitationsConfig, namespace: str | None = None) -> str:
    """Generate a self-contained zero-dep C++20 header with compile-time CiteKey enum."""
    ns = _cpp_namespace(cfg, namespace)
    enum_names = _cite_key_names(cfg)
    _require_plain_bibtex_filename(cfg)
    always_bits = 0
    for idx, e in enumerate(cfg.entries):
        if e.always and idx < 64:
            always_bits |= 1 << idx

    enum_lines = [f"    {name} = {idx}," for idx, name in enumerate(enum_names)]
    entry_lines = []
    for e in cfg.entries:
        entry_lines.append(
            "    CitationEntry{\n"
            f'        "{_c_escape(e.key)}",\n'
            f'        "{_c_escape(e.label)}",\n'
            f'        "{_c_escape(e.doi)}",\n'
            f'        "{_c_escape(e.citation)}",\n'
            f'        "{_c_escape(e.bibtex)}",\n'
            f"        {'true' if e.own else 'false'},\n"
            f"        {'true' if e.always else 'false'},\n"
            "    },"
        )

    n_entries = len(cfg.entries)
    return f"""// Auto-generated by TurtleTech-ehf/meerkat from citations.toml.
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
{chr(10).join(enum_lines)}
    Count = {n_entries}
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

inline constexpr std::array<CitationEntry, {n_entries}> kEntries = {{{{
{chr(10).join(entry_lines)}
}}}};

inline constexpr std::string_view kSoftware = "{_c_escape(cfg.software)}";
inline constexpr std::string_view kEnvDisable = "{_c_escape(cfg.env_disable)}";
inline constexpr std::string_view kBibtexFilename = "{_c_escape(cfg.bibtex_filename)}";
inline constexpr std::string_view kBannerHeader = "{_c_escape(cfg.banner_header)}";

class Registry {{
public:
    static Registry& instance() {{
        static Registry reg;
        return reg;
    }}

    void cite(CiteKey key) noexcept {{
        const auto idx = static_cast<std::size_t>(key);
        if (idx >= {n_entries}) return;
        if constexpr ({n_entries} <= 64) {{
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
        if constexpr ({n_entries} > 64) {{
            std::lock_guard<std::mutex> lock(mu_);
            for (std::size_t i = 0; i < {n_entries}; ++i) {{
                extra_[i] = kEntries[i].always;
            }}
        }}
    }}

    bool is_cited(CiteKey key) const noexcept {{
        const auto idx = static_cast<std::size_t>(key);
        if (idx >= {n_entries}) return false;
        if constexpr ({n_entries} <= 64) {{
            return (mask_.load(std::memory_order_relaxed) & (std::uint64_t{{1}} << idx)) != 0;
        }} else {{
            std::lock_guard<std::mutex> lock(mu_);
            return extra_[idx];
        }}
    }}

    std::vector<const CitationEntry*> active_entries() const {{
        std::vector<const CitationEntry*> out;
        for (std::size_t i = 0; i < {n_entries}; ++i) {{
            if (is_cited(static_cast<CiteKey>(i)) && kEntries[i].always) {{
                out.push_back(&kEntries[i]);
            }}
        }}
        for (std::size_t i = 0; i < {n_entries}; ++i) {{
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
            return v != nullptr && v[0] != '\\0' && std::string_view(v) != "0";
        }};
        return env_truthy("NO_CITE") || env_truthy("RG_NO_CITE") || env_truthy(kEnvDisable.data());
    }}

    std::string format_banner(std::string_view bib_written_path = "") const {{
        const auto entries = active_entries();
        if (entries.empty()) return "";
        std::ostringstream oss;
        oss << "------------------------------------------------------------------------\\n";
        oss << kBannerHeader << "\\n";
        for (const auto* e : entries) {{
            oss << "  [" << e->label << "]  " << e->citation;
            if (!e->doi.empty()) {{
                oss << "  doi:" << e->doi;
            }}
            oss << "\\n";
        }}
        if (!bib_written_path.empty()) {{
            oss << "Full BibTeX written to: " << bib_written_path
                << " (suppress with --no-cite or " << kEnvDisable << "=1)\\n";
        }} else {{
            oss << "(suppress with --no-cite or " << kEnvDisable << "=1)\\n";
        }}
        oss << "------------------------------------------------------------------------\\n";
        return oss.str();
    }}

    std::string format_bibtex() const {{
        const auto entries = active_entries();
        std::ostringstream oss;
        for (const auto* e : entries) {{
            oss << e->bibtex << "\\n\\n";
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
        for (std::size_t i = 0; i < {n_entries}; ++i) {{
            extra_[i] = kEntries[i].always;
        }}
    }}

    std::atomic<std::uint64_t> mask_;
    mutable std::mutex mu_;
    std::array<bool, {n_entries}> extra_{{}};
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
"""


def generate_rust_module(cfg: CitationsConfig) -> str:
    """Generate a self-contained zero-dep Rust module with lock-free AtomicU64 bitmask."""
    if len(cfg.entries) > 64:
        raise ValueError("Rust bitmask codegen currently supports up to 64 citation entries")

    enum_names = _cite_key_names(cfg)
    _require_plain_bibtex_filename(cfg)
    always_bits = 0
    for idx, e in enumerate(cfg.entries):
        if e.always:
            always_bits |= 1 << idx

    enum_lines = [f"    {name} = {idx}," for idx, name in enumerate(enum_names)]
    entry_lines = []
    for e in cfg.entries:
        entry_lines.append(
            "    CitationEntry {\n"
            f'        key: "{_rust_escape(e.key)}",\n'
            f'        label: "{_rust_escape(e.label)}",\n'
            f'        doi: "{_rust_escape(e.doi)}",\n'
            f'        citation: "{_rust_escape(e.citation)}",\n'
            f'        bibtex: "{_rust_escape(e.bibtex)}",\n'
            f"        own: {'true' if e.own else 'false'},\n"
            f"        always: {'true' if e.always else 'false'},\n"
            "    },"
        )

    n_entries = len(cfg.entries)
    return f"""// Auto-generated by TurtleTech-ehf/meerkat from citations.toml.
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
{chr(10).join(enum_lines)}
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

pub const SOFTWARE: &str = "{_rust_escape(cfg.software)}";
pub const ENV_DISABLE: &str = "{_rust_escape(cfg.env_disable)}";
pub const BIBTEX_FILENAME: &str = "{_rust_escape(cfg.bibtex_filename)}";
pub const BANNER_HEADER: &str = "{_rust_escape(cfg.banner_header)}";
const ALWAYS_MASK: u64 = {always_bits}u64;

pub const ENTRIES: [CitationEntry; {n_entries}] = [
{chr(10).join(entry_lines)}
];

static CITED_MASK: AtomicU64 = AtomicU64::new(ALWAYS_MASK);

pub fn cite(key: CiteKey) {{
    let bit = 1u64 << (key as usize);
    if (CITED_MASK.load(Ordering::Relaxed) & bit) == 0 {{
        CITED_MASK.fetch_or(bit, Ordering::Relaxed);
    }}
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
    out.push_str("------------------------------------------------------------------------\\n");
    out.push_str(BANNER_HEADER);
    out.push('\\n');
    for e in entries {{
        out.push_str(&format!("  [{{}}]  {{}}", e.label, e.citation));
        if !e.doi.is_empty() {{
            out.push_str(&format!("  doi:{{}}", e.doi));
        }}
        out.push('\\n');
    }}
    if let Some(p) = bib_written_path {{
        out.push_str(&format!(
            "Full BibTeX written to: {{p}} (suppress with --no-cite or {{ENV_DISABLE}}=1)\\n"
        ));
    }} else {{
        out.push_str(&format!(
            "(suppress with --no-cite or {{ENV_DISABLE}}=1)\\n"
        ));
    }}
    out.push_str("------------------------------------------------------------------------\\n");
    out
}}

pub fn format_bibtex() -> String {{
    let mut out = String::new();
    for e in active_entries() {{
        out.push_str(e.bibtex);
        out.push_str("\\n\\n");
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
"""


def generate_python_module(cfg: CitationsConfig) -> str:
    """Generate a self-contained zero-dep Python runtime citation registry with atexit hook."""
    _require_plain_bibtex_filename(cfg)
    entries_literal = []
    for e in cfg.entries:
        entries_literal.append(
            "    CitationEntry(\n"
            f"        key={e.key!r},\n"
            f"        label={e.label!r},\n"
            f"        doi={e.doi!r},\n"
            f"        citation={e.citation!r},\n"
            f"        bibtex={e.bibtex!r},\n"
            f"        own={e.own!r},\n"
            f"        always={e.always!r},\n"
            f"        trigger={e.trigger!r},\n"
            "    ),"
        )

    return f'''"""Auto-generated by TurtleTech-ehf/meerkat from citations.toml.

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


SOFTWARE = {cfg.software!r}
ENV_DISABLE = {cfg.env_disable!r}
BIBTEX_FILENAME = {cfg.bibtex_filename!r}
BANNER_HEADER = {cfg.banner_header!r}

ENTRIES: tuple[CitationEntry, ...] = (
{chr(10).join(entries_literal)}
)

_BY_KEY: dict[str, CitationEntry] = {{e.key: e for e in ENTRIES}}
_LOCK = threading.Lock()
_CITED: set[str] = set()
_ATEXIT_REGISTERED = False


def cite(key: str) -> None:
    """Record that a method citation key was used during this process."""
    if key not in _BY_KEY:
        raise KeyError(f"unknown citation key {{key!r}} for {{SOFTWARE}}")
    with _LOCK:
        _CITED.add(key)


def reset_citations() -> None:
    """Clear recorded runtime citations (primarily for testing)."""
    with _LOCK:
        _CITED.clear()


def get_citations(include_always: bool = True) -> list[CitationEntry]:
    """Return deduplicated active citations (base entries first, then invoked methods)."""
    with _LOCK:
        cited = set(_CITED)
    if not cited and not include_always:
        return []
    out: list[CitationEntry] = []
    for e in ENTRIES:
        if e.always and (include_always or e.key in cited):
            out.append(e)
    for e in ENTRIES:
        if not e.always and e.key in cited:
            out.append(e)
    return out


def is_suppressed(cli_no_cite: bool = False) -> bool:
    if cli_no_cite:
        return True
    if os.environ.get("PYTEST_CURRENT_TEST"):
        return True
    for var in ("NO_CITE", "RG_NO_CITE", ENV_DISABLE):
        val = os.environ.get(var, "")
        if val and val != "0":
            return True
    return False


def format_banner(bib_written_path: str = "", include_always: bool = True) -> str:
    entries = get_citations(include_always=include_always)
    if not entries:
        return ""
    lines = [
        "------------------------------------------------------------------------",
        BANNER_HEADER,
    ]
    for e in entries:
        doi_part = f"  doi:{{e.doi}}" if e.doi else ""
        lines.append(f"  [{{e.label}}]  {{e.citation}}{{doi_part}}")
    if bib_written_path:
        lines.append(
            f"Full BibTeX written to: {{bib_written_path}} "
            f"(suppress with --no-cite or {{ENV_DISABLE}}=1)"
        )
    else:
        lines.append(f"(suppress with --no-cite or {{ENV_DISABLE}}=1)")
    lines.append("------------------------------------------------------------------------")
    return "\\n".join(lines) + "\\n"


def format_bibtex(include_always: bool = True) -> str:
    return "\\n\\n".join(e.bibtex for e in get_citations(include_always=include_always)) + "\\n"


def write_bibtex(path: str | Path, include_always: bool = True) -> Path:
    target = Path(path)
    target.write_text(format_bibtex(include_always=include_always), encoding="utf-8")
    return target


def emit_citations(
    stream: TextIO | None = None,
    out_dir: str | Path | None = None,
    cli_no_cite: bool = False,
    only_if_invoked: bool = False,
) -> bool:
    if is_suppressed(cli_no_cite):
        return False
    with _LOCK:
        has_invoked = bool(_CITED)
    if only_if_invoked and not has_invoked:
        return False
    bib_note = ""
    if out_dir is not None:
        bib_path = Path(out_dir) / BIBTEX_FILENAME
        write_bibtex(bib_path)
        bib_note = str(bib_path)
    banner = format_banner(bib_written_path=bib_note)
    if not banner:
        return False
    (stream or sys.stderr).write(banner)
    return True


def enable_atexit_citations() -> None:
    """Register once-per-process atexit citation emission (only if cite() was called)."""
    global _ATEXIT_REGISTERED
    if not _ATEXIT_REGISTERED:
        atexit.register(emit_citations, None, None, False, True)
        _ATEXIT_REGISTERED = True


please_cite = cite
'''


def check_citations(
    cfg: CitationsConfig,
    online: bool = False,
    fetcher: JsonFetcher = fetch_json,
) -> list[str]:
    """Validate citation keys, BibTeX syntax, DOI format, and optional Crossref existence."""
    errors: list[str] = []
    if not any(e.always for e in cfg.entries):
        errors.append("no entry has always = true (base software citation should have always = true)")

    for entry in cfg.entries:
        if not _BIBTEX_HEAD_RE.search(entry.bibtex):
            errors.append(f"{entry.key}: bibtex must start with a valid @type{{citekey, header")
        if entry.bibtex.count("{") != entry.bibtex.count("}"):
            errors.append(f"{entry.key}: unbalanced braces in bibtex")
        if entry.doi:
            if not _DOI_RE.match(entry.doi):
                errors.append(f"{entry.key}: invalid DOI format {entry.doi!r}")
            elif online:
                doi = quote(entry.doi, safe="/")
                resp: Any = fetcher(f"https://api.crossref.org/works/{doi}", None, 20)
                if not isinstance(resp, dict) or "message" not in resp:
                    errors.append(f"{entry.key}: DOI {entry.doi!r} not resolved via Crossref")
    return errors
