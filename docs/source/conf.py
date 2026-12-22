import importlib.util
import sys
from pathlib import Path

_DOCS = Path(__file__).resolve().parent
_REPO = _DOCS.parents[1]
_SRC = _REPO / "src"
if str(_SRC) not in sys.path:
    sys.path.insert(0, str(_SRC))

from meerkat.sphinx_discoverability import ecosystem_nav_links

project = "meerkat"
copyright = '2026--present, <a href="https://turtletech.us">TurtleTech ehf.</a>'
author = "TurtleTech ehf."
release = "0.7.0"

extensions = ["meerkat.sphinx_discoverability"]
if importlib.util.find_spec("myst_parser") is not None:
    extensions.append("myst_parser")
if importlib.util.find_spec("sphinx_sitemap") is not None:
    extensions.append("sphinx_sitemap")
exclude_patterns = ["_build"]
html_static_path = ["_static"]
html_css_files = ["meerkat.css"]
html_logo = "../../branding/meerkat_logo.png"
html_favicon = "../../branding/favicon.ico"
html_baseurl = "https://meerkat.turtletech.us/docs/"

meerkat_repo_root = str(_REPO)
meerkat_site_description = (
    "Zero-telemetry adoption statistics and method-aware runtime citations "
    "for open-source and scientific software."
)
meerkat_programming_languages = ["Python", "Rust"]
meerkat_author_id = "https://research.rgoswami.me/#person"
meerkat_clean_urls = False

if importlib.util.find_spec("shibuya") is not None:
    html_theme = "shibuya"
    html_theme_options = {
        "accent_color": "jade",
        "nav_links": [ecosystem_nav_links()],
    }
else:
    html_theme = "alabaster"
    html_theme_options = {
        "description": "Zero-telemetry adoption stats & method-aware citations",
        "github_user": "TurtleTech-ehf",
        "github_repo": "meerkat",
        "fixed_sidebar": True,
        "page_width": "1060px",
        "sidebar_width": "240px",
        "anchor": "#114232",
        "link": "#114232",
        "link_hover": "#c7622b",
    }
