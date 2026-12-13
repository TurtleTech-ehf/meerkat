"""End-to-end CLI subcommand tests."""

from __future__ import annotations

from pathlib import Path

from adoption_stats.cli import main


def test_cli_check_codegen_and_render_citing(tmp_path: Path) -> None:
    cit = tmp_path / "citations.toml"
    cit.write_text(
        """
schema_version = 1

[meta]
software = "rsx-rs"
slug = "rsx"

[[entries]]
key = "rsx_base"
label = "rsx-rs"
own = true
always = true
doi = "10.1186/s12859-026-06628-4"
citation = "Goswami et al., BMC Bioinformatics (2026)"
bibtex = "@article{goswami2026rsx, title={rsx}, year={2026}, doi={10.1186/s12859-026-06628-4}}"
""",
        encoding="utf-8",
    )
    assert main(["check-cite", "--config", str(cit)]) == 0

    rs_out = tmp_path / "citations_registry.rs"
    assert main(["codegen-cite", "--config", str(cit), "--lang", "rust", "--out", str(rs_out)]) == 0
    assert "pub enum CiteKey" in rs_out.read_text(encoding="utf-8")

    org_out = tmp_path / "citing.org"
    assert (
        main(["render-citing", "--config", str(cit), "--format", "org", "--out", str(org_out)])
        == 0
    )
    assert "#+TITLE: Citing rsx-rs" in org_out.read_text(encoding="utf-8")
