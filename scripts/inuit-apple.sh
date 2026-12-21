#!/bin/sh
# Builds the library of Inuit for iOS and Mac Catalyst, and packs it with its
# header into one XCFramework that an Xcode project links.
#
#     sh scripts/inuit-apple.sh [folder]
#
# The folder receives Inuit.xcframework. By default it is target/Inuit.xcframework.
#
# The toolchain must have four targets installed, which rustup adds with
# `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
# aarch64-apple-ios-macabi`. Set CARGO to the cargo of such a toolchain when the
# one on the path has none. Each build goes through scripts/build-slot.sh.
set -eu
cd "$(dirname "$0")/.."

out=${1:-target/Inuit.xcframework}
cargo=${CARGO:-cargo}
pack=target/inuit-pack
headers=crates/inuit-ios/include

device=aarch64-apple-ios
catalyst=aarch64-apple-ios-macabi
arm_sim=aarch64-apple-ios-sim
intel_sim=x86_64-apple-ios

for target in $device $catalyst $arm_sim $intel_sim; do
    sh scripts/build-slot.sh "$cargo" build --release -j 2 -p inuit-ios --target "$target" --lib
done

rm -rf "$pack"
mkdir -p "$pack/simulator" "$pack"
lipo -create "target/$arm_sim/release/libinuit_ios.a" "target/$intel_sim/release/libinuit_ios.a" -output "$pack/simulator/libinuit_ios.a"

rm -rf "$out"
xcodebuild -create-xcframework \
    -library "target/$device/release/libinuit_ios.a" -headers "$headers" \
    -library "$pack/simulator/libinuit_ios.a" -headers "$headers" \
    -library "target/$catalyst/release/libinuit_ios.a" -headers "$headers" \
    -output "$out" >"$pack/xcframework.log" 2>&1 || { cat "$pack/xcframework.log"; exit 1; }
tail -3 "$pack/xcframework.log"
