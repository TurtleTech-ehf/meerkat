Configuration reference (``meerkat.toml``)
==========================================

Every repository uses a single root Tom's Obvious Minimal Language (TOML) file
named ``meerkat.toml`` (no leading dot, so global dotfiles ignore rules never
skip it).

Every path inside this file resolves relative to the repository directory
containing the manifest. Absolute paths, ``..`` segments, and symbolic links
outside that directory raise an error for ``citations_file`` and for every
output path in project, contribution, and rollup manifests.

Sections
--------

``[project]``
  Every command except ``export-sbom`` needs this table.

  * ``name``: Display title.
  * ``slug``: URL-safe identifier used in rollups.
  * ``docs_url``: Base URL of the documentation site.
  * ``repo``: GitHub ``owner/name`` slug.
  * ``citations_file``: Optional path to ``citations.toml``; auto-imports
    ``own = true`` Digital Object Identifier (DOI) entries into scholarly
    citation tracking.

``[registries]``
  Arrays of package names for ``crates``, ``pypi``, ``conda_forge``, ``npm``,
  and ``cran``.

``[scholarly]``
  Optional explicit ``dois`` (``{ doi, label, own }``) and ``zenodo_records``
  (``{ record_id, label, note }``).

``[antics]``
  * ``site_token``: Public token that manual pages send with a visit.
    ``meerkat.sphinx_site`` reads this value.
  * ``mode``, ``share_token``, ``domain``, ``period`` and ``embed``: see :doc:`antics`.

``[sbom]``
  * ``lockfiles``, ``dev_lockfiles``: the files that :doc:`sbom` reads.

``[version]``
  * ``files``: the pages that name the version. The `release script
    <https://github.com/stackhands/.github/tree/main/tools>`__ reads this table, and meerkat does not.

``[output]``
  * ``format``: ``org``, ``myst``, ``hugo``, or ``mkdocs``.
  * ``json``, ``svg``, ``svg_doc_path``, ``page``: Output paths relative to
    the repository root.
