"""Reading and replacing published files."""

from __future__ import annotations

from pathlib import Path

import pytest

from meerkat.files import atomic_write_text, read_json_object


def test_a_failed_replace_keeps_the_published_file(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    path = tmp_path / "out" / "stats.json"
    atomic_write_text(path, "first, longer content\n")

    def refuse(_src: Path, _dst: Path) -> None:
        raise OSError("no space left")

    with monkeypatch.context() as patched:
        patched.setattr("os.replace", refuse)
        with pytest.raises(OSError, match="no space left"):
            atomic_write_text(path, "second\n")
    assert path.read_text(encoding="utf-8") == "first, longer content\n"

    atomic_write_text(path, "second\n")
    assert path.read_text(encoding="utf-8") == "second\n"
    assert [entry.name for entry in path.parent.iterdir()] == ["stats.json"]


def test_an_unusable_copy_is_named_and_ignored(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    path = tmp_path / "stats.json"
    assert read_json_object(path) is None
    assert capsys.readouterr().err == ""

    for content in ('{"history": [', "[1, 2]"):
        path.write_text(content, encoding="utf-8")
        assert read_json_object(path) is None
        assert str(path) in capsys.readouterr().err

    path.write_text('{"history": []}', encoding="utf-8")
    assert read_json_object(path) == {"history": []}
