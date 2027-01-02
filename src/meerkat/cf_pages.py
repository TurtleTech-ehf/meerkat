"""Cloudflare Pages artifact generators for Sphinx documentation sites.

Pure stdlib helpers that emit strict ``_headers``, quota-scoped
``_routes.json``, and a ``functions/_middleware.js`` handler implementing
RFC 9110 ``Accept: text/markdown`` negotiation and fail-closed
``/.well-known/*`` 404 responses with HTTP 304 passthrough.
"""

from __future__ import annotations

import base64
import hashlib
import html
import json
import os
import re
from pathlib import Path
from typing import Mapping, Sequence
from urllib.parse import unquote

from meerkat.files import atomic_write_bytes

__all__ = [
    "DEFAULT_CONTENT_SIGNAL",
    "DEFAULT_MARKDOWN_ROUTES",
    "DEFAULT_ROUTES_EXCLUDE",
    "DEFAULT_ROUTES_INCLUDE",
    "cf_headers_content",
    "cf_middleware_js_content",
    "cf_routes_json_content",
    "fingerprinted_static_paths",
    "harden_headers_csp",
    "harden_html_scripts",
    "harden_site_output",
]

DEFAULT_CONTENT_SIGNAL = "ai-train=yes, search=yes, ai-input=yes"
_NO_VARY_SEARCH = (
    'params=("utm_source" "utm_medium" "utm_campaign" "utm_term" '
    '"utm_content" "gclid" "fbclid")'
)
_DISCOVERY_LINKS = (
    '</llms.txt>; rel="alternate"; type="text/markdown"',
    '</llms-full.txt>; rel="alternate"; type="text/markdown"',
    '</.well-known/agent-skills/index.json>; rel="service-doc"; type="application/json"',
    '</sitemap.xml>; rel="sitemap"; type="application/xml"',
)
DEFAULT_ROUTES_INCLUDE: tuple[str, ...] = (
    "/",
    "/index.html",
    "/.well-known/*",
)
DEFAULT_ROUTES_EXCLUDE: tuple[str, ...] = (
    "/.well-known/security.txt",
    "/.well-known/agent-skills/*",
)
DEFAULT_MARKDOWN_ROUTES: tuple[tuple[str, str], ...] = (
    ("/", "/llms.txt"),
    ("/index.html", "/llms.txt"),
)

# The reading switch loads its script from the first address and its formatter from the second.
_SNAPPER = ("https://snapper.turtletech.us", "https://app.snapper.turtletech.us")

# MathJax loads its script, its fonts and the tables for screen readers from here.
_MATHJAX = "https://cdn.jsdelivr.net"

_MAX_ROUTE_RULES = 100
_MAX_ROUTE_RULE_LEN = 100

_SCRIPT_TAG_RE = re.compile(r"<script\b([^>]*)>(.*?)</script>", re.IGNORECASE | re.DOTALL)
_SCRIPT_ATTR_RE = re.compile(
    r"""([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"""
)
_EXECUTABLE_SCRIPT_TYPES = frozenset(
    {
        "",
        "text/javascript",
        "application/javascript",
        "text/ecmascript",
        "application/ecmascript",
        "module",
    }
)
_FINGERPRINTED_ASSET_RE = re.compile(r"\.[0-9a-f]{8,}\.(?:css|js)$", re.IGNORECASE)
_CSP_HEADER_RE = re.compile(r"^([ \t]*Content-Security-Policy:[ \t]*)(.+)$", re.IGNORECASE | re.MULTILINE)


def _default_csp(
    *,
    allow_mathjax_cdn: bool = True,
    script_hashes: Sequence[str] | None = None,
) -> str:
    script_src = ["'self'"]
    if script_hashes is None:
        script_src.append("'unsafe-inline'")
    else:
        script_src.extend(script_hashes)
    script_src.extend(
        [
            "'wasm-unsafe-eval'",
            "https://antics-api.turtletech.us",
            *_SNAPPER,
        ]
    )
    font_src = ["'self'", "data:"]
    connect_src = ["'self'", "https://antics-api.turtletech.us", *_SNAPPER]
    workers: list[str] = []
    if allow_mathjax_cdn:
        for sources in (script_src, font_src, connect_src):
            sources.append(_MATHJAX)
        # The page starts the worker that prepares formulas for a screen reader from a blob address.
        workers.append("worker-src 'self' blob:")
    directives = [
        "default-src 'self'",
        f"script-src {' '.join(script_src)}",
        "style-src 'self' 'unsafe-inline'",
        "img-src 'self' data: https:",
        f"font-src {' '.join(font_src)}",
        f"connect-src {' '.join(connect_src)}",
        *workers,
        "base-uri 'self'",
        "form-action 'self'",
        "frame-ancestors 'self'",
        "object-src 'none'",
        "upgrade-insecure-requests",
    ]
    return "; ".join(directives)


def cf_headers_content(
    *,
    content_signal: str = DEFAULT_CONTENT_SIGNAL,
    csp: str | None = None,
    allow_mathjax_cdn: bool = True,
    script_hashes: Sequence[str] | None = None,
    extra_rules: str = "",
) -> str:
    """Build a Cloudflare Pages ``_headers`` file for a Sphinx site.

    Pass ``csp=""`` to omit ``Content-Security-Policy``; pass ``csp=None``
    for the default Sphinx-compatible policy.
    """
    policy = (
        _default_csp(allow_mathjax_cdn=allow_mathjax_cdn, script_hashes=script_hashes)
        if csp is None
        else csp.strip()
    )
    signal = str(content_signal or DEFAULT_CONTENT_SIGNAL).strip()
    global_lines = [
        "/*",
        "  Strict-Transport-Security: max-age=31536000; includeSubDomains",
    ]
    if policy:
        global_lines.append(f"  Content-Security-Policy: {policy}")
    global_lines.extend(
        [
            "  X-Content-Type-Options: nosniff",
            "  X-Frame-Options: SAMEORIGIN",
            "  Referrer-Policy: strict-origin-when-cross-origin",
            "  Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()",
            "  Cross-Origin-Opener-Policy: same-origin",
            "  Cross-Origin-Resource-Policy: same-site",
            f"  No-Vary-Search: {_NO_VARY_SEARCH}",
            f"  Content-Signal: {signal}",
            f"  Link: {', '.join(_DISCOVERY_LINKS)}",
        ]
    )
    sections = [
        "\n".join(global_lines),
        "/\n  Vary: Accept",
        "/index.html\n  Vary: Accept",
        "\n".join(
            [
                "/llms.txt",
                "  Content-Type: text/markdown; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/llms-full.txt",
                "  Content-Type: text/markdown; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/robots.txt",
                "  Content-Type: text/plain; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/sitemap.xml",
                "  Content-Type: application/xml; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/.well-known/security.txt",
                "  Content-Type: text/plain; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=3600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/.well-known/agent-skills/index.json",
                "  Content-Type: application/json; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/.well-known/agent-skills/*/SKILL.md",
                "  Content-Type: text/markdown; charset=utf-8",
                "  Access-Control-Allow-Origin: *",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=600, must-revalidate",
            ]
        ),
        "\n".join(
            [
                "/_static/*",
                "  Cache-Control: public, max-age=86400, stale-while-revalidate=604800",
            ]
        ),
        "\n".join(
            [
                "/_static/fonts/*",
                "  ! Cache-Control",
                "  Cache-Control: public, max-age=31536000, immutable",
            ]
        ),
        "\n".join(
            [
                "/_images/*",
                "  ! Cross-Origin-Resource-Policy",
                "  Cross-Origin-Resource-Policy: cross-origin",
                "  Cache-Control: public, max-age=86400, stale-while-revalidate=604800",
            ]
        ),
    ]
    extra = extra_rules.strip()
    if extra:
        sections.append(extra)
    return "\n\n".join(sections) + "\n"


def _dedupe_rules(rules: Sequence[str]) -> list[str]:
    out: list[str] = []
    for item in rules:
        rule = str(item).strip()
        if not rule:
            continue
        if not rule.startswith("/"):
            raise ValueError(f"Cloudflare Pages route rule must start with '/': {rule!r}")
        if len(rule) > _MAX_ROUTE_RULE_LEN:
            raise ValueError(
                f"Cloudflare Pages route rule exceeds {_MAX_ROUTE_RULE_LEN} chars: {rule!r}"
            )
        if rule not in out:
            out.append(rule)
    return out


def cf_routes_json_content(
    *,
    include: Sequence[str] | None = None,
    exclude: Sequence[str] | None = None,
) -> str:
    """Build a quota-scoped Cloudflare Pages ``_routes.json``.

    Defaults to invoking Functions only on ``/``, ``/index.html``, and
    non-static ``/.well-known/*`` paths, keeping static assets and inner
    documentation pages on Cloudflare's free static asset edge.
    """
    inc = _dedupe_rules(DEFAULT_ROUTES_INCLUDE if include is None else include)
    exc = _dedupe_rules(DEFAULT_ROUTES_EXCLUDE if exclude is None else exclude)
    if not inc:
        raise ValueError("Cloudflare Pages _routes.json requires at least one include rule")
    if len(inc) + len(exc) > _MAX_ROUTE_RULES:
        raise ValueError(
            f"Cloudflare Pages _routes.json has {len(inc) + len(exc)} rules "
            f"(limit is {_MAX_ROUTE_RULES})"
        )
    payload = {
        "version": 1,
        "include": inc,
        "exclude": exc,
    }
    return json.dumps(payload, indent=2, ensure_ascii=True) + "\n"


def cf_middleware_js_content(
    *,
    content_signal: str = DEFAULT_CONTENT_SIGNAL,
    markdown_routes: Mapping[str, str] | Sequence[tuple[str, str]] | None = None,
) -> str:
    """Build a Cloudflare Pages ``functions/_middleware.js`` handler.

    Handles ``Accept: text/markdown`` content negotiation with RFC 9110
    q-value preference and fail-closed ``404`` / ``304`` handling under
    ``/.well-known/*``.
    """
    if markdown_routes is None:
        pairs = list(DEFAULT_MARKDOWN_ROUTES)
    elif isinstance(markdown_routes, Mapping):
        pairs = [(str(k), str(v)) for k, v in markdown_routes.items()]
    else:
        pairs = [(str(k), str(v)) for k, v in markdown_routes]
    signal = str(content_signal or DEFAULT_CONTENT_SIGNAL).strip()
    routes_literal = ",\n".join(
        f"  [{json.dumps(path)}, {json.dumps(target)}]" for path, target in pairs
    )
    links_literal = ",\n".join(f"  {json.dumps(link)}" for link in _DISCOVERY_LINKS)
    return (
        "const MARKDOWN_ROUTES = new Map([\n"
        f"{routes_literal},\n"
        "]);\n\n"
        "const DISCOVERY_LINK_HEADER = [\n"
        f"{links_literal},\n"
        "].join(', ');\n\n"
        f"const NO_VARY_SEARCH = {json.dumps(_NO_VARY_SEARCH)};\n"
        f"const CONTENT_SIGNAL = {json.dumps(signal)};\n\n"
        "function prefersMarkdown(acceptHeader) {\n"
        "  if (!acceptHeader) return false;\n"
        "  let mdQ = -1;\n"
        "  let htmlQ = -1;\n"
        "  for (const part of acceptHeader.split(',')) {\n"
        "    const pieces = part.trim().split(';');\n"
        "    const media = (pieces[0] || '').trim().toLowerCase();\n"
        "    let q = 1.0;\n"
        "    for (let i = 1; i < pieces.length; i++) {\n"
        "      const m = pieces[i].trim().match(/^q=([0-9.]+)$/i);\n"
        "      if (m) {\n"
        "        const parsed = Number.parseFloat(m[1]);\n"
        "        if (!Number.isNaN(parsed)) q = parsed;\n"
        "      }\n"
        "    }\n"
        "    if (media === 'text/markdown') mdQ = Math.max(mdQ, q);\n"
        "    if (media === 'text/html' || media === 'application/xhtml+xml') htmlQ = Math.max(htmlQ, q);\n"
        "  }\n"
        "  return mdQ > 0 && mdQ >= htmlQ;\n"
        "}\n\n"
        "export async function onRequest(context) {\n"
        "  const { request, env, next } = context;\n"
        "  if (request.method !== 'GET' && request.method !== 'HEAD') {\n"
        "    return next();\n"
        "  }\n\n"
        "  const url = new URL(request.url);\n\n"
        "  if (url.pathname.startsWith('/.well-known/')) {\n"
        "    const assetResp = await env.ASSETS.fetch(request);\n"
        "    if (assetResp.status === 304) {\n"
        "      return assetResp;\n"
        "    }\n"
        "    const ct = (assetResp.headers.get('Content-Type') || '').toLowerCase();\n"
        "    if (assetResp.status === 404 || (assetResp.ok && ct.includes('text/html'))) {\n"
        "      return new Response('Not Found\\n', {\n"
        "        status: 404,\n"
        "        headers: {\n"
        "          'Content-Type': 'text/plain; charset=utf-8',\n"
        "          'Cache-Control': 'no-store',\n"
        "          'Cross-Origin-Resource-Policy': 'same-site',\n"
        "        },\n"
        "      });\n"
        "    }\n"
        "    if (!assetResp.ok) {\n"
        "      return assetResp;\n"
        "    }\n"
        "    const headers = new Headers(assetResp.headers);\n"
        "    if (url.pathname.endsWith('.json')) {\n"
        "      headers.set('Content-Type', 'application/json; charset=utf-8');\n"
        "    } else if (url.pathname.endsWith('.md')) {\n"
        "      headers.set('Content-Type', 'text/markdown; charset=utf-8');\n"
        "    } else if (url.pathname.endsWith('.txt')) {\n"
        "      headers.set('Content-Type', 'text/plain; charset=utf-8');\n"
        "    }\n"
        "    headers.set('Access-Control-Allow-Origin', '*');\n"
        "    headers.set('Cross-Origin-Resource-Policy', 'cross-origin');\n"
        "    return new Response(request.method === 'HEAD' ? null : assetResp.body, {\n"
        "      status: assetResp.status,\n"
        "      headers,\n"
        "    });\n"
        "  }\n\n"
        "  const mdPath = MARKDOWN_ROUTES.get(url.pathname);\n"
        "  if (!mdPath || !prefersMarkdown(request.headers.get('Accept') || '')) {\n"
        "    return next();\n"
        "  }\n\n"
        "  const mdUrl = new URL(mdPath, url.origin);\n"
        "  const assetResp = await env.ASSETS.fetch(new Request(mdUrl.toString(), {\n"
        "    method: 'GET',\n"
        "    headers: { Accept: 'text/markdown, text/plain, */*' },\n"
        "  }));\n"
        "  if (!assetResp.ok) {\n"
        "    return next();\n"
        "  }\n\n"
        "  const text = await assetResp.text();\n"
        "  const tokens = Math.max(1, Math.ceil(text.length / 4));\n"
        "  const headers = new Headers(assetResp.headers);\n"
        "  headers.set('Content-Type', 'text/markdown; charset=utf-8');\n"
        "  headers.set('Vary', 'Accept');\n"
        "  headers.set('x-markdown-tokens', String(tokens));\n"
        "  headers.set('Content-Signal', CONTENT_SIGNAL);\n"
        "  headers.set('Cross-Origin-Resource-Policy', 'same-site');\n"
        "  headers.set('No-Vary-Search', NO_VARY_SEARCH);\n"
        "  headers.set('Access-Control-Allow-Origin', '*');\n"
        "  headers.set('Link', DISCOVERY_LINK_HEADER);\n"
        "  return new Response(request.method === 'HEAD' ? null : text, {\n"
        "    status: assetResp.status,\n"
        "    headers,\n"
        "  });\n"
        "}\n"
    )


def _parse_script_attrs(attr_text: str) -> dict[str, str]:
    attrs: dict[str, str] = {}
    for match in _SCRIPT_ATTR_RE.finditer(attr_text):
        key = match.group(1).lower()
        val = (
            match.group(2)
            if match.group(2) is not None
            else (match.group(3) if match.group(3) is not None else (match.group(4) or ""))
        )
        attrs[key] = html.unescape(val)
    return attrs


def harden_html_scripts(outdir: Path) -> list[str]:
    """Attach SHA-384 SRI to local ``<script src>`` tags and collect inline script hashes."""
    root = Path(outdir).resolve()
    sri_cache: dict[Path, str] = {}
    inline_hashes: set[str] = set()

    for dirpath, _, filenames in os.walk(root):
        here = Path(dirpath)
        rel_dir = here.relative_to(root)
        if rel_dir.parts and rel_dir.parts[0] in {"_static", "_sources"}:
            continue
        for filename in sorted(filenames):
            if not filename.endswith(".html"):
                continue
            page = here / filename
            try:
                original = page.read_text(encoding="utf-8")
            except (OSError, UnicodeError):
                continue

            def replace(match: re.Match[str], page_dir: Path = here) -> str:
                attrs_text = match.group(1)
                body = match.group(2)
                attrs = _parse_script_attrs(attrs_text)
                if "src" not in attrs:
                    script_type = attrs.get("type", "").split(";", 1)[0].strip().lower()
                    if script_type in _EXECUTABLE_SCRIPT_TYPES and body:
                        digest = base64.b64encode(
                            hashlib.sha256(body.encode("utf-8")).digest()
                        ).decode("ascii")
                        inline_hashes.add(f"'sha256-{digest}'")
                    return match.group(0)
                src = attrs.get("src", "").strip()
                if not src or src.startswith(("http://", "https://", "//", "data:", "blob:")):
                    return match.group(0)
                clean_src = unquote(src.split("?", 1)[0].split("#", 1)[0])
                if not clean_src:
                    return match.group(0)
                target = (
                    root / clean_src.lstrip("/")
                    if clean_src.startswith("/")
                    else page_dir / clean_src
                )
                try:
                    resolved = target.resolve()
                except OSError:
                    return match.group(0)
                if not resolved.is_relative_to(root) or not resolved.is_file():
                    return match.group(0)
                integrity = sri_cache.get(resolved)
                if integrity is None:
                    integrity = "sha384-" + base64.b64encode(
                        hashlib.sha384(resolved.read_bytes()).digest()
                    ).decode("ascii")
                    sri_cache[resolved] = integrity
                if "integrity" in attrs:
                    if attrs["integrity"] == integrity:
                        return match.group(0)
                    updated_attrs = re.sub(
                        r"""\bintegrity\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+)""",
                        f'integrity="{integrity}"',
                        attrs_text,
                        count=1,
                        flags=re.IGNORECASE,
                    )
                    return f"<script{updated_attrs}>{body}</script>"
                return f'<script{attrs_text} integrity="{integrity}">{body}</script>'

            updated = _SCRIPT_TAG_RE.sub(replace, original)
            if updated != original:
                atomic_write_bytes(page, updated.encode("utf-8"))

    return sorted(inline_hashes)


def fingerprinted_static_paths(outdir: Path) -> list[str]:
    """Return site-root paths for content-hashed CSS/JS assets under ``_static``."""
    root = Path(outdir).resolve()
    static_dir = root / "_static"
    if not static_dir.is_dir():
        return []
    found: list[str] = []
    for asset in sorted(static_dir.rglob("*")):
        if asset.is_file() and _FINGERPRINTED_ASSET_RE.search(asset.name):
            found.append("/" + asset.relative_to(root).as_posix())
    return found


def harden_headers_csp(
    headers_text: str,
    script_hashes: Sequence[str],
    *,
    fingerprinted_paths: Sequence[str] = (),
) -> str:
    """Replace ``'unsafe-inline'`` in ``script-src`` with exact SHA-256 hashes and pin hashed assets."""
    hashes = list(dict.fromkeys(script_hashes))

    def rewrite_policy(match: re.Match[str]) -> str:
        prefix, policy = match.group(1), match.group(2)
        directives = [d.strip() for d in policy.split(";") if d.strip()]
        out_directives: list[str] = []
        for directive in directives:
            parts = directive.split()
            if parts and parts[0].lower() == "script-src":
                filtered = [tok for tok in parts[1:] if tok.lower() != "'unsafe-inline'"]
                new_tokens: list[str] = []
                inserted = False
                for tok in filtered:
                    new_tokens.append(tok)
                    if not inserted and tok.lower() == "'self'":
                        for h in hashes:
                            if h not in filtered:
                                new_tokens.append(h)
                        inserted = True
                if not inserted:
                    for h in hashes:
                        if h not in new_tokens:
                            new_tokens.append(h)
                out_directives.append("script-src " + " ".join(new_tokens))
            else:
                out_directives.append(directive)
        return prefix + "; ".join(out_directives)

    rewritten = _CSP_HEADER_RE.sub(rewrite_policy, headers_text)
    existing_headings = {line.strip() for line in rewritten.splitlines() if line and not line[0].isspace()}
    additions: list[str] = []
    for asset_path in fingerprinted_paths:
        if asset_path in existing_headings:
            continue
        additions.append(
            f"{asset_path}\n"
            "  ! Cache-Control\n"
            "  Cache-Control: public, max-age=31536000, immutable"
        )
    if additions:
        rewritten = rewritten.rstrip("\n") + "\n\n" + "\n\n".join(additions) + "\n"
    return rewritten


def harden_site_output(outdir: Path) -> list[str]:
    """Attach script SRI hashes across ``outdir`` and harden ``_headers`` when present."""
    root = Path(outdir)
    hashes = harden_html_scripts(root)
    headers_path = root / "_headers"
    if headers_path.is_file():
        original = headers_path.read_text(encoding="utf-8")
        updated = harden_headers_csp(
            original,
            hashes,
            fingerprinted_paths=fingerprinted_static_paths(root),
        )
        if updated != original:
            atomic_write_bytes(headers_path, updated.encode("utf-8"))
    return hashes
