#!/bin/sh
# Builds the general web shell and serves Desen App at http://127.0.0.1:8000/.
set -eu
cd "$(dirname "$0")/../.."
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build -p desen-cli -p desen-registry -p desen-app-server --release
mkdir -p target/app-web
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html target/app-web/
python3 app/scripts/registry-token.py
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm target/app-web/
python3 app/scripts/dev-config.py
export DESEN_WEB_ROOT="$PWD/target/app-web"
exec python3 tools/deployment/dev.py target/app-dev.json
