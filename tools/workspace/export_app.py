#!/usr/bin/env python3
"""Export an application with a pinned, local Desen source dependency bundle."""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tomllib
from urllib.parse import unquote


OMIT = {".git", ".private", ".desen", ".DS_Store", "target", "node_modules", "__pycache__"}
DEPENDENCY_TABLES = {"dependencies", "dev-dependencies", "build-dependencies"}
OBSIDIAN_PERSONAL = {"workspace.json", "workspace-mobile.json", "workspaces.json", "bookmarks.json", "cache", "cache.json"}
DERIVED_OUTPUTS = {"crates/desen-shell-web/web/desen_shell_web.wasm"}


def filesystem_identity(path: Path):
    try:
        metadata = path.stat()
    except (FileNotFoundError, NotADirectoryError):
        return None
    return metadata.st_dev, metadata.st_ino


def root_identities(roots):
    return {identity for root in roots if (identity := filesystem_identity(root)) is not None}


def within_roots(path: Path, roots, identities=None):
    if any(path.is_relative_to(root) for root in roots):
        return True
    identities = root_identities(roots) if identities is None else identities
    if not identities:
        return False
    return any(filesystem_identity(ancestor) in identities for ancestor in (path, *path.parents))


def source_path(path: Path, excluded_roots):
    lexical = Path(os.path.abspath(path))
    if within_roots(lexical, excluded_roots):
        raise ValueError(f"source cannot include runtime storage or private state: {path}")
    resolved = path.resolve()
    if within_roots(resolved, excluded_roots):
        raise ValueError(f"source cannot include runtime storage or private state: {path}")
    return resolved


def source_files(directory: Path, excluded_roots=()):
    identities = root_identities(excluded_roots)
    def omitted(path):
        if within_roots(path, excluded_roots, identities):
            return True
        relative = path.relative_to(directory)
        package_asset = relative.parts[0] == "desen.package"
        if not package_asset and any(part in OMIT for part in relative.parts):
            return True
        personal_state = not package_asset and ".obsidian" in relative.parts and any(
            part in OBSIDIAN_PERSONAL for part in relative.parts[relative.parts.index(".obsidian") + 1:]
        )
        return personal_state

    files = []
    for current, folders, names in os.walk(directory):
        parent = Path(current)
        kept = []
        for name in sorted(folders):
            path = parent / name
            if omitted(path):
                continue
            if path.is_symlink():
                raise ValueError(f"source symlinks are not exported: {path}")
            kept.append(name)
        folders[:] = kept
        for name in sorted(names):
            path = parent / name
            if omitted(path):
                continue
            if path.is_symlink():
                raise ValueError(f"source symlinks are not exported: {path}")
            if path.is_file():
                files.append(path)
    yield from sorted(files)


def digest_files(files: dict[str, bytes]) -> str:
    digest = hashlib.sha256()
    for path, content in sorted(files.items()):
        digest.update(path.encode())
        digest.update(b"\0")
        digest.update(hashlib.sha256(content).digest())
    return digest.hexdigest()


def dependency_tables(manifest):
    for name in DEPENDENCY_TABLES:
        yield manifest.get(name, {})
    for target in manifest.get("target", {}).values():
        for name in DEPENDENCY_TABLES:
            yield target.get(name, {})


def local_dependencies(manifest: Path, root: Path, workspace, excluded_roots=()):
    data = tomllib.loads(manifest.read_text())
    for table in dependency_tables(data):
        for name, value in table.items():
            if not isinstance(value, dict):
                continue
            if value.get("workspace"):
                value = workspace.get("dependencies", {}).get(name, {})
                origin = root
            else:
                origin = manifest.parent
            if isinstance(value, dict) and "path" in value:
                dependency = source_path(origin / value["path"], excluded_roots)
                if not dependency.is_relative_to(root):
                    raise ValueError(f"dependency escapes source repository: {manifest}: {name}")
                yield dependency


def quote(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def toml_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return quote(value)
    if isinstance(value, (float, int)):
        return str(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{quote(key)} = {toml_value(item)}" for key, item in value.items()) + " }"
    raise ValueError(f"unsupported TOML value: {value!r}")


def dump_toml(data):
    lines = []

    def section(table, prefix=()):
        scalars = {key: value for key, value in table.items() if not isinstance(value, dict)}
        if prefix:
            lines.append("[" + ".".join(quote(part) for part in prefix) + "]")
        for key, value in scalars.items():
            lines.append(f"{quote(key)} = {toml_value(value)}")
        if scalars or prefix:
            lines.append("")
        for key, value in table.items():
            if isinstance(value, dict):
                section(value, (*prefix, key))

    section(data)
    return "\n".join(lines)


def merge_tables(defaults, overrides):
    """Keep upstream defaults; an application's explicit keys take precedence."""
    merged = dict(defaults)
    for key, value in overrides.items():
        previous = merged.get(key)
        merged[key] = merge_tables(previous, value) if isinstance(previous, dict) and isinstance(value, dict) else value
    return merged


def cargo_roots(manifests):
    """A nested application workspace owns its members' build profiles."""
    data = {path: tomllib.loads(path.read_text()) for path in manifests}
    for path, manifest in data.items():
        if "workspace" in manifest:
            yield path
            continue
        owned = False
        for parent, outer in data.items():
            if parent == path or "workspace" not in outer or not path.is_relative_to(parent.parent):
                continue
            relative = path.parent.relative_to(parent.parent).as_posix()
            if not any(fnmatch.fnmatchcase(relative, pattern) for pattern in outer["workspace"].get("exclude", [])):
                owned = True
                break
        if not owned:
            yield path


def remap_paths(source: str, origin: Path, destination: Path, mapped: dict[Path, Path]) -> str:
    def replace(match):
        target = (origin / match.group(2)).resolve()
        if target not in mapped:
            return match.group(0)
        relative = os.path.relpath(mapped[target], destination).replace(os.sep, "/")
        return match.group(1) + quote(relative)

    return re.sub(r'(\bpath\s*=\s*)"([^"\n]+)"', replace, source)


def remap_links(source: str, origin: Path, destination: Path, files, directories, root: Path, excluded):
    def replace(match):
        if match.group("code") is not None:
            return match.group(0)
        label, target = match.group("label"), match.group("target").strip()
        if target.startswith("#") or re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I):
            return match.group(0)
        title = ""
        if target.startswith("<"):
            close = target.find(">")
            path, title = target[1:close], target[close + 1:]
        else:
            parts = target.split(maxsplit=1)
            path = parts[0] if parts else ""
            title = " " + parts[1] if len(parts) > 1 else ""
        path, separator, fragment = path.partition("#")
        line = re.search(r":\d+$", path)
        suffix = line.group(0) if line else ""
        if line:
            path = path[:line.start()]
        resolved = (origin.parent / unquote(path)).resolve()
        copied = files.get(resolved)
        if copied is None and resolved.is_dir():
            for before, after in directories:
                if resolved.is_relative_to(before):
                    candidate = after / resolved.relative_to(before)
                    if candidate.is_dir():
                        copied = candidate
                        break
        if copied is None:
            excluded.append({
                "source": origin.relative_to(root).as_posix(),
                "target": target,
                "reason": "outside the pinned export" if resolved.exists() else "missing upstream source",
            })
            return label.removeprefix("!").removeprefix("[").removesuffix("]")
        relative = os.path.relpath(copied, destination.parent).replace(os.sep, "/") + suffix
        if separator:
            relative += "#" + fragment
        if " " in relative:
            relative = "<" + relative + ">"
        return f"{label}({relative}{title})"

    output = []
    fence = None
    links = re.compile(r"(?P<code>`+)[^\n]*?(?P=code)|(?P<label>!?\[[^\]\n]+\])\((?P<target>[^)\n]+)\)")
    for line in source.splitlines(keepends=True):
        marker = re.match(r"^[ \t]{0,3}(`{3,}|~{3,})(.*)$", line)
        if fence is not None:
            output.append(line)
            if marker and marker.group(1)[0] == fence[0] and len(marker.group(1)) >= len(fence) and not marker.group(2).strip():
                fence = None
        elif marker:
            fence = marker.group(1)
            output.append(line)
        else:
            output.append(links.sub(replace, line))
    return "".join(output)


def export_independent_app(app: Path, destination: Path):
    if destination.exists() or destination.is_relative_to(app):
        raise ValueError("destination must be a new directory outside the application")
    lock_file = app / "desen-source.lock.json"
    lock = json.loads(lock_file.read_text()) if lock_file.is_file() else None
    if lock is not None:
        sdk = (app / lock["dependency_bundle"]).resolve()
        if not sdk.is_relative_to(app / ".desen/dependencies"):
            raise ValueError("locked SDK must stay inside the application")
        bootstrap = runpy.run_path(str(Path(__file__).with_name("bootstrap_sdk.py")))
        bootstrap["verify"](sdk, lock["files"])
    excluded = tuple(app / name for name in ["storage", ".local", ".private", "artifacts"])
    files = {path.relative_to(app).as_posix(): path.read_bytes() for path in source_files(app, excluded)
             if path.relative_to(app).as_posix() not in {"source-export.json", "EXPORT.md"}}
    for relative in files:
        if Path(relative).name != "Cargo.toml" or Path(relative).parts[0] == "desen.package":
            continue
        manifest = app / relative
        data = tomllib.loads(files[relative].decode())
        tables = [*dependency_tables(data), data.get("workspace", {}).get("dependencies", {}),
                  *data.get("patch", {}).values(), data.get("replace", {})]
        for table in tables:
            for value in table.values():
                if isinstance(value, dict) and "path" in value:
                    dependency = source_path(manifest.parent / value["path"], excluded)
                    if not dependency.is_relative_to(app):
                        raise ValueError(f"application dependency escapes its repository: {relative}")
        targets = [data.get("lib", {}), *data.get("bin", []), *data.get("test", []),
                   *data.get("bench", []), *data.get("example", [])]
        paths = [target["path"] for target in targets if "path" in target]
        package = data.get("package", {})
        paths += [package[key] for key in ["build", "workspace", "readme", "license-file"] if isinstance(package.get(key), str)]
        paths += data.get("workspace", {}).get("members", [])
        for path in paths:
            if not source_path(manifest.parent / path, excluded).is_relative_to(app):
                raise ValueError(f"application target or workspace escapes its repository: {relative}")
    records = [{"path": path, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)} for path, content in sorted(files.items())]
    receipt = {"format": 2, "kind": "independent-application-copy", "application": app.name,
               "application_sha256": digest_files(files), "exported_application_sha256": digest_files(files),
               "application_files": records, "exported_application_files": records,
               "dependency_source_sha256": lock["source_sha256"] if lock is not None else None,
               "dependency_installed_sha256": lock["installed_sha256"] if lock is not None else None,
               "dependency_bundle": lock["dependency_bundle"] if lock is not None else None,
               "files": lock["files"] if lock is not None else [], "exported_dependency_files": lock["files"] if lock is not None else [],
               "transformations": [], "excluded_runtime_storage_roots": [path.relative_to(app).as_posix() for path in excluded]}
    try:
        destination.mkdir(parents=True)
        for relative, content in files.items():
            target = destination / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
            target.chmod((app / relative).stat().st_mode & 0o777)
        for record in lock["files"] if lock is not None else []:
            target = destination / lock["dependency_bundle"] / record["path"]
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(sdk / record["path"], target)
            target.chmod((sdk / record["path"]).stat().st_mode & 0o777)
        if lock is not None:
            (destination / ".desen/sdk").symlink_to(Path(lock["dependency_bundle"]).relative_to(".desen"), target_is_directory=True)
        (destination / "source-export.json").write_text(json.dumps(receipt, indent=2) + "\n")
        note = "# Independent application copy\n\nThe application manifests, lock and source files are unchanged. `source-export.json` records this copy. Private state is excluded. Follow this repository's README and own check script; no parent checkout is required.\n"
        if lock is not None:
            note += "\nThe locked SDK is included; `desen-source.json` retains its installation provenance. Verify it with `python3 -B scripts/bootstrap-sdk.py --verify`. For a fresh clone without `.desen/`, set `DESEN_SDK_ARCHIVE` to the locked offline archive and run `python3 -B scripts/bootstrap-sdk.py`.\n"
        else:
            note += "\nThis consumer package uses an explicitly installed `DESEN_CLI`; no source SDK is required.\n"
        (destination / "EXPORT.md").write_text(note)
    except BaseException:
        shutil.rmtree(destination)
        raise
    return receipt


def export_app(root: Path, app: Path, destination: Path, *, legacy=False):
    root, app, destination = root.resolve(), app.resolve(), destination.resolve()
    locked = (app / "desen-source.lock.json").is_file()
    excluded = tuple(app / name for name in ["storage", ".local", ".private", "artifacts"])
    package_only = (app / "desen.package/package.dsn").is_file() and not any(
        path.name == "Cargo.toml" and path.relative_to(app).parts[0] != "desen.package"
        for path in source_files(app, excluded)
    ) if not locked and not legacy else False
    if not legacy and (locked or package_only):
        return export_independent_app(app, destination)
    if not app.is_relative_to(root / "apps") or not app.is_dir():
        raise ValueError("application must be an existing directory below apps/")
    if destination.exists():
        raise ValueError(f"destination already exists: {destination}")
    if destination.is_relative_to(root):
        raise ValueError("destination must be outside the source repository so Cargo cannot inherit its workspace")
    workspace_manifest = tomllib.loads((root / "Cargo.toml").read_text())
    workspace = workspace_manifest["workspace"]
    storage_roots = (app / "storage", app / ".local", app / ".private", app / "artifacts",
                     root / "services/registry/storage", root / "services/registry/.private",
                     root / "tools/distribution/storage", root / "tools/distribution/.private")
    app_files = {path.relative_to(app).as_posix(): path.read_bytes() for path in source_files(app, storage_roots)}
    manifests = [app / path for path in app_files if Path(path).name == "Cargo.toml"]
    independent_manifests = set(cargo_roots(manifests))
    for manifest in manifests:
        parsed = tomllib.loads(manifest.read_text())
        package = parsed.get("package", {})
        inherited = [name for name, value in package.items() if isinstance(value, dict) and value.get("workspace")]
        if inherited:
            raise ValueError(f"application manifest must declare its own package metadata: {manifest}: {', '.join(inherited)}")
        if parsed.get("lints", {}).get("workspace"):
            raise ValueError(f"application manifest must declare its own lints: {manifest}")
        for table in dependency_tables(parsed):
            if any(isinstance(value, dict) and value.get("workspace") for value in table.values()):
                raise ValueError(f"application manifest must declare its own dependencies: {manifest}")
    dependencies = set()
    pending = manifests.copy()
    source_dependencies = app / "desen-source-dependencies.json"
    extras = json.loads(source_dependencies.read_text()) if source_dependencies.is_file() else {}
    for relative in extras.get("cargo", []):
        dependency = source_path(root / relative, storage_roots)
        if not dependency.is_relative_to(root) or not (dependency / "Cargo.toml").is_file():
            raise ValueError(f"missing explicit source dependency: {relative}")
        dependencies.add(dependency)
        pending.append(dependency / "Cargo.toml")
    while pending:
        manifest = pending.pop()
        for dependency in local_dependencies(manifest, root, workspace, storage_roots):
            if dependency.is_relative_to(app) or dependency in dependencies:
                continue
            if not (dependency / "Cargo.toml").is_file():
                raise ValueError(f"missing local dependency manifest: {dependency}")
            dependencies.add(dependency)
            pending.append(dependency / "Cargo.toml")
    dependency_files = {}
    for directory in sorted(dependencies):
        for path in source_files(directory, storage_roots):
            dependency_files[path.relative_to(root).as_posix()] = path.read_bytes()
    for relative in extras.get("files", []):
        path = source_path(root / relative, storage_roots)
        if not path.is_relative_to(root) or not path.is_file():
            raise ValueError(f"missing explicit source file: {relative}")
        dependency_files[path.relative_to(root).as_posix()] = path.read_bytes()
    # Upstream language documentation includes the core's test inputs.
    if (root / "docs").is_dir():
        for path in source_files(root / "docs", storage_roots):
            dependency_files[path.relative_to(root).as_posix()] = path.read_bytes()
    if (root / "AGENTS.md").is_file():
        dependency_files["AGENTS.md"] = (root / "AGENTS.md").read_bytes()
    if dependencies or manifests:
        dependency_files["Cargo.toml"] = (root / "Cargo.toml").read_bytes()
        if (root / "Cargo.lock").is_file():
            dependency_files["Cargo.lock"] = (root / "Cargo.lock").read_bytes()
    excluded_outputs = []
    for path in sorted(DERIVED_OUTPUTS & dependency_files.keys()):
        content = dependency_files.pop(path)
        excluded_outputs.append({"path": path, "sha256": hashlib.sha256(content).hexdigest(),
                                 "bytes": len(content), "reason": "regenerable browser runtime output"})
    source_hash = digest_files(dependency_files)
    bundle = destination / ".desen/dependencies" / f"source-{source_hash[:16]}"
    mapped = {directory: bundle / directory.relative_to(root) for directory in dependencies}
    mapped.update({manifest.parent: destination / manifest.parent.relative_to(app) for manifest in manifests})
    lock = root / "Cargo.lock"
    records = []
    transformations = []
    try:
        destination.mkdir(parents=True)
        for path, content in sorted(app_files.items()):
            target = destination / path
            target.parent.mkdir(parents=True, exist_ok=True)
            if target.name == "Cargo.toml":
                source = app / path
                content = remap_paths(content.decode(), source.parent, target.parent, mapped).encode()
                if source in independent_manifests and workspace_manifest.get("profile"):
                    parsed = tomllib.loads(content.decode())
                    parsed["profile"] = merge_tables(workspace_manifest["profile"], parsed.get("profile", {}))
                    content = dump_toml(parsed).encode()
                    transformations.append({
                        "kind": "cargo-profiles",
                        "source": "Cargo.toml",
                        "source_sha256": hashlib.sha256((root / "Cargo.toml").read_bytes()).hexdigest(),
                        "destination": path,
                        "merge": "application keys override upstream keys recursively",
                        "profiles": parsed["profile"],
                    })
            target.write_bytes(content)
            source = app / path
            target.chmod(source.stat().st_mode & 0o777)
        for path, content in sorted(dependency_files.items()):
            target = bundle / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
            target.chmod((root / path).stat().st_mode & 0o777)
            records.append({"path": path, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)})
        if dependencies:
            bundled_workspace = {key: value for key, value in workspace_manifest.items() if key in {"workspace", "profile"}}
            bundled_workspace["workspace"] = dict(workspace)
            bundled_workspace["workspace"]["members"] = sorted(path.relative_to(root).as_posix() for path in dependencies)
            bundled_workspace["workspace"].pop("default-members", None)
            bundled_workspace["workspace"].pop("exclude", None)
            (bundle / "Cargo.toml").write_text(dump_toml(bundled_workspace))
            if lock.is_file():
                shutil.copyfile(lock, bundle / "Cargo.lock")
        if lock.is_file() and manifests:
            shutil.copyfile(lock, destination / "Cargo.lock")
        # Optional native acceptance drivers are App-owned, and are present only
        # when the source manifest explicitly enables the corresponding feature.
        excluded_consumers = []
        for path in dependency_files:
            if not path.endswith(".rs"):
                continue
            target = bundle / path
            source = target.read_text()
            def native_path(match):
                original = ((root / path).parent / match.group(1)).resolve()
                if not original.is_relative_to(app) or not original.is_file():
                    return match.group(0)
                relative = os.path.relpath(destination / original.relative_to(app), target.parent)
                return '#[path = ' + quote(relative.replace(os.sep, "/")) + ']'
            updated = re.sub(r'#\[path = "([^"]+)"\]', native_path, source)
            def excluded_consumer(match):
                original = ((root / path).parent / match.group(1)).resolve()
                if not original.is_relative_to(root / "apps") or original.is_relative_to(app):
                    return match.group(0)
                excluded_consumers.append({"source": path, "consumer": original.relative_to(root).as_posix()})
                return 'compile_error!("Consumer tests are outside this application export: ' + original.relative_to(root).as_posix() + '");'
            updated = re.sub(r'#\[path = "([^"]+)"\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;', excluded_consumer, updated)
            if updated != source:
                target.write_text(updated)
        copied_files = {app / path: destination / path for path in app_files}
        copied_files.update({root / path: bundle / path for path in dependency_files})
        copied_directories = [(app, destination), *((directory, bundle / directory.relative_to(root)) for directory in sorted(dependencies))]
        if (bundle / "docs").is_dir():
            copied_directories.append((root / "docs", bundle / "docs"))
        excluded_links = []
        for original, copied in copied_files.items():
            if copied.suffix == ".md":
                copied.write_text(remap_links(copied.read_text(), original, copied, copied_files, copied_directories, root, excluded_links))
        try:
            revision = subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True, stderr=subprocess.DEVNULL).strip()
        except subprocess.CalledProcessError:
            revision = None
        exported_app = {path: (destination / path).read_bytes() for path in app_files}
        if (destination / "Cargo.lock").is_file():
            exported_app["Cargo.lock"] = (destination / "Cargo.lock").read_bytes()
        receipt = {
            "format": 1,
            "application": app.relative_to(root).as_posix(),
            "git_revision": revision,
            "application_sha256": digest_files(app_files),
            "application_files": [
                {"path": path, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)}
                for path, content in sorted(app_files.items())
            ],
            "exported_application_sha256": digest_files(exported_app),
            "exported_application_files": [
                {"path": path, "sha256": hashlib.sha256(content).hexdigest(), "bytes": len(content)}
                for path, content in sorted(exported_app.items())
            ],
            "transformations": transformations,
            "dependency_source_sha256": source_hash,
            "dependency_bundle": bundle.relative_to(destination).as_posix() if dependency_files else None,
            "files": records,
            "excluded_links": excluded_links,
            "excluded_consumers": excluded_consumers,
            "excluded_generated_outputs": excluded_outputs,
            "excluded_runtime_storage_roots": [path.relative_to(root).as_posix() for path in storage_roots],
            "exported_dependency_files": [
                {"path": path.relative_to(bundle).as_posix(), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
                for path in source_files(bundle)
            ] if dependency_files else [],
        }
        (destination / "desen-source.json").write_text(json.dumps(receipt, ensure_ascii=False, indent=2) + "\n")
        if "Cargo.toml" in app_files:
            commands = ["cargo test --offline --all-targets"]
        elif manifests:
            commands = [f"cargo test --offline --manifest-path {manifest.relative_to(app).as_posix()} --all-targets" for manifest in manifests]
        else:
            commands = ["desen check --package desen.package --bindings bindings.json"]
        if any(path.startswith("tests/acceptance/") and path.endswith("Cargo.toml") for path in app_files):
            commands.append("CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --offline --release --manifest-path tests/acceptance/Cargo.toml --all-targets")
        if dependencies and root / "crates/desen-cli" in dependencies and (destination / "tests/acceptance/cli").is_dir():
            sdk = bundle.relative_to(destination).as_posix()
            commands.append(f'DESEN_APP_ROOT="$PWD" cargo test --offline --manifest-path {sdk}/crates/desen-cli/Cargo.toml --features app-tests --test app_consumers')
        if root / "crates/desen-shell-macos" in dependencies and (destination / "tests/acceptance/native/macos_window.rs").is_file():
            sdk = bundle.relative_to(destination).as_posix()
            commands.append(f'DESEN_APP_ROOT="$PWD" DESEN_WINDOW=1 cargo test --offline --manifest-path {sdk}/crates/desen-shell-macos/Cargo.toml --features app-tests --test smoke')
        if (destination / "scripts/web.sh").is_file():
            commands.append("sh scripts/web.sh")
        note = "# Standalone source export\n\nThis directory is the application source root. Local Desen dependencies are pinned by the file hashes in `desen-source.json`. Designer storage and build caches are excluded. Independent Cargo roots retain upstream build profiles; explicit application keys override upstream keys recursively. Original and exported application hashes are recorded separately. Upstream documents are pinned reference snapshots; their authority stays upstream. Links to sources outside this snapshot are rendered as labels and recorded in `excluded_links` in the source receipt.\n\nValidate with the existing Rust toolchain and local Cargo cache. Complete UI traversal uses the product/release profile, matching the upstream gate; backend, core and focused regression checks may use the development profile.\n\n```sh\n" + "\n".join(commands) + "\n```\n\nThe application's own README describes its runtime and deployment requirements.\n"
        if (bundle / "AGENTS.md").is_file():
            note += f"\nUpstream agent rules: [{bundle.relative_to(destination).as_posix()}/AGENTS.md]({bundle.relative_to(destination).as_posix()}/AGENTS.md).\n"
        (destination / "EXPORT.md").write_text(note)
    except BaseException:
        shutil.rmtree(destination)
        raise
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application", help="application directory, relative to the repository root")
    parser.add_argument("destination", type=Path, help="new standalone source directory")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--legacy-workspace", action="store_true", help="convert an older workspace migration fixture")
    args = parser.parse_args()
    app = Path(args.application)
    if not app.is_absolute():
        app = args.root / app
    try:
        receipt = export_app(args.root, app, args.destination, legacy=args.legacy_workspace)
    except (OSError, ValueError, KeyError, tomllib.TOMLDecodeError) as error:
        parser.exit(1, f"export-app: {error}\n")
    identity = receipt["dependency_source_sha256"] or receipt["application_sha256"]
    print(f"export-app: {args.destination.resolve()} ({identity[:16]})")


if __name__ == "__main__":
    main()
