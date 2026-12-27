#!/bin/sh
set -eu
inuit=${1:?usage: cli-react.sh /path/to/inuit}
examples=$(dirname "$0")/../../../examples
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for pair in card rows groups spread; do
    base=$examples/react/$pair
    for ext in jsx crepus; do
        "$inuit" render "$base.$ext" --context "$base.json" --font "$examples/fonts/Geist-Regular.ttf" \
            --width 320 --height 180 --tree "$tmp/$ext.json" --snap "$tmp/$ext.png"
    done
    cmp "$tmp/jsx.json" "$tmp/crepus.json"
    cmp "$tmp/jsx.png" "$tmp/crepus.png"
done
python3 "$(dirname "$0")/react_updates.py" "$inuit"
