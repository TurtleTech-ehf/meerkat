Configuration Reference (``meerkat.toml``)
==========================================

Every repository uses a single root TOML file named ``meerkat.toml`` (no leading
dot, so global dotfiles ignore rules never skip it).

Paths are relative to the directory of the manifest. An absolute path, ``..``, or
a symbolic link that leads out of that directory is an error, for ``citations_file``
and for every output of project, contribution and rollup manifests.

Sections
--------

``[project]``
  Every command except ``export-sbom`` needs this table.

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
  Optional explicit ``dois`` (``{ doi, label, own }``) and ``zenodo_records``
  (``{ record_id, label, note }``).

``[antics]``
  * ``site_token`` -- Token that the pages of the manual send with a visit. It stands in every
    page and is not a secret. ``meerkat.sphinx_site`` reads it.
  * ``mode``, ``share_token``, ``domain``, ``period`` and ``embed`` -- see :doc:`antics`.

``[sbom]``
  * ``lockfiles``, ``dev_lockfiles`` -- the files that :doc:`sbom` reads.

``[version]``
  * ``files`` -- the pages that name the version. The `release script
    <https://github.com/stackhands/.github/tree/main/tools>`__ reads this table, and meerkat does not.

``[output]``
  * ``format`` -- ``org``, ``myst``, ``hugo``, or ``mkdocs``.
  * ``json``, ``svg``, ``svg_doc_path``, ``page`` -- Output paths relative to
    the repository root.
