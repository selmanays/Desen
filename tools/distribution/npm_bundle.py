#!/usr/bin/env python3
"""Copy explicitly selected verified native releases into the optional npm adapter."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tarfile

from release import TARGETS, regular, version


def bundle(releases, package, targets):
    manifest = json.loads(regular(package / "package.json"))
    release = manifest["version"]
    version(release)
    directory = releases / "releases" / release
    artifacts = json.loads(regular(directory / "manifest.json"))
    engine = artifacts.get("engine", "")
    if artifacts.get("format") != 1 or artifacts.get("version") != release or version(engine) != engine:
        raise ValueError("npm and standalone release metadata differ")
    prepared = []
    for target in targets:
        if target not in TARGETS:
            raise ValueError("unsupported native release target")
        artifact = artifacts["artifacts"].get(target)
        name = f"desen-{release}-{target}.tar.gz"
        if not artifact or artifact.get("file") != name:
            raise ValueError(f"release has no verified native artifact for {target}")
        archive = directory / name
        if hashlib.sha256(regular(archive)).hexdigest() != artifact.get("sha256"):
            raise ValueError("standalone archive checksum differs")
        files = {}
        with tarfile.open(archive, "r:gz") as tar:
            for item in tar:
                if not item.isfile() or item.name in files or not re.fullmatch(r"bin/desen|release\.(json|txt)|web/(index\.html|desen_shell_web\.wasm|THIRD-PARTY-NOTICES\.txt|[A-Za-z0-9_-]+\.js)", item.name):
                    raise ValueError("unsafe native release archive")
                files[item.name] = tar.extractfile(item).read()
        metadata = json.loads(files["release.json"])
        if any(metadata.get(key) != value for key, value in {"format": 1, "version": release, "engine": engine, "target": target}.items()):
            raise ValueError("native archive release metadata differs")
        for name, digest in metadata["files"].items():
            if name not in files or hashlib.sha256(files[name]).hexdigest() != digest:
                raise ValueError("native archive file checksum differs")
        prepared.append((target, files))
    destination = package / "dist" / "native"
    if destination.exists():
        shutil.rmtree(destination)
    for target, files in prepared:
        for name, data in files.items():
            path = destination / target / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(0o755 if name == "bin/desen" else 0o644)
    print(f"desen {release}: npm adapter bundles {', '.join(targets)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--releases", type=Path, required=True)
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--target", action="append", required=True)
    args = parser.parse_args()
    try:
        bundle(args.releases, args.package, args.target)
    except (ValueError, OSError, KeyError, tarfile.TarError) as error:
        parser.exit(1, f"desen npm bundle: {error}\n")
