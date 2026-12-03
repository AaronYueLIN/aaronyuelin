#!/bin/sh
# Prebuild the static wasm asset. Cloudflare Pages is not assumed to
# have rustc; commit public/vendor/aaronyuelin-wasm after this runs.
set -eu
cd "$(dirname "$0")/.."
cargo build --release --target wasm32-unknown-unknown -p aaronyuelin-wasm
wasm-bindgen \
  --target web \
  --out-dir public/vendor/aaronyuelin-wasm \
  target/wasm32-unknown-unknown/release/aaronyuelin_wasm.wasm
rm -f public/vendor/aaronyuelin-wasm/.gitignore
wasm="public/vendor/aaronyuelin-wasm/aaronyuelin_wasm_bg.wasm"
bytes=$(wc -c < "$wasm")
limit=$((25 * 1024 * 1024))
echo "wasm bytes: $bytes (limit $limit)"
if [ "$bytes" -ge "$limit" ]; then
  echo "wasm exceeds the Cloudflare Pages 25 MiB file limit" >&2
  exit 1
fi
