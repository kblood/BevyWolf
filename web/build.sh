#!/bin/sh
# The version for browsers, into dist/web. Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version 0.2.130
set -e
cd "$(dirname "$0")/.."
cargo build --profile web --locked --target wasm32-unknown-unknown -p bevywolf "$@"
mkdir -p dist/web
wasm-bindgen --target web --no-typescript --out-dir dist/web target/wasm32-unknown-unknown/web/bevywolf.wasm
cp web/index.html web/icon.png LICENSE dist/web/
ls -l dist/web
