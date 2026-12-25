#!/bin/sh
set -eu
app=examples/settings
font='examples/fonts/Geist[wght].ttf'
cli=${CARGO_TARGET_DIR:-target}/debug/inuit
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
"${IN_BIN:-in}" build --path "$app/native/check-model.in" --out "$out/check-model"
"$out/check-model" > "$out/model.json"
python3 - "$out/model.json" <<'PY'
import json, sys
with open(sys.argv[1], 'rb') as f:
    model = json.load(f)
if model != {'rows': [{'label': 'é"\\\n', 'event': 'go', 'selected': True}]}:
    raise SystemExit('escaped choice did not round-trip')
PY
"${IN_BIN:-in}" build --path "$app/native/main.in" --out "$out/general"
"$cli" ir "$app/general.inui" --for-inuit > "$out/view.json"
run() {
    "$out/general" 3< "$out/view.json" 5< "$font" > "$out/actual.png"
}
check() {
    state=$1
    shift
    python3 -c 'import struct, sys
for coordinate in sys.argv[1:]:
    sys.stdout.buffer.write(struct.pack("<f", float(coordinate)))' "$@" > "$out/taps"
    run < "$out/taps"
    "$cli" render "$app/general.inui" --context "$app/$state.json" --font "$font" \
        --width 460 --height 420 --scale 1 --snap "$out/reference.png"
    cmp "$out/reference.png" "$out/actual.png"
}
check default
check launch-at-login-on 70 90
check recent-apps-off 70 150
check compact-mode-on 70 250
check position-top 285 200
check position-bottom 405 200
check default 285 200 340 200 70 90 0 0 70 90
cp "$out/reference.png" "$out/default.png"
check launch-at-login-on 70 90
# Leave eight bytes of scratch, then cross the separate-frame boundary.
# Check the retry with a single toggle (not a miss) and with no tap at all.
limit=$((65536 + 1048576 + 131072 - 460 * 420 * 4 - $(wc -c < "$out/view.json") - 8))
for size in "$limit" "$((limit + 1))" 1048575; do
    cp "$font" "$out/padded.ttf"
    python3 -c 'import os,sys; os.truncate(sys.argv[1], int(sys.argv[2]))' "$out/padded.ttf" "$size"
    "$out/general" 3< "$out/view.json" 5< "$out/padded.ttf" < "$out/taps" > "$out/actual.png"
    cmp "$out/reference.png" "$out/actual.png"
    "$out/general" 3< "$out/view.json" 5< "$out/padded.ttf" < /dev/null > "$out/actual.png"
    cmp "$out/default.png" "$out/actual.png"
done
if printf x | run; then exit 1; else test "$?" = 13; fi
test ! -s "$out/actual.png"
sed 's/toggle:launch_at_login/toggle:launch_at_login_extra/g' "$out/view.json" > "$out/unknown"
mv "$out/unknown" "$out/view.json"
if run < "$out/taps"; then exit 1; else test "$?" = 15; fi
test ! -s "$out/actual.png"
echo 'General matched all six fixtures and the return to default; partial taps and unknown actions produced no image.'
