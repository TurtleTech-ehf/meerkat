Scoped portfolio rollups
========================

Aggregate multiple repositories into a single lab, personal, or company
adoption page without double-counting citations across shared papers:

.. code-block:: bash

   meerkat rollup --manifest rollup.toml

Meerkat fetches each project's live ``stats.json``, extracts every ``own = true``
Digital Object Identifier (DOI), deduplicates by normalized lowercase DOI across
the entire portfolio, and renders a combined JSON snapshot, horizontal bar SVG,
and Hugo/Org/MyST page.

When building a combined portfolio snapshot, two projects may share the same
slug. A project is recognised from run to run by the address of its report, and
by the host, owner and name in ``repo_url`` when that address changed.
``--local-map`` lists a local report under ``github.com/owner/name``, or under
the slug when no other project has it.

A redirect of a report is followed within the same site, for example from
``example.org`` to ``www.example.org``, and to the hosts that the manifest names
in ``stats_json_url``, ``stats_capnp_url`` and ``docs_url``. For a page that moved
from ``github.io`` to a domain of its own, set ``docs_url`` or the new address.

The chart ranks projects by downloads. A project with a measured zero keeps
its row. When a report is missing, empty, or unreadable, the project keeps the
figures of its last report and the page names the date of that report. A
project that never reported appears separately with its documentation and
repository links.

Use the project's ``status`` field when reading the JSON: ``ok`` is a report
from this run, ``cached`` keeps the figures of an earlier one, and ``error``
has none. The totals add up ``ok`` and ``cached`` rows, while ``ok_count``
counts the reports of this run.

When projects share a paper, the portfolio uses the largest citation count
reported for its DOI once. The sum of the project counts can therefore
exceed the portfolio total. ``citations_by_doi`` lists the counts behind
that total; a project with no DOI adds its citation total as it is. Registry
counts include repeat downloads and can span different periods.

To render these portfolio counts and citations in a custom layout, set
``format = "json"`` in ``[output]`` and keep the ``json`` and ``svg`` paths.
This leaves page authorship with the site. See the
`research software portfolio <https://research.rgoswami.me/software/stats/>`_
for an interactive example.

Embedding upstream contributions
--------------------------------

A rollup manifest can also include a ``[contributor]`` table, one or more
``[[contributions]]`` entries, an optional ``output.contributions_svg`` chart,
and ``[cv]`` export targets. Meerkat appends a **"Contributions to Other
Projects"** section to the rendered rollup page while keeping upstream stars and
package reach strictly separate from your owned-project totals. See
:doc:`contributions` for the full schema and CV renderer options.
