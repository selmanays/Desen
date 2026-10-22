"""Report build output and retired evidence sizes without reading their contents."""

from pathlib import Path
import argparse
import collections
import json
import os
import stat
import time


def inventory(path):
    totals = collections.Counter()
    inodes = {}
    pending = [path]
    while pending:
        current = pending.pop()
        try:
            metadata = current.lstat()
        except FileNotFoundError:
            totals["vanished_entries"] += 1
            continue
        if stat.S_ISLNK(metadata.st_mode):
            totals["symlinks"] += 1
        elif stat.S_ISREG(metadata.st_mode):
            totals["files"] += 1
            totals["logical_bytes"] += metadata.st_size
            totals["path_allocated_bytes"] += metadata.st_blocks * 512
            inodes[(metadata.st_dev, metadata.st_ino)] = (
                metadata.st_size, metadata.st_blocks * 512
            )
        elif stat.S_ISDIR(metadata.st_mode):
            totals["directories"] += 1
            try:
                with os.scandir(current) as entries:
                    pending.extend(Path(entry.path) for entry in entries)
            except FileNotFoundError:
                totals["vanished_entries"] += 1
        else:
            totals["special_entries"] += 1
    return totals, inodes


def sizes(totals, inodes):
    return {
        **totals,
        "unique_inode_logical_bytes": sum(item[0] for item in inodes.values()),
        "unique_inode_allocated_bytes": sum(item[1] for item in inodes.values()),
    }


def report(root, relative):
    path = root / relative
    if not path.exists():
        return {"path": relative, "exists": False}
    if path.is_symlink() or not path.is_dir():
        raise ValueError(f"expected an ordinary directory: {path}")
    totals = collections.Counter()
    inodes = {}
    entries = []
    for child in sorted(path.iterdir()):
        counts, identities = inventory(child)
        totals.update(counts)
        inodes.update(identities)
        entries.append({"path": str(child.relative_to(root)), **sizes(counts, identities)})
    return {"path": relative, "exists": True, **sizes(totals, inodes), "entries": entries}


def build_roots(root):
    yield "target"
    applications = root / "apps"
    if applications.is_symlink() or not applications.is_dir():
        return
    markers = ("Cargo.toml", "desen.package", "tasks.desen", "deployment.json")
    for application in sorted(applications.iterdir()):
        if application.is_symlink() or not application.is_dir():
            continue
        candidates = sorted(application.iterdir()) if application.name == "trials" else [application]
        for owner in candidates:
            if owner.is_symlink() or not owner.is_dir():
                continue
            if any((owner / marker).exists() for marker in markers):
                yield (owner / "target").relative_to(root).as_posix()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    arguments = parser.parse_args()
    root = arguments.root.resolve()
    started = time.time()
    roots = [report(root, relative) for relative in [*build_roots(root), "artifacts/legacy-target"]]
    print(json.dumps({
        "version": 1,
        "workspace": str(root),
        "started_unix": started,
        "finished_unix": time.time(),
        "note": "Read-only size inventory; live builds may change during the scan. Symlinks are not followed. Moving evidence does not reclaim disk space; APFS compression, clones and snapshots can differ from allocated-block estimates.",
        "roots": roots,
    }, indent=2))


if __name__ == "__main__":
    main()
