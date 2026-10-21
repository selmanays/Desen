#!/usr/bin/env python3
"""Verify staged version histories and activate them only with services stopped."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import stat
from urllib.parse import urlsplit

from relocate import fingerprint


def digest(value):
    return hashlib.sha256(value).hexdigest()


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".pending")
    with temporary.open("w") as output:
        json.dump(value, output, indent=2)
        output.write("\n")
        output.flush()
        os.fsync(output.fileno())
    temporary.replace(path)


def files(path):
    return {entry["path"]: entry["sha256"] for entry in fingerprint(path)}


def archive_files(content):
    if not content.startswith(b"DSNPKG1\n"):
        raise ValueError("invalid staged publication archive")
    offset = 8
    result = {}
    while offset < len(content):
        end = content.index(0, offset)
        name = content[offset:end].decode()
        size = int.from_bytes(content[end + 1:end + 9], "big")
        offset = end + 9
        result[name] = content[offset:offset + size]
        offset += size
    if offset != len(content):
        raise ValueError("truncated staged publication archive")
    return result


def audit(store, mapping):
    root = Path(store["output"])
    index = json.loads((root / "history/index.json").read_text())
    if index["head"] != store.get("staged_head", store["head"]):
        raise ValueError("staged head changed")
    pending = index["head"]
    count = 0
    cache = {}
    checked_text = set()
    versions = set()
    while pending:
        revision = json.loads((root / "history/revisions" / (pending + ".json")).read_text())
        if revision["id"] != pending or revision["prefix"] != index["prefix"]:
            raise ValueError("staged revision identity differs")
        snapshot = {}
        for name, reference in revision["files"].items():
            if reference not in cache:
                content = (root / "history/objects" / reference).read_bytes()
                if digest(content) != reference:
                    raise ValueError("staged object failed SHA-256")
                cache[reference] = content
            snapshot[name] = cache[reference]
        if store["kind"] == "registry":
            metadata = json.loads(snapshot["publication.json"])
            if metadata["identity"] != store["identity"] or metadata["hash"] != digest(snapshot["archive.dsnpkg"]):
                raise ValueError("staged publication metadata differs")
            if not metadata["version"].startswith("0.") or revision["label"] != metadata["version"]:
                raise ValueError("staged publication still has a stable label")
            snapshot = archive_files(snapshot["archive.dsnpkg"])
        for name, content in snapshot.items():
            if not name.endswith((".dsn", ".md", ".json")):
                continue
            key = (name, digest(content))
            if key in checked_text:
                continue
            checked_text.add(key)
            text = content.decode()
            if name.rsplit("/", 1)[-1] == "package.dsn":
                identity = re.search(r"^package (\S+)", text, re.M)
                version = re.search(r'^  version: "([^\"]+)"', text, re.M)
                if identity and identity[1] in mapping:
                    if not version or not version[1].startswith("0."):
                        raise ValueError("owned historical manifest still has a stable version")
                    versions.add(version[1])
            for identity, version in re.findall(r"\b(desen/[A-Za-z0-9_-]+)@(\d+\.\d+\.\d+)", text):
                if identity in mapping and not version.startswith("0."):
                    raise ValueError("owned historical qualified pin still has a stable version")
            if "desen@beta" in text:
                raise ValueError("historical npm command still selects beta")
            for match in re.finditer(r"1\.0\.0-beta\.\d+", text):
                preceding = text[:match.start()]
                unrelated = preceding.endswith("@") and not preceding.endswith("desen@") and not any(preceding.endswith(identity + "@") for identity in mapping)
                if not unrelated:
                    raise ValueError("historical Desen release identifier still selects major 1")
        pending = revision["parent"]
        count += 1
    return {"revisions": count, "historical_owned_versions": sorted(versions), "checked_text_objects": len(checked_text), "all_historical_owned_versions_zero": True}


def prepare(plan_path, ready_path):
    plan = json.loads(plan_path.read_text())
    summaries = []
    for position, store in enumerate(plan["stores"]):
        live, original, output = (Path(store[key]) for key in ["live", "original", "output"])
        if files(live) != store["file_sha256"] or files(original) != store["file_sha256"]:
            raise ValueError("live or recovery originals changed; activation refused")
        os.chmod(output, stat.S_IMODE(original.stat().st_mode))
        audit_result = audit(store, plan["mappings"])
        inventory = fingerprint(output)
        store["staged_files"] = {entry["path"]: entry["sha256"] for entry in inventory}
        store["retired"] = str(original.parent.parent / "retired-live" / original.name)
        summaries.append({"ordinal": position, "kind": store["kind"], "identity": store["identity"], "original_head": store["head"], "head": store.get("staged_head", store["head"]), "migration_checkpoint": store["kind"] == "project", "files": len(inventory), "bytes": sum(entry["bytes"] for entry in inventory), "inventory_sha256": digest(json.dumps(inventory, sort_keys=True).encode()), **audit_result})
    activation_plan = plan_path.with_name("activation-plan.json")
    write_json(activation_plan, plan)
    result = {"status": "staged-ready-for-stopped-service-activation", "activation_plan_sha256": digest(activation_plan.read_bytes()), "originals_and_backups_verified": True, "stores": summaries}
    write_json(ready_path, result)
    return result


def assert_stopped(config):
    ports = {int(config["port"])}
    for route in config.get("routes", []):
        if port := urlsplit(route["upstream"]).port:
            ports.add(port)
    for command in config.get("processes", []):
        if "--port" in command:
            ports.add(int(command[command.index("--port") + 1]))
    for port in sorted(ports):
        with socket.socket() as connection:
            connection.settimeout(0.2)
            if connection.connect_ex(("127.0.0.1", port)) == 0:
                raise ValueError(f"stop the configured listener on port {port} before activation")


def activate(plan, receipt, stopped):
    stopped()
    for store in plan["stores"]:
        if files(Path(store["live"])) != store["file_sha256"] or files(Path(store["original"])) != store["file_sha256"] or files(Path(store["output"])) != store["staged_files"] or Path(store["retired"]).exists():
            raise ValueError("activation preflight differs from the verified source or staged inventory")
    moved = []
    journal = receipt.with_suffix(".journal.json")
    try:
        for store in plan["stores"]:
            stopped()
            live, staged, retired = (Path(store[key]) for key in ["live", "output", "retired"])
            retired.parent.mkdir(parents=True, exist_ok=True)
            moved.append(store)
            write_json(journal, {"status": "activating", "completed": len(moved) - 1, "planned_stores": len(plan["stores"])})
            live.rename(retired)
            staged.rename(live)
            if files(live) != store["staged_files"]:
                raise ValueError("activated source differs from its staged inventory")
        result = {"status": "activated", "stores": len(moved), "original_live_trees_retained": True, "all_new_files_verified": True}
        write_json(receipt, result)
        write_json(journal, result)
        return result
    except BaseException:
        for store in reversed(moved):
            live, staged, retired = (Path(store[key]) for key in ["live", "output", "retired"])
            if retired.exists():
                if live.exists() and not staged.exists():
                    live.rename(staged)
                if not live.exists():
                    retired.rename(live)
        write_json(journal, {"status": "rolled-back", "original_live_trees_restored": True})
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plan", type=Path)
    parser.add_argument("--prepare", type=Path, metavar="READY_JSON")
    parser.add_argument("--activate", action="store_true")
    parser.add_argument("--ready", type=Path)
    parser.add_argument("--receipt", type=Path)
    parser.add_argument("--service-config", type=Path)
    args = parser.parse_args()
    if args.prepare:
        result = prepare(args.plan, args.prepare)
    elif args.activate and args.receipt and args.service_config and args.ready:
        if digest(args.plan.read_bytes()) != json.loads(args.ready.read_text())["activation_plan_sha256"]:
            parser.error("activation plan differs from the ready receipt")
        config = json.loads(args.service_config.read_text())
        result = activate(json.loads(args.plan.read_text()), args.receipt, lambda: assert_stopped(config))
    else:
        parser.error("choose --prepare READY_JSON or --activate --ready --receipt --service-config")
    print(json.dumps(result))


if __name__ == "__main__":
    main()
