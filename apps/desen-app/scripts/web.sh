#!/bin/sh
# Build local services and serve the developer packages on port 8000.
set -eu
[ "$#" -eq 0 ] || { echo "usage: web.sh" >&2; exit 2; }
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
python3 -B "$app/scripts/bootstrap-sdk.py" --verify
source_root=$(python3 "$app/scripts/paths.py" source)
target_root=$(python3 "$app/scripts/paths.py" target)
export CARGO_TARGET_DIR="$target_root"
cd "$source_root"
cargo build --offline --locked -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build --offline --locked -p desen-cli -p desen-registry --release
cargo build --offline --locked --manifest-path "$app/Cargo.toml" --release
mkdir -p "$target_root/desen-app/web"
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html "$target_root/desen-app/web/"
cp crates/desen-shell-web/web/THIRD-PARTY-NOTICES.txt "$target_root/desen-app/web/"
cp "$target_root/wasm32-unknown-unknown/release/desen_shell_web.wasm" "$target_root/desen-app/web/"
python3 "$app/scripts/registry-token.py"
python3 "$app/scripts/dev-config.py" "$@"
export DESEN_WEB_ROOT="$target_root/desen-app/web"
exec python3 tools/deployment/dev.py "$target_root/desen-app/dev.json"
