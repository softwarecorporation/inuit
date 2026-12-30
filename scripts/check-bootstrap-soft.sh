#!/bin/sh
# Run from the Inuit root with the executable from check-native-bootstrap.sh.
set -eu
if [ "$#" -ne 1 ] || [ ! -x "$1" ]; then
    echo 'usage: sh scripts/check-bootstrap-soft.sh path/to/compiler' >&2
    exit 2
fi
test "$(uname -sm)" = 'Darwin arm64' || { echo 'Requires macOS arm64' >&2; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/inuit-bootstrap.XXXXXX")
trap 'rm -rf "$work"' EXIT

# Only the module header is new. The compiler has no CLI or Rust tools on PATH.
echo 'module inuit.soft;' > "$work/soft.in"
cat inaug/layout/soft.in >> "$work/soft.in"
shasum -a 256 "$1" "$work/soft.in"
env -i PATH=/no-toolchain "$1" < "$work/soft.in" > "$work/soft.s"
xcrun as -arch arm64 -o "$work/soft.o" "$work/soft.s"
xcrun ar rcs "$work/libsoft.a" "$work/soft.o"

# Disable automatic discovery so only this object can satisfy the binding.
export INUIT_INAUGURATION=off CARGO_TARGET_DIR="$work/target"
sh scripts/build-slot.sh cargo rustc --locked --release -p inuit-inaug --lib -- \
    --cfg inauguration_soft -L "native=$work" -l static=soft
lib=$CARGO_TARGET_DIR/release
sh scripts/build-slot.sh rustc --test --edition=2024 -O crates/inuit-core/tests/inauguration-soft.rs \
    --extern "inuit_inaug=$lib/libinuit_inaug.rlib" -L "dependency=$lib/deps" -o "$work/compare"
"$work/compare" --nocapture --test-threads=1 > "$work/results" || { cat "$work/results" >&2; exit 1; }
cat "$work/results"
# The normal test may skip an unlinked library. This check requires every case.
grep -Fq '5015184 pairs and 40121472 software arithmetic results checked.' "$work/results"
