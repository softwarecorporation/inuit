#!/bin/sh
# Runs a build command when one of two build slots of this Mac is free.
#
#     sh scripts/build-slot.sh cargo test -p inuit -j 2
#
# The Mac that builds Inuit is shared with other projects. At most two builds
# of Inuit run on it at once, and none starts while less than 25 GB is free.
# A slot is held until the command ends. A slot whose owner is gone is taken.
set -eu

slots=${INUIT_BUILD_SLOTS:-/tmp/inuit-build-slots}
mkdir -p "$slots"

# The time a folder was last changed: the form of BSD's stat on macOS and of
# GNU's stat on Linux, so that the script runs on both.
modified() {
  if stat -f %m "$1" 2>/dev/null; then return; fi
  stat -c %Y "$1"
}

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
            trap 'release' EXIT
            trap 'release; exit 130' INT
            trap 'release; exit 143' TERM
            status=0
            "$@" || status=$?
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
