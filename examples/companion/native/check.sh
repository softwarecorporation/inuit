#!/bin/sh
# From the workspace root, compare an Inauguration program with the CLI.
set -eu
app=examples/companion
font=examples/fonts/Geist-Regular.ttf
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
export CARGO_BUILD_JOBS=6
"${IN_BIN:-in}" build --path "$app/native/replay.in" --out "$out/replay"
"${CARGO_TARGET_DIR:-target}/debug/inuit" render "$app/CompanionScreen.inui" \
    --context "$app/context.json" --font "$font" --script "$app/tap-items-1.json" \
    --snap "$out/cli.png" --tree "$out/cli.json" > "$out/cli.events"

replay() {
    "$out/replay" 3< "$app/CompanionScreen.inui" 4< "$app/context.json" 5< "$font" \
        6> "$out/native.png" 7> "$out/native.json" > "$out/native.events"
}
printf '%s' '[{"x":195,"y":220}]' | replay
grep -q '"event":"choose:1"' "$out/cli.events"
for part in png json events; do cmp "$out/cli.$part" "$out/native.$part"; done
printf '%s' '[]' | replay
test ! -s "$out/native.events"
cmp "$out/cli.png" "$out/native.png"
if printf '%s' '[{"press":"unknown"}]' | replay; then exit 1; fi
for part in png json events; do test ! -s "$out/native.$part"; done
echo 'Companion PNG, tree and event match; empty and invalid scripts passed.'
