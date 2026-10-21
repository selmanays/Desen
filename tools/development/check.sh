#!/bin/sh
# Optional checkout-maintenance checks, separate from each product's own gate.
set -eu
cd "$(dirname "$0")/../.."
python3 -B tools/development/check_versions.py
python3 -B -m unittest discover -s tools/development/tests
python3 -B -m unittest discover -s tools/workspace/tests
python3 -B -m unittest discover -s tools/storage/tests
python3 -B -m unittest discover -s tools/knowledge/tests
python3 -B tools/knowledge/check.py
echo "maintenance: ok"
