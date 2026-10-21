#!/bin/sh
# Build and pack the complete release locally; upload is a separate action.
set -eu
cd "$(dirname "$0")/../.."
python3 -B scripts/check-versions.py
sh npm/desen/build.sh
python3 -B -m unittest discover -s tools/distribution/tests
node --test npm/desen/tests/*.test.mjs
node npm/desen/src/package.mjs
sh tools/distribution/build.sh
mkdir -p target/npm-release
npm pack ./npm/desen --ignore-scripts --json --pack-destination target/npm-release
