#!/usr/bin/env python3
"""Provision a local registry credential without replacing an existing one."""

import os
import secrets
from paths import REGISTRY_TOKEN

token = REGISTRY_TOKEN
token.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
try:
    descriptor = os.open(token, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
except FileExistsError:
    pass
else:
    with os.fdopen(descriptor, "w") as stream:
        stream.write(secrets.token_hex(32))
token.chmod(0o600)
