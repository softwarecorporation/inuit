#!/bin/sh
# Offline x86_64 Linux test. Requires the pinned `in`, cached Cargo dependencies
# and Mesa's surfaceless EGL and GLES 3.1 runtime libraries. No Vulkan device.
# Pass `window` for Xvfb, libX11 and ImageMagick's independent root capture.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -sm)" = 'Linux x86_64' || { echo 'Requires x86_64 Linux' >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gles=$PWD/crates/inuit-gpu/tests/gles
source=$work/gles.in
cp crates/inuit-gpu/src/gles.in "$source"
mode=${1:-offscreen}
case "$mode" in offscreen|window) ;; *) echo 'Expected offscreen or window' >&2; exit 2 ;; esac
set --
if [ "$mode" = window ]; then
    cat "$source" "$gles/window.in" > "$work/window.in"
    source=$work/window.in
    set -- --cfg inuit_gles_window -C link-arg=-l:libX11.so.6
fi
command in compile --target native --target-triple x86_64-unknown-linux-gnu \
    --linkage static-lib --profile lean --path "$source" \
    --out "$work/retained.o"
# Only this unit test binary sees the extra object and system libraries.
cargo rustc --offline --locked -j2 -p inuit-gpu --features vulkan --profile test --lib -- \
    --cfg inuit_gles_test '--check-cfg=cfg(inuit_gles_window)' "$@" --emit="link=$work/parity" -C "link-arg=$work/retained.o" \
    -C link-arg=-l:libEGL.so.1 -C link-arg=-l:libGLESv2.so.2
unset DISPLAY WAYLAND_DISPLAY
export LIBGL_ALWAYS_SOFTWARE=1
if [ "$mode" = window ]; then
    export VK_DRIVER_FILES=/nonexistent MESA_GLES_VERSION_OVERRIDE=3.1
    for test in present_twice present_resize replace_surface replace_context; do
        name=vulkan::gles::window::$test
        "$work/parity" --list | grep -Fx "$name: test"
        xvfb-run -a -s '-screen 0 390x844x24 -nolisten tcp' "$work/parity" --exact "$name" --nocapture
    done
    exit 0
fi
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

# Exercise the normal desktop entry, without test-only objects or a Vulkan device.
export VK_DRIVER_FILES=/nonexistent
unset INUIT_GLES
desktop() {
    cargo test --offline --locked -j2 -p inuit-gpu --features gles --test parity -- --exact desktop_gles --ignored --nocapture > "$work/result"
    cat "$work/result"
    grep -Fx 'test desktop_gles ... ok' "$work/result" >/dev/null
}
desktop
export INUIT_GLES=1
MESA_GLES_VERSION_OVERRIDE=3.1 desktop
MESA_GLES_VERSION_OVERRIDE=3.0 desktop
