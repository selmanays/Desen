#!/usr/bin/env python3
"""Wire the local App to the separately launched loopback registry."""
import json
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
token = token_file.read_text().strip()
web = target / "app-web"
web.mkdir(exist_ok=True)
bindings = {
    "desen": 1,
    "package": "desen/playground",
    "api": "http://127.0.0.1:8000",
    "headers": {"Authorization": f"Bearer {token}"},
    "data": {},
    "actions": {"publish": {"post": "/v1/publications", "errors": {"invalid-design": [422], "unauthorized": [401]}}},
}
(web / "registry-bindings.json").write_text(json.dumps(bindings, indent=2) + "\n")
