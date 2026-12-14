Scoped Portfolio Rollups
========================

Aggregate multiple repositories into a single lab, personal, or company
adoption page without double-counting citations across shared papers:

.. code-block:: bash

   meerkat rollup --manifest rollup.toml

Meerkat fetches each project's live ``stats.json``, extracts every ``own = true``
DOI, deduplicates by normalized lowercase DOI across the entire portfolio, and
renders a combined JSON snapshot, horizontal bar SVG, and Hugo/Org/MyST page.

The chart ranks reporting projects by downloads. A project with a measured
zero keeps its row. A missing or empty report appears separately with its
documentation and repository links. Use the project's ``status`` field when
reading the JSON. Only ``ok`` rows contribute to the comparison.

When projects share a paper, the portfolio uses the largest citation count
reported for its DOI once. The sum of the project counts can therefore
exceed the portfolio total. Registry counts include repeat downloads and
can span different periods.

For a custom site layout, set ``format = "json"`` in ``[output]`` and keep
the ``json`` and ``svg`` paths. This leaves page authorship with the site.
See the `research software portfolio <https://research.rgoswami.me/software/stats/>`_
for an interactive example.

Embedding upstream contributions
--------------------------------

A rollup manifest can also include a ``[contributor]`` table, one or more
``[[contributions]]`` entries, an optional ``output.contributions_svg`` chart,
and ``[cv]`` export targets. Meerkat appends a **"Contributions to Other
Projects"** section to the rendered rollup page while keeping upstream stars and
package reach strictly separate from your owned-project totals. See
:doc:`contributions` for the full schema and CV renderer options.
