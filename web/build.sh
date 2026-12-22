#!/bin/sh
# Builds the engine for the page. Needs the wasm32-unknown-unknown target and
# wasm-bindgen-cli at the version in crates/web/Cargo.toml.
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --profile web --target wasm32-unknown-unknown -p icebreach-web
wasm-bindgen --target web --no-typescript --out-dir web/engine target/wasm32-unknown-unknown/web/icebreach_web.wasm
# The page carries the engine as text, because hosts differ on serving .wasm.
printf 'export default "%s";\n' "$(base64 -w0 web/engine/icebreach_web_bg.wasm)" > web/engine/bytes.js
rm web/engine/icebreach_web_bg.wasm
