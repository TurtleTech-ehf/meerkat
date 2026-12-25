#!/usr/bin/env bash
# Version bumper for the Cocogitto pre_bump_hooks.
# Sets the version in every file that names it. In Cargo.lock only the entry of
# this package changes: a release ships the dependencies its tests ran against.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 <semver-version>" >&2
  exit 1
fi

VERSION="${1#v}"
if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]]; then
  echo "Error: invalid semver version: $VERSION" >&2
  exit 1
fi

python3 - "$VERSION" <<'PY'
import json
import re
import sys
from pathlib import Path

version = sys.argv[1]
updated: list[str] = []

def update_cargo_toml(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    section = None
    out_lines: list[str] = []
    changed = False
    for line in text.splitlines(keepends=True):
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
        if section in ("[package]", "[workspace.package]") and not changed:
            new_line, count = re.subn(
                r'^(\s*version\s*=\s*")[^"]+(")',
                rf'\g<1>{version}\g<2>',
                line,
                count=1,
            )
            if count:
                line = new_line
                changed = True
        out_lines.append(line)
    if changed:
        path.write_text("".join(out_lines), encoding="utf-8")
        updated.append(str(path))

cargo_toml = Path("Cargo.toml")
if cargo_toml.is_file():
    update_cargo_toml(cargo_toml)

for json_rel in ("codemeta.json", "site-svelte/package.json"):
    jp = Path(json_rel)
    if jp.is_file():
        data = json.loads(jp.read_text(encoding="utf-8"))
        if "version" in data:
            data["version"] = version
            jp.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
            updated.append(str(jp))

pyproject = Path("pyproject.toml")
if pyproject.is_file():
    text = pyproject.read_text(encoding="utf-8")
    section = None
    out_lines: list[str] = []
    changed = False
    for line in text.splitlines(keepends=True):
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
        if section == "[project]" and not changed:
            new_line, count = re.subn(
                r'^(\s*version\s*=\s*")[^"]+(")',
                rf'\g<1>{version}\g<2>',
                line,
                count=1,
            )
            if count:
                line = new_line
                changed = True
        out_lines.append(line)
    if changed:
        pyproject.write_text("".join(out_lines), encoding="utf-8")
        updated.append(str(pyproject))

def update_text(rel: str, pattern: str) -> None:
    """Put the version between the two groups of every match."""
    path = Path(rel)
    text, count = re.subn(
        pattern,
        rf'\g<1>{version}\g<2>',
        path.read_text(encoding="utf-8"),
        flags=re.MULTILINE,
    )
    if not count:
        sys.exit(f"Error: no version to update in {rel}")
    path.write_text(text, encoding="utf-8")
    updated.append(rel)

update_text("src/meerkat/__init__.py", r'^(__version__\s*=\s*")[^"]+(")')
update_text("Cargo.lock", r'^(name = "meerkat-stats"\nversion = ")[^"]+(")')
update_text("CITATION.cff", r'^(version:\s*")[^"]+(")')

# The pages that tell people which release to install or to use as an action.
for page in (
    "README.md",
    "docs/source/quickstart.rst",
    "docs/source/sbom.rst",
    "docs/source/sphinx-site.rst",
    "site-svelte/src/routes/+page.svelte",
):
    update_text(page, r'(TurtleTech-ehf/meerkat(?:\.git|/setup|/\.github/workflows/stats\.yml)?@v)[0-9A-Za-z.+-]*[0-9A-Za-z]()')

print(f"Updated version to {version} in: {', '.join(updated)}")
PY
