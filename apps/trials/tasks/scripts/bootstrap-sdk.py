#!/usr/bin/env python3
"""Install the application's locked Desen SDK from an existing offline archive."""

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import tarfile
import tempfile


def safe_relative(value):
    path = PurePosixPath(value)
    if path.is_absolute() or ".." in path.parts or not path.parts or "\\" in value:
        raise ValueError(f"unsafe SDK path: {value}")
    return path


def verify(directory, records):
    expected = {record["path"]: record for record in records}
    actual = {path.relative_to(directory).as_posix(): path for path in directory.rglob("*") if path.is_file()}
    if actual.keys() != expected.keys() or any(path.is_symlink() for path in directory.rglob("*")):
        raise ValueError("installed SDK file inventory differs from the lock")
    for name, path in actual.items():
        record = expected[name]
        if path.stat().st_size != record["bytes"] or hashlib.sha256(path.read_bytes()).hexdigest() != record["sha256"]:
            raise ValueError(f"installed SDK differs from the lock: {name}")


def link_sdk(app, destination):
    alias = app / ".desen/sdk"
    if alias.is_symlink():
        if alias.resolve() == destination:
            return
    elif alias.exists():
        raise ValueError(".desen/sdk must be the installer-managed source alias")
    with tempfile.TemporaryDirectory(prefix=".alias-", dir=alias.parent, ignore_cleanup_errors=True) as temporary:
        staged = Path(temporary) / "sdk"
        staged.symlink_to(destination.relative_to(alias.parent), target_is_directory=True)
        staged.replace(alias)


def verify_alias(app, destination):
    alias = app / ".desen/sdk"
    if not alias.is_symlink() or alias.resolve() != destination:
        raise ValueError(".desen/sdk alias does not match the locked SDK; run bootstrap-sdk.py without --verify")


def install_sources(app, lock, archive=None, verify_only=False):
    """Prepare verified immutable sources without changing application pointers."""
    app = Path(app).resolve()
    relative = safe_relative(lock["dependency_bundle"])
    if relative.parts[:2] != (".desen", "dependencies"):
        raise ValueError("SDK installation must stay inside .desen/dependencies/")
    destination = app / relative
    if not destination.resolve().is_relative_to(app):
        raise ValueError("SDK installation cannot escape the application")
    for record in lock["files"]:
        safe_relative(record["path"])
    if destination.exists():
        verify(destination, lock["files"])
        return destination
    if verify_only:
        raise ValueError("the locked SDK is not installed; run bootstrap-sdk.py with DESEN_SDK_ARCHIVE")
    selected = archive or os.environ.get("DESEN_SDK_ARCHIVE")
    if not selected:
        raise ValueError("set DESEN_SDK_ARCHIVE to the offline archive " + lock["archive"]["file"])
    package = Path(selected).expanduser().resolve()
    if package.stat().st_size != lock["archive"]["bytes"] or hashlib.sha256(package.read_bytes()).hexdigest() != lock["archive"]["sha256"]:
        raise ValueError("SDK archive differs from the locked SHA-256 or byte count")
    destination.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=".install-", dir=destination.parent))
    try:
        with tarfile.open(package, "r:gz") as source:
            seen = set()
            for member in source:
                relative = safe_relative(member.name)
                if relative.parts[0] != "sdk" or len(relative.parts) < 2:
                    raise ValueError("SDK archive members must be below sdk/")
                relative = PurePosixPath(*relative.parts[1:])
                if not member.isfile() or relative.as_posix() in seen:
                    raise ValueError("SDK archive must contain unique regular files only")
                seen.add(relative.as_posix())
                target = staging / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                with source.extractfile(member) as stream, target.open("wb") as output:
                    shutil.copyfileobj(stream, output)
                target.chmod((member.mode & 0o555) | 0o444)
        verify(staging, lock["files"])
        staging.rename(destination)
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise
    return destination


def install(app, archive=None, verify_only=False):
    app = Path(app).resolve()
    lock = json.loads((app / "desen-source.lock.json").read_text())
    destination = install_sources(app, lock, archive, verify_only)
    if verify_only:
        verify_alias(app, destination)
    else:
        link_sdk(app, destination)
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--verify", action="store_true", help="verify the existing installation without installing")
    args = parser.parse_args()
    try:
        installed = install(Path(__file__).resolve().parents[1], args.archive, args.verify)
    except (OSError, ValueError, KeyError, tarfile.TarError) as error:
        parser.exit(1, f"bootstrap-sdk: {error}\n")
    print(f"SDK verified: {installed}")


if __name__ == "__main__":
    main()
