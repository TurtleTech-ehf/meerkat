"""The manual of meerkat, which the package of this checkout sets up, not an installed one."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "src"))

extensions = ["meerkat.sphinx_site", "myst_parser"]
exclude_patterns = ["_build"]
copyright = '2026\N{EN DASH}present, <a href="https://turtletech.us">TurtleTech ehf.</a>'

html_theme_options = {"accent_color": "jade"}
html_css_files = ["meerkat.css"]
html_logo = "../../branding/meerkat_logo.png"
html_favicon = "../../branding/favicon.ico"

# The manual counts its visits, as the start page does.
meerkat_antics_enable = True
meerkat_programming_languages = ["Python", "Rust"]
meerkat_author_id = "https://research.rgoswami.me/#person"
