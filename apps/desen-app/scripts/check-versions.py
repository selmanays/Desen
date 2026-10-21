#!/usr/bin/env python3
"""Check only this repository's declared product versions during development."""

import argparse
import json
from pathlib import Path
import re
import sys
import tomllib


SEMVER = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?")
EXCLUDED = {".git", ".private", ".local", ".desen", ".work", "target", "storage", "history", "artifacts"}
FIELDS = {"cargo", "npm", "packages", "versions", "profiles", "sdk"}


def development_version(value, label):
    match = SEMVER.fullmatch(value) if isinstance(value, str) else None
    if not match or (match[4] and any(part.isdigit() and len(part) > 1 and part[0] == "0" for part in match[4].split("."))):
        raise ValueError(f"{label}: expected a canonical semantic product version")
    if match[1] != "0":
        raise ValueError(f"{label}: {value} is not a development version; use 0.x.y until the founder explicitly authorizes a stable release")


def owned_path(root, relative):
    relative = Path(relative)
    if relative.is_absolute() or ".." in relative.parts or EXCLUDED.intersection(part.casefold() for part in relative.parts):
        raise ValueError(f"version policy path is not owned source: {relative}")
    path = root / relative
    linked = any(root.joinpath(*relative.parts[:index]).is_symlink() for index in range(1, len(relative.parts) + 1))
    if linked or not path.resolve().is_relative_to(root) or not path.is_file():
        raise ValueError(f"version policy file is missing or outside this repository: {relative}")
    return path


def check(root):
    root = Path(root).resolve()
    policy = json.loads((root / "version-policy.json").read_text())
    if policy.get("format") != 1 or set(policy) - FIELDS - {"format"}:
        raise ValueError("unsupported product version policy")
    records = []

    def record(path, value, field):
        label = f"{path.relative_to(root)}:{field}"
        development_version(value, label)
        records.append((label, value))

    pending = [(relative, None) for relative in policy.get("cargo", [])]
    seen = set()
    owned_packages = {}
    lock_paths = set()
    for relative in policy.get("cargo", []):
        lock = owned_path(root, relative).with_name("Cargo.lock")
        if lock.is_file():
            lock_paths.add(owned_path(root, lock.relative_to(root)))
    while pending:
        relative, inherited = pending.pop()
        path = owned_path(root, relative)
        if path in seen:
            continue
        seen.add(path)
        manifest = tomllib.loads(path.read_text())
        workspace = manifest.get("workspace", {})
        version = workspace.get("package", {}).get("version", inherited)
        if "version" in workspace.get("package", {}):
            record(path, version, "workspace.package.version")
        if "package" in manifest:
            value = manifest["package"].get("version")
            if isinstance(value, dict) and value == {"workspace": True}:
                value = version
            record(path, value, "package.version")
            name = manifest["package"]["name"]
            if name in owned_packages and owned_packages[name] != value:
                raise ValueError(f"owned Cargo package has conflicting versions: {name}")
            owned_packages[name] = value
        for member in workspace.get("members", []):
            if any(token in member for token in "*?["):
                raise ValueError("version policy requires explicit Cargo workspace members")
            pending.append(((path.parent / member / "Cargo.toml").relative_to(root).as_posix(), version))

    for lock in sorted(lock_paths):
        for package in tomllib.loads(lock.read_text()).get("package", []):
            if "source" not in package and package["name"] in owned_packages:
                value = package["version"]
                record(lock, value, package["name"])
                if value != owned_packages[package["name"]]:
                    raise ValueError(f"{lock.relative_to(root)}: owned package version differs from its manifest: {package['name']}")

    for relative in policy.get("npm", []):
        path = owned_path(root, relative)
        record(path, json.loads(path.read_text()).get("version"), "version")
    for relative in policy.get("sdk", []):
        path = owned_path(root, relative)
        record(path, json.loads(path.read_text()).get("version"), "pinned SDK version")
    for relative in policy.get("packages", []):
        path = owned_path(root, relative)
        versions = re.findall(r'^  version:\s*"([^"\n]+)"\s*$', path.read_text(), re.MULTILINE)
        if len(versions) != 1:
            raise ValueError(f"{relative}: expected exactly one package version")
        record(path, versions[0], "version")
    for relative in policy.get("versions", []):
        path = owned_path(root, relative)
        record(path, path.read_text().strip(), "version")
    for relative in policy.get("profiles", []):
        path = owned_path(root, relative)
        profile = json.loads(path.read_text())
        if "version" in profile:
            record(path, profile["version"], "version")
        identity = profile.get("package", "")
        if "@" in identity:
            record(path, identity.rsplit("@", 1)[1], "package selector")
    if not records:
        raise ValueError("version policy declares no product versions")
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--value", help="check an explicitly selected local delivery version")
    args = parser.parse_args()
    try:
        if args.value is not None:
            development_version(args.value, "selected delivery")
            count = 1
        else:
            count = len(check(args.root))
        print(f"versions: ok ({count} development product versions)")
    except (ValueError, OSError, KeyError, TypeError, tomllib.TOMLDecodeError) as error:
        print(f"versions: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
