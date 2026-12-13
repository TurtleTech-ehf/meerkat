Quickstart
==========

Install from PyPI (zero third-party dependencies, Python 3.11+):

.. code-block:: bash

   pip install meerkat-stats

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

Run locally or schedule weekly in GitHub Actions:

.. code-block:: yaml

   - uses: TurtleTech-ehf/meerkat@v1
     with:
       config: meerkat.toml
     env:
       GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
