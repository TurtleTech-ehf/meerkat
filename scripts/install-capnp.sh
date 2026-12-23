#!/usr/bin/env bash
# Builds the Cap'n Proto schema compiler from source and installs it in
# /usr/local/bin. The workflows use it on macOS runners with an Intel processor:
# Homebrew has no package of capnp for them, and it builds a new cmake before it
# builds capnp, which takes half an hour.
set -euo pipefail

version=1.6.1
sha256=b293b30426b0cb7cf528a24c118ba484aaf9fbed887b723aded02ce4f369bfa2

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL --retry 3 --max-time 120 -o "$work/capnproto.tar.gz" \
  "https://github.com/capnproto/capnproto/archive/refs/tags/v$version.tar.gz"
echo "$sha256  $work/capnproto.tar.gz" | shasum -a 256 -c -
tar -xzf "$work/capnproto.tar.gz" -C "$work"

cmake -S "$work/capnproto-$version" -B "$work/build" \
  -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF
cmake --build "$work/build" --target capnp_tool --parallel "$(getconf _NPROCESSORS_ONLN)"
sudo install -m 0755 "$work/build/c++/src/capnp/capnp" /usr/local/bin/capnp
capnp --version
