#!/bin/sh
# Puts winit 0.30.13 plus patches/winit-0.30.13-panel.patch in vendor/winit, where Cargo.toml expects it.
set -eu
cd "$(dirname "$0")/.."
version=0.30.13
sha256=a6755fa58a9f8350bd1e472d4c3fcc25f824ec358933bba33306d0b63df5978d
if [ -e vendor/winit ]; then
    echo "vendor/winit already exists; move it away to fetch it again" >&2
    exit 1
fi
tmp=$(mktemp -d)
curl -fsSL -o "$tmp/winit.crate" "https://static.crates.io/crates/winit/winit-$version.crate"
echo "$sha256  $tmp/winit.crate" | shasum -a 256 -c -
tar -xzf "$tmp/winit.crate" -C "$tmp"
patch -f -d "$tmp/winit-$version" -p1 < "patches/winit-$version-panel.patch"
shasum -a 256 < "patches/winit-$version-panel.patch" > "$tmp/winit-$version/.panel-patch-sha256"
mkdir -p vendor
mv "$tmp/winit-$version" vendor/winit
