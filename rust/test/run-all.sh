#!/bin/sh
# Runs every screen check in turn: test/run-all.sh <results folder>
# Each run waits for an unlocked, quiet Mac. A run cut short by a person or a lock is tried again, up to 5 times.
set -u
cd "$(dirname "$0")/.."
out=$1
mkdir -p "$out"
swiftc -O test/driver.swift -o "$out/driver" || exit 1
run() {
    for try in 1 2 3 4 5; do
        "$out/driver" "$PWD/target/release/panel-poc" "$1" "$2" "$3" > "$out/$1-$2-$3-$try.log" 2>&1
        status=$?
        echo "$1 $2 $3 try $try: exit $status" | tee -a "$out/summary.txt"
        [ $status -eq 0 ] || [ $status -eq 1 ] && return
    done
}
run panel software keys
run ordinary software keys                # control: takes no keys
run ordinary-activating software keys     # control: must fail check 1
run panel software cycles
run panel femtovg keys
run panel femtovg cycles
run panel software memory
run panel femtovg memory
run panel software fullscreen
run ordinary software fullscreen          # control: must not appear on the full-screen space
echo done >> "$out/summary.txt"
