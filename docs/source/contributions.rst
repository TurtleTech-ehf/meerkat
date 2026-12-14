Upstream Contributions & CV Components
======================================

Many research software engineers and open-source maintainers spend substantial
effort inside **upstream projects they do not own** — authoring merged pull
requests, reviewing other contributors' pull requests, and maintaining core
subsystems (for example, NumPy's ``f2py`` or ``airspeed-velocity/asv``).

Meerkat tracks those contributions with verifiable public provenance and renders
both **stats page sections** and **drop-in CV / resume components**.

Design principles
-----------------

1. **Verifiable provenance on every count**: Every merged PR count links to
   ``is:pr is:merged author:{handle}`` on GitHub, and every review count links
   to ``is:pr reviewed-by:{handle} -author:{handle}`` (**self-reviews are
   explicitly excluded**).
2. **Strict attribution honesty**: Upstream repository stars and attached
   package registry downloads (such as crates.io downloads for ``dlpk``) reflect
   *upstream project reach* — they are **never** added into owned-project rollup
   totals, and downloads are never mislabeled as unique users.
3. **Resilient offline / rate-limit fallback**: If the GitHub API is
   rate-limited or offline, Meerkat carries forward the last known snapshot with
   ``status = "cached"`` instead of zeroing out your CV.
4. **Canonical Cap'n Proto + JSON snapshots**: Snapshots encode losslessly into
   ``ContributionsSnapshot`` (and inside ``PortfolioRollup``) via
   ``schemas/meerkat.capnp``, with browser decoding via ``@haozeke/capnp``.

Standalone manifest (``contributions.toml``)
--------------------------------------------

.. code-block:: toml

   schema_version = 2

   [meta]
   title = "Contributions to Other Projects"

   [contributor]
   handle = "HaoZeke"
   name = "Rohit Goswami"
   orcid = "0000-0002-2393-8056"
   url = "https://rgoswami.me"

   [[contributions]]
   name = "NumPy"
   repo = "numpy/numpy"
   role = "maintainer"
   area = "f2py"

   [[contributions]]
   name = "Airspeed Velocity"
   repo = "airspeed-velocity/asv"
   role = "co-maintainer"

   [[contributions]]
   name = "dlpk"
   repo = "metatensor/dlpk"
   role = "contributor"
   crates = ["dlpk"]

   [output]
   format = "myst"
   json = "dist/contributions.json"
   capnp = "dist/contributions.capnp.bin"
   svg = "dist/contributions.svg"
   page = "dist/contributions.md"

   [cv]
   latex = "dist/cv_contributions.tex"
   typst = "dist/cv_contributions.typ"
   org = "dist/cv_contributions.org"
   markdown = "dist/cv_contributions.md"
   json_resume = "dist/cv_contributions.resume.json"
   html = "dist/cv_contributions.html"
   prose = "dist/cv_contributions.txt"

See ``examples/contributions.toml`` for a full working manifest.

CLI usage
---------

Fetch live upstream metrics and emit all configured outputs (set
``GITHUB_TOKEN`` to avoid unauthenticated GitHub Search API rate limits):

.. code-block:: bash

   GITHUB_TOKEN=$(gh auth token) meerkat contributions --manifest examples/contributions.toml

Render any CV / resume artifact on demand from a saved ``contributions.json``,
``contributions.capnp.bin``, or ``rollup.json`` snapshot:

.. code-block:: bash

   meerkat render-cv --in dist/contributions.capnp.bin --format latex --out cv_oss.tex
   meerkat render-cv --in dist/contributions.json --format typst --out cv_oss.typ
   meerkat render-cv --in dist/contributions.json --format org --out cv_oss.org
   meerkat render-cv --in dist/contributions.json --format markdown --out cv_oss.md
   meerkat render-cv --in dist/contributions.json --format json-resume --out resume.json
   meerkat render-cv --in dist/contributions.json --format html --out cv_oss.html
   meerkat render-cv --in dist/contributions.json --format prose --max-items 6 --min-prs 5

Embedding in ``rollup.toml``
----------------------------

Add ``[contributor]`` and one or more ``[[contributions]]`` blocks (plus
optional ``output.contributions_svg`` and ``[cv]`` targets) directly inside any
``rollup.toml``. ``meerkat rollup`` automatically appends a **"Contributions to
Other Projects"** section to your portfolio stats page while keeping owned
download and star totals completely separate from upstream reach.

Auto-discovery (opt-in)
-----------------------

Set ``[discovery] auto_discover = true`` in ``contributions.toml`` to discover
additional external repositories where ``contributor.handle`` has merged PRs,
filtered by ``exclude_owners``, ``min_prs``, and ``max_repos``.
