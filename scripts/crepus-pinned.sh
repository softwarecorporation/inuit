#!/bin/sh
# Puts the build of `crepus` that Space's CI pins next to Inuit, without
# touching any `crepus` already on the PATH.
#
#     sh scripts/crepus-pinned.sh            # downloads tools/crepus-0.16.5/crepus
#     tools/crepus-0.16.5/crepus --version
#
# The download comes from the release that Space's workflow uses, and its
# SHA-256 is checked against the sums published with the release.
set -eu
version=0.16.5
folder=tools/crepus-$version
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) asset=crepus-aarch64-macos ;;
  Linux-x86_64) asset=crepus-x86_64-linux ;;
  *) echo "no build of crepus $version for $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
base=https://github.com/softwarecorporation/crepuscularity/releases/download/v$version
mkdir -p "$folder"
curl -fsSL --retry 3 "$base/SHA256SUMS.txt" -o "$folder/SHA256SUMS.txt"
curl -fsSL --retry 3 "$base/$asset" -o "$folder/crepus"
expected=$(grep " $asset\$" "$folder/SHA256SUMS.txt" | cut -d' ' -f1)
actual=$(shasum -a 256 "$folder/crepus" | cut -d' ' -f1)
[ "$expected" = "$actual" ] || { echo "sha256 of $asset does not match the release" >&2; exit 1; }
chmod +x "$folder/crepus"
"$folder/crepus" --version
