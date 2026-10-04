#!/bin/sh
# Builds the general web shell and serves Desen App at http://127.0.0.1:8000/.
set -eu
cd "$(dirname "$0")/../.."
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build -p desen-cli --release
mkdir -p target/app-web
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html target/app-web/
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm target/app-web/
exec target/release/desen serve --port 8000 --package app/app.desen target/app-web
