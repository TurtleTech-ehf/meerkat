"""Compile-and-run smoke tests for C++20, Rust, and Python runtime citation codegen."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path

import pytest

from meerkat.cite_codegen import (
    check_citations,
    generate_cpp_header,
    generate_python_module,
    generate_rust_module,
)
from meerkat.config import CitationsConfig, load_citations_config

SAMPLE_TOML = """
schema_version = 1

[meta]
software = "DemoSim"
slug = "demosim"
env_disable = "DEMOSIM_NO_CITE"
bibtex_filename = "demosim_citations.bib"

[[entries]]
key = "base"
label = "DemoSim"
own = true
always = true
doi = "10.1000/demosim.2026"
citation = "Author et al., J. Comp. Chem. (2026)"
bibtex = '''@article{demosim2026,
  author = {Author, A.},
  title  = {DemoSim},
  year   = {2026},
  doi    = {10.1000/demosim.2026}
}'''

[[entries]]
key = "gpr_dimer"
label = "GPR-Dimer"
own = true
always = false
trigger = "saddle.method = gpr_dimer"
doi = "10.1063/5.0251754"
citation = "Goswami et al., JCTC (2025)"
bibtex = '''@article{goswami2025gpr,
  author = {Goswami, Rohit},
  title  = {GPR-Dimer},
  year   = {2025},
  doi    = {10.1063/5.0251754}
}'''

[[entries]]
key = "lbfgs"
label = "L-BFGS"
own = false
always = false
trigger = "optimizer = lbfgs"
doi = "10.1007/BF01589116"
citation = "Liu and Nocedal, Math. Program. 45, 503 (1989)"
bibtex = '''@article{liu1989lbfgs,
  author = {Liu, Dong C. and Nocedal, Jorge},
  title  = {On the limited memory BFGS method},
  year   = {1989},
  doi    = {10.1007/BF01589116}
}'''
"""


def _load_sample(tmp_path: Path) -> CitationsConfig:
    p = tmp_path / "citations.toml"
    p.write_text(SAMPLE_TOML, encoding="utf-8")
    return load_citations_config(p)


def test_check_citations_validates_syntax_and_online_doi(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    assert check_citations(cfg, online=False) == []
    errs = check_citations(
        cfg,
        online=True,
        fetcher=lambda u, _h, _t: {"message": {}} if "5.0251754" in u else None,
    )
    assert len(errs) == 2


def test_a_doi_is_looked_up_with_all_of_its_characters(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    doi = "10.1002/(SICI)1097<1::AID>3.0.CO;2-#"
    cfg = replace(cfg, entries=(replace(cfg.entries[0], doi=doi),))
    asked = []

    def fetcher(url: str, *_: object) -> dict[str, object]:
        asked.append(url)
        return {"message": {}}

    assert check_citations(cfg, online=True, fetcher=fetcher) == []
    path = "10.1002/%28SICI%291097%3C1%3A%3AAID%3E3.0.CO%3B2-%23"
    assert asked == [f"https://api.crossref.org/works/{path}"]


@pytest.mark.skipif(shutil.which("g++") is None, reason="g++ not installed")
def test_cpp20_codegen_compiles_and_executes(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    hdr = tmp_path / "citations_registry.hpp"
    hdr.write_text(generate_cpp_header(cfg), encoding="utf-8")

    driver = tmp_path / "main.cpp"
    driver.write_text(
        """
#include "citations_registry.hpp"
#include <cassert>
#include <filesystem>
#include <sstream>

int main(int /*argc*/, char** argv) {
    using namespace demosim_cite;
    // Duplicate calls must deduplicate
    please_cite(CiteKey::Lbfgs);
    please_cite(CiteKey::GprDimer);
    please_cite(CiteKey::Lbfgs);

    auto active = Registry::instance().active_entries();
    assert(active.size() == 3);
    // Always-on base entry comes first
    assert(active[0]->key == "base");
    assert(active[1]->key == "gpr_dimer");
    assert(active[2]->key == "lbfgs");

    std::filesystem::path run_dir(argv[1]);
    std::ostringstream err;
    emit_citations(err, run_dir, false);
    const std::string text = err.str();
    assert(text.find("[DemoSim]") != std::string::npos);
    assert(text.find("[GPR-Dimer]") != std::string::npos);
    assert(text.find("[L-BFGS]") != std::string::npos);
    assert(std::filesystem::exists(run_dir / "demosim_citations.bib"));

    // Suppressed run produces nothing
    std::ostringstream quiet;
    emit_citations(quiet, {}, true);
    assert(quiet.str().empty());
    return 0;
}
""",
        encoding="utf-8",
    )

    binary = tmp_path / "test_cite_cpp"
    subprocess.run(
        [
            "g++",
            "-std=c++20",
            "-Wall",
            "-Wextra",
            "-Werror",
            str(driver),
            "-I",
            str(tmp_path),
            "-o",
            str(binary),
        ],
        check=True,
    )
    run_dir = tmp_path / "run"
    run_dir.mkdir()
    clean_env = {k: v for k, v in os.environ.items() if "NO_CITE" not in k}
    subprocess.run([str(binary), str(run_dir)], check=True, env=clean_env)
    bib = (run_dir / "demosim_citations.bib").read_text(encoding="utf-8")
    assert "@article{demosim2026" in bib
    assert "@article{goswami2025gpr" in bib
    assert "@article{liu1989lbfgs" in bib


def test_cpp_mask_covers_the_first_64_entries_only(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    entries = tuple(
        replace(cfg.entries[0], key=f"work_{idx}", always=idx in (0, 64)) for idx in range(65)
    )
    assert "kAlwaysMask = 1ULL;" in generate_cpp_header(replace(cfg, entries=entries))


@pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not installed")
def test_rust_codegen_compiles_and_passes_unit_tests(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    mod = tmp_path / "citations_registry.rs"
    mod.write_text(
        generate_rust_module(cfg)
        + """
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_order_and_bibtex() {
        reset();
        cite(CiteKey::Lbfgs);
        cite(CiteKey::GprDimer);
        cite(CiteKey::Lbfgs);
        let active = active_entries();
        assert_eq!(active.len(), 3);
        assert_eq!(active[0].key, "base");
        assert_eq!(active[1].key, "gpr_dimer");
        assert_eq!(active[2].key, "lbfgs");
        let banner = format_banner(None);
        assert!(banner.contains("[DemoSim]"));
        assert!(banner.contains("[GPR-Dimer]"));
        assert!(banner.contains("[L-BFGS]"));
        let bib = format_bibtex();
        assert!(bib.contains("@article{demosim2026"));
        assert!(bib.contains("@article{goswami2025gpr"));
        assert!(is_suppressed(true));
    }
}
""",
        encoding="utf-8",
    )

    test_bin = tmp_path / "test_cite_rs"
    subprocess.run(
        ["rustc", "--edition=2021", "--test", str(mod), "-o", str(test_bin)],
        check=True,
    )
    subprocess.run([str(test_bin)], check=True)


def test_python_codegen_atexit_and_pytest_suppression(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    py_mod = tmp_path / "_citations_registry.py"
    py_mod.write_text(generate_python_module(cfg), encoding="utf-8")

    # Subprocess with cite() called -> emits once on atexit
    clean_env = {
        k: v
        for k, v in os.environ.items()
        if "NO_CITE" not in k and k != "PYTEST_CURRENT_TEST"
    }
    clean_env["PYTHONPATH"] = str(tmp_path)
    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            (
                "import _citations_registry as c; "
                "c.enable_atexit_citations(); "
                "c.cite('gpr_dimer'); c.cite('gpr_dimer'); "
                f"c.write_bibtex({str(tmp_path / 'out.bib')!r})"
            ),
        ],
        capture_output=True,
        text=True,
        env=clean_env,
        check=True,
    )
    assert "[DemoSim]" in proc.stderr
    assert "[GPR-Dimer]" in proc.stderr
    assert "[L-BFGS]" not in proc.stderr
    assert "@article{goswami2025gpr" in (tmp_path / "out.bib").read_text(encoding="utf-8")

    # Subprocess with NO_CITE=1 -> silent stderr
    quiet_env = dict(clean_env, DEMOSIM_NO_CITE="1")
    proc_quiet = subprocess.run(
        [
            sys.executable,
            "-c",
            "import _citations_registry as c; c.enable_atexit_citations(); c.cite('gpr_dimer')",
        ],
        capture_output=True,
        text=True,
        env=quiet_env,
        check=True,
    )
    assert proc_quiet.stderr == ""

    # Subprocess with PYTEST_CURRENT_TEST set -> silent stderr
    pytest_env = dict(clean_env, PYTEST_CURRENT_TEST="tests/test_x.py::test_y")
    proc_pytest = subprocess.run(
        [
            sys.executable,
            "-c",
            "import _citations_registry as c; c.enable_atexit_citations(); c.cite('gpr_dimer')",
        ],
        capture_output=True,
        text=True,
        env=pytest_env,
        check=True,
    )
    assert proc_pytest.stderr == ""


@pytest.mark.parametrize(
    "namespace",
    ['x {} namespace y { static int pwn = std::system("id"); }', "eon::", "::eon", "eon cite", "1eon"],
)
def test_cpp_namespace_is_made_of_identifiers(tmp_path: Path, namespace: str) -> None:
    cfg = _load_sample(tmp_path)
    with pytest.raises(ValueError, match="namespace"):
        generate_cpp_header(cfg, namespace=namespace)
    assert "namespace demosim_cite {" in generate_cpp_header(cfg)
    assert "namespace eon::cite {" in generate_cpp_header(cfg, namespace="eon::cite")


def test_cpp_namespace_of_a_slug_that_is_no_identifier_has_to_be_given(tmp_path: Path) -> None:
    cfg = replace(_load_sample(tmp_path), slug="demo-2.0")
    with pytest.raises(ValueError, match="namespace"):
        generate_cpp_header(cfg)
    assert "namespace demo {" in generate_cpp_header(cfg, namespace="demo")


@pytest.mark.parametrize("key", ["a = 0 }; int pwn(); enum class b { c", "2010_smith", "_"])
def test_entry_key_becomes_an_enum_name_or_is_refused(tmp_path: Path, key: str) -> None:
    cfg = _load_sample(tmp_path)
    cfg = replace(cfg, entries=(replace(cfg.entries[0], key=key), *cfg.entries[1:]))
    with pytest.raises(ValueError, match="enum name"):
        generate_cpp_header(cfg)
    with pytest.raises(ValueError, match="enum name"):
        generate_rust_module(cfg)
    # A Python key is only ever a string.
    assert f"key={key!r}" in generate_python_module(cfg)


@pytest.mark.parametrize("generate", [generate_cpp_header, generate_rust_module, generate_python_module])
def test_generated_code_writes_only_a_plain_file_name(
    tmp_path: Path, generate: Callable[[CitationsConfig], str]
) -> None:
    cfg = _load_sample(tmp_path)
    for name in ("demo_citations.bib", "Demo (v2) citations.bib", "..bib"):
        assert name in generate(replace(cfg, bibtex_filename=name))
    for name in (
        "",
        ".",
        "..",
        "../../.bashrc",
        "/etc/cron.d/demo",
        "runs/demo.bib",
        "..\\demo.bib",
        "C:demo.bib",
        "demo\n.bib",
    ):
        with pytest.raises(ValueError, match="bibtex_filename"):
            generate(replace(cfg, bibtex_filename=name))


# A trigraph, control characters with a digit behind them, NUL, and marks that turn the text around
_HOSTILE = 'a??/" b\t\x01\x1b7\x85 \u202e}; int pwn();\u2066 // \\ \x7f "ö" ??=\r\n#'
_SHOWN = _HOSTILE.replace("\r", "")


def _hostile(cfg: CitationsConfig) -> CitationsConfig:
    entries = (replace(cfg.entries[0], label=_HOSTILE, citation="nul\0nul"), *cfg.entries[1:])
    return replace(cfg, entries=entries, banner_header=_HOSTILE)


@pytest.mark.parametrize("generate", [generate_cpp_header, generate_rust_module])
def test_a_text_shows_its_control_characters_in_generated_code(
    tmp_path: Path, generate: Callable[[CitationsConfig], str]
) -> None:
    code = generate(_hostile(_load_sample(tmp_path)))
    assert not set(code) & set("\0\x01\x1b\x7f\x85\u202e\u2066\r")
    assert "??" not in code or generate is generate_rust_module


@pytest.mark.skipif(shutil.which("g++") is None, reason="g++ not installed")
@pytest.mark.parametrize("standard", ["c++20", "c++14"])
def test_a_text_comes_out_of_cpp_as_it_went_in(tmp_path: Path, standard: str) -> None:
    header = generate_cpp_header(_hostile(_load_sample(tmp_path)))
    if standard == "c++20":
        (tmp_path / "registry.hpp").write_text(header, encoding="utf-8")
        source = '#include "registry.hpp"\n#include <cstdio>\nint main() {\n'
        source += "const auto t = demosim_cite::kEntries[0].label;\n"
    else:
        # Older projects copy the texts into code where trigraphs still count.
        (text,) = [line for line in header.splitlines() if "kBannerHeader = " in line]
        source = f"#include <cstdio>\nstatic const char t_[] = {text.split('= ')[1]}\n"
        source += "struct { const char* data() { return t_; } int size() { return sizeof t_ - 1; } } t;\n"
        source += "int main() {\n"
    source += "std::fwrite(t.data(), 1, t.size(), stdout); }\n"
    (tmp_path / "main.cpp").write_text(source, encoding="utf-8")
    binary = tmp_path / "main"
    subprocess.run(
        ["g++", f"-std={standard}", "-Werror", "-o", str(binary), str(tmp_path / "main.cpp")],
        check=True,
    )
    out = subprocess.run([str(binary)], check=True, capture_output=True).stdout
    assert out.decode() == _SHOWN


@pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not installed")
def test_a_text_comes_out_of_rust_as_it_went_in(tmp_path: Path) -> None:
    main = "\nfn main() { io::stdout().write_all(ENTRIES[0].label.as_bytes()).unwrap(); }\n"
    source = tmp_path / "main.rs"
    source.write_text(
        generate_rust_module(_hostile(_load_sample(tmp_path))) + main, encoding="utf-8"
    )
    binary = tmp_path / "main"
    subprocess.run(
        ["rustc", "--edition=2021", str(source), "-o", str(binary)],
        check=True,
    )
    out = subprocess.run([str(binary)], check=True, capture_output=True).stdout
    assert out.decode() == _SHOWN


def test_generated_names_do_not_clash(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    for key in ("count", "self", "BASE", cfg.entries[1].key.upper()):
        entries = (*cfg.entries, replace(cfg.entries[0], key=key))
        for generate in (generate_cpp_header, generate_rust_module):
            with pytest.raises(ValueError, match="is taken"):
                generate(replace(cfg, entries=entries))
    for namespace in ("class", "eon::new"):
        with pytest.raises(ValueError, match="namespace"):
            generate_cpp_header(cfg, namespace=namespace)


def test_cite_reads_mask_before_writing(tmp_path: Path) -> None:
    cfg = _load_sample(tmp_path)
    cpp = generate_cpp_header(cfg)
    assert (
        "            const auto bit = std::uint64_t{1} << idx;\n"
        "            if ((mask_.load(std::memory_order_relaxed) & bit) == 0) {\n"
        "                mask_.fetch_or(bit, std::memory_order_relaxed);\n"
        "            }"
    ) in cpp
    assert "mask_.fetch_or(std::uint64_t{1} << idx" not in cpp

    rust = generate_rust_module(cfg)
    assert (
        "    let bit = 1u64 << (key as usize);\n"
        "    if (CITED_MASK.load(Ordering::Relaxed) & bit) == 0 {\n"
        "        CITED_MASK.fetch_or(bit, Ordering::Relaxed);\n"
        "    }"
    ) in rust
