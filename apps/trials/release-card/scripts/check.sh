#!/bin/sh
# Check this consumer package and its canonical source with the installed CLI.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
python3 -B "$app/scripts/check-versions.py"
cli=${DESEN_CLI:-desen}
"$cli" check --package "$app/desen.package" --bindings "$app/bindings.json"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/desen-release-check.XXXXXX")
trap 'rm -rf "$scratch"' EXIT HUP INT TERM
cp -R "$app/desen.package" "$scratch/desen.package"
"$cli" fmt --package "$scratch/desen.package"
diff -r "$app/desen.package" "$scratch/desen.package"
echo "check: ok"
