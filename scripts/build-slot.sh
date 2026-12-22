#!/bin/sh
# Runs a build command when one of two build slots of this Mac is free.
#
#     sh scripts/build-slot.sh cargo test -p inuit -j 2
#
# The Mac that builds Inuit is shared with other projects. At most two builds
# of Inuit run on it at once, and none starts while less than 25 GB is free.
# A slot is held until the command ends. A slot whose owner is gone is taken.
#
# Each slot has one folder for the output of cargo, and every thread that
# builds in that slot shares it. A dependency is compiled once in a slot and
# not once for each thread, so many threads take the room of two. A command
# that names CARGO_TARGET_DIR builds in the folder it names.
set -eu

slots=${INUIT_BUILD_SLOTS:-/tmp/inuit-build-slots}
targets=${INUIT_BUILD_TARGETS:-/tmp/inuit-target-place}
mkdir -p "$slots" "$targets"

# True when a process below the one numbered `$1` is building or compiling.
# The commands are listed by their names, so that a cargo of rustup is counted
# as well as a cargo on the path.
busy_below() {
    all="$1"
    frontier="$1"
    while [ -n "$frontier" ]; do
        next=""
        for at in $frontier; do
            for kid in $(pgrep -P "$at" 2>/dev/null); do
                all="$all $kid"
                next="$next $kid"
            done
        done
        frontier="$next"
    done
    for at in $all; do
        ps -o command= -p "$at" 2>/dev/null
    done | grep -qiE '(^|[ /])(cargo|rustc|rust-lld|ld|cc|clang|zig|sccache|xcodebuild|gradle|emulator)( |$)'
}

# A slot is held only while a build runs in it. When nothing below the command
# has compiled anything for a minute, the command is stopped and the slot is
# released for the builds that wait.
# The longest one command may hold a slot, in seconds. A command that needs
# longer is run again in smaller steps, so that the builds that wait get their
# turn. `INUIT_SLOT_MAX` changes it.
max=${INUIT_SLOT_MAX:-720}

watch() {
    # The clock is read at every turn. On a loaded Mac one turn takes much
    # longer than its sleep, so counting turns let a command hold its slot for
    # several times the limit.
    started=$(date +%s)
    building=$started
    while kill -0 "$1" 2>/dev/null; do
        sleep 5
        at=$(date +%s)
        if busy_below "$1"; then
            building=$at
        fi
        idle=$((at - building))
        held=$((at - started))
        if [ "$idle" -ge 60 ]; then
            echo "inuit: a build slot was held for a minute without a build running in it. Its command was stopped." >&2
            kill -TERM "$1" 2>/dev/null
            return
        fi
        if [ "$held" -ge "$max" ]; then
            echo "inuit: a command held a build slot for $((max / 60)) minutes and was stopped. Run it again in smaller steps." >&2
            kill -TERM "$1" 2>/dev/null
            return
        fi
    done
}

# The time a folder was last changed: the form of BSD's stat on macOS and of
# GNU's stat on Linux, chosen once, so that the script runs on both. A folder
# that has just gone gives the start of time, which ages it out.
if stat -f %m . >/dev/null 2>&1; then
  modified() { stat -f %m "$1" 2>/dev/null || echo 0; }
else
  modified() { stat -c %Y "$1" 2>/dev/null || echo 0; }
fi

free=$(df -g / | tail -1 | awk '{print $4}')
if [ "$free" -lt 25 ]; then
    echo "inuit: ${free} GB is free, below the 25 GB a build needs. Nothing was built." >&2
    exit 75
fi

release() {
    rm -f "$slot/pid"
    rmdir "$slot"
}

while :; do
    for name in 1 2; do
        slot="$slots/$name"
        if mkdir "$slot" 2>/dev/null; then
            echo $$ > "$slot/pid"
            if [ -z "${CARGO_TARGET_DIR:-}" ]; then
                CARGO_TARGET_DIR="$targets/$name"
                export CARGO_TARGET_DIR
                echo "inuit: cargo builds in $CARGO_TARGET_DIR" >&2
            fi
            child=""
            trap 'release' EXIT
            trap 'kill "$child" 2>/dev/null; release; exit 130' INT
            trap 'kill "$child" 2>/dev/null; release; exit 143' TERM
            status=0
            "$@" &
            child=$!
            watch "$child" &
            wait "$child" || status=$?
            release
            trap - EXIT INT TERM
            exit "$status"
        fi
        owner=$(cat "$slot/pid" 2>/dev/null || true)
        if [ -n "$owner" ] && ! kill -0 "$owner" 2>/dev/null; then
            # The owner is gone, so the slot is free.
            rm -f "$slot/pid"
            rmdir "$slot" 2>/dev/null || true
        elif [ -z "$owner" ] && [ "$(( $(date +%s) - $(modified "$slot") ))" -gt 60 ]; then
            # A slot made more than a minute ago and never taken.
            rmdir "$slot" 2>/dev/null || true
        fi
    done
    sleep 5
done
