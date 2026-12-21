#!/bin/sh
set -eu

inuit=${1:?usage: cli-include.sh /path/to/inuit}
screen=$(dirname "$0")/../../../examples/includes/components/outer.crepus
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

"$inuit" ir "$screen" --for-inuit > "$tmp/ir.json"
grep -Eq '"content"[[:space:]]*:[[:space:]]*"Deep"' "$tmp/ir.json"

"$inuit" render "$screen" --tree "$tmp/tree.json"
grep -Eq '"text"[[:space:]]*:[[:space:]]*"Deep"' "$tmp/tree.json"
