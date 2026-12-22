Load-Safe Antics Integration
============================

`Antics <https://antics.turtletech.us/>`_ provides cookieless, privacy-first
documentation analytics from TurtleTech ehf.

Meerkat enforces two strict load-safety rules:

1. **Weekly build-time snapshot by default** (``embed = false``): Meerkat makes
   one HTTP GET per project per week during GitHub Actions, writes aggregate
   counts into static ``stats.json``, and links to the live read-only public
   dashboard. Visitor page loads never hit the analytics API.
2. **Never iframe polling routes**: Antics's ``/share/{token}`` route polls
   every 15 seconds and blocks framing with ``X-Frame-Options: DENY``. Meerkat
   rejects ``embed = true`` unless configured strictly for Antics's zero-JS,
   non-polling, rollup-only ``/d/{token}/widget`` endpoint (available on Antics
   paid plans). ``widget_url`` has to be that page on ``api_base`` or
   ``dashboard_base``, over HTTPS.
