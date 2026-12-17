#!/bin/sh
# Compiles the runtime. Run this after every change of this crate, and commit the
# result. CI checks that the file fits the source.
#
# `rustc` is called directly, because cargo puts the name of the machine into
# the file. The version is fixed, because a new compiler gives a new file.
#
# Usage: build.sh [FILE]
set -eu
version=1.100.1
cd "$(dirname "$0")"
out=${1:-../codegen/src/runtime.wasm}

rustup toolchain install "$version" --profile minimal \
  --target wasm32-unknown-unknown --no-self-update >/dev/null 2>&1

rustc "+$version" src/lib.rs -o "$out" \
  --crate-name nawia_runtime --crate-type cdylib --edition 2024 \
  --target wasm32-unknown-unknown \
  -C opt-level=s -C lto=fat -C codegen-units=1 -C panic=abort -C strip=symbols \
  -C link-arg=-zstack-size=32768 -C link-arg=--stack-first \
  -C link-arg=--export=__heap_base
chmod 644 "$out"
