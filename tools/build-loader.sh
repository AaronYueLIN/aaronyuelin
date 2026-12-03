#!/bin/sh
# Rebuild the prebuilt loader. Cloudflare Pages does not need rustc;
# the wasm and glue checked in under public/vendor are what the site serves.
set -eu
cd "$(dirname "$0")/../crates/aaronyuelin-loader"
cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir ../../public/vendor/aaronyuelin-loader \
  target/wasm32-unknown-unknown/release/aaronyuelin_loader.wasm
