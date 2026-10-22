#!/usr/bin/env python3
"""Snapshot local evidence without deleting sources or replacing older backups."""

import argparse
import ctypes
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import stat
import sys
import tempfile


def checked_path(value, *, directory=False):
    path = Path(os.path.abspath(value))
    for part in [*reversed(path.parents), path]:
        if part.is_symlink():
            raise ValueError(f"symlink path component is not allowed: {part}")
    if directory and not path.is_dir():
        raise ValueError(f"expected an existing ordinary directory: {path}")
    return path


def stamp(metadata):
    return (metadata.st_dev, metadata.st_ino, metadata.st_mode, metadata.st_size,
            metadata.st_mtime_ns, metadata.st_ctime_ns)


def inventory(root):
    entries, identities = [], {}

    def unchanged(before, after, path):
        if stamp(before) != stamp(after):
            raise ValueError(f"source changed while reading: {path}")

    def visit(descriptor, relative):
        before = os.fstat(descriptor)
        entries.append({"path": relative, "kind": "directory", "mode": stat.S_IMODE(before.st_mode)})
        identities[relative] = stamp(before)
        for name in sorted(os.listdir(descriptor)):
            path = name if relative == "." else f"{relative}/{name}"
            metadata = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
            record = {"path": path, "mode": stat.S_IMODE(metadata.st_mode)}
            if stat.S_ISDIR(metadata.st_mode):
                child = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=descriptor)
                try:
                    unchanged(metadata, os.fstat(child), path)
                    visit(child, path)
                finally:
                    os.close(child)
            elif stat.S_ISREG(metadata.st_mode):
                child = os.open(name, os.O_RDONLY | os.O_NOFOLLOW, dir_fd=descriptor)
                with os.fdopen(child, "rb") as source:
                    unchanged(metadata, os.fstat(source.fileno()), path)
                    digest = hashlib.file_digest(source, "sha256").hexdigest()
                    unchanged(metadata, os.fstat(source.fileno()), path)
                entries.append({**record, "kind": "file", "bytes": metadata.st_size, "sha256": digest})
                identities[path] = stamp(metadata)
            elif stat.S_ISLNK(metadata.st_mode):
                target = os.readlink(name, dir_fd=descriptor)
                unchanged(metadata, os.stat(name, dir_fd=descriptor, follow_symlinks=False), path)
                entries.append({**record, "kind": "symlink", "target": target})
                identities[path] = stamp(metadata)
            else:
                raise ValueError(f"unsupported special file: {path}")
        unchanged(before, os.fstat(descriptor), relative)

    descriptor = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        visit(descriptor, ".")
    finally:
        os.close(descriptor)
    return entries, identities


def clone_file(source, destination):
    if sys.platform != "darwin":
        raise ValueError("APFS clone mode requires macOS; no full-copy fallback is performed")
    library = ctypes.CDLL(None, use_errno=True)
    function = library.clonefile
    function.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
    # CLONE_NOFOLLOW, CLONE_NOOWNERCOPY and CLONE_NOFOLLOW_ANY.
    if function(os.fsencode(source), os.fsencode(destination), 0x0000000B):
        number = ctypes.get_errno()
        raise OSError(number, os.strerror(number), str(source))
    shutil.copystat(source, destination, follow_symlinks=False)
    return destination


def copy_evidence(source, destination, mode):
    function = clone_file if mode == "clone" else shutil.copy2
    shutil.copytree(source, destination, symlinks=True, copy_function=function)


def exclusive_rename(source, destination):
    library = ctypes.CDLL(None, use_errno=True)
    if sys.platform == "darwin":
        function = library.renamex_np
        function.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
        result = function(os.fsencode(source), os.fsencode(destination), 0x00000004)
    elif sys.platform.startswith("linux") and hasattr(library, "renameat2"):
        function = library.renameat2
        function.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
        result = function(-100, os.fsencode(source), -100, os.fsencode(destination), 1)
    else:
        raise ValueError("this platform has no supported atomic exclusive directory rename")
    if result:
        number = ctypes.get_errno()
        raise OSError(number, os.strerror(number), str(destination))


def write_json(path, value):
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, "w") as output:
        json.dump(value, output, ensure_ascii=True, indent=2)
        output.write("\n")
        output.flush()
        os.fsync(output.fileno())


def verify(destination):
    destination = checked_path(destination, directory=True)
    if stat.S_IMODE(destination.stat().st_mode) != 0o700:
        raise ValueError("snapshot directory permissions must be 0700")
    if (destination / "failure.json").exists():
        raise ValueError("failed partial evidence snapshot is not a completed backup")
    paths = [checked_path(destination / name) for name in ["manifest.json", "receipt.json"]]
    if any(not path.is_file() or stat.S_IMODE(path.stat().st_mode) != 0o600 for path in paths):
        raise ValueError("snapshot control files must be ordinary files with 0600 permissions")
    manifest = json.loads(paths[0].read_text())
    receipt = json.loads(paths[1].read_text())
    if manifest.get("format") != 1 or receipt.get("format") != 1 or receipt.get("status") != "verified":
        raise ValueError("unsupported or incomplete evidence snapshot")
    digest = hashlib.sha256(paths[0].read_bytes()).hexdigest()
    if receipt.get("manifest_sha256") != digest:
        raise ValueError("snapshot manifest SHA-256 differs from its receipt")
    entries = manifest["entries"]
    for row in entries:
        path = PurePosixPath(row["path"])
        if path.is_absolute() or ".." in path.parts or not row["path"]:
            raise ValueError("unsafe relative path in snapshot manifest")
    actual, _ = inventory(checked_path(destination / "data", directory=True))
    if actual != entries:
        raise ValueError("snapshot data differs from its file, mode or symlink inventory")
    return {"status": "verified", "snapshot": str(destination), "manifest_sha256": digest,
            "entries": len(entries), "files": sum(row["kind"] == "file" for row in entries),
            "symlinks": sum(row["kind"] == "symlink" for row in entries)}


def snapshot(source, destination, *, apply=False, copy_mode="clone"):
    source = checked_path(source, directory=True)
    destination = checked_path(destination)
    checked_path(destination.parent, directory=True)
    if destination.is_relative_to(source):
        raise ValueError("snapshot destination must be outside its source")
    if destination.exists():
        raise ValueError("snapshot destination already exists; older backups are never replaced")
    entries, identities = inventory(source)
    result = {"status": "planned", "source": str(source), "destination": str(destination),
              "copy_mode": copy_mode, "entries": len(entries),
              "files": sum(row["kind"] == "file" for row in entries),
              "bytes": sum(row.get("bytes", 0) for row in entries),
              "symlinks": sum(row["kind"] == "symlink" for row in entries),
              "limit": "A second local APFS copy does not protect against loss of its shared physical disk."}
    if not apply:
        return result
    if copy_mode not in {"clone", "copy"}:
        raise ValueError("unsupported evidence copy mode")
    if copy_mode == "clone" and sys.platform != "darwin":
        raise ValueError("APFS clone mode requires macOS; no full-copy fallback is performed")
    partial = Path(tempfile.mkdtemp(prefix=f".{destination.name}.partial-", dir=destination.parent))
    try:
        copy_evidence(source, partial / "data", copy_mode)
        copied, _ = inventory(partial / "data")
        if copied != entries:
            raise ValueError("copied evidence differs from the source inventory")
        current, current_identities = inventory(source)
        if current != entries or current_identities != identities:
            raise ValueError("source changed during evidence backup; stop writers and retry with a new destination")
        manifest = {"format": 1, "created_utc": datetime.now(timezone.utc).isoformat(),
                    "source": str(source), "copy_mode": copy_mode, "entries": entries}
        write_json(partial / "manifest.json", manifest)
        digest = hashlib.sha256((partial / "manifest.json").read_bytes()).hexdigest()
        write_json(partial / "receipt.json", {"format": 1, "status": "verified", "manifest_sha256": digest})
        verification = verify(partial)
        exclusive_rename(partial, destination)
        return {**result, **verification, "snapshot": str(destination)}
    except Exception as error:
        if partial.exists():
            write_json(partial / "failure.json", {"status": "failed", "error_type": type(error).__name__,
                                                  "message": str(error)})
        raise ValueError(f"evidence backup failed; private partial preserved at {partial}: {error}") from error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    create = commands.add_parser("snapshot", help="plan a snapshot, or create it with --apply")
    create.add_argument("--source", type=Path, required=True)
    create.add_argument("--destination", type=Path, required=True)
    create.add_argument("--apply", action="store_true")
    create.add_argument("--copy-mode", choices=["clone", "copy"], default="clone",
                        help="clone requires macOS; copy is an explicitly selected portable full copy")
    check = commands.add_parser("verify", help="read and independently verify an existing snapshot")
    check.add_argument("destination", type=Path)
    arguments = parser.parse_args()
    try:
        result = (snapshot(arguments.source, arguments.destination, apply=arguments.apply,
                           copy_mode=arguments.copy_mode) if arguments.command == "snapshot"
                  else verify(arguments.destination))
        print(json.dumps(result, indent=2))
    except (ValueError, OSError, KeyError, TypeError) as error:
        print(f"evidence backup: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
