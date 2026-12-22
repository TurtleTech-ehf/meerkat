Quickstart
==========

Use Python 3.11 or later and Git. In an active Python environment, install
the public source revision and check the command line help.

.. code-block:: bash

   python -m pip install git+https://github.com/TurtleTech-ehf/meerkat.git@9be1bfcc7a7ddeca37c50eb92056c98457bee79e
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
under ``docs/source/_static/``. To compare several projects, see :doc:`rollups`.

To run the same command in GitHub Actions, add this step to a job that
checks out the repository. It writes the files named under ``[output]`` and
commits nothing, so the job has to commit or deploy them afterwards.

.. code-block:: yaml

   - uses: TurtleTech-ehf/meerkat@v1
     with:
       config: meerkat.toml
     env:
       GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
