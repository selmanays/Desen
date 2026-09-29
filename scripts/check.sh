#!/bin/sh
# The whole local gate: formatting, lints, tests and the web build.
set -eu
cd "$(dirname "$0")/.."
python3 tools/gen_schema.py --check
python3 tools/gen_diagnostics.py --check
python3 tools/unicode/gen_normalization.py --check
python3 tools/gen_math_reference.py --check
python3 -B tools/unicode/gen_tables.py --check
python3 -B tools/unicode/gen_text_tables.py --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
# The playground rebuilt through its own UI takes over a minute in dev.
cargo test --release --quiet -p desen-shell-web --test playground_rebuild \
  the_playground_rebuilds_itself_through_its_own_ui -- --ignored --exact
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release --quiet
# The macOS shell builds elsewhere too: its AppKit bridge is gated to macOS.
cargo check -p desen-shell-macos --target wasm32-unknown-unknown --quiet
node crates/desen-shell-web/web/tests/wire.test.mjs
node crates/desen-shell-web/web/tests/keys.test.mjs
node crates/desen-shell-web/web/tests/fallback.test.mjs
node crates/desen-shell-web/web/tests/storage.test.mjs
node crates/desen-shell-web/web/tests/http.test.mjs
echo "check: ok"
