#!/usr/bin/env python3
"""Check framework gate prerequisites without installing or building anything."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys


def check(root):
    if sys.version_info < (3, 11):
        return ["Python 3.11 or newer is required (including tomllib)."]
    import tomllib

    errors = []
    environment = dict(os.environ, RUSTUP_AUTO_INSTALL="0")

    def command(arguments):
        result = subprocess.run(arguments, env=environment, capture_output=True, text=True)
        if result.returncode:
            raise ValueError(result.stderr.strip() or "command failed: " + " ".join(arguments))
        return result.stdout.strip()

    required = ("rustup", "cargo", "rustc", "node")
    missing = [name for name in required if shutil.which(name) is None]
    errors.extend(f"Missing required command: {name}." for name in missing)
    if "node" not in missing:
        minimum = json.loads((root / "npm/desen/package.json").read_text())["engines"]["node"]
        try:
            major = int(command(["node", "--version"]).lstrip("v").split(".")[0])
            if not minimum.startswith(">=") or major < int(minimum[2:]):
                errors.append(f"Node.js {minimum} is required for browser SDK build/tests.")
        except (ValueError, OSError) as error:
            errors.append(f"Cannot verify Node.js: {error}")
    if "rustup" not in missing:
        toolchain = tomllib.loads((root / "rust-toolchain.toml").read_text())["toolchain"]
        channel = toolchain["channel"]
        try:
            command(["rustup", "run", channel, "rustc", "--version"])
            targets = command(["rustup", "target", "list", "--installed", "--toolchain", channel]).splitlines()
            components = command(["rustup", "component", "list", "--installed", "--toolchain", channel]).splitlines()
            for target in toolchain.get("targets", []):
                if target not in targets:
                    errors.append(f"Rust {channel} target is not installed: {target}.")
            for component in toolchain.get("components", []):
                if not any(item == component or item.startswith(component + "-") for item in components):
                    errors.append(f"Rust {channel} component is not installed: {component}.")
        except (ValueError, OSError) as error:
            errors.append(f"Rust {channel} is not ready: {error}")
    return errors


def main():
    if sys.version_info < (3, 11):
        errors = ["Python 3.11 or newer is required (including tomllib)."]
    else:
        errors = check(Path(__file__).resolve().parents[1])
    for error in errors:
        print("preflight: " + error, file=sys.stderr)
    if errors:
        print("preflight: See README.md development prerequisites; nothing was installed or built.", file=sys.stderr)
        return 1
    print("preflight: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
