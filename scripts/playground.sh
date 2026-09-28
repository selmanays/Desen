#!/bin/sh
# Builds the web shell and serves the playground package on
# http://127.0.0.1:8000/ (override the port with PORT=...).
set -eu
cd "$(dirname "$0")/.."
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm crates/desen-shell-web/web/
cargo run --release -p desen-cli -- serve --port "${PORT:-8000}" --package playground.desen crates/desen-shell-web/web
