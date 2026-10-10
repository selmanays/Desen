#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
cargo build --release -p desen-cli --lib --target wasm32-unknown-unknown
cargo build --release -p desen-shell-web --target wasm32-unknown-unknown
mkdir -p npm/desen/dist npm/desen/web
cp target/wasm32-unknown-unknown/release/desen_cli.wasm npm/desen/dist/
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm npm/desen/web/
cp crates/desen-shell-web/web/*.js npm/desen/web/
cp crates/desen-shell-web/web/index.html npm/desen/web/
