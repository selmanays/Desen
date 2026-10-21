#!/bin/sh
# Verify the independent application with its locked offline SDK.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$app"
python3 -B scripts/check-versions.py
python3 -B scripts/bootstrap-sdk.py --verify
python3 -B -m unittest discover -s tests -p 'test_*.py'
python3 -B scripts/gen-property-controls.py --check
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$app/target}"
export CARGO_PROFILE_RELEASE_PANIC=unwind
source_root=$(python3 -B scripts/paths.py source)
cargo fmt --all -- --check
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo build --offline --locked --manifest-path "$source_root/Cargo.toml" -p desen-cli --release
export DESEN_CLI="$CARGO_TARGET_DIR/release/desen"
cargo test --offline --locked --release --workspace --quiet
echo "check: ok"
