"""End-to-end CLI subcommand tests."""

from __future__ import annotations

import json
import re
import shlex
import shutil
from pathlib import Path

import pytest

from meerkat import http as client
from meerkat.cli import main

_REPO = Path(__file__).resolve().parents[1]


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


def _commands(document: str) -> list[list[str]]:
    """The documented calls for contributions and CV files, in their order."""
    text = (_REPO / document).read_text(encoding="utf-8")
    calls = re.findall(r"meerkat ((?:contributions|render-cv) --(?:in|manifest) .+)", text)
    return [shlex.split(call) for call in calls]


@pytest.mark.parametrize("document", ["README.md", "docs/source/contributions.rst"])
def test_the_documented_cv_commands_work_in_a_fresh_checkout(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, document: str
) -> None:
    def unreachable(*_: object) -> None:
        raise OSError("out of reach")

    monkeypatch.setattr(client, "_open", unreachable)
    monkeypatch.setattr("time.sleep", lambda _seconds: None)
    monkeypatch.chdir(tmp_path)
    shutil.copytree(_REPO / "examples", "examples", ignore=shutil.ignore_patterns("dist"))
    collect, *render = _commands(document)
    assert collect[0] == "contributions" and len(render) >= 2
    assert main(collect) == 3, "nobody answers here, but the files are written"
    for call in render:
        assert main(call) == 0, call


def test_a_file_that_render_cv_cannot_use_is_named(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    for name, content in (
        ("packed.capnp.bin", b"\x10\x05\x50\x02\xff\xfe"),
        ("list.json", b"[]"),
        ("stats.json", json.dumps({"totals": {}}).encode()),
        ("absent.json", None),
    ):
        path = tmp_path / name
        if content is not None:
            path.write_bytes(content)
        assert main(["render-cv", "--in", str(path), "--format", "prose"]) == 1
        said = capsys.readouterr().err
        assert said.startswith("[error] ") and name in said and said.count("\n") == 1
