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
# Metal otherwise targets the SDK version, which older simulators cannot load.
export IPHONEOS_DEPLOYMENT_TARGET=${IPHONEOS_DEPLOYMENT_TARGET:-17.0}
# The builds write under target, wherever CARGO_TARGET_DIR points, and the
# libraries are read from there.
built=target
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
