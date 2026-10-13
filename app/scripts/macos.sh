#!/bin/sh
# Runs Desen App in the general macOS shell.
set -eu
cd "$(dirname "$0")/../.."
cargo build --release -p desen-shell-macos
python3 app/scripts/dev-config.py
# The shared local services are started by web.sh on port 8000.
exec target/release/desen-shell-macos --package app/project/desen.package --bindings target/app-bindings.json
