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

Pull requests are counted on GitHub. For a project that lives elsewhere, set
``forge`` (for example ``"gitlab"``) and ``url``: its row links to that page and
carries its package reach only. Without packages there is nothing to look up, and
the row says ``status = "skipped"``.

CLI usage
---------

Fetch live upstream metrics and emit all configured outputs (set
``GITHUB_TOKEN`` to avoid unauthenticated GitHub Search API rate limits):

.. code-block:: bash

   GITHUB_TOKEN=$(gh auth token) meerkat contributions --manifest examples/contributions.toml

Paths in a manifest are relative to the manifest, so its files are in
``examples/dist/``. Render any CV / resume artifact on demand from a saved
``contributions.json`` or ``rollup.json`` snapshot. The Rust client also reads
``contributions.capnp.bin``:

.. code-block:: bash

   meerkat render-cv --in examples/dist/contributions.json --format latex --out cv_oss.tex
   meerkat render-cv --in examples/dist/contributions.json --format typst --out cv_oss.typ
   meerkat render-cv --in examples/dist/contributions.json --format org --out cv_oss.org
   meerkat render-cv --in examples/dist/contributions.json --format markdown --out cv_oss.md
   meerkat render-cv --in examples/dist/contributions.json --format json-resume --out resume.json
   meerkat render-cv --in examples/dist/contributions.json --format html --out cv_oss.html
   meerkat render-cv --in examples/dist/contributions.json --format prose --max-items 6 --min-prs 5

Embedding in ``rollup.toml``
----------------------------

Add ``[contributor]`` and one or more ``[[contributions]]`` blocks (plus
optional ``output.contributions_svg`` and ``[cv]`` targets) directly inside any
``rollup.toml``. ``meerkat rollup`` automatically appends a **"Contributions to
Other Projects"** section to your portfolio stats page while keeping owned
download and star totals completely separate from upstream reach.

Auto-discovery (opt-in)
-----------------------

Add a ``[discovery]`` table in either ``contributions.toml`` or ``rollup.toml``
to automatically discover your full multi-year public upstream contribution
history (both merged pull requests and peer reviews of others' pull requests).
Only repositories that GitHub reports as public are published, whatever the
token can read:

.. code-block:: toml

   [discovery]
   auto_discover = true
   since_year = 2016           # omit to auto-detect from GitHub user.createdAt
   min_prs = 1                 # keep repos with >= 1 merged PR ...
   min_reviews = 1             # ... OR >= 1 peer review of others' PRs
   max_repos = 250             # cap discovered repos (0 = unlimited)
   track_rank_limit = 25       # fetch /contributors rank for curated + top N discovered
   exclude_owners = ["MyOrg"]  # exclude your own orgs / forks
   exclude_repos = ["org/noise"]

When ``GITHUB_TOKEN`` (or ``GH_TOKEN``) is set, Meerkat uses a 2-stage GitHub
GraphQL pipeline:

1. **Multi-year discovery** via ``contributionsCollection`` (one query per year)
   so contributions from earlier years and review-only maintainer roles are never
   clipped by REST Search's 100-result / 1,000-result caps.
2. **Batched verification** (10 repositories per GraphQL request) to compute
   exact merged PR counts (``is:pr is:merged``) and peer review counts excluding
   self-reviews (``reviewed-by:{handle} -author:{handle}``) without hitting the
   30 req/min REST Search rate limit. Repositories with zero merged PRs and zero
   peer reviews (for example, closed unmerged PRs) are automatically filtered out.

A project that an earlier run published stays on the page with
``status = "cached"`` when a run could not look for it: a year that failed, a
search that GitHub cut short, or a run without a token, which finds merged pull
requests only. Its name has to be public at that moment: every run asks GitHub
again, and without a clear answer the project leaves the page, the snapshots, the
charts and the CV files. List it under ``exclude_repos`` to take it off for good.

Use ``[cv] max_items = 15`` to keep generated LaTeX/Typst/Markdown CV snippets
crisp while retaining the full verified project, PR, and review totals in the
summary line and JSON/Cap'n Proto snapshot. ``[cv] min_prs = 5`` leaves projects
with fewer merged pull requests out of the CV files altogether, also out of
their totals.
