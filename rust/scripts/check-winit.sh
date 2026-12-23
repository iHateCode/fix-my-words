#!/bin/sh
# Fails if vendor/winit was not made from the current patch: a panel built with an old one takes the keyboard.
set -eu
cd "$(dirname "$0")/.."
if [ "$(shasum -a 256 < patches/winit-0.30.13-panel.patch)" != "$(cat vendor/winit/.panel-patch-sha256 2>/dev/null)" ]; then
    echo "vendor/winit was not made from the current patch: move it away and run scripts/fetch-winit.sh" >&2
    exit 1
fi
