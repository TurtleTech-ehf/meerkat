"""What a manifest may name."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from meerkat.config import (
    MAX_CITATIONS_BYTES,
    ConfigError,
    load_citations_config,
    load_contributions_config,
    load_project_config,
    load_rollup_config,
)

PROJECT = '[project]\nname = "Demo"\n'
CONTRIBUTIONS = """
[contributor]
handle = "octocat"
[[contributions]]
repo = "example/widgets"
"""
ROLLUP = """
[rollup]
[[projects]]
name = "Demo"
stats_json_url = "https://demo.example.org/stats.json"
"""


def _manifest(directory: Path, text: str) -> Path:
    path = directory / "manifest.toml"
    path.write_text(text, encoding="utf-8")
    return path


def test_a_list_holds_strings_only(tmp_path: Path) -> None:
    def load(owners: str) -> tuple[str, ...]:
        text = f"{CONTRIBUTIONS}[discovery]\nexclude_owners = [{owners}]\n"
        return load_contributions_config(_manifest(tmp_path, text)).discovery.exclude_owners

    assert load('"octocat ", " ", "example"') == ("octocat", "example")
    for owners in ('"octocat", { name = "example" }', '"octocat", 42'):
        with pytest.raises(ConfigError, match=r"exclude_owners\[1\] must be a string"):
            load(owners)


@pytest.mark.parametrize(
    "antics",
    [
        'widget_url = "https://antics-api.turtletech.us/d/tok/widget?sig=abc"',
        'widget_url = "https://antics.turtletech.us/d/4fe1.9c02/widget"',
        'dashboard_base = "https://stats.example.org/antics/"\n'
        'widget_url = "https://stats.example.org/antics/d/tok/widget"',
    ],
)
def test_a_dashboard_widget_can_be_embedded(tmp_path: Path, antics: str) -> None:
    text = f"{PROJECT}[antics]\nembed = true\n{antics}\n"
    cfg = load_project_config(_manifest(tmp_path, text))
    assert cfg.antics is not None and cfg.antics.embed


@pytest.mark.parametrize(
    "url",
    [
        "https://antics.turtletech.us/share/tok",
        "https://antics.turtletech.us/%73hare/tok/widget",
        "https://antics.turtletech.us/d/../share/tok/widget",
        "https://antics.turtletech.us.example.org/d/tok/widget",
        "https://antics.turtletech.us@example.org/d/tok/widget",
        "https://example.org/d/tok/widget",
        "http://antics.turtletech.us/d/tok/widget",
        "javascript:alert(1)",
    ],
)
def test_another_page_is_not_a_widget(tmp_path: Path, url: str) -> None:
    text = f'{PROJECT}[antics]\nwidget_url = "{url}"\n'
    with pytest.raises(ConfigError, match="over https .never iframe /share/"):
        load_project_config(_manifest(tmp_path, text))


@pytest.mark.parametrize(
    "antics",
    ["", 'mode = "share"\nwidget_url = "https://antics.turtletech.us/d/tok/widget"\n'],
)
def test_embedding_needs_the_widget_of_a_dashboard(tmp_path: Path, antics: str) -> None:
    text = f"{PROJECT}[antics]\nembed = true\n{antics}"
    with pytest.raises(ConfigError, match="requires mode='dashboard'"):
        load_project_config(_manifest(tmp_path, text))


@pytest.mark.parametrize("configured", ["/etc/passwd", "../private.toml"])
def test_citations_come_from_a_file_of_the_project(tmp_path: Path, configured: str) -> None:
    project = tmp_path / "project"
    project.mkdir()
    (tmp_path / "private.toml").write_text("token = s3cret", encoding="utf-8")
    text = f'{PROJECT}citations_file = "{configured}"\n'
    with pytest.raises(ConfigError, match="citations_file: .* is not a relative path"):
        load_project_config(_manifest(project, text))


def test_a_citation_manifest_has_an_upper_size(tmp_path: Path) -> None:
    path = _manifest(tmp_path, "#" * (MAX_CITATIONS_BYTES + 1))
    with pytest.raises(ConfigError, match="larger than"):
        load_citations_config(path)


@pytest.mark.parametrize(
    ("load", "base", "key"),
    [
        (load_project_config, PROJECT, "[output]\njson"),
        (load_project_config, PROJECT, "[output]\nsvg"),
        (load_project_config, PROJECT, "[output]\npage"),
        (load_contributions_config, CONTRIBUTIONS, "[output]\njson"),
        (load_contributions_config, CONTRIBUTIONS, "[output]\nsvg"),
        (load_contributions_config, CONTRIBUTIONS, "[output]\npage"),
        (load_contributions_config, CONTRIBUTIONS, "[cv]\nlatex"),
        (load_rollup_config, ROLLUP, "[output]\njson"),
        (load_rollup_config, ROLLUP, "[output]\nsvg"),
        (load_rollup_config, ROLLUP, "[output]\ncontributions_svg"),
        (load_rollup_config, ROLLUP, "[output]\npage"),
        (load_rollup_config, ROLLUP, "[cv]\nprose"),
    ],
)
def test_a_manifest_writes_only_below_its_own_directory(
    tmp_path: Path, load: Callable[[Path], Any], base: str, key: str
) -> None:
    load(_manifest(tmp_path, f'{base}{key} = "docs/out"\n'))
    for path in ("/tmp/out", "../out", "docs/../../out"):
        with pytest.raises(ConfigError, match=f"output path: {path} is not a relative path"):
            load(_manifest(tmp_path, f'{base}{key} = "{path}"\n'))
