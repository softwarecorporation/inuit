#!/bin/sh
set -eu
inuit=${1:?usage: cli-frontends.sh /path/to/inuit}
examples=$(dirname "$0")/../../../examples
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

for source in react/card.jsx frontends/card.html frontends/card.tsx frontends/card.svelte; do
    ext=${source##*.}
    "$inuit" ir "$examples/$source" --context "$examples/react/card.json" > "$tmp/$ext.ir"
    for input in "$examples/$source" "$tmp/$ext.ir"; do
        "$inuit" render "$input" --context "$examples/react/card.json" --font "$examples/fonts/Geist-Regular.ttf" \
            --width 320 --height 180 --tree "$tmp/$ext.json" --snap "$tmp/$ext.png"
        cmp "$tmp/jsx.json" "$tmp/$ext.json"
        cmp "$tmp/jsx.png" "$tmp/$ext.png"
    done
done

echo '{"query":""}' > "$tmp/context"
echo '[{"key":"search","type":"Oslo"},{"key":"go"}]' > "$tmp/steps"
"$inuit" render "$examples/frontends/search.svelte" --font "$examples/fonts/Geist-Regular.ttf" \
    --context "$tmp/context" --script "$tmp/steps" --tree "$tmp/before" --after-tree "$tmp/after" > "$tmp/events"
grep -q 'Enter a destination' "$tmp/before"
grep -q 'Oslo' "$tmp/after"
grep -q 'submit' "$tmp/events"
