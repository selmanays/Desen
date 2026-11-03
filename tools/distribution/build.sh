#!/bin/sh
# Build the host runtime and prepare an immutable release for our own server.
set -eu
cd "$(dirname "$0")/../.."
version=${1:-$(cat tools/distribution/VERSION)}
test "$#" -le 2 || { echo 'usage: sh tools/distribution/build.sh [VERSION [OUTPUT_DIR]]' >&2; exit 2; }
python3 -B scripts/check-versions.py
python3 -B scripts/check-versions.py --value "$version"
distribution_storage_root=${DESEN_DISTRIBUTION_STORAGE_ROOT:-tools/distribution/storage}
output=${2:-$distribution_storage_root}
# Cargo writes its outputs where CARGO_TARGET_DIR points; the web staging stays in target/.
built=${CARGO_TARGET_DIR:-target}
cargo build --release -p desen-cli --bin desen
cargo build --release -p desen-shell-web --target wasm32-unknown-unknown
target=$(rustc -vV | sed -n 's/^host: //p')
web=target/cli-build/web
mkdir -p "$web"
python3 -B tools/font_notices.py --check
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html crates/desen-shell-web/web/THIRD-PARTY-NOTICES.txt "$web/"
cp "$built/wasm32-unknown-unknown/release/desen_shell_web.wasm" "$web/"
python3 tools/distribution/release.py --binary "$built/release/desen" --web "$web" \
  --output "$output" --version "$version" --target "$target"
