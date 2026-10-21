#!/bin/sh
# Run this consumer with an installed CLI; no framework source build is required.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$app"
exec "${DESEN_CLI:-desen}" run --package "$app/desen.package" --bindings "$app/bindings.json" "$@"
