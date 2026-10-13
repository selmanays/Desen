#!/bin/sh
# The whole local gate: formatting, lints, tests and the web build.
set -eu
cd "$(dirname "$0")/.."
python3 tools/gen_schema.py --check
python3 tools/gen_property_controls.py --check
python3 tools/gen_diagnostics.py --check
python3 tools/unicode/gen_normalization.py --check
python3 tools/gen_math_reference.py --check
python3 -B tools/unicode/gen_tables.py --check
python3 -B tools/unicode/gen_text_tables.py --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
# Keep debug core coverage, and run complete UI traversal in the product profile.
cargo test -p desen-core --quiet
# The CLI also emits a cdylib; integration test crates use the unwind harness.
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release --workspace --quiet
# Desen App rebuilt through its own UI, and what it rebuilt browsing
# and rebuilding itself, take minutes even in release.
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release --quiet -p desen-app-tests --test app_rebuild -- --ignored --exact \
  the_playground_rebuilds_itself_through_its_own_ui \
  the_rebuilt_playground_browses_like_the_original \
  the_rebuilt_playground_rebuilds_itself
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release --quiet
# The macOS shell builds elsewhere too: its AppKit bridge is gated to macOS.
cargo check -p desen-shell-macos --target wasm32-unknown-unknown --quiet
python3 -B -m unittest discover -s tools/distribution/tests
python3 -B -m unittest discover -s tools/deployment/tests
sh npm/desen/build.sh
node --test npm/desen/tests/*.test.mjs
node crates/desen-shell-web/web/tests/wire.test.mjs
node crates/desen-shell-web/web/tests/keys.test.mjs
node crates/desen-shell-web/web/tests/cursor.test.mjs
node crates/desen-shell-web/web/tests/worker.test.mjs
node crates/desen-shell-web/web/tests/scheduler.test.mjs
node crates/desen-shell-web/web/tests/presentation.test.mjs
node crates/desen-shell-web/web/tests/startup.test.mjs
node crates/desen-shell-web/web/tests/worker-canvas.test.mjs
node crates/desen-shell-web/web/tests/navigation.test.mjs
node crates/desen-shell-web/web/tests/fallback.test.mjs
node crates/desen-shell-web/web/tests/storage.test.mjs
node crates/desen-shell-web/web/tests/store.test.mjs
node crates/desen-shell-web/web/tests/http.test.mjs
node crates/desen-shell-web/web/tests/picker.test.mjs
node crates/desen-shell-web/web/tests/file-save.test.mjs
echo "check: ok"
