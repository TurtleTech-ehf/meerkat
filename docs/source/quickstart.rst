Quickstart
==========

Use Python 3.11 or later and Git. In an active Python environment, install
release ``v0.14.0`` and check the command line help.

.. code-block:: bash

   python -m pip install git+https://github.com/TurtleTech-ehf/meerkat.git@v0.14.0
   meerkat --help

Create ``meerkat.toml`` in your repository root:

.. code-block:: toml

   schema_version = 1

   [project]
   name = "MyProject"
   slug = "myproject"
   docs_url = "https://myproject.example.org"
   repo = "org/myproject"
   citations_file = "citations.toml"

   [registries]
   pypi = ["myproject"]
   crates = ["myproject-core"]
   conda_forge = ["myproject"]

   [antics]
   mode = "dashboard"
   share_token = ""
   domain = "myproject.example.org"
   embed = false

   [output]
   format = "org" # org | myst | hugo | mkdocs
   json = "docs/source/_static/stats.json"
   svg = "docs/source/_static/adoption_summary.svg"
   svg_doc_path = "/_static/adoption_summary.svg"
   page = "docs/orgmode/stats.org"

Generate the report from the directory containing the configuration.

.. code-block:: bash

   meerkat fetch --config meerkat.toml

Open the page under ``docs/orgmode/`` and check the totals against the JSON
under ``docs/source/_static/``. To compare multiple projects, see :doc:`rollups`.

When a source times out or fails, its last figures stay on the page with the date
they are from. A source that never answered shows ``n/a`` instead of a zero. The
command names both, writes all files and ends with exit code 3, as ``rollup`` and
``contributions`` do. Other errors end with exit code 1 or 2.

To refresh those report files each week on GitHub, save this workflow as
``.github/workflows/update_stats.yml``. It commits the files named under
``[output]``. After an incomplete run it commits them too, and then fails, so that
the gap is seen.

.. code-block:: yaml

   name: statistics
   on:
     schedule:
       - cron: "0 6 * * 1"
     workflow_dispatch:
   permissions:
     contents: read
   jobs:
     statistics:
       permissions:
         contents: write
         pull-requests: write
       uses: TurtleTech-ehf/meerkat/.github/workflows/stats.yml@v0.14.0

This statistics workflow takes two inputs under ``with:``. ``config`` is the path of the
configuration. ``pull-request: true`` opens a pull request instead of a push, for a
main branch that takes none.

Another job can run meerkat as a step. The action writes the same files and commits
nothing:

.. code-block:: yaml

   - uses: TurtleTech-ehf/meerkat@v0.14.0
     with:
       config: meerkat.toml
     env:
       GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}

An incomplete run gives a warning there and sets the output ``complete`` to
``false``. Set the input ``fail-on-incomplete`` to ``true`` to make it an error.

The Rust program also reads the Git history. In a shallow clone, which
``actions/checkout`` makes by default, it leaves out the figures about commits,
authors and tags. With ``fetch-depth: 0`` in that step they are there.
