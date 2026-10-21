#!/usr/bin/env python3
"""Pin an application's SDK delivery without introducing a parent-repo path."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

from bootstrap_sdk import install_sources, link_sdk, safe_relative
from export_app import source_files


def pin(app, archive, lock_path=None):
    app, archive = Path(app).resolve(), Path(archive).resolve()
    lock = json.loads(Path(lock_path or str(archive) + ".lock.json").read_text())
    relative = safe_relative(lock["dependency_bundle"])
    if relative.parts[:2] != (".desen", "dependencies") or not (app / relative).resolve().is_relative_to(app):
        raise ValueError("SDK installation must stay inside the application")
    if archive.stat().st_size != lock["archive"]["bytes"] or hashlib.sha256(archive.read_bytes()).hexdigest() != lock["archive"]["sha256"]:
        raise ValueError("SDK archive differs from the locked SHA-256 or byte count")
    old_path = app / "desen-source.lock.json"
    previous = json.loads(old_path.read_text()) if old_path.exists() else None
    updates = {}
    if previous:
        excluded = tuple(app / name for name in ["storage", ".local", ".private", "artifacts"])
        for path in source_files(app, excluded):
            if path.name == "Cargo.toml" and path.relative_to(app).parts[0] != "desen.package":
                content = path.read_text().replace(previous["dependency_bundle"], lock["dependency_bundle"])
                updates[path] = content.encode()
    bootstrap = Path(__file__).with_name("bootstrap_sdk.py")
    updates[app / "scripts/bootstrap-sdk.py"] = bootstrap.read_bytes()
    updates[old_path] = (json.dumps(lock, indent=2) + "\n").encode()
    receipt = {"format": 2, "kind": "installed-sdk", "lock": "desen-source.lock.json",
               "dependency_bundle": lock["dependency_bundle"], "source_sha256": lock["source_sha256"],
               "installed_sha256": lock["installed_sha256"], "archive": lock["archive"],
               "provenance": lock["dependency_bundle"] + "/desen-sdk.json"}
    updates[app / "desen-source.json"] = (json.dumps(receipt, indent=2) + "\n").encode()
    for path in updates:
        parents = path.relative_to(app).parents
        if (path.is_symlink() or any((app / parent).is_symlink() for parent in parents)
                or not path.resolve().is_relative_to(app) or (path.exists() and not path.is_file())):
            raise ValueError(f"SDK pin control files must be application-local regular files: {path}")
    installed = install_sources(app, lock, archive)
    staging = Path(tempfile.mkdtemp(prefix=".pin-", dir=app / ".desen"))
    prepared, changed, created = [], [], []
    try:
        for index, (path, content) in enumerate(updates.items()):
            pending = staging / "new" / str(index) / path.name
            backup = staging / "old" / str(index) / path.name
            pending.parent.mkdir(parents=True)
            mode = path.stat().st_mode & 0o777 if path.exists() else 0o644
            if path.exists():
                backup.parent.mkdir(parents=True)
                shutil.copy2(path, backup)
            else:
                backup = None
                if path.name == "bootstrap-sdk.py":
                    mode = bootstrap.stat().st_mode & 0o777
            pending.write_bytes(content)
            pending.chmod(mode)
            prepared.append((path, pending, backup))
        for path, pending, backup in prepared:
            if not path.parent.exists():
                path.parent.mkdir()
                created.append(path.parent)
            pending.replace(path)
            changed.append((path, backup))
        link_sdk(app, installed)
    except BaseException as error:
        failures = []
        for path, backup in reversed(changed):
            try:
                if backup is None:
                    path.unlink(missing_ok=True)
                else:
                    backup.replace(path)
            except OSError as failure:
                failures.append(failure)
        for directory in reversed(created):
            try:
                directory.rmdir()
            except OSError as failure:
                failures.append(failure)
        if failures:
            raise RuntimeError(f"SDK pin rollback incomplete; recovery files are preserved at {staging}") from error
        shutil.rmtree(staging, ignore_errors=True)
        raise
    shutil.rmtree(staging, ignore_errors=True)
    return installed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application", type=Path)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--lock", type=Path)
    args = parser.parse_args()
    print(pin(args.application, args.archive, args.lock))


if __name__ == "__main__":
    main()
