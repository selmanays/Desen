#!/usr/bin/env python3
"""Prepare an application's developer bindings for a deployment origin."""

import argparse
import json
from pathlib import Path

def application(name):
    folder = Path(name).resolve()
    if not folder.is_dir():
        raise ValueError("supply the application's repository directory")
    return folder, json.loads((folder / "deployment.json").read_text())


def build(name, origin=None):
    folder, profile = application(name)
    bindings = (folder / profile["bindings"]).resolve()
    if not bindings.is_relative_to(folder):
        raise ValueError("bindings must belong to the application repository")
    value = json.loads(bindings.read_text())
    source_origin = value["api"]
    value["api"] = origin or profile["origin"]
    if "media" in value:
        value["media"] = [value["api"] if item == source_origin else item for item in value["media"]]
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application")
    parser.add_argument("output", type=Path)
    parser.add_argument("--origin")
    args = parser.parse_args()
    try:
        value = build(args.application, args.origin)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(value, indent=2) + "\n")
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"bindings: {error}\n")


if __name__ == "__main__":
    main()
