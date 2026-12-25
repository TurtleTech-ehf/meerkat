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

   pip install "meerkat-stats[site] @ git+https://github.com/TurtleTech-ehf/meerkat@v0.7.4"

A value that ``conf.py`` sets itself wins, and ``html_theme_options`` and ``html_context`` are
merged with the ones below.

What the project files give
---------------------------

``CITATION.cff``
  * ``title`` -- the name of the project and of the site, up to the first colon.
  * ``authors`` -- the author and the line about copyright, with the current year.
  * ``version`` -- the version and the release.
  * ``url`` -- the address of the manual, for canonical links, the sitemap and the error page.
  * ``repository-code`` -- the link to the repository, and to the source of each page.
  * ``abstract`` -- the description of the site.

``meerkat.toml``
  * ``[antics] site_token`` -- the token that the pages send with a visit. It is not a secret.
  * ``[antics] share_token`` -- the public dashboard behind the badge *Stats by Antics*.
  * ``[project] slug`` -- the name of the project's report on
    `SciMap <https://scimap.rgoswami.me/>`_. Without it, the name of the repository.

``docs/source/_static``
  * ``favicon.svg``, ``favicon.ico`` or ``favicon.png`` -- the icon.
  * ``apple-touch-icon.png`` and ``site.webmanifest`` -- the icons on a phone. The folder
    ``favicons`` can hold them, and the icon, too.
  * ``logo-light.svg`` and ``logo-dark.svg`` -- the logo, when both are there.
  * ``og-card.png`` or ``og.png`` -- the picture that a shared link shows.
  * ``custom.css`` -- the style of the project.

What each page gets
-------------------

* A navigation bar with the parts that the manual has (*Get started*, *Tutorials*, *How-to*,
  *Reference*, *Explanation*), and with the other sites. A part leads to its index page, or to
  the first of its pages in the table of contents. The list ``meerkat_nav_links`` in ``conf.py``
  puts more entries between them, in the form of Shibuya's ``nav_links``.
* A link to the source of the page, when Git tracks that source. A page that a tool writes
  has no such link.
* Four badges at the foot. The one about statistics leads to the ``stats`` page of the
  manual, and the one about citations to its ``citation`` page. A manual without them leads to
  the report of the project on SciMap.
* An error page that works at every address, ``llms.txt`` with the title, address and
  description of every page, and ``llms-full.txt`` with their sources.

Pages of other generators
-------------------------

``cargo doc``, ``zig build docs`` and Doxygen write pages of their own. The table
``meerkat_api_pages`` in ``conf.py`` brings them into the manual:

.. code-block:: python

   meerkat_api_pages = {"api": "target/doc"}

``api`` is the folder in the site, and ``target/doc`` the folder in the repository that the other
program has written before Sphinx runs. Each page gets the statistics script, the reader and the
four badges. A folder without an ``index.html``, which is what ``cargo doc`` leaves, gets a
start page that names every crate in it.

Pages in Org
------------

The pages below ``docs/orgmode`` are written as reStructuredText beside ``conf.py`` before
Sphinx looks for its sources. A page that has not changed is not written again, and a page whose
Org file is gone goes too. A file without the line ``Written by meerkat`` on top stays as it is.
Name the written pages in ``.gitignore``. They need Emacs 29 or newer.

The conversion runs no source block, and prints no date, author or table of contents. A name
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
