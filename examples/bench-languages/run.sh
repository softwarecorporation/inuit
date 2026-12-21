#!/bin/sh
# Measures two pieces of Inuit's painter in Rust and in Zig, on the same work.
# See docs/benchmarks/languages.md for what it measures and what came of it.
#
#     sh examples/bench-languages/run.sh
#
# Needs Zig 0.17 or later. Zig is found through `ZIG`, or at ~/.local/bin/zig.
set -eu
cd "$(dirname "$0")"
export SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export ZIG_GLOBAL_CACHE_DIR="$PWD/zig-cache" ZIG_LOCAL_CACHE_DIR="$PWD/.zig-cache"
export CARGO_TARGET_DIR="$PWD/target"
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
slot() {
    sh ../../scripts/build-slot.sh "$@"
}
zig=${ZIG:-$HOME/.local/bin/zig}
"$zig" version
rustc --version
slot "$zig" build-obj bench.zig -O ReleaseFast -fllvm -mcpu=native -j2 -femit-bin=bench.o
export RUSTFLAGS='-C target-cpu=native'
slot cargo build --offline --release -j 2
uptime
slot ./target/release/bench-languages
