#!/usr/bin/env python3
"""Provision the local registry's private operator credential."""
import os
from pathlib import Path
import secrets

target = Path("target")
target.mkdir(exist_ok=True)
token_file = target / "registry-token"
try:
    descriptor = os.open(token_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
except FileExistsError:
    pass
else:
    with os.fdopen(descriptor, "w") as stream:
        stream.write(secrets.token_hex(32))
token_file.chmod(0o600)
# Remove the obsolete generated browser binding that exposed this credential.
(target / "app-web/registry-bindings.json").unlink(missing_ok=True)
