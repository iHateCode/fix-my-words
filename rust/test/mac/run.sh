#!/bin/sh
# Builds and runs the Mac text and panel checks: test/mac/run.sh <results folder>
# Waits up to 10 minutes for an unlocked, quiet Mac. Exit 3 from a driver means not run.
set -eu
cd "$(dirname "$0")/../.."
export PATH="$PATH:/opt/homebrew/opt/rustup/bin"
out=$1
mkdir -p "$out"
if [ "$(shasum -a 256 < patches/winit-0.30.13-panel.patch)" != "$(cat vendor/winit/.panel-patch-sha256 2>/dev/null)" ]; then
    echo "vendor/winit was not made from the current patch: move it away and run scripts/fetch-winit.sh" >&2
    exit 1
fi
cargo build --release --locked --example text_access
swiftc -O test/mac/driver.swift -o "$out/driver"
swiftc -parse-as-library ../TestPad/TestPadApp.swift -o "$out/TestPad"
failed=0
"$out/driver" target/release/examples/text_access textedit > "$out/textedit.log" 2>&1 || failed=$?
"$out/driver" target/release/examples/text_access pad "$out/TestPad" > "$out/pad.log" 2>&1 || failed=$?
cat "$out/textedit.log" "$out/pad.log"
exit $failed
