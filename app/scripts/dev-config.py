#!/usr/bin/env python3
"""Wire local development services through the App's normal contracts."""

import importlib.util
import json
from pathlib import Path

root = Path(__file__).resolve().parents[2]
module = importlib.util.spec_from_file_location("deployment_bindings", root / "tools/deployment/bindings.py")
bindings = importlib.util.module_from_spec(module)
module.loader.exec_module(bindings)
target = root / "target"
web = target / "app-web"
web.mkdir(parents=True, exist_ok=True)
(target / "app-bindings.json").write_text(json.dumps(bindings.app("http://127.0.0.1:8000"), indent=2) + "\n")
config = {
    "port": 8000,
    "routes": [
        {"prefix": "/app/v1/", "upstream": "http://127.0.0.1:8081", "preserve_host": True},
        {"prefix": "/v1/", "upstream": "http://127.0.0.1:8083"},
        {"prefix": "/install.sh", "upstream": "http://127.0.0.1:8083"},
        {"prefix": "/releases/", "upstream": "http://127.0.0.1:8083"},
        {"prefix": "/", "upstream": "http://127.0.0.1:8080", "preserve_host": True},
    ],
    "processes": [
        ["target/release/desen-app-server", "serve", "--root", "target/app-accounts",
         "--origin", "http://127.0.0.1:8000", "--port", "8081", "--local-http-cookie",
         "--registry-root", "target/registry", "--registry-url", "http://127.0.0.1:8000/"],
        # Pages served at this origin ask the registry for their releases.
        ["target/release/desen-registry", "--port", "8083", "--root", "target/registry",
         "--token-file", "target/registry-token", "--cli-releases", "target/cli-release",
         "--origin", "http://127.0.0.1:8000"],
        ["target/release/desen", "run", "--package", "app/project/desen.package",
         "--bindings", "target/app-bindings.json", "--port", "8080",
         "--origin", "http://127.0.0.1:8000"],
    ],
}
(target / "app-dev.json").write_text(json.dumps(config, indent=2) + "\n")
