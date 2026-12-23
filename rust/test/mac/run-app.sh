#!/bin/sh
# Builds and runs the full Mac app acceptance checks: test/mac/run-app.sh <results folder> [mode...]
# Waits up to 10 minutes per mode for an unlocked, quiet Mac. Exit 3 from app means not run.
# Never deletes temp folders and never touches the current Fix My Words app or its saved key.
set -u
cd "$(dirname "$0")/../.."
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"

if [ $# -lt 1 ]; then
    echo "usage: test/mac/run-app.sh <results folder> [mode...]" >&2
    exit 2
fi

out=$1
shift
mkdir -p "$out/logs"
failed=0
note() { echo "$1" | tee -a "$out/summary.txt"; }

if [ "$(shasum -a 256 < patches/winit-0.30.13-panel.patch)" != "$(cat vendor/winit/.panel-patch-sha256 2>/dev/null)" ]; then
    echo "vendor/winit was not made from the current patch: move it away and run scripts/fetch-winit.sh" >&2
    exit 1
fi

cargo build --locked --profile measure --bin fix-my-words-poc || exit 1
cargo build --locked --example stub_openrouter || exit 1
swiftc -O test/mac/app.swift -o "$out/app-driver" || exit 1
swiftc -parse-as-library ../TestPad/TestPadApp.swift -o "$out/TestPad" || exit 1

app_bin="$PWD/target/measure/fix-my-words-poc"
stub_bin="$PWD/target/debug/examples/stub_openrouter"
pad_bin="$out/TestPad"

note "commit $(git rev-parse HEAD)$([ -z "$(git status --porcelain .)" ] || echo ' plus uncommitted changes')"
touch "$out/started"

if [ $# -gt 0 ]; then
    modes="$*"
else
    modes="controls t1-fix t2-keys t4-refused t5-clipboard t6-unsafe-clipboard t7-errors t8-keychain t9-leaks t11-quit t12-second-press t10-measure"
fi

for mode in $modes; do
    status=3
    for try in 1 2 3 4 5; do
        log="$out/${mode}-try${try}.log"
        "$out/app-driver" "$app_bin" "$stub_bin" "$pad_bin" "$out/logs" "$mode" > "$log" 2>&1
        status=$?
        [ $status -eq 3 ] || break
        note "not run: $mode try $try ($(grep '^ABORT ' "$log" | tail -1))"
        # Stop retrying immediately when the clipboard is concealed/unreadable or macOS prompts.
        if grep -qE '^ABORT (the clipboard|macOS asked|no Accessibility|another build)' "$log"; then
            break
        fi
        sleep 5
    done

    if [ $status -eq 0 ]; then
        note "PASS: $mode"
    elif [ $status -eq 3 ]; then
        note "not run: $mode"
        failed=1
    else
        note "FAIL: $mode (exit $status)"
        failed=1
    fi
done

sleep 5
crashes=$(find "$HOME/Library/Logs/DiagnosticReports" /Library/Logs/DiagnosticReports -name 'fix-my-words-poc*' -newer "$out/started" 2>/dev/null)
if [ -n "$crashes" ]; then
    failed=1
    note "UNEXPECTED: crash reports: $crashes"
else
    note "as expected: no crash report for fix-my-words-poc"
fi

note "done, $([ $failed -eq 0 ] && echo 'everything as expected' || echo 'NOT everything as expected')"
exit $failed
