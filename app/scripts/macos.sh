#!/bin/sh
# Runs Desen App in the general macOS shell.
set -eu
cd "$(dirname "$0")/../.."
cargo build --release -p desen-shell-macos
python3 app/scripts/registry-bindings.py
exec target/release/desen-shell-macos --package app/project/desen.package --bindings target/app-web/registry-bindings.json
