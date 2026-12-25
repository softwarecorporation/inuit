#!/bin/sh
# From the workspace root, compare the ABI-only program with the hosted CLI.
set -eu
app=examples/companion
font=examples/fonts/Geist-Regular.ttf
cli=${CARGO_TARGET_DIR:-target}/debug/inuit
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
"${IN_BIN:-in}" build --path "$app/snapshot/main.in" --out "$out/snapshot"
"$cli" ir "$app/CompanionScreen.inui" --for-inuit > "$out/view.json"
"$cli" render "$app/CompanionScreen.inui" --context "$app/context.json" \
    --width 390 --height 844 --scale 2 --font "$font" --snap "$out/cli.png"
snapshot() {
    "$out/snapshot" 3< "$out/view.json" 4< "$1" 5< "$font" > "$out/direct.png"
}
snapshot "$app/context.json"
cmp "$out/cli.png" "$out/direct.png"
# A hundred rows exceed the spare font space. Retry with the same inputs.
python3 -c 'import json, sys
data = json.load(sys.stdin)
data["items"] *= 20
json.dump(data, sys.stdout)' < "$app/context.json" > "$out/long.json"
"$cli" render "$app/CompanionScreen.inui" --context "$out/long.json" \
    --width 390 --height 844 --scale 2 --font "$font" --snap "$out/long.png"
snapshot "$out/long.json"
cmp "$out/long.png" "$out/direct.png"
printf '{' > "$out/invalid"
dd if=/dev/zero of="$out/full" bs=65536 count=1 2>/dev/null
for context in /dev/null "$out/invalid" "$out/full"; do
    if snapshot "$context"; then exit 1; fi
    test ! -s "$out/direct.png"
done
echo 'Direct PNG matches the CLI; empty, malformed and oversized inputs wrote nothing.'
