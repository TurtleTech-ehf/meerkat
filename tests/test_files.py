"""Reading and replacing published files."""

from __future__ import annotations

from pathlib import Path

import pytest

from meerkat.files import atomic_write_text, inside, read_json_object


def test_a_configured_path_stays_below_the_root(tmp_path: Path) -> None:
    root = tmp_path / "project"
    (root / "docs").mkdir(parents=True)
    (tmp_path / "private.toml").touch()
    (root / "pages").symlink_to("docs")
    (root / "site").symlink_to(tmp_path)
    (root / "citations.toml").symlink_to("../private.toml")

    for path in ("stats.json", "./docs/new/stats.json", "docs/..json", "pages/new/stats.json"):
        assert inside(root, Path(path)) == root / path
    for path in ("/etc/passwd", "../private.toml", "docs/../../private.toml"):
        with pytest.raises(ValueError, match="is not a relative path"):
            inside(root, Path(path))
    for path in ("", ".", "./"):
        with pytest.raises(ValueError, match="names no file"):
            inside(root, Path(path))
    for path in ("site/stats.json", "site/new/stats.json", "citations.toml"):
        with pytest.raises(ValueError, match="leads outside"):
            inside(root, Path(path))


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

    path.chmod(0o640)
    atomic_write_text(path, "second\n")
    assert path.read_text(encoding="utf-8") == "second\n"
    assert path.stat().st_mode & 0o777 == 0o640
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
