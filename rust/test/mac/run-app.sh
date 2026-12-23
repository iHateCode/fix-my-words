#!/bin/sh
# Builds and runs the full Mac app acceptance checks: test/mac/run-app.sh <results folder> [mode...]
# Waits up to 10 minutes per mode for an unlocked, quiet Mac.
# Exit codes from app-driver:
#   0 = PASS, 1 = FAIL, 3 = clean ABORT (not run, retryable), 4 = clipboard NOT put back (stop!),
#   129/130/143 = SIGHUP/SIGINT/SIGTERM (stop whole run immediately).
#   Any other exit code (e.g. a crash): stop whole run immediately without starting further modes.
# Never deletes temp folders and never touches the current Fix My Words app or its saved key.
set -u
script_path=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
cd "$(dirname "$0")/../.."
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"

if [ $# -lt 1 ]; then
    echo "usage: test/mac/run-app.sh <results folder> [mode...]" >&2
    exit 2
fi

out=$1
shift

if [ -e "$out" ]; then
    if [ ! -d "$out" ]; then
        echo "error: results path exists and is not a directory: $out" >&2
        exit 2
    fi
    if [ -n "$(ls -A "$out" 2>/dev/null)" ]; then
        echo "error: results folder must be new or empty: $out" >&2
        exit 2
    fi
fi

mkdir -p "$out/logs"
failed=0
interrupted_code=0
note() { echo "$1" | tee -a "$out/summary.txt"; }

# Record signals without exiting mid-child so app-driver can finish waiting for an in-flight paste,
# restoring the clipboard, and stopping its children before the script exits.
trap 'interrupted_code=130' INT
trap 'interrupted_code=143' TERM
trap 'interrupted_code=129' HUP

if [ -n "${FMW_TEST_STANDIN_DRIVER:-}" ]; then
    driver_bin="$FMW_TEST_STANDIN_DRIVER"
    app_bin="/bin/true"
    stub_bin="/bin/true"
    pad_bin="/bin/true"
else
    if [ "$(shasum -a 256 < patches/winit-0.30.13-panel.patch)" != "$(cat vendor/winit/.panel-patch-sha256 2>/dev/null)" ]; then
        echo "vendor/winit was not made from the current patch: move it away and run scripts/fetch-winit.sh" >&2
        exit 1
    fi

    cargo build --locked --profile measure --bin fix-my-words-poc || exit 1
    cargo build --locked --example stub_openrouter || exit 1
    swiftc -O test/mac/app.swift -o "$out/app-driver" || exit 1
    swiftc -parse-as-library ../TestPad/TestPadApp.swift -o "$out/TestPad" || exit 1

    driver_bin="$out/app-driver"
    app_bin="$PWD/target/measure/fix-my-words-poc"
    stub_bin="$PWD/target/debug/examples/stub_openrouter"
    pad_bin="$out/TestPad"
fi

if [ "$interrupted_code" -ne 0 ]; then
    note "ABORT interrupted before running modes (exit $interrupted_code)"
    exit "$interrupted_code"
fi

note "commit $(git rev-parse HEAD)$([ -z "$(git status --porcelain .)" ] || echo ' plus uncommitted changes')"
touch "$out/started"

if [ $# -gt 0 ]; then
    modes="$*"
else
    modes="controls t1-fix t2-keys t4-refused t5-clipboard t6-unsafe-clipboard t7-errors t8-keychain t9-leaks t11-quit t12-second-press t10-measure r1-vscode r2-firefox r3-safari"
fi

for mode in $modes; do
    if [ "$interrupted_code" -ne 0 ]; then
        note "ABORT interrupted (exit $interrupted_code)"
        exit "$interrupted_code"
    fi
    status=3
    last_log=""
    prev_abort_sig=""
    for try in 1 2 3 4 5; do
        log="$out/${mode}-try${try}.log"
        last_log="$log"
        FMW_RUN_APP_SH="$script_path" "$driver_bin" "$app_bin" "$stub_bin" "$pad_bin" "$out/logs" "$mode" > "$log" 2>&1
        status=$?
        case $status in
            4)
                note "FAIL: $mode (clipboard was NOT put back; stopping run without retry)"
                exit 4
                ;;
            129|130|143)
                if grep -q '^FAIL clipboard-restore:' "$log"; then
                    note "FAIL: $mode (clipboard was NOT put back during interrupt; stopping run)"
                    exit 4
                fi
                note "not run: $mode (interrupted, exit $status)"
                exit "$status"
                ;;
            0|1)
                if [ "$interrupted_code" -ne 0 ]; then
                    note "not run: $mode (interrupted, exit $interrupted_code)"
                    exit "$interrupted_code"
                fi
                break
                ;;
            3)
                if grep -q '^FAIL clipboard-restore:' "$log"; then
                    note "FAIL: $mode (clipboard was NOT put back; stopping run without retry)"
                    exit 4
                fi
                if [ "$interrupted_code" -ne 0 ]; then
                    note "not run: $mode (interrupted, exit $interrupted_code)"
                    exit "$interrupted_code"
                fi
                abort_line=$(grep '^ABORT ' "$log" | tail -1)
                note "not run: $mode try $try ($abort_line)"
                if grep -qE '^ABORT (the clipboard|macOS asked|no Accessibility|another build|a key is already saved|Settings window did not show key state|Safari is already running|.*is not installed|.*showed a first-start)' "$log"; then
                    break
                fi
                abort_point=$(grep -E '^(PASS|FAIL) ' "$log" | grep -v '^PASS clipboard-restore:' | tail -1 | cut -d: -f1)
                norm_reason=$(printf '%s' "$abort_line" | sed 's/[0-9][0-9.]*/N/g')
                abort_sig="${abort_point}|${norm_reason}"
                if [ "$try" -ge 2 ] && [ "$abort_sig" = "$prev_abort_sig" ]; then
                    note "not run: $mode (stopped twice at the same point for the same reason; not retrying)"
                    break
                fi
                prev_abort_sig="$abort_sig"
                sleep 5
                if [ "$interrupted_code" -ne 0 ]; then
                    note "ABORT interrupted (exit $interrupted_code)"
                    exit "$interrupted_code"
                fi
                ;;
            *)
                note "FAIL: $mode (unexpected exit $status; stopping run)"
                exit 1
                ;;
        esac
    done

    editors=""
    if [ -n "$last_log" ] && [ -f "$last_log" ]; then
        editors=$(grep '^INFO editor=' "$last_log" | sed 's/^INFO editor=//' | tr '\n' ',' | sed 's/,$//; s/,/, /g')
    fi
    editor_note=""
    if [ -n "$editors" ]; then
        editor_note=" [editor: $editors]"
    fi

    if [ $status -eq 0 ]; then
        note "PASS: $mode$editor_note"
    elif [ $status -eq 3 ]; then
        note "not run: $mode$editor_note"
        failed=1
    else
        note "FAIL: $mode (exit $status)$editor_note"
        failed=1
    fi
done

if [ -z "${FMW_TEST_STANDIN_DRIVER:-}" ]; then
    sleep 5
    if [ "$interrupted_code" -ne 0 ]; then
        note "ABORT interrupted (exit $interrupted_code)"
        exit "$interrupted_code"
    fi
    crashes=$(find "$HOME/Library/Logs/DiagnosticReports" /Library/Logs/DiagnosticReports -name 'fix-my-words-poc*' -newer "$out/started" 2>/dev/null)
    if [ -n "$crashes" ]; then
        failed=1
        note "UNEXPECTED: crash reports: $crashes"
    else
        note "as expected: no crash report for fix-my-words-poc"
    fi
fi

note "done, $([ $failed -eq 0 ] && echo 'everything as expected' || echo 'NOT everything as expected')"
exit $failed
