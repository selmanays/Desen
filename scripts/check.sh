#!/bin/sh
# The whole local gate: formatting, lints, tests and the web build.
set -eu
cd "$(dirname "$0")/.."
export RUSTUP_AUTO_INSTALL=0
if ! command -v python3 >/dev/null 2>&1; then
  echo "preflight: Python 3.11 or newer must be on PATH; see README.md." >&2
  exit 1
fi
python3 -B scripts/preflight.py
python3 -B -m unittest discover -s scripts/tests
python3 -B scripts/check-versions.py
python3 -B tools/font_notices.py --check
python3 tools/gen_schema.py --check
python3 tools/gen_diagnostics.py --check
python3 tools/unicode/gen_normalization.py --check
python3 tools/gen_math_reference.py --check
python3 -B tools/unicode/gen_tables.py --check
python3 -B tools/unicode/gen_text_tables.py --check
python3 -B tools/unicode/gen_bidi.py --output-root . --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features desen-shell-macos/native-tests -- -D warnings
# Keep debug core coverage, and run complete UI traversal in the product profile.
cargo test -p desen-core --quiet
# The CLI also emits a cdylib; integration test crates use the unwind harness.
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release --workspace --features desen-shell-macos/native-tests --quiet
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release --quiet
# The macOS shell builds elsewhere too: its AppKit bridge is gated to macOS.
cargo check -p desen-shell-macos --target wasm32-unknown-unknown --quiet
# The iOS shell builds for the simulator and the device.
cargo check -p desen-shell-ios --target aarch64-apple-ios-sim --quiet
cargo check -p desen-shell-ios --target aarch64-apple-ios --quiet
# Its development checks and observation compile only for iOS with native-tests: lint them there.
cargo clippy -p desen-shell-ios --target aarch64-apple-ios-sim --features native-tests --all-targets --quiet -- -D warnings
cargo clippy -p desen-shell-ios --target aarch64-apple-ios --features native-tests --all-targets --quiet -- -D warnings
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
node crates/desen-shell-web/web/tests/release.test.mjs
node crates/desen-shell-web/web/tests/storage.test.mjs
node crates/desen-shell-web/web/tests/store.test.mjs
node crates/desen-shell-web/web/tests/http.test.mjs
node crates/desen-shell-web/web/tests/picker.test.mjs
node crates/desen-shell-web/web/tests/file-save.test.mjs
node crates/desen-shell-web/web/tests/drop.test.mjs
node crates/desen-shell-web/web/tests/outgoing-drag.test.mjs
node crates/desen-shell-web/web/tests/outgoing-drag-refresh.test.mjs
node --test crates/desen-shell-web/web/tests/native-drag-eligibility.test.mjs
node --test crates/desen-shell-web/web/tests/approved-drag-reservation.test.mjs
node --test crates/desen-shell-web/web/tests/outgoing-wire.test.mjs
node crates/desen-shell-web/web/tests/touch.test.mjs
node crates/desen-shell-web/web/tests/text-input.test.mjs
node --test crates/desen-shell-web/web/tests/media-transport.test.mjs
node --test crates/desen-shell-web/web/tests/worker-media.test.mjs
node --test crates/desen-shell-web/web/tests/semantics.test.mjs
node --test crates/desen-shell-web/web/tests/semantics-wire.test.mjs
echo "check: ok"
