#!/usr/bin/env python3
"""Generate this application's bindings with its locked SDK tooling."""

import runpy
from paths import SOURCE

runpy.run_path(str(SOURCE / "tools/deployment/bindings.py"), run_name="__main__")
