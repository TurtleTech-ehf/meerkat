Scoped Portfolio Rollups
========================

Aggregate multiple repositories into a single lab, personal, or company
adoption page without double-counting citations across shared papers:

.. code-block:: bash

   meerkat rollup --manifest rollup.toml

Meerkat fetches each project's live ``stats.json``, extracts every ``own = true``
DOI, deduplicates by normalized lowercase DOI across the entire portfolio, and
renders a combined JSON snapshot, horizontal bar SVG, and Hugo/Org/MyST page.
