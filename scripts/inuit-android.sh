#!/bin/sh
# Builds the library of Inuit for Android with the linkers of the Android NDK,
# and lays it out as an Android project reads it.
#
#     sh scripts/inuit-android.sh [folder]
#
# The folder receives libinuit_android.so for arm64-v8a, armeabi-v7a and
# x86_64, each under a folder of its ABI, which is the layout of `jniLibs` in an
# Android project. By default the folder is target/inuit-android.
#
# The toolchain must have the three targets installed, which rustup adds with
# `rustup target add aarch64-linux-android armv7-linux-androideabi
# x86_64-linux-android`. Set CARGO to the cargo of such a toolchain when the one
# on the path has none. The NDK is found in the Android SDK; set ANDROID_NDK to
# its root when it is elsewhere. Each build goes through scripts/build-slot.sh.
set -eu
cd "$(dirname "$0")/.."

out=${1:-target/inuit-android}
cargo=${CARGO:-cargo}
sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
ndk=${ANDROID_NDK:-$(ls -d "$sdk"/ndk/* | sort -V | tail -1)}
case $(uname -s) in
    Darwin) host=darwin-x86_64 ;;
    Linux) host=linux-x86_64 ;;
    *) echo "inuit: this system is not one the NDK has a toolchain for" >&2; exit 1 ;;
esac
prebuilt="$ndk/toolchains/llvm/prebuilt/$host/bin"

# Builds one target with the linker of the NDK and copies the library to its ABI.
build() {
    target=$1
    linker=$2
    abi=$3
    # The linker for the target, and the compiler and the archiver for the few
    # crates of the picture decoder that are written in C.
    upper=$(echo "$target" | tr 'a-z-' 'A-Z_')
    lower=$(echo "$target" | tr '-' '_')
    # NDK r27 and earlier default to 4 KiB segments even on 64-bit targets.
    set --
    if [ "$abi" != armeabi-v7a ]; then
        set -- -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384
    fi
    env "CARGO_TARGET_${upper}_LINKER=$prebuilt/$linker" "CC_${lower}=$prebuilt/$linker" "AR_${lower}=$prebuilt/llvm-ar" \
        sh scripts/build-slot.sh "$cargo" rustc --lib --release -j 2 -p inuit-android --target "$target" --target-dir target -- "$@"
    mkdir -p "$out/$abi"
    cp "target/$target/release/libinuit_android.so" "$out/$abi/"
}

build aarch64-linux-android aarch64-linux-android24-clang arm64-v8a
build armv7-linux-androideabi armv7a-linux-androideabi24-clang armeabi-v7a
build x86_64-linux-android x86_64-linux-android24-clang x86_64

ls -la "$out"/*/
