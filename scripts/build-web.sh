#!/bin/sh
# Builds LabZero for the project page: site/why.wasm
# Needs the Rust target wasm32-unknown-unknown.
set -e
cd "$(dirname "$0")/.."
RUSTFLAGS="-C target-feature=+simd128 --remap-path-prefix=$HOME=/home --remap-path-prefix=$PWD=/labzero" \
  cargo build --release -p labzero-web --target wasm32-unknown-unknown
cp "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/labzero_web.wasm" site/why.wasm
ls -l site/why.wasm
