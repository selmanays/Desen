#!/usr/bin/env python3
"""Prepare this site's local content and serve it through one loopback origin."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys


def owned(root, relative):
    path = (root / relative).resolve()
    if not path.is_relative_to(root):
        raise ValueError("profile paths must belong to this application")
    return path


def mount(value):
    if not value.startswith("/") or not value.endswith("/") or ".." in value.split("/"):
        raise ValueError("mount must be an absolute directory path")
    return value


def prepare(root, executable):
    root = Path(root).resolve()
    cli = shutil.which(str(executable))
    if not cli:
        raise ValueError("set DESEN_CLI to an installed Desen executable")
    cli = str(Path(cli).resolve())
    profile = json.loads((root / "deployment.json").read_text())
    content = profile["content"]
    base, prefix = mount(profile["local_base_path"]), mount(content["mount"])
    port, content_port = int(profile["port"]), int(content["port"])
    if (port == content_port or 8000 in {port, content_port}
            or not all(1 <= value <= 65535 for value in (port, content_port))):
        raise ValueError("site and content ports must be distinct loopback upstreams")
    if prefix == "/" or prefix == base:
        raise ValueError("content mount must be separate from the interface")
    source = owned(root, content["source"])
    builder = owned(root, content["builder"])
    bindings = json.loads(owned(root, profile["bindings"]).read_text())
    package = root / "desen.package"
    if not (package / "package.dsn").is_file():
        raise ValueError("pull this application's published package first")
    output = owned(root, "target/development")
    content_root = output / "content"
    subprocess.run([sys.executable, "-B", str(builder), str(source),
                    str(content_root / prefix.lstrip("/"))], check=True)
    origin = "http://127.0.0.1:8000"
    bindings["api"] = origin
    binding_path = output / "bindings.json"
    binding_path.parent.mkdir(parents=True, exist_ok=True)
    binding_path.write_text(json.dumps(bindings, indent=2) + "\n")
    config = {
        "port": 8000,
        "routes": [
            {"prefix": prefix, "upstream": f"http://127.0.0.1:{content_port}"},
            {"prefix": "/", "upstream": f"http://127.0.0.1:{port}", "preserve_host": True},
        ],
        "processes": [
            [cli, "run", "--package", str(package), "--bindings", str(binding_path),
             "--port", str(port), "--origin", origin, "--base-path", base],
            [sys.executable, "-B", "-m", "http.server", str(content_port),
             "--bind", "127.0.0.1", "--directory", str(content_root)],
        ],
    }
    destination = output / "runtime.json"
    destination.write_text(json.dumps(config, indent=2) + "\n")
    return destination, config, origin + base


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default=os.environ.get("DESEN_CLI", "desen"))
    parser.add_argument("--prepare-only", action="store_true", help="prepare files without starting services")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    proxy = root / ".desen/sdk/tools/deployment/dev.py"
    try:
        if not proxy.is_file():
            raise ValueError("install the locked SDK with scripts/bootstrap-sdk.py first")
        path, _, address = prepare(root, args.cli)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"runtime: {error}\n")
    print(f"Site: {address}", flush=True)
    if not args.prepare_only:
        os.execv(sys.executable, [sys.executable, "-B", str(proxy), str(path)])


if __name__ == "__main__":
    main()
