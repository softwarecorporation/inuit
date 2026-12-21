#!/bin/sh
# Builds Inuit's C interface as one payload for a guest that has no operating
# system, and checks that the payload keeps its contract.
#
#     sh scripts/inuit-payload.sh
#
# writes tools/inuit-payload/inuit-render-x86_64.bin, the code and read-only
# data of the interface with no header, and a manifest beside it. The contract
# the payload must keep is in docs/design/architecture.md under "The payload".
# The script fails if the payload breaks one of its rules.
set -eu
cd "$(dirname "$0")/.."
target=x86_64-unknown-none
out=tools/inuit-payload
# Code that runs wherever it is loaded. The target has no SSE and no operating
# system, its floating point is done in software, and nothing unwinds.
export RUSTFLAGS="-C relocation-model=pic -C code-model=small -C panic=abort -C debuginfo=0"
mkdir -p "$out"
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --target "$target" --manifest-path crates/inuit-payload/Cargo.toml
archive=$(ls target/$target/release/libinuit_payload.a)
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
lld="$sysroot/lib/rustlib/$host/bin/rust-lld"
# One image with every symbol resolved: nothing may be left to the loader.
"$lld" -flavor gnu -shared -o "$out/inuit-render.so" -z text --no-undefined \
  -Bsymbolic --build-id=none --whole-archive "$archive" --no-whole-archive
python3 scripts/inuit_payload.py "$out/inuit-render.so" \
  "$out/inuit-render-x86_64.bin" "$out/inuit-render-x86_64.json" "$(rustc --version)"
