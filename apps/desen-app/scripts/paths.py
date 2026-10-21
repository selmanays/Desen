#!/usr/bin/env python3
"""Resolve application sources separately from build and durable data roots."""

import json
import os
from pathlib import Path
import sys

APP = Path(__file__).resolve().parents[1]
LOCK = APP / "desen-source.lock.json"
if not LOCK.is_file():
    raise SystemExit("SDK lock is missing; restore desen-source.lock.json, then run scripts/bootstrap-sdk.py")
SOURCE = (APP / json.loads(LOCK.read_text())["dependency_bundle"]).resolve()
if not SOURCE.is_relative_to(APP / ".desen/dependencies"):
    raise SystemExit("SDK source must stay inside the application's .desen/dependencies/")
WORKSPACE = APP
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", APP / "target")).resolve()
REGISTRY = APP / ".local/registry"
DISTRIBUTION = APP / ".local/distribution"
APP_STORAGE = Path(os.environ.get("DESEN_APP_STORAGE_ROOT", APP / "storage")).resolve()
REGISTRY_STORAGE = Path(os.environ.get("DESEN_REGISTRY_STORAGE_ROOT", REGISTRY / "storage")).resolve()
DISTRIBUTION_STORAGE = Path(os.environ.get("DESEN_DISTRIBUTION_STORAGE_ROOT", DISTRIBUTION / "storage")).resolve()
REGISTRY_TOKEN = Path(os.environ.get("DESEN_REGISTRY_TOKEN_FILE", REGISTRY / ".private/registry-token")).resolve()

if __name__ == "__main__":
    values = {"app": APP, "source": SOURCE, "workspace": WORKSPACE, "target": TARGET,
              "app-storage": APP_STORAGE, "registry-storage": REGISTRY_STORAGE,
              "distribution-storage": DISTRIBUTION_STORAGE, "registry-token": REGISTRY_TOKEN}
    if len(sys.argv) != 2 or sys.argv[1] not in values:
        raise SystemExit("usage: paths.py " + "|".join(values))
    print(values[sys.argv[1]])
