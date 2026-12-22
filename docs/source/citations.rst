Method-Aware Runtime Citations (``citations.toml``)
===================================================

Meerkat uses one ``citations.toml`` per repository to drive three synchronized
artifacts:

1. **Zero-dependency runtime citation codegen** for C++20, Rust, and Python.
2. **Documentation "How to Cite" pages** via ``meerkat render-citing``.
3. **Automatic DOI tracking** in ``meerkat fetch`` (strictly ``own = true``
   entries, so upstream method references with ``own = false`` are cited at
   runtime without inflating own-software citation counts).

Code Generation
---------------

.. code-block:: bash

   meerkat check-cite --config citations.toml
   meerkat codegen-cite --config citations.toml --lang cpp --out include/CitationsRegistry.hpp
   meerkat codegen-cite --config citations.toml --lang rust --out src/citations.rs
   meerkat codegen-cite --config citations.toml --lang python --out src/pkg/_citations.py

The C++ namespace (``--namespace``, by default ``<slug>_cite``) and the enum
names made from the entry keys have to be identifiers, and ``bibtex_filename`` a
plain file name, because the generated code writes it into the directory of a
run. ``codegen-cite`` refuses a manifest that does not meet this.

Runtime Guarantees
------------------

* **Never corrupts stdout**: CLI tools emit only to ``stderr``.
* **Lock-free hot paths**: C++20 and Rust use ``std::atomic`` / ``AtomicU64``
  bitmasks so calling ``please_cite(...)`` inside tight loops costs nanoseconds.
* **Universal user opt-outs**: ``--no-cite``, ``NO_CITE=1``, ``RG_NO_CITE=1``,
  ``<TOOL>_NO_CITE=1``, and automatic silence under ``PYTEST_CURRENT_TEST``.
* **Verified BibTeX**: Pair with `OokCite <https://ookcite.turtletech.us/>`_
  to audit DOIs and keep every entry accurate.
