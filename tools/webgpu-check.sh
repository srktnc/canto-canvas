#!/bin/sh
# Requires wasm-bindgen matching Cargo.lock, Playwright, Chrome and Chromium.
set -eu
out="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release -p canto-canvas --example portable --target wasm32-unknown-unknown
mkdir -p "$out/orbit-web"
wasm-bindgen --target web --out-dir "$out/orbit-web" "$out/wasm32-unknown-unknown/release/examples/portable.wasm"
cp examples/portable/index.html "$out/orbit-web/"
for mode in chrome software; do
    node tools/orbit-web.cjs "$out/orbit-web" "$mode"
done
