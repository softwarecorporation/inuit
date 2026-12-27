#!/bin/sh
set -eu

# Compile the screen with the same CLI and lockfile as a native app.
mkdir -p target
cargo run --locked --manifest-path ../Cargo.toml -p inuit --bin inuit -- \
  ir --for-inuit public/platforms/solstice.inui > target/solstice.ir
# The Inauguration bindings require a 64-bit target. Only wasm32 uses the Rust path.
INUIT_INAUGURATION=off cargo build --locked --release --target wasm32-unknown-unknown --lib --examples
out=target/wasm32-unknown-unknown/release
cp "$out/inuit_site.wasm" public/field.wasm
cp "$out/examples/corners.wasm" public/benchmarks/
cp "$out/examples/resize.wasm" public/platforms/
