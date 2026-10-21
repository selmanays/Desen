#!/bin/sh
# Consumer acceptance is owned and run by this repository.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
python3 -B "$app/scripts/check-versions.py"
python3 -B "$app/scripts/bootstrap-sdk.py" --verify
DESEN_CLI=${DESEN_CLI:-desen}
export DESEN_CLI
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$app/target}"
cargo test --offline --locked --manifest-path "$app/tests/Cargo.toml" --all-targets
python3 -B -m unittest discover -s "$app/api"
echo "check: ok"
