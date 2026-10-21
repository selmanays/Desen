#!/usr/bin/env python3
"""Compose explicitly supplied independent applications on one local origin."""

import argparse
import json
from pathlib import Path
import subprocess
import sys


def owned(root, relative):
    path = (root / relative).resolve()
    if not path.is_relative_to(root):
        raise ValueError("profile paths must belong to their application repository")
    return path


def mount(value):
    if not value.startswith("/") or not value.endswith("/") or ".." in value.split("/"):
        raise ValueError("mount must be an absolute directory path")
    return value


def compose(base, sites, cli):
    config = json.loads(json.dumps(base))
    origin = f"http://127.0.0.1:{config['port']}"
    routes = config["routes"]
    fallback = [route for route in routes if route["prefix"] == "/"]
    routes[:] = [route for route in routes if route["prefix"] != "/"]
    ports = {int(config["port"])}
    for command in config["processes"]:
        if "--port" in command:
            ports.add(int(command[command.index("--port") + 1]))
    prefixes = {route["prefix"] for route in routes}
    for supplied in sites:
        site = Path(supplied).resolve()
        profile = json.loads((site / "deployment.json").read_text())
        if not (site / "desen.package/package.dsn").is_file():
            raise ValueError(f"missing published consumer package: {site}")
        port, prefix = int(profile["port"]), mount(profile["local_base_path"])
        if port in ports or prefix in prefixes or prefix == "/":
            raise ValueError("application ports and mounted paths must be distinct")
        ports.add(port)
        prefixes.add(prefix)
        output = site / "target/development"
        output.mkdir(parents=True, exist_ok=True)
        bindings = json.loads(owned(site, profile["bindings"]).read_text())
        bindings["api"] = origin
        binding_path = output / "bindings.json"
        binding_path.write_text(json.dumps(bindings, indent=2) + "\n")
        config["processes"].append([str(cli), "run", "--package", str(site / "desen.package"),
                                    "--bindings", str(binding_path), "--port", str(port),
                                    "--origin", origin, "--base-path", prefix])
        routes.append({"prefix": prefix, "upstream": f"http://127.0.0.1:{port}", "preserve_host": True})
        if content := profile.get("content"):
            content_port, content_mount = int(content["port"]), mount(content["mount"])
            if content_port in ports or content_mount in prefixes:
                raise ValueError("content ports and mounted paths must be distinct")
            ports.add(content_port)
            prefixes.add(content_mount)
            content_root = output / "content"
            subprocess.run([sys.executable, "-B", str(owned(site, content["builder"])),
                            str(owned(site, content["source"])),
                            str(content_root / content_mount.lstrip("/"))], check=True)
            config["processes"].append([sys.executable, "-B", "-m", "http.server", str(content_port),
                                        "--bind", "127.0.0.1", "--directory", str(content_root)])
            routes.append({"prefix": content_mount, "upstream": f"http://127.0.0.1:{content_port}"})
    routes.extend(fallback)
    return config


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-config", required=True, type=Path)
    parser.add_argument("--site", action="append", default=[], type=Path)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        value = compose(json.loads(args.base_config.read_text()), args.site, args.cli.resolve())
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(value, indent=2) + "\n")
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"portfolio: {error}\n")


if __name__ == "__main__":
    main()
