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
#
# When the build finds Inauguration's compiler `in` on the PATH or in
# ~/.cargo/bin, it compiles the files of inaug/ for the guest and links them,
# and the payload carries their code. The manifest names the files. Without
# the compiler, and with INUIT_INAUGURATION=off, the payload is built from the
# Rust alone and the manifest says so. CARGO_TARGET_DIR names the folder cargo
# builds in; it is target when nothing does.
#
# The checker reads what the build of inuit-inaug wrote from the one folder
# cargo names for it, since a build may keep the folder of an older build
# beside it, and it writes nothing until the image has kept every rule.
set -eu
cd "$(dirname "$0")/.."
target=x86_64-unknown-none
out=tools/inuit-payload
# Code that runs wherever it is loaded. The target has no SSE and no operating
# system, its floating point is done in software, and nothing unwinds.
export RUSTFLAGS="-C relocation-model=pic -C code-model=small -C panic=abort -C debuginfo=0"
mkdir -p "$out"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
# What cargo says of the build is kept for the checker. The diagnostics of
# rustc still go to the standard error, where they are read.
messages=$(mktemp)
trap 'rm -f "$messages"' EXIT
# A compiler cache can reuse a staticlib when only a transitive native
# object changed. Keep Cargo's own freshness checks for this build.
RUSTC_WRAPPER='' cargo build --locked --release --target "$target" --manifest-path crates/inuit-payload/Cargo.toml \
  --message-format=json-render-diagnostics > "$messages"
# The folder of the build script of inuit-inaug, where the build wrote its
# report and its libraries. Cargo names it in a message, also when the build
# ran no script again, and the newest folder is not always the one of the build.
out_dir=$(python3 scripts/inuit_payload.py --out-dir "$messages")
archive=$(ls "$CARGO_TARGET_DIR/$target/release/libinuit_payload.a")
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
lld="$sysroot/lib/rustlib/$host/bin/rust-lld"
# Keep the native functions for the manifest check without exporting their
# internal names. The Cargo messages are no longer needed after out_dir_of.
python3 scripts/inuit_payload.py --roots "$out_dir" > "$messages"
# Space maps the flat image as a unit. No OS loader maps these ELF segments
# separately, so keep cache-line alignment without page-sized gaps.
"$lld" -flavor gnu -shared -o "$out/inuit-render.so" -z text --no-undefined \
  -z max-page-size=64 -z common-page-size=64 \
  --gc-sections --version-script=scripts/inuit-payload.map "@$messages" \
  -Bsymbolic --build-id=none --whole-archive "$archive" --no-whole-archive
python3 scripts/inuit_payload.py "$out/inuit-render.so" \
  "$out/inuit-render-x86_64.bin" "$out/inuit-render-x86_64.json" "$(rustc --version)" \
  "$out_dir"
