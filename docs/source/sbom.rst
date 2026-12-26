Bills of materials (``export-sbom``)
====================================

``meerkat export-sbom`` writes a CycloneDX 1.6 software bill of materials from the files in which
a project already names its dependencies. The same files give the same document.

.. code-block:: bash

   meerkat export-sbom --out project.cdx.json

It reads the files of the current directory that it knows:

.. list-table::
   :header-rows: 1

   * - Language or tool
     - Files
   * - Rust
     - ``Cargo.lock``
   * - Python
     - ``uv.lock``, ``pyproject.toml``
   * - JavaScript
     - ``package-lock.json``, ``bun.lock``, ``pnpm-lock.yaml``
   * - conda
     - ``pixi.lock`` (formats 6 and 7)
   * - Zig
     - ``build.zig.zon``
   * - Fortran
     - ``fpm.toml``
   * - Julia
     - ``Project.toml``
   * - R
     - ``DESCRIPTION``
   * - Nim
     - ``*.nimble``
   * - Ruby
     - ``*.gemspec``
   * - Emacs Lisp
     - ``*.el`` with the header ``Package-Requires``
   * - Meson
     - ``subprojects/*.wrap``
   * - Nix
     - ``flake.lock``
   * - Containers
     - ``Dockerfile``, ``Containerfile``

The packages of ``pixi.lock`` and ``flake.lock`` build and test the project and are no part of it, so
they have the scope ``excluded``. A project with its lock files elsewhere names them in ``meerkat.toml``:

.. code-block:: toml

   [sbom]
   lockfiles = ["Cargo.lock", "python/Cargo.lock"]
   dev_lockfiles = ["pixi.lock", "docs/uv.lock"]

The options ``--lockfile FILE`` and ``--dev-lockfile FILE`` do the same for one call, and can be
repeated. ``meerkat.toml`` also gives the name and the repository, the licence file gives the
licence, and the last tag the version. The options ``--name``, ``--repo``, ``--license`` and
``--version`` replace them, and ``--binary``, ``--target``, ``--commit`` and ``--toolchain`` tie the
document to one built program.

A package without a version or a source stops the export, so that no document leaves it out.

In a workflow
-------------

The action ``setup`` puts the program of a release on the ``PATH``. It checks the signed statement
about where the program was built, and downloads nothing else:

.. code-block:: yaml

   - uses: TurtleTech-ehf/meerkat/setup@v0.10.2
   - run: meerkat export-sbom --out project.cdx.json
