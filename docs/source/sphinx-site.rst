Documentation sites (``meerkat.sphinx_site``)
=============================================

One Sphinx extension sets up the manual of a project from the files that already describe it.
The whole ``conf.py`` can be:

.. code-block:: python

   extensions = ["meerkat.sphinx_site"]

It loads the `Shibuya <https://shibuya.lepture.com/>`_ theme, the extensions of every manual
(intersphinx, MathJax, copy buttons, ``sphinx-design`` and a sitemap) and
``meerkat.sphinx_discoverability``. Install it with the extra ``site``:

.. code-block:: bash

   pip install "meerkat-stats[site] @ git+https://github.com/TurtleTech-ehf/meerkat@v0.13.6"

A value that ``conf.py`` sets itself wins, and ``html_theme_options`` and ``html_context`` are
merged with the ones below.

What the project files give
---------------------------

``CITATION.cff``
  * ``title``: the name of the project and of the site, up to the first colon.
  * ``authors``: the author and the line about copyright, with the current year.
  * ``version``: the version and the release.
  * ``url``: the address of the manual, for canonical links, the sitemap and the error page.
  * ``repository-code``: the link to the repository, and to the source of each page.
  * ``abstract``: the description of the site.

``meerkat.toml``
  * ``[antics] site_token``: the token that the pages send with a visit. It is not a secret.
  * ``[antics] share_token``: the public dashboard behind the badge *Stats by Antics*. Without
    it, the badge of a manual that counts its visits leads to the site of Antics.
  * ``[project] slug``: the name of the project's report on
    `SciMap <https://scimap.rgoswami.me/>`_. Without it, the name of the repository.

``docs/source/_static``
  * ``favicon.svg``, ``favicon.ico`` or ``favicon.png``: the icon.
  * ``apple-touch-icon.png`` and ``site.webmanifest``: the icons on a phone. The folder
    ``favicons`` can hold them, and the icon, too.
  * ``logo-light.svg`` and ``logo-dark.svg``: the logo, when both are there.
  * ``og-card.png``, ``og-image.png`` or ``og.png``: the picture that a shared link shows.
    A page shows its own with the field ``:cover:`` and the address of a picture.
  * ``custom.css``: the style of the project.

What each page gets
-------------------

* A navigation bar with the parts that the manual has (*Get started*, *Tutorials*, *How-to*,
  *Reference*, *Explanation*), and with the other sites. A part leads to its index page, or to
  the first of its pages in the table of contents. The list ``meerkat_nav_links`` in ``conf.py``
  puts more entries between them, in the form of Shibuya's ``nav_links``.
* A link to the source of the page, when Git tracks that source. A page that a tool writes
  has no such link.
* Up to four badges at the foot. The one about statistics leads to the ``stats`` page of the
  manual, and the one about citations to its ``citation`` page. A manual without them leads to
  the report of the project on SciMap.
* The badge *Stats by Antics*, when the manual counts its visits or names a public dashboard.
  The counter puts the small button *analytics: on* beside it. One press takes the reader's
  browser out of the count.
* The fonts Atkinson Hyperlegible Next and JetBrains Mono, from the site itself. A build
  downloads them once. A project with its own ``partials/webfonts.html`` keeps its fonts.
* The sign of GitHub or GitLab, drawn from a file of the site. The box beside the text names
  the repository. Neither asks another host for anything.
* An error page that works at every address, ``llms.txt`` with the title, address and
  description of every page, and ``llms-full.txt`` with their sources.

.. include:: _includes/navigation.org
   :start-after: #+title: Choosing navigation links
   :end-before: #+begin_src python

.. literalinclude:: _includes/navigation.org
   :language: python
   :start-after: #+begin_src python
   :end-before: #+end_src

The title block of a front page
-------------------------------

The directive ``hero`` says what a project does, before the text begins:

.. code-block:: rst

   .. hero:: Install software on top of EESSI

      Build recipes on the disk of the compute node, for every type of CPU.

      * Static binary
      * Workstation and Slurm
      * :doc:`Get started <getting-started>`
      * :doc:`Reference <reference>`

A link of the list becomes a button, and every other entry a label. The block shows
``_static/mark.svg``, or else the icon of the site, and takes the accent colour of the theme.
An Org page writes it as a block:

.. code-block:: org

   #+attr_rst: :title Install software on top of EESSI
   #+begin_hero
   Build recipes on the disk of the compute node, for every type of CPU.

   - Static binary
   - Workstation and Slurm
   - [[file:getting-started.org][Get started]]
   - [[file:reference.org][Reference]]
   #+end_hero

Extensions of a manual
----------------------

A manual lists the extensions that only it needs beside ``meerkat.sphinx_site``. Some of them get
settings here:

* ``sphinxcontrib.mermaid`` takes its script from the site itself, as the pages do with the fonts.
  A diagram is as high as its drawing, up to 32rem.
* ``sphinxcontrib.bibtex`` reads the file ``references.bib`` beside ``conf.py``.
* ``sphinxcontrib_rust`` writes its pages to the folder ``crates`` beside ``conf.py`` in each build,
  and a path in ``rust_crates`` is relative to ``conf.py``. The first build compiles the program
  ``sphinx-rustdocgen`` in the version of the package, unless one is installed.
* ``doxyrest`` and ``cpplexer`` are found in the environment that has the program ``doxyrest``,
  when they stand behind ``meerkat.sphinx_site`` in the list. The pages leave out their script,
  which needs jQuery, and the style sheet marks the target of a link.
* ``sphinx_ookcite`` stops the build when it cannot read a collection within 25 seconds.
  It reads only files of the manual, so each build copies ``CITATION.cff`` of the repository beside
  ``conf.py``. A page names it with ``:cff: CITATION.cff``. Name the copy in ``.gitignore``.

The changelog
-------------

The file ``CHANGELOG.md`` of the repository is the page ``changelog`` of the manual. Add
``changelog`` to a table of contents to show it there. ``meerkat_changelog_page`` in ``conf.py``
gives it another name, such as ``reference/changelog``, and an empty name leaves it out. A manual
that has a page of that name keeps its own page.

Links from the changelog to files of the repository lead to these files on GitHub. Name the
written ``changelog.md`` in ``.gitignore``.

Pictures
--------

A picture ``map.png`` with a ``map-dark.png`` beside it is the one for the light theme, and the
page shows ``map-dark.png`` in the dark theme. With ``map-light.png`` it is the other way round.

Pictures can live in a data set on Hugging Face instead of the repository. The file
``docs/figures.pin`` names the data set and its commit, and then the SHA-256 and the path of
each file:

.. code-block:: text

   HaoZeke/plot-docs 0cc7d58384298b6cac2f0075db8b708b24813ce3
   17a889f7d903cb310f40593ec714eb7ecbdff8442316d225cb30b7b7e4da56b2  atlas/cage-web.png

The build puts the files into the folder ``_figures`` beside ``conf.py``, and a page shows
``/_figures/atlas/cage-web.png``. A file with another digest stops the build.

Every other file ``docs/NAME.pin`` fills the folder ``_NAME`` in the same way. With
``html_extra_path = ["_downloads"]`` in ``conf.py`` the site serves the files of
``docs/downloads.pin`` under their own names.

A page prints a number of the file that ``meerkat fetch`` writes by its place there.
``|github.release_downloads|`` is one of them, and ``|updated_utc|`` gives the day.

Pages of other generators
-------------------------

``cargo doc``, ``zig build docs`` and Doxygen write pages of their own. The table
``meerkat_api_pages`` in ``conf.py`` brings them into the manual:

.. code-block:: python

   meerkat_api_pages = {"api": "target/doc"}

``api`` is the folder in the site, and ``target/doc`` the folder in the repository that the other
program has written before Sphinx runs. Each page gets the statistics script, the reader and the
four badges. ``cargo doc`` leaves no ``index.html``. Such a folder gets a start page with a link
to every crate in it.

Pages in Org
------------

The pages below ``docs/orgmode`` are written as reStructuredText beside ``conf.py`` before
Sphinx looks for its sources. A page that has not changed is not written again, and a page whose
Org file is gone goes too. A file without the line ``Written by meerkat`` on top stays as it is.
Name the written pages in ``.gitignore``. They need Emacs 29 or newer.

A line ``#+description:`` gives the description of the page for search engines and ``llms.txt``.

A block of dot code with a file name becomes a picture, which Graphviz draws during the build.
The dark theme shows it with light lines. The page needs no other mention of the file:

.. code-block:: org

   #+caption: Who asks whom
   #+attr_rst: :alt The reader asks the server.
   #+begin_src dot :file who.svg
   digraph { rankdir=LR; reader -> server }
   #+end_src

The conversion runs no other block, and prints no date, author or table of contents. A name
such as ``EESSI_USER_INSTALL`` needs no quoting: only ``a_{b}`` and ``a^{b}`` lower or raise a
text. A link to another page is a file link, and these link types give the roles of Sphinx:

.. list-table::
   :header-rows: 1

   * - In Org
     - In Sphinx
   * - ``[[file:guide.org][the guide]]``
     - a link to the page
   * - ``[[file:guide.org::#deep][its end]]``
     - a link to the heading with that ``CUSTOM_ID``
   * - ``[[file:data.json][the data]]``
     - a download
   * - ``[[py:json.loads]]``
     - ``:py:obj:``
   * - ``[[rust:struct:krate::Plan]]``
     - ``:rust:struct:``
   * - ``[[zig:package.run]]``, ``[[autodoc:package.proc]]``
     - ``:zig:obj:``, ``:zig:autodoc:``
   * - ``[[site:rgpot:howto/index]]``
     - a page of another manual, by its name in ``intersphinx_mapping``
   * - ``[[man:bwrap(1)]]``, ``[[term:word]]``, ``[[ref:label]]``
     - ``:manpage:``, ``:term:``, ``:ref:``
