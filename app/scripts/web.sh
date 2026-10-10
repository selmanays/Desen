#!/bin/sh
# Builds the general web shell and serves Desen App at http://127.0.0.1:8000/.
set -eu
cd "$(dirname "$0")/../.."
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build -p desen-registry --release
mkdir -p target/app-web
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html target/app-web/
python3 app/scripts/registry-bindings.py
python3 - <<'PY_INDEX'
from pathlib import Path
path = Path("target/app-web/index.html")
path.write_text(path.read_text().replace("start();", 'start({ bindings: "registry-bindings.json" });'))
PY_INDEX
cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm target/app-web/
exec target/release/desen-registry --port 8000 --root target/registry --token-file target/registry-token --package app/project/desen.package --web target/app-web
