#!/bin/sh
# Builds the library of Inuit for iOS and Mac Catalyst, and packs it with its
# header into one XCFramework that an Xcode project links.
#
#     sh scripts/inuit-apple.sh [folder]
#
# The folder receives Inuit.xcframework. By default it is target.
# It has a slice for a phone, one for both simulators and one for Mac Catalyst on
# Apple silicon and on Intel.
#
# The toolchain must have five targets installed, which rustup adds with
# `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
# aarch64-apple-ios-macabi x86_64-apple-ios-macabi`. Set CARGO to the cargo of
# such a toolchain when the one on the path has none. Each build goes through
# scripts/build-slot.sh.
set -eu
cd "$(dirname "$0")/.."

folder=${1:-target}
out=$folder/Inuit.xcframework
cargo=${CARGO:-cargo}
# Give Cargo and Metal the same minimum as the cache key. Otherwise Cargo
# can reuse objects and shaders built for a newer system.
if ! minimum=$(LC_ALL=C awk 'BEGIN {
    v = ENVIRON["IPHONEOS_DEPLOYMENT_TARGET"]
    if (v == "") v = "17.0"
    if (v !~ /^[0-9]+([.][0-9]+){0,2}$/) exit 1
    split(v, part, "[.]")
    # Mach-O stores the major, minor and patch in 16, 8 and 8 bits.
    if (part[1] < 1 || part[1] > 65535 || part[2] > 255 || part[3] > 255) exit 1
    printf "%d.%d", part[1], part[2]
    if (part[3] + 0) printf ".%d", part[3]
}'); then
    echo 'Invalid IPHONEOS_DEPLOYMENT_TARGET: expected a numeric version such as 17.0.' >&2
    exit 1
fi
export IPHONEOS_DEPLOYMENT_TARGET=$minimum
built=target/apple/$minimum
pack=$(mktemp -d "${TMPDIR:-/tmp}/inuit-pack.XXXXXX")
trap 'rm -rf "$pack"' EXIT
headers=crates/inuit-ios/include

device=aarch64-apple-ios
catalyst=aarch64-apple-ios-macabi
catalyst_intel=x86_64-apple-ios-macabi
arm_sim=aarch64-apple-ios-sim
intel_sim=x86_64-apple-ios

for target in $device $catalyst $catalyst_intel $arm_sim $intel_sim; do
    sh scripts/build-slot.sh "$cargo" build --release -j 2 -p inuit-ios --target "$target" --lib --target-dir "$built"
done

mkdir -p "$pack/simulator" "$pack/catalyst"
# The slice of a simulator and the slice of Mac Catalyst each hold Apple silicon and Intel.
lipo -create "$built/$arm_sim/release/libinuit_ios.a" "$built/$intel_sim/release/libinuit_ios.a" -output "$pack/simulator/libinuit_ios.a"
lipo -create "$built/$catalyst/release/libinuit_ios.a" "$built/$catalyst_intel/release/libinuit_ios.a" -output "$pack/catalyst/libinuit_ios.a"

# Only the XCFramework that is about to be made again is removed.
mkdir -p "$folder"
rm -rf "$out"
xcodebuild -create-xcframework \
    -library "$built/$device/release/libinuit_ios.a" -headers "$headers" \
    -library "$pack/simulator/libinuit_ios.a" -headers "$headers" \
    -library "$pack/catalyst/libinuit_ios.a" -headers "$headers" \
    -output "$out" >"$pack/xcframework.log" 2>&1 || { cat "$pack/xcframework.log"; exit 1; }
tail -3 "$pack/xcframework.log"
