#!/bin/sh
# Check this consumer and its content helpers without building the framework.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$app"
python3 -B scripts/check-versions.py
python3 -B scripts/bootstrap-sdk.py --verify
"${DESEN_CLI:-desen}" check --package desen.package --bindings bindings.json
python3 -B -m unittest discover -s tests -p 'test_*.py'
echo "check: ok"
