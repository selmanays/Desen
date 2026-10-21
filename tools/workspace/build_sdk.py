#!/usr/bin/env python3
"""Create a deterministic offline source SDK from reusable workspace owners."""

import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tomllib

from export_app import DERIVED_OUTPUTS, digest_files, dump_toml, local_dependencies, remap_links, source_files, source_path, within_roots


def lock_subset(content, names):
    parsed = tomllib.loads(content)
    packages = parsed["package"]
    selected = {index for index, package in enumerate(packages) if package["name"] in names and "source" not in package}
    pending = list(selected)
    while pending:
        package = packages[pending.pop()]
        for dependency in package.get("dependencies", []):
            identity = dependency.split(" ")
            matches = [index for index, candidate in enumerate(packages)
                       if candidate["name"] == identity[0] and (len(identity) < 2 or candidate["version"] == identity[1])]
            if len(matches) != 1:
                raise ValueError(f"ambiguous locked dependency: {dependency}")
            if matches[0] not in selected:
                selected.add(matches[0])
                pending.append(matches[0])
    blocks = content.split("[[package]]")
    return blocks[0] + "".join("[[package]]" + block for index, block in enumerate(blocks[1:]) if index in selected)


def build(root, recipe, output):
    root, output = Path(root).resolve(), Path(output).resolve()
    recipe = json.loads(Path(recipe).read_text())
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    workspace = manifest["workspace"]
    excluded = tuple(root / relative for relative in [".git", ".private", ".local", ".desen", ".work", "target", "storage", "artifacts",
                                                     "services/registry/storage", "services/registry/.private",
                                                     "tools/distribution/storage", "tools/distribution/.private"])
    dependencies = set()
    pending = [source_path(root / relative, excluded) for relative in recipe["cargo"]]
    while pending:
        directory = pending.pop()
        if directory in dependencies:
            continue
        if not within_roots(directory, (root,)) or within_roots(directory, (root / "apps",)):
            raise ValueError(f"SDK dependencies must be reusable source owners: {directory}")
        dependencies.add(directory)
        pending.extend(local_dependencies(directory / "Cargo.toml", root, workspace, excluded))
    original = {}
    modes = {}
    for directory in [*sorted(dependencies), root / "docs"]:
        for path in source_files(directory, excluded):
            relative = path.relative_to(root).as_posix()
            if relative not in DERIVED_OUTPUTS:
                original[relative] = path.read_bytes()
                modes[relative] = path.stat().st_mode & 0o777
    for relative in ["Cargo.toml", "Cargo.lock", "AGENTS.md", *recipe.get("files", [])]:
        path = source_path(root / relative, excluded)
        if not within_roots(path, (root,)) or within_roots(path, (root / "apps",)):
            raise ValueError(f"SDK file must be reusable source: {relative}")
        original[relative] = path.read_bytes()
        modes[relative] = path.stat().st_mode & 0o777
    source_hash = digest_files(original)
    files = dict(original)
    bundled = {key: value for key, value in manifest.items() if key in {"workspace", "profile"}}
    bundled["workspace"] = dict(workspace)
    bundled["workspace"]["members"] = sorted(directory.relative_to(root).as_posix() for directory in dependencies)
    bundled["workspace"].pop("default-members", None)
    bundled["workspace"].pop("exclude", None)
    files["Cargo.toml"] = dump_toml(bundled).encode()
    names = {tomllib.loads((directory / "Cargo.toml").read_text())["package"]["name"] for directory in dependencies}
    files["Cargo.lock"] = lock_subset(original["Cargo.lock"].decode(), names).encode()
    copied = {root / relative: Path("/sdk") / relative for relative in files}
    directories = [(directory, Path("/sdk") / directory.relative_to(root)) for directory in dependencies]
    directories.append((root / "docs", Path("/sdk/docs")))
    excluded_links = []
    for relative, content in list(files.items()):
        if relative.endswith(".md"):
            files[relative] = remap_links(content.decode(), root / relative, Path("/sdk") / relative,
                                          copied, directories, root, excluded_links).encode()
    try:
        revision = subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True, stderr=subprocess.DEVNULL).strip()
    except subprocess.CalledProcessError:
        revision = None
    provenance = {"format": 1, "version": workspace["package"]["version"], "source_sha256": source_hash,
                  "origin_revision": revision,
                  "files": [{"path": path, "sha256": hashlib.sha256(content).hexdigest()} for path, content in sorted(original.items())],
                  "transformations": ["SDK-only Cargo workspace", "reachable SDK Cargo.lock packages", "upstream reference links"],
                  "excluded_links": excluded_links}
    files["desen-sdk.json"] = (json.dumps(provenance, ensure_ascii=False, indent=2) + "\n").encode()
    modes["desen-sdk.json"] = 0o644
    installed_hash = digest_files(files)
    records = [{"path": path, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)} for path, content in sorted(files.items())]
    buffer = io.BytesIO()
    with gzip.GzipFile(fileobj=buffer, mode="wb", filename="", mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
            for path, content in sorted(files.items()):
                info = tarfile.TarInfo("sdk/" + path)
                info.size, info.mode, info.mtime = len(content), (modes[path] & 0o555) | 0o444, 0
                archive.addfile(info, io.BytesIO(content))
    content = buffer.getvalue()
    filename = "desen-source-sdk-" + installed_hash + ".tar.gz"
    output.mkdir(parents=True, exist_ok=True)
    target = output / filename
    if target.exists() and target.read_bytes() != content:
        raise ValueError("content-addressed SDK archive already exists with different bytes")
    target.write_bytes(content)
    lock = {"format": 1, "version": workspace["package"]["version"], "source_sha256": source_hash,
            "installed_sha256": installed_hash, "dependency_bundle": ".desen/dependencies/source-" + source_hash[:16],
            "archive": {"file": filename, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)},
            "files": records}
    (output / (filename + ".lock.json")).write_text(json.dumps(lock, indent=2) + "\n")
    return target, lock


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    args = parser.parse_args()
    archive, lock = build(args.root, args.recipe, args.output)
    print(json.dumps({"archive": str(archive), "source_sha256": lock["source_sha256"], "installed_sha256": lock["installed_sha256"]}))


if __name__ == "__main__":
    main()
