#!/bin/sh
# Measures Inuit in Rust, Zig and Inauguration on an Apple Silicon Mac.
# See docs/benchmarks/languages.md for what it measures and what came of it.
#
#     sh examples/bench-languages/run.sh
#
# Needs Zig 0.17 or later. Zig is found through `ZIG`, or at ~/.local/bin/zig.
set -eu
cd "$(dirname "$0")"
slot=${INUIT_SLOT:-../../scripts/build-slot.sh}
build() { INUIT_SLOT_MAX=180 sh "$slot" "$@"; }
export SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export ZIG_GLOBAL_CACHE_DIR="$PWD/zig-cache" ZIG_LOCAL_CACHE_DIR="$PWD/.zig-cache"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$CARGO_TARGET_DIR"
export BENCH_NATIVE="$(cd "$CARGO_TARGET_DIR" && pwd)/native"
mkdir -p "$BENCH_NATIVE"
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
zig=${ZIG:-$HOME/.local/bin/zig}
compiler=${IN:-$(/usr/bin/which in || echo "$HOME/.cargo/bin/in")}
if [ "${1:-}" = --extract ]; then
    build cargo run --locked --offline -j 2 --features inuit-crepus --bin extract
    exit
fi
cat ../../inaug/scene/math.in points.in paint.in > "$BENCH_NATIVE/paint.in"
for part in edit data springs paint layout; do
    source="$part.in"
    if [ "$part" = paint ]; then source="$BENCH_NATIVE/paint.in"; fi
    build "$compiler" compile --path "$source" --target native --target-triple aarch64-apple-darwin \
        --linkage static-lib --profile lean --entry "in_$part" --out "$BENCH_NATIVE/lib$part.a"
done
build "$zig" build-obj bench.zig -O ReleaseFast -fllvm -mcpu=native -j2 -femit-bin="$BENCH_NATIVE/bench.o"
export RUSTFLAGS='-C target-cpu=native'
# Keep the Rust reference independent of the .in ports linked above.
export INUIT_INAUGURATION=off
# b77db352 resolves calls within each object by offset, without relocations.
# Removing or folding a helper would leave those branches pointing elsewhere.
build cargo rustc --locked --offline --release -j 2 --bin bench-languages -- \
    -C link-dead-code=yes -C link-arg=-Wl,-no_deduplicate
# Release the build slot before timing. Never start a long run under load.
if sysctl -n vm.loadavg | awk '{exit !($2 >= 10)}'; then
    rounds=${1:-3}; percent=${2:-1}
    if [ "$rounds" -gt 3 ] || [ "$percent" -gt 1 ]; then
        echo 'Load ≥ 10: use at most 3 rounds at 1%.' >&2
        exit 1
    fi
else
    rounds=${1:-12}; percent=${2:-100}
fi
"$CARGO_TARGET_DIR/release/bench-languages" "$rounds" "$percent" "$(rustc --version)" "$("$zig" version)" "$("$compiler" --version)${IN_REVISION:+ at $IN_REVISION}" "$(uptime)"
