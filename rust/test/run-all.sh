#!/bin/sh
# Builds the panel and runs every screen check in turn: test/run-all.sh <results folder>
# Each run waits for an unlocked, quiet Mac. A run cut short by a person or a lock is tried again, up to 5 times.
# Exits 1 if any run did not end as expected, and writes the commit id and every outcome to summary.txt.
set -u
cd "$(dirname "$0")/.."
export PATH="$PATH:/opt/homebrew/opt/rustup/bin"
out=$1
mkdir -p "$out"
failed=0
note() { echo "$1" | tee -a "$out/summary.txt"; }

if [ "$(shasum -a 256 < patches/winit-0.30.13-panel.patch)" != "$(cat vendor/winit/.panel-patch-sha256 2>/dev/null)" ]; then
    echo "vendor/winit was not made from the current patch: move it away and run scripts/fetch-winit.sh" >&2
    exit 1
fi
cargo build --release --locked --example panel_test || exit 1
swiftc -O test/driver.swift -o "$out/driver" || exit 1
note "commit $(git rev-parse HEAD)$([ -z "$(git status --porcelain .)" ] || echo ' plus uncommitted changes')"
touch "$out/started"

# run <expected exit status> <kind> <renderer> <mode> [the check that must fail, for a control]
run() {
    for try in 1 2 3 4 5; do
        log="$out/$2-$3-$4-$try.log"
        "$out/driver" "$PWD/target/release/examples/panel_test" "$2" "$3" "$4" > "$log" 2>&1
        status=$?
        [ $status -eq 3 ] || break
        note "not run: $2 $3 $4 try $try was cut short"
    done
    if [ $status -eq "$1" ] && { [ $# -lt 5 ] || grep -q "^FAIL $5" "$log"; }; then
        note "as expected: $2 $3 $4 exit $status"
    else
        failed=1
        note "UNEXPECTED: $2 $3 $4 exit $status, expected $1${5:+ with FAIL $5}"
    fi
}
run 0 panel software keys
run 1 ordinary software keys "2 keys reach the panel"                         # control: takes no keys
run 1 ordinary-activating software keys "1 TextEdit active, selection kept"   # control: takes over from TextEdit
run 0 panel software reopen
run 0 panel software cycles
run 0 panel femtovg keys
run 0 panel femtovg reopen
run 0 panel femtovg cycles
run 0 panel software memory
run 0 panel femtovg memory
run 0 panel software fullscreen
run 1 ordinary software fullscreen "5 key reaches the panel"                  # control: also appears over full screen, but takes no keys

sleep 10    # macOS writes a crash report a few seconds after the crash
crashes=$(find "$HOME/Library/Logs/DiagnosticReports" /Library/Logs/DiagnosticReports -name 'panel_test*' -newer "$out/started" 2>/dev/null)
if [ -n "$crashes" ]; then
    failed=1
    note "UNEXPECTED: crash reports: $crashes"
else
    note "as expected: no crash report for panel_test"
fi
note "done, $([ $failed -eq 0 ] && echo 'everything as expected' || echo 'NOT everything as expected')"
exit $failed
