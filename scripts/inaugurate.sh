#!/bin/sh
# Compiles the code of Inuit that is written in Inauguration into a static
# library for the machine that runs the command.
#
#     sh scripts/inaugurate.sh
#
# compiles each file of inaug/ into target/inaug/<machine>/libinuit-<name>.a
# with Inauguration's compiler. On an Apple Silicon Mac the target is
# aarch64-apple-darwin, the linkage is a static library and the profile is
# lean. The tests of Inuit link a library when it exists and is newer than its
# source, which crates/inuit-inaug/build.rs checks.
#
# Inauguration's compiler `in` must be on the PATH or in ~/.cargo/bin. The
# script says how to install it when it is not there.
#
# A file that uses the type `f32` needs a compiler that has it. Whether a file
# uses it is read from its code and not from its comments. Inauguration
# 0.9.322 has it not: the first that has it is on the branch
# `inuit-compiler-f32-c-abi` of Inauguration. A compiler that cannot read the
# type passes such a file over, with a message, and compiles the others.
#
# A test calls the functions of `inaug/math.in` with numbers of 32 bits. That
# needs the revision `cdfa540f` on the same branch, the first that passes such a
# number to and from C in a register of floats.
set -eu
cd "$(dirname "$0")/.."

# `in` is a word of the shell, so `command -v in` answers for the word and not
# for a program. The PATH is read one folder at a time instead.
compiler=
oldifs=$IFS
IFS=:
for dir in $PATH; do
    [ -n "$dir" ] || dir=.
    if [ -x "$dir/in" ]; then
        compiler="$dir/in"
        break
    fi
done
IFS=$oldifs
if [ -z "$compiler" ] && [ -x "$HOME/.cargo/bin/in" ]; then
    compiler="$HOME/.cargo/bin/in"
fi
if [ -z "$compiler" ]; then
    echo "inuit: Inauguration's compiler \`in\` was not found. Install it with \`cargo install inauguration\`, or on a Mac with \`wax install inauguration\`, and run this again. Nothing was compiled." >&2
    exit 1
fi

case $(uname -s)-$(uname -m) in
    Darwin-arm64) machine=aarch64-apple-darwin ;;
    *)
        echo "inuit: Inauguration has no static library for $(uname -s)-$(uname -m). Nothing was compiled." >&2
        exit 1
        ;;
esac

out=target/inaug/$machine
mkdir -p "$out"

# True when the compiler has the type `f32`, which a small file says by
# compiling or not compiling.
has_f32=0
probe="$out/has-f32.in"
printf 'fn probe(value: f32) -> f32 {\n  return value;\n}\n' > "$probe"
status=0
report=$("$compiler" compile --path "$probe" --target native --target-triple "$machine" \
    --linkage static-lib --profile lean --out "$out/has-f32.a" --json) || status=$?
if [ "$status" -eq 0 ] && printf '%s\n' "$report" | grep -q '"success": true'; then
    has_f32=1
fi
rm -f "$probe" "$out/has-f32.a" "$out/has-f32.abi.json"
for source in inaug/*.in; do
    name=$(basename "$source" .in)
    library="$out/libinuit-$name.a"
    # A library that fails to compile leaves nothing behind for a test to link.
    rm -f "$library"
    # What a comment says does not count: only the code of the file is read.
    if [ "$has_f32" -eq 0 ] && sed 's,//.*,,' "$source" | grep -qw 'f32'; then
        echo "inuit: $source needs a compiler that has the type f32, and this one has it not. It was passed over." >&2
        continue
    fi
    status=0
    report=$("$compiler" compile --path "$source" --target native --target-triple "$machine" \
        --linkage static-lib --profile lean --out "$library" --json) || status=$?
    if [ "$status" -ne 0 ] || ! printf '%s\n' "$report" | grep -q '"success": true'; then
        printf '%s\n' "$report" | grep -E '"(error|reason_code)"' >&2 || true
        echo "inuit: Inauguration could not compile $source into $library." >&2
        exit 1
    fi
    echo "$library"
done
