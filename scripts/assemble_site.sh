#!/usr/bin/env bash
# Assemble the SvelteKit landing page and Sphinx docs into dist/
# and verify every required output before Cloudflare Pages deployment.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
site_dir="$repo_root/site-svelte/build"
docs_dir="$repo_root/docs/build"
dist_dir="$repo_root/dist"

# Sync canonical branding assets into site-svelte/static before building
cp "$repo_root"/branding/* "$repo_root/site-svelte/static/"

if [[ ! -d "$site_dir" ]]; then
  printf 'missing landing page build at %s (run npm run build in site-svelte)\n' "$site_dir" >&2
  exit 1
fi
if [[ ! -d "$docs_dir" ]]; then
  printf 'missing Sphinx docs build at %s (run sphinx-build -b html docs/source docs/build)\n' "$docs_dir" >&2
  exit 1
fi

rm -rf "$dist_dir"
mkdir -p "$dist_dir"
cp -r "$site_dir/." "$dist_dir/"
cp -r "$docs_dir" "$dist_dir/docs"
find "$dist_dir/docs" -name '.doctrees' -type d -prune -exec rm -rf {} +
find "$dist_dir/docs" -name '.buildinfo' -type f -delete

# The landing page uses the manual's pinned files. Its styles name the
# two families without the suffix that Fontsource adds to variable fonts.
(
  cd "$dist_dir"
  for sheet in docs/_static/fonts/*/*.css; do
    sed -e "s/ Variable'/'/g" -e "s|url(\\./files/|url(/${sheet%/*}/files/|g" "$sheet"
  done > fonts.css
)

required_files=(
  index.html
  fonts.css
  404.html
  _headers
  _routes.json
  community/index.html
  antics-badge.svg
  meerkat-badge.svg
  ookcite-badge.svg
  snapper-badge.svg
  meerkat_logo.png
  og-card.png
  apple-touch-icon.png
  favicon.ico
  robots.txt
  sitemap.xml
  llms.txt
  llms-full.txt
  .well-known/security.txt
  .well-known/agent-skills/index.json
  .well-known/agent-skills/meerkat-adoption/SKILL.md
  stats.capnp.bin
  stats.json
  docs/index.html
  docs/quickstart.html
  docs/citations.html
  docs/antics.html
  docs/rollups.html
)

for rel in "${required_files[@]}"; do
  if [[ ! -s "$dist_dir/$rel" ]]; then
    printf 'assembled site is missing %s\n' "$rel" >&2
    exit 1
  fi
done

if ! grep -Fq 'https://antics.turtletech.us/' "$dist_dir/index.html"; then
  printf 'assembled index.html is missing the Antics funnel link\n' >&2
  exit 1
fi
if ! grep -Fq 'https://ookcite.turtletech.us/' "$dist_dir/index.html"; then
  printf 'assembled index.html is missing the OokCite funnel link\n' >&2
  exit 1
fi

node --test "$repo_root/site-svelte/test/distribution.mjs"
printf 'assembled and verified dist/ (%d required artifacts)\n' "${#required_files[@]}"
