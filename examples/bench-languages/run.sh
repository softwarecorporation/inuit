#!/bin/sh
# Measures Inuit in Rust, Zig and Inauguration on Apple Silicon or x86-64 Linux.
# See docs/benchmarks/languages.md for what it measures and what came of it.
#
#     sh examples/bench-languages/run.sh
#     sh examples/bench-languages/run.sh --memory  # Linux, four full batches per language
#
# Needs Zig 0.17 or later. Zig is found through `ZIG`, or at ~/.local/bin/zig.
set -eu
cd "$(dirname "$0")"
case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)
        triple=aarch64-apple-darwin
        link=-Wl,-no_deduplicate
        limit=10
        pic=
        slot=${INUIT_SLOT:-../../scripts/build-slot.sh}
        build() { INUIT_SLOT_MAX=180 sh "$slot" "$@"; }
        busy() { sysctl -n vm.loadavg | awk '{exit !($2 >= 10)}'; }
        export SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
        export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
        ;;
    Linux-x86_64)
        triple=x86_64-unknown-linux-gnu
        # in 0.9.323 emits absolute addresses for data.in's string literals.
        link=-Wl,--icf=none,-no-pie
        pic=-fPIC
        limit=$(nproc)
        if [ "$limit" -gt 10 ]; then limit=10; fi
        build() { "$@"; }
        busy() { awk -v limit="$limit" '{exit !($1 >= limit)}' /proc/loadavg; }
        ;;
    *) echo 'Expected Apple Silicon macOS or x86-64 Linux.' >&2; exit 1 ;;
esac
export ZIG_GLOBAL_CACHE_DIR="$PWD/zig-cache" ZIG_LOCAL_CACHE_DIR="$PWD/.zig-cache"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
if [ "${1:-}" = --memory ]; then
    [ "$triple" = x86_64-unknown-linux-gnu ] && [ "$#" = 1 ] || {
        echo 'Use --memory alone on x86-64 Linux.' >&2; exit 1
    }
    export CARGO_TARGET_DIR="$CARGO_TARGET_DIR/memory"
fi
mkdir -p "$CARGO_TARGET_DIR"
export BENCH_NATIVE="$(cd "$CARGO_TARGET_DIR" && pwd)/native"
mkdir -p "$BENCH_NATIVE"
zig=${ZIG:-$HOME/.local/bin/zig}
compiler=${IN:-$(/usr/bin/which in || echo "$HOME/.cargo/bin/in")}
if [ "${1:-}" = --extract ]; then
    build cargo run --locked --offline -j 2 --features inuit-crepus --bin extract
    exit
fi
for part in edit data springs mask discover paint layout reflow; do
    build "$compiler" compile --path "$part.in" --target native --target-triple "$triple" \
        --linkage static-lib --profile lean --entry "in_$part" --out "$BENCH_NATIVE/lib$part.a"
done
if [ "${1:-}" = --compile-in ]; then
    exit 0
fi
# The layout ports implement only the two reviewed fixtures.
if command -v sha256sum >/dev/null; then
    verify() { sha256sum -c layout.sha256; }
else
    verify() { shasum -a 256 -c layout.sha256; }
fi
verify || { echo 'Unsupported layout: expected the frozen companion IR, context, Geist Regular and shrink.ir toolbar.' >&2; exit 1; }
build "$zig" build-obj bench.zig -O ReleaseFast -fllvm -mcpu=native -j2 $pic -femit-bin="$BENCH_NATIVE/bench.o"
export RUSTFLAGS='-C target-cpu=native'
# Keep the Rust reference independent of the .in ports linked above.
export INUIT_INAUGURATION=off
# b77db352 resolves calls within each object by offset, without relocations.
# Removing or folding a helper would leave those branches pointing elsewhere.
if [ "${1:-}" = --memory ]; then
    build cargo rustc --locked --offline --release -j 2 --bin bench-languages --features memory -- \
        -C link-dead-code=yes -C link-arg="$link"
    rustc --version; "$zig" version; "$compiler" --version
    for row in mask discover reflow wrapped; do
        for lang in Rust Zig Inauguration; do
            "$CARGO_TARGET_DIR/release/bench-languages" 1 100 "$row" "$lang"
        done
    done
    exit 0
fi
build cargo rustc --locked --offline --release -j 2 --bin bench-languages -- \
    -C link-dead-code=yes -C link-arg="$link"
# Release the build slot before timing. Never start a long run under load.
if busy; then
    rounds=${1:-3}; percent=${2:-1}
    if [ "$rounds" -gt 3 ] || [ "$percent" -gt 1 ]; then
        echo "Load ≥ $limit: use at most 3 rounds at 1%." >&2
        exit 1
    fi
else
    rounds=${1:-12}; percent=${2:-100}
fi
"$CARGO_TARGET_DIR/release/bench-languages" "$rounds" "$percent" "$(rustc --version)" "$("$zig" version)" "$("$compiler" --version)${IN_REVISION:+ at $IN_REVISION}" "$(uptime)"
