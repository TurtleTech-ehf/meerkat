Runtime citations (``citations.toml``)
======================================

Meerkat uses one ``citations.toml`` per repository to drive three synchronized
artifacts:

1. **Zero-dependency code generation** for C++20, Rust, and Python runtime citations.
2. **Documentation "How to Cite" pages** via ``meerkat render-citing``.
3. **Automatic Digital Object Identifier (DOI) citation tracking**:
   ``meerkat fetch`` counts only ``own = true`` entries. Upstream method
   references with ``own = false`` emit at runtime without inflating
   own-software totals.

Code generation
---------------

.. code-block:: bash

   meerkat check-cite --config citations.toml
   meerkat codegen-cite --config citations.toml --lang cpp --out include/CitationsRegistry.hpp
   meerkat codegen-cite --config citations.toml --lang rust --out src/citations.rs
   meerkat codegen-cite --config citations.toml --lang python --out src/pkg/_citations.py

The generator requires valid identifiers for both the C++ namespace
(``--namespace``, defaulting to ``<slug>_cite``) and the enum names derived
from entry keys. Set ``bibtex_filename`` to a plain file name; generated code
writes that file into the active run directory. ``codegen-cite`` rejects
manifests that violate these constraints.

Runtime guarantees
------------------

* **Never corrupts stdout**: CLI tools emit only to ``stderr``.
* **Lock-free hot paths**: C++20 and Rust use ``std::atomic`` / ``AtomicU64``
  bitmasks so calling ``please_cite(...)`` inside tight loops costs nanoseconds.
* **Universal user opt-outs**: ``--no-cite``, ``NO_CITE=1``, ``RG_NO_CITE=1``,
  ``<TOOL>_NO_CITE=1``, and automatic silence under ``PYTEST_CURRENT_TEST``.
* **Verified BibTeX**: Pair with `OokCite <https://ookcite.turtletech.us/>`_
  to audit DOI entries and keep every record accurate.
