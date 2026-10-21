#!/bin/sh
# Serve this repository with an installed Desen CLI and its own content service.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$app"
python3 -B scripts/bootstrap-sdk.py --verify
exec python3 -B scripts/runtime.py --cli "${DESEN_CLI:-desen}" "$@"
