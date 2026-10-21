#!/usr/bin/env python3
"""Relocate stopped services' durable data with byte verification and rollback."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import socket


def assert_stopped(config):
    ports = {int(config["port"])}
    for command in config.get("processes", []):
        if "--port" in command:
            ports.add(int(command[command.index("--port") + 1]))
    for port in sorted(ports):
        with socket.socket() as connection:
            connection.settimeout(0.2)
            if connection.connect_ex(("127.0.0.1", port)) == 0:
                raise ValueError(f"stop the configured service listening on port {port} first")


def fingerprint(path):
    if path.is_symlink():
        raise ValueError(f"symlinks are not migrated: {path}")
    files = [path] if path.is_file() else sorted(path.rglob("*"))
    records = []
    for file in files:
        if file.is_symlink():
            raise ValueError(f"symlinks are not migrated: {file}")
        if file.is_file():
            relative = "." if file == path else file.relative_to(path).as_posix()
            records.append({"path": relative, "bytes": file.stat().st_size,
                            "sha256": hashlib.sha256(file.read_bytes()).hexdigest()})
        elif not file.is_dir():
            raise ValueError(f"not an ordinary file or directory: {file}")
    return records


def relocate(root, mappings, backup, receipt):
    root, backup, receipt = Path(root).resolve(), Path(backup).resolve(), Path(receipt).resolve()
    destinations = [(root / entry["destination"]).resolve() for entry in mappings]
    for index, destination in enumerate(destinations):
        if any(destination.is_relative_to(other) or other.is_relative_to(destination)
               for other in destinations[:index]):
            raise ValueError("destination roots overlap; each receipt needs a separate tree")
    entries = []
    for entry in mappings:
        source, destination = root / entry["source"], root / entry["destination"]
        if not source.resolve().is_relative_to(root) or not destination.resolve().is_relative_to(root):
            raise ValueError("migration paths must stay inside the workspace")
        if source.exists() and destination.exists():
            raise ValueError(f"both old and new data exist: {source} -> {destination}")
        if not source.exists() and not destination.exists():
            continue
        actual = source if source.exists() else destination
        files = fingerprint(actual)
        entries.append({**entry, "files": files, "already_moved": not source.exists()})
    if receipt.exists():
        previous = json.loads(receipt.read_text())
        if [{"source": e["source"], "destination": e["destination"], "files": e["files"]} for e in previous["entries"]] != [
                {"source": e["source"], "destination": e["destination"], "files": e["files"]} for e in entries]:
            raise ValueError("existing migration receipt does not match current data")
        return previous
    if backup.exists():
        raise ValueError(f"backup already exists without a receipt: {backup}")
    backup.mkdir(parents=True, mode=0o700)
    moved = []
    try:
        for entry in entries:
            if entry["already_moved"]:
                raise ValueError("destination exists without the matching migration receipt")
            source, destination = root / entry["source"], root / entry["destination"]
            copy = backup / entry["source"]
            copy.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            if source.is_dir():
                shutil.copytree(source, copy)
            else:
                shutil.copy2(source, copy)
            if fingerprint(copy) != entry["files"]:
                raise ValueError(f"backup verification failed: {source}")
        for entry in entries:
            source, destination = root / entry["source"], root / entry["destination"]
            destination.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            source.rename(destination)
            moved.append((source, destination))
            if fingerprint(destination) != entry["files"]:
                raise ValueError(f"destination verification failed: {destination}")
        result = {"format": 1, "entries": entries}
        receipt.parent.mkdir(parents=True, exist_ok=True)
        temporary = receipt.with_suffix(receipt.suffix + ".pending")
        temporary.write_text(json.dumps(result, indent=2) + "\n")
        temporary.replace(receipt)
        return result
    except BaseException:
        for source, destination in reversed(moved):
            if destination.exists() and not source.exists():
                destination.rename(source)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plan", type=Path)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--backup", type=Path)
    parser.add_argument("--receipt", type=Path)
    parser.add_argument("--service-config", type=Path)
    args = parser.parse_args()
    mappings = json.loads(args.plan.read_text())
    if not args.apply:
        for entry in mappings:
            print(f"{entry['source']} -> {entry['destination']}")
        return
    if args.backup is None or args.receipt is None or args.service_config is None:
        parser.error("--apply requires --backup, --receipt and --service-config")
    try:
        assert_stopped(json.loads(args.service_config.read_text()))
        result = relocate(args.root, mappings, args.backup, args.receipt)
    except (OSError, ValueError) as error:
        parser.exit(1, f"relocate: {error}\n")
    print(f"relocate: {len(result['entries'])} locations verified; file contents were not printed")


if __name__ == "__main__":
    main()
