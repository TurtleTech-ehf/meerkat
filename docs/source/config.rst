Configuration Reference (``meerkat.toml``)
==========================================

Every repository uses a single root TOML file named ``meerkat.toml`` (no leading
dot, so global dotfiles ignore rules never skip it).

Sections
--------

``[project]``
  * ``name`` -- Display title.
  * ``slug`` -- URL-safe identifier used in rollups.
  * ``docs_url`` -- Base URL of the documentation site.
  * ``repo`` -- GitHub ``owner/name`` slug.
  * ``citations_file`` -- Optional path to ``citations.toml``; auto-imports
    ``own = true`` DOIs into scholarly citation tracking.

``[registries]``
  Arrays of package names for ``crates``, ``pypi``, ``conda_forge``, ``npm``,
  and ``cran``.

``[scholarly]``
  Optional explicit ``works`` (``{ doi, label, own }``) and ``zenodo_records``
  (``{ record_id, label, note }``).

``[output]``
  * ``format`` -- ``org``, ``myst``, ``hugo``, or ``mkdocs``.
  * ``json``, ``svg``, ``svg_doc_path``, ``page`` -- Output paths relative to
    the repository root.
