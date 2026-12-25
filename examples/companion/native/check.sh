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
# Leave four unused bytes across all inputs. The first replay cannot fit
# even the PNG signature. The retry must still emit exactly one event.
python3 - "$app" "$font" "$out" <<'PY'
from pathlib import Path
import sys
app, font, out = map(Path, sys.argv[1:])
view = (app / 'CompanionScreen.inui').read_bytes()
(out / 'view').write_bytes(view + b'\n#' + b' ' * (65533 - len(view)))
(out / 'context').write_bytes((app / 'context.json').read_bytes().ljust(65535))
(out / 'font').write_bytes(font.read_bytes().ljust(1048575, b'\0'))
(out / 'steps').write_bytes(b'[{"x":195,"y":220}]'.ljust(65535))
PY
"$out/replay" < "$out/steps" 3< "$out/view" 4< "$out/context" 5< "$out/font" \
    6> "$out/native.png" 7> "$out/native.json" > "$out/native.events"
for part in png json events; do cmp "$out/cli.$part" "$out/native.$part"; done
printf '%s' '[]' | replay
test ! -s "$out/native.events"
cmp "$out/cli.png" "$out/native.png"
if printf '%s' '[{"press":"unknown"}]' | replay; then exit 1; fi
for part in png json events; do test ! -s "$out/native.$part"; done
echo 'Companion PNG, tree and event match on first pass and retry; empty and invalid scripts passed.'
