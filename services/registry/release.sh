#!/bin/sh
# Prepare a host-native deployment bundle without installing or deploying it.
set -eu
cd "$(dirname "$0")/../.."
python3 -B scripts/check-versions.py
cargo test -p desen-registry --test registry
cargo build --release -p desen-registry
host_triple=$(rustc -vV | sed -n 's/^host: //p')
case "$host_triple" in *[!a-zA-Z0-9_-]*|'') echo 'invalid Rust host triple' >&2; exit 1;; esac
bundle="target/registry-release/$host_triple"
mkdir -p "$bundle"
cp target/release/desen-registry "$bundle/"
cp services/registry/deploy/* "$bundle/"
python3 - "$bundle" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
paths = sorted(path for path in root.iterdir() if path.is_file() and path.name != 'SHA256SUMS')
(root / 'SHA256SUMS').write_text(''.join(f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n' for path in paths))
PY
printf 'Registry bundle: %s\n' "$bundle"
