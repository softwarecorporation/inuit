#!/usr/bin/env bash
# Run from the workspace root with Linux CI's `in` on PATH.
set -euo pipefail
export CARGO_BUILD_JOBS=5 INUIT_INAUGURATION=required
here=$PWD/crates/inuit-abi/tests/guest/d14
boot=$here/../qemu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$here/trace.in" "$work/"
for target in x86_64-unknown-linux-gnu x86_64-unknown-none; do
    test "$(df -B1 --output=avail . | tail -1)" -ge 21474836480
    cargo build --locked --release --target "$target" -p inuit-soft -p inuit-core -p inuit-layout -p inuit-scene -p inuit-text
    lib=${CARGO_TARGET_DIR:-target}/$target/release
    args=(--edition=2024 -O --target "$target" -Cpanic=abort -Ldependency="$lib/deps")
    for dir in "$lib"/build/*/*/out; do args+=(-Ldependency="$dir"); done
    for name in soft core layout scene text; do args+=(--extern "inuit_$name=$lib/libinuit_$name.rlib"); done
    command in compile --path "$work/trace.in" --target native --target-triple "$target" --linkage static-lib --profile lean --out "$work/$target.o"
    if [[ $target == *linux* ]]; then
        rustc "${args[@]}" "$here/probe.rs" -Clink-arg="$work/$target.o" -o "$work/host"
        "$work/host" > "$work/expected"
    else
        rustc "${args[@]}" --crate-type staticlib "$here/probe.rs" -o "$work/probe.a"
    fi
done
lld=$(rustc --print target-libdir)/../bin/rust-lld
(
    cd "$work"
    "$lld" -flavor gnu --oformat=binary -T "$boot/harness.ld" --gc-sections -e boot probe.a x86_64-unknown-none.o -o harness.bin
    touch guest.a cases
    nasm -f bin "$boot/boot.asm" -o guest.img
    status=0
    timeout 60 qemu-system-x86_64 -m 512M -kernel guest.img -display none -no-reboot -nic none -debugcon stdio \
        -device isa-debug-exit,iobase=0xf4,iosize=4 > actual || status=$?
    test "$status" = 1
    cmp expected actual
    sha256sum expected actual
)
# The final bytes of each equal-length frame are the actual BGRA target.
half=$(( $(stat -c%s "$work/actual") / 2 ))
out=$(mktemp -d "${CARGO_TARGET_DIR:-target}/d14.XXXXXX")
for i in 1 2; do
    head -c "$((half*i))" "$work/actual" | tail -c 92160 > "$out/trace-$i.bgra"
done
if cmp -s "$out/trace-1.bgra" "$out/trace-2.bgra"; then exit 1; fi
echo "Two distinct 240x96 BGRA frames in $out"
