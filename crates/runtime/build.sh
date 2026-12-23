#!/bin/sh
# Compiles the runtime. Run this after every change of this crate, and commit the
# result. CI checks that the file fits the source.
#
# `rustc` is called directly, because cargo puts the name of the machine into
# the file. The version is fixed, because a new compiler gives a new file.
#
# The result is three files, and a program gets the smallest one that can do
# what it needs. The small one can't write a Float as text, which takes more
# code than everything else together. The full one also has the maths of the
# `libm` crate and the things that need big tables: reading a Float from text,
# and upper and lower case. That more than doubles its size.
#
# `libm` is compiled from the source that cargo downloaded, in the version of
# `Cargo.lock`, which is the one that the interpreter uses.
#
# Usage: build.sh [FOLDER]
set -eu
version=1.100.1
cd "$(dirname "$0")"
out=${1:-../codegen/src}

rustup toolchain install "$version" --profile minimal \
  --target wasm32-unknown-unknown --no-self-update >/dev/null 2>&1

# Where cargo keeps the source of `libm`.
libm=$(cargo metadata --format-version 1 --locked |
  tr ',' '\n' | sed -n 's|.*"manifest_path":"\(.*/libm-[0-9.]*\)/Cargo.toml".*|\1|p' | head -n 1)
test -n "$libm"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The same options for both, or the two can't be put together.
options="--edition 2024 --target wasm32-unknown-unknown \
  -C opt-level=s -C codegen-units=1 -C panic=abort -C strip=symbols"

# The names of folders on this machine must not get into the file.
rustc "+$version" "$libm/src/lib.rs" -o "$work/liblibm.rlib" \
  --crate-name libm --crate-type rlib --cap-lints allow \
  --remap-path-prefix "$libm=libm" $options

build() {
  file=$1
  shift
  rustc "+$version" src/lib.rs -o "$file" "$@" \
    --crate-name nawia_runtime --crate-type cdylib $options -C lto=fat \
    -C link-arg=-zstack-size=32768 -C link-arg=--stack-first \
    -C link-arg=--export=__heap_base
  chmod 644 "$file"
}

build "$out/runtime_small.wasm" --cfg small
build "$out/runtime.wasm"
build "$out/runtime_full.wasm" --cfg full --extern "libm=$work/liblibm.rlib"
