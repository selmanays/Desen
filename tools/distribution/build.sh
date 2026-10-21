#!/bin/sh
# Build the host runtime and prepare an immutable release for our own server.
set -eu
cd "$(dirname "$0")/../.."
version=${1:-$(cat tools/distribution/VERSION)}
test "$#" -le 2 || { echo 'usage: sh tools/distribution/build.sh [VERSION [OUTPUT_DIR]]' >&2; exit 2; }
output=${2:-target/cli-release}
# Cargo writes its outputs where CARGO_TARGET_DIR points; the web staging stays in target/.
built=${CARGO_TARGET_DIR:-target}
cargo build --release -p desen-cli --bin desen
cargo build --release -p desen-shell-web --target wasm32-unknown-unknown
target=$(rustc -vV | sed -n 's/^host: //p')
web=target/cli-build/web
mkdir -p "$web"
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html "$web/"
cp "$built/wasm32-unknown-unknown/release/desen_shell_web.wasm" "$web/"
python3 tools/distribution/release.py --binary "$built/release/desen" --web "$web" \
  --output "$output" --version "$version" --target "$target"
