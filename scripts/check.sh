#!/bin/sh
# The whole local gate: formatting, lints, tests and the web build.
set -eu
cd "$(dirname "$0")/.."
python3 tools/gen_schema.py --check
python3 tools/gen_property_catalog.py --check
python3 tools/gen_diagnostics.py --check
python3 tools/unicode/gen_normalization.py --check
python3 tools/gen_math_reference.py --check
python3 -B tools/unicode/gen_tables.py --check
python3 -B tools/unicode/gen_text_tables.py --check
python3 -B -m unittest discover -s trials/tasks/api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
cargo build -p desen-cli --example archive --quiet
python3 -B tools/test_archive_inspect.py "${CARGO_TARGET_DIR:-target}/debug/examples/archive"
# The source-free typed replay uses every original rebuild act. Keep it
# mandatory, in release, alongside the three UI rebuild proofs below.
cargo test --release --quiet -p desen-core --lib -- --ignored --exact \
  eval::tests::editor_playground_replay::the_existing_playground_plan_is_replayed_with_typed_choices
# The playground rebuilt through its own UI, and what it rebuilt browsing
# and rebuilding itself, take minutes even in release.
cargo test --release --quiet -p desen-shell-web --test playground_rebuild -- --ignored --exact \
  the_playground_rebuilds_itself_through_its_own_ui \
  the_rebuilt_playground_browses_like_the_original \
  the_rebuilt_playground_rebuilds_itself
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release --quiet
# The macOS shell builds elsewhere too: its AppKit bridge is gated to macOS.
cargo check -p desen-shell-macos --target wasm32-unknown-unknown --quiet
node crates/desen-shell-web/web/tests/wire.test.mjs
node crates/desen-shell-web/web/tests/keys.test.mjs
node crates/desen-shell-web/web/tests/fallback.test.mjs
node crates/desen-shell-web/web/tests/storage.test.mjs
node crates/desen-shell-web/web/tests/http.test.mjs
node crates/desen-shell-web/web/tests/files.test.mjs
echo "check: ok"
