#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
mkdir -p target
staging=$(mktemp -d "$PWD/target/npm-native.XXXXXXXX")
trap 'rm -rf "$staging"' EXIT
trap 'exit 1' HUP INT TERM
version=$(cat tools/distribution/VERSION)
python3 - "$version" <<'PY'
import json, sys
if json.load(open("npm/desen/package.json"))["version"] != sys.argv[1]:
    raise SystemExit("npm version must equal the standalone distribution version")
PY
sh tools/distribution/build.sh "$version" "$staging"
target=$(rustc -vV | sed -n 's/^host: //p')
python3 -B tools/distribution/npm_bundle.py --releases "$staging" --package npm/desen --target "$target"
mkdir -p npm/desen/web
cp target/cli-build/web/* npm/desen/web/
