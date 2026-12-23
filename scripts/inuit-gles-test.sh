#!/bin/sh
# Offline x86_64 Linux test. Requires the pinned `in`, cached Cargo dependencies
# and Mesa's surfaceless EGL and GLES 3.1 runtime libraries. No Vulkan device.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -sm)" = 'Linux x86_64' || { echo 'Requires x86_64 Linux' >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
command in compile --target native --target-triple x86_64-unknown-linux-gnu \
    --linkage static-lib --profile lean --path "$PWD/crates/inuit-gpu/tests/gles/retained.in" \
    --out "$work/retained.o"
# Only this unit test binary sees the extra object and system libraries.
cargo rustc --offline --locked -j2 -p inuit-gpu --features vulkan --profile test --lib -- \
    --cfg inuit_gles_test --emit="link=$work/parity" -C "link-arg=$work/retained.o" \
    -C link-arg=-l:libEGL.so.1 -C link-arg=-l:libGLESv2.so.2
unset DISPLAY WAYLAND_DISPLAY
export LIBGL_ALWAYS_SOFTWARE=1
# Mesa reads the version override at startup. Compare this run's actual GPU
# readbacks with fresh software frames after each kind of refusal.
run() {
    test_name=vulkan::gles::$2
    "$work/parity" --list | grep -Fx "$test_name: test"
    MESA_GLES_VERSION_OVERRIDE=$1 INUIT_GLES_PIXELS="$work/$2" "$work/parity" --exact "$test_name" --nocapture
}
run 3.1 retained_parity
run 3.0 refused_context
run 3.1 missing_format
cmp "$work/retained_parity" "$work/refused_context"
cmp "$work/retained_parity" "$work/missing_format"
