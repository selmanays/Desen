#!/usr/bin/env python3
"""Connect ordinary developer packages to local services on one origin."""

import argparse
import json
import os
from pathlib import Path
from paths import APP, APP_STORAGE, DISTRIBUTION_STORAGE, REGISTRY_STORAGE, REGISTRY_TOKEN, TARGET

origin = "http://127.0.0.1:8000"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--personal-ai-owner", default=os.environ.get("DESEN_PERSONAL_AI_OWNER"))
parser.add_argument("--chatgpt-local", action="store_true", default=os.environ.get("DESEN_CHATGPT_LOCAL") == "1")
parser.add_argument("--claude-code", type=Path, default=os.environ.get("DESEN_CLAUDE_CODE"))
args = parser.parse_args()
if bool(args.personal_ai_owner) != bool(args.chatgpt_local or args.claude_code):
    parser.error("personal AI requires an existing owner and at least one explicit provider")
output = TARGET / "desen-app"
output.mkdir(parents=True, exist_ok=True)
bindings = json.loads((APP / "bindings.json").read_text())
bindings["api"] = origin
local_bindings = output / "bindings.json"
local_bindings.write_text(json.dumps(bindings, indent=2) + "\n")
processes = [
    [str(TARGET / "release/desen-app-server"), "serve", "--root", str(APP_STORAGE),
     "--origin", origin, "--port", "8081", "--local-http-cookie",
     "--registry-root", str(REGISTRY_STORAGE), "--registry-url", origin + "/"],
    [str(TARGET / "release/desen-registry"), "--port", "8083", "--root", str(REGISTRY_STORAGE),
     "--token-file", str(REGISTRY_TOKEN),
     "--cli-releases", str(DISTRIBUTION_STORAGE), "--origin", origin],
    [str(TARGET / "release/desen"), "run", "--package", str(APP / "desen.package"),
     "--bindings", str(local_bindings), "--port", "8080", "--origin", origin],
]
if args.personal_ai_owner:
    processes[0].extend(["--personal-ai-owner", args.personal_ai_owner])
    if args.chatgpt_local:
        processes[0].append("--chatgpt-local")
    if args.claude_code:
        processes[0].extend(["--claude-code", str(args.claude_code.resolve())])
routes = [
    {"prefix": "/app/v1/", "upstream": "http://127.0.0.1:8081", "preserve_host": True},
    {"prefix": "/v1/", "upstream": "http://127.0.0.1:8083"},
    {"prefix": "/install.sh", "upstream": "http://127.0.0.1:8083"},
    {"prefix": "/releases/", "upstream": "http://127.0.0.1:8083"},
]
routes.append({"prefix": "/", "upstream": "http://127.0.0.1:8080", "preserve_host": True})
(output / "dev.json").write_text(json.dumps({"port": 8000, "routes": routes, "processes": processes}, indent=2) + "\n")
