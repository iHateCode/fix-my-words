#!/bin/sh
# Builds and runs the Mac text and panel checks: test/mac/run.sh <results folder>
# Waits up to 10 minutes for an unlocked, quiet Mac. Exit 1: a check failed. Exit 3: none failed,
# but a part was not run.
set -eu
cd "$(dirname "$0")/../.."
export PATH="$PATH:/opt/homebrew/opt/rustup/bin"
out=$1
mkdir -p "$out"
scripts/check-winit.sh
cargo build --release --locked --example text_access
swiftc -O test/mac/driver.swift -o "$out/driver"
swiftc -parse-as-library ../TestPad/TestPadApp.swift -o "$out/TestPad"
result=0
note() { if [ "$1" -ne 3 ]; then result=1; elif [ $result -eq 0 ]; then result=3; fi; }
"$out/driver" target/release/examples/text_access textedit > "$out/textedit.log" 2>&1 || note $?
"$out/driver" target/release/examples/text_access pad "$out/TestPad" > "$out/pad.log" 2>&1 || note $?
cat "$out/textedit.log" "$out/pad.log"
exit $result
