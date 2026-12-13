import importlib.util

project = "meerkat"
copyright = '2026--present, <a href="https://turtletech.us">TurtleTech ehf.</a>'
author = "TurtleTech ehf."
release = "0.2.0"

extensions = []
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

if importlib.util.find_spec("shibuya") is not None:
    html_theme = "shibuya"
    html_theme_options = {"accent_color": "jade"}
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
