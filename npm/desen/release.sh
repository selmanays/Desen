#!/bin/sh
# Build and pack the complete release locally; upload is a separate action.
set -eu
cd "$(dirname "$0")/../.."
sh npm/desen/build.sh
node --test npm/desen/tests/cli.test.mjs
node npm/desen/src/package.mjs
mkdir -p target/npm-release
npm pack ./npm/desen --ignore-scripts --json --pack-destination target/npm-release
