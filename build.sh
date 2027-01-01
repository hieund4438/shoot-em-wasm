#!/usr/bin/env bash
# Build the playable page into dist/. Needs the wasm32-unknown-unknown target, a wasm-bindgen CLI
# of the version in Cargo.lock; wasm-opt (binaryen) is optional and slow. FAST=1 trades file size for
# quick rebuilds and skips it. PROBE=1 adds exports for browser tests.
set -euo pipefail
cd "$(dirname "$0")"
PROFILE=release; [ -n "${FAST:-}" ] && PROFILE=fast
cargo build --profile $PROFILE --target wasm32-unknown-unknown -p app ${PROBE:+--features probe}
rm -rf dist && mkdir dist
wasm-bindgen --target web --no-typescript --out-dir dist --out-name game \
  "$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/wasm32-unknown-unknown/$PROFILE/app.wasm"
if command -v wasm-opt >/dev/null && [ -z "${FAST:-}" ]; then
  wasm-opt -Os --strip-producers --all-features dist/game_bg.wasm -o dist/opt.wasm && mv dist/opt.wasm dist/game_bg.wasm
fi
cp web/style.css dist/
sed "s/WASM_SIZE/$(stat -c %s dist/game_bg.wasm)/" web/index.html > dist/index.html
ls -l dist
