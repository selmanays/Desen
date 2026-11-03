#!/usr/bin/env python3
"""Package built native and browser runtimes without deploying them."""

import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile


TARGETS = {
    "aarch64-apple-darwin", "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
}
RELEASE = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?")


def version(value):
    match = RELEASE.fullmatch(value)
    if not match or (match[4] and any(part.isdigit() and len(part) > 1 and part[0] == "0" for part in match[4].split("."))):
        raise ValueError("release version must be a canonical semantic version")
    return ".".join(match.group(1, 2, 3))


def regular(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"release input must be a regular file: {path}")
    return path.read_bytes()


def build(binary, web, output, release, target):
    product = version(release)
    if product.split(".")[0] != "0":
        raise ValueError("Desen development releases must use version 0.x.y; stable requires explicit founder authorization")
    if target not in TARGETS:
        raise ValueError("unsupported release target")
    binary_bytes = regular(binary)
    actual = subprocess.check_output([str(binary.resolve()), "--version"], text=True).strip()
    if actual != f"desen {product}":
        raise ValueError("release base version must equal the native product version")
    compatibility = subprocess.check_output([str(binary.resolve()), "--engine-version"], text=True).strip()
    if not compatibility.startswith("desen-engine "):
        raise ValueError("native engine compatibility version is missing")
    engine = compatibility.removeprefix("desen-engine ")
    if version(engine) != engine:
        raise ValueError("native engine compatibility version must be canonical")
    notices = regular(Path(__file__).resolve().parents[2] / "crates/desen-core/fonts/THIRD-PARTY-NOTICES.txt")
    payload = {"bin/desen": binary_bytes, "web/THIRD-PARTY-NOTICES.txt": notices}
    for path in sorted(web.iterdir()):
        if path.name in {"index.html", "desen_shell_web.wasm", "THIRD-PARTY-NOTICES.txt"} or re.fullmatch(r"[A-Za-z0-9_-]+\.js", path.name):
            data = regular(path)
            if path.name == "THIRD-PARTY-NOTICES.txt" and data != notices:
                raise ValueError("browser font notices differ from the native source")
            payload[f"web/{path.name}"] = data
        else:
            raise ValueError(f"unexpected web release file {path.name}")
    for name in ["index.html", "desen.js", "engine.js", "worker-engine.js", "worker.js", "desen_shell_web.wasm"]:
        if f"web/{name}" not in payload:
            raise ValueError(f"missing web runtime file {name}")
    if not payload["web/desen_shell_web.wasm"].startswith(b"\0asm\x01\0\0\0"):
        raise ValueError("web runtime is not WebAssembly")
    metadata = {"format": 1, "version": release, "engine": engine, "target": target}
    metadata["files"] = {name: hashlib.sha256(data).hexdigest() for name, data in sorted(payload.items())}
    payload["release.json"] = (json.dumps(metadata, sort_keys=True, indent=2) + "\n").encode()
    payload["release.txt"] = f"desen-release 1\nversion {release}\nengine {engine}\ntarget {target}\n".encode()
    archive = io.BytesIO()
    with gzip.GzipFile(fileobj=archive, mode="wb", filename="", mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for name, data in sorted(payload.items()):
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                entry.mode = 0o755 if name == "bin/desen" else 0o644
                tar.addfile(entry, io.BytesIO(data))
    directory = output / "releases" / release
    directory.mkdir(parents=True, exist_ok=True)
    filename = f"desen-{release}-{target}.tar.gz"
    data = archive.getvalue()
    digest = hashlib.sha256(data).hexdigest()
    manifest_path = directory / "manifest.json"
    manifest = {"format": 1, "version": release, "engine": engine, "artifacts": {}}
    if manifest_path.exists():
        manifest = json.loads(regular(manifest_path))
        if any(manifest.get(key) != metadata[key] for key in ["format", "version", "engine"]):
            raise ValueError("existing release manifest differs")
        for old_target, artifact in manifest["artifacts"].items():
            old_name = f"desen-{release}-{old_target}.tar.gz"
            if old_target not in TARGETS or artifact.get("file") != old_name or artifact.get("sha256") != hashlib.sha256(regular(directory / old_name)).hexdigest():
                raise ValueError("existing release artifact differs")
    archive_path = directory / filename
    if archive_path.exists() and regular(archive_path) != data:
        raise ValueError("release artifacts are immutable; choose a new release version")
    archive_path.write_bytes(data)
    manifest["artifacts"][target] = {"file": filename, "sha256": digest, "bytes": len(data)}
    manifest_path.write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n")
    checksums = sorted((artifact["file"], artifact["sha256"]) for artifact in manifest["artifacts"].values())
    (directory / "SHA256SUMS").write_text("".join(f"{digest}  {name}\n" for name, digest in checksums))
    installer = Path(__file__).with_name("install.sh")
    (output / "install.sh").write_bytes(regular(installer))
    (output / "install.sh").chmod(0o755)
    return archive_path


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["binary", "web", "output"]:
        parser.add_argument(f"--{name}", type=Path, required=True)
    for name in ["version", "target"]:
        parser.add_argument(f"--{name}", required=True)
    args = parser.parse_args()
    try:
        print(build(args.binary, args.web, args.output, args.version, args.target))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"desen release: {error}\n")
