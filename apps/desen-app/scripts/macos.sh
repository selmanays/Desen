#!/bin/sh
# Run the ordinary developer package in the general macOS shell.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
python3 -B "$app/scripts/bootstrap-sdk.py" --verify
source_root=$(python3 "$app/scripts/paths.py" source)
target_root=$(python3 "$app/scripts/paths.py" target)
export CARGO_TARGET_DIR="$target_root"
cd "$source_root"
cargo build --offline --locked --release -p desen-shell-macos
python3 "$app/scripts/dev-config.py"
exec "$target_root/release/desen-shell-macos" --package "$app/desen.package" --bindings "$target_root/desen-app/bindings.json"
