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
# The largest accepted slices leave no aligned layout space. Retry without
# overwriting the last bytes of the view, context or font.
python3 - "$out" "$app/context.json" "$font" <<'PY'
from pathlib import Path
import sys
out = Path(sys.argv[1])
for name, source, size, pad in [('view', out/'view.json', 65535, b' '),
                                ('context', Path(sys.argv[2]), 65535, b' '),
                                ('font', Path(sys.argv[3]), 1048575, b'\0')]:
    (out/name).write_bytes(source.read_bytes().ljust(size, pad))
PY
"$out/snapshot" 3< "$out/view" 4< "$out/context" 5< "$out/font" > "$out/direct.png"
cmp "$out/cli.png" "$out/direct.png"
# A hundred rows exceed the spare input space. Retry with the same inputs.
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
reject() {
    if snapshot "$1"; then exit 1; else status=$?; fi
    test "$status" -eq "$2"
    test ! -s "$out/direct.png"
}
reject /dev/null 12
reject "$out/invalid" 16
reject "$out/full" 12
echo 'Direct PNG matches the CLI; empty, malformed and oversized inputs wrote nothing.'
