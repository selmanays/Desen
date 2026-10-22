#!/usr/bin/env python3
"""Check vault metadata, local Markdown links and the generated source map."""

from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[2]
VAULTS = {
    "docs": "core",
    "apps/desen-app/docs": "desen-app",
    "apps/desen-docs/docs": "desen-docs",
    "apps/desen-run/docs": "desen-run",
}
TYPES = {"index", "specification", "decision", "implementation", "guide", "plan", "record", "generated"}
STATUSES = {"current", "planned", "historical"}
OMIT = {".git", ".private", ".obsidian", "target", "node_modules", "__pycache__", "desen.package", "history"}
INLINE_LINK = re.compile(r"!?\[[^\]\n]*\]\((<[^>\n]*>|[^\s()]*(?:\([^()\n]*\)[^\s()]*)*)(?:\s+[\"'][^\n]*?[\"'])?\)")
REFERENCE = re.compile(r"^\s{0,3}\[[^\]\n]+\]:\s*(<[^>\n]*>|\S+)", re.M)
SDK_INVENTORY = "locked SDK inventory: "
SDK_FRAGMENT = "unverified SDK fragment: "


def metadata(text: str):
    if not text.startswith("---\n"):
        return {}, text
    end = text.find("\n---\n", 4)
    if end == -1:
        return {}, text
    values = {}
    for line in text[4:end].splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        key, separator, value = line.partition(":")
        if separator:
            values[key.strip()] = value.strip()
    return values, text[end + 5:].lstrip("\n")


def visible(text: str, preserve_inline=False):
    """Leave line numbers intact while omitting fenced and inline code."""
    out = []
    fence = None
    for line in text.splitlines(keepends=True):
        marker = re.match(r"^\s{0,3}(`{3,}|~{3,})", line)
        if marker:
            run = marker[1]
            if fence is None:
                fence = run
            elif run[0] == fence[0] and len(run) >= len(fence):
                fence = None
            out.append("\n")
        elif fence:
            out.append("\n")
        else:
            out.append(re.sub(r"(`+)(.*?)\1", lambda match: match[2] if preserve_inline else "", line))
    return re.sub(r"<!--.*?-->", "", "".join(out), flags=re.S)


def same_path(left: Path, right: Path):
    if left == right:
        return True
    try:
        return left.samefile(right)
    except (FileNotFoundError, NotADirectoryError):
        return False


def runtime_path(root: Path, path: Path, areas=("storage", "artifacts")):
    parts = path.relative_to(root).parts
    if not parts:
        return False
    runtime = set(areas)
    def component(count):
        return root.joinpath(*parts[:count])
    if any(same_path(component(1), root / name) for name in runtime):
        return True
    if len(parts) < 3:
        return False
    if same_path(component(1), root / "apps"):
        index = 3 if same_path(component(2), root / "apps/trials") else 2
    elif same_path(component(1), root / "services") or same_path(component(2), root / "tools/distribution"):
        index = 2
    else:
        return False
    return len(parts) > index and any(same_path(component(index + 1), component(index) / name) for name in runtime)


def markdown_files(root: Path):
    paths = []
    for directory, folders, files in os.walk(root):
        folders[:] = sorted(name for name in folders if name not in OMIT and not name.startswith(".")
                            and not runtime_path(root, Path(directory) / name))
        for name in sorted(files):
            if name.endswith(".md"):
                paths.append(Path(directory) / name)
    return paths


def vault_documents(root: Path):
    for path in markdown_files(root):
        for relative, scope in VAULTS.items():
            if path.is_relative_to(root / relative):
                yield path, scope
                break
        else:
            parts = path.relative_to(root).parts
            if len(parts) >= 5 and parts[:2] == ("apps", "trials") and parts[3] == "docs":
                yield path, "trials"


def metadata_errors(root: Path):
    errors = []
    for relative in VAULTS:
        if not (root / relative / "README.md").is_file():
            errors.append(f"{relative}/README.md: missing vault entry")
    for path, scope in vault_documents(root):
        label = path.relative_to(root).as_posix()
        values, body = metadata(path.read_text())
        if values.get("type") not in TYPES:
            errors.append(f"{label}: missing or invalid type")
        if values.get("status") not in STATUSES:
            errors.append(f"{label}: missing or invalid status")
        if values.get("scope") != scope:
            errors.append(f"{label}: scope must be {scope}")
        for field, allowed in {"work": {"open", "closed"},
                               "acceptance": {"pending", "accepted", "not-required"}}.items():
            if field in values and values[field] not in allowed:
                errors.append(f"{label}: invalid {field}; use {', '.join(sorted(allowed))}")
        if not body.startswith("# "):
            errors.append(f"{label}: document must start with one H1")
            continue
        if "/templates/" in "/" + label:
            continue
        introduction = re.split(r"^##\s", body, maxsplit=1, flags=re.M)[0]
        lines = [line.strip() for line in visible(introduction).splitlines()[1:]
                 if line.strip() and not line.startswith("#")]
        if not any(not line.startswith(("Son ", "Tarih:", "Kaydedilme tarihi:", "|", "- ")) for line in lines):
            errors.append(f"{label}: missing plain-language introduction")
    return errors


def headings(text: str):
    result = set()
    counts = Counter()
    for line in visible(text, preserve_inline=True).splitlines():
        match = re.match(r"^#{1,6}\s+(.+?)\s*#*\s*$", line)
        if not match:
            continue
        title = match[1]
        # Preserve letters from Turkish and other languages; strip markup/punctuation.
        plain = re.sub(r"\[([^]]+)\]\([^)]+\)", r"\1", title).lower()
        slug = re.sub(r"[^\w\s-]", "", plain)
        slug = re.sub(r"\s", "-", slug)
        suffix = counts[slug]
        counts[slug] += 1
        result.add(slug if suffix == 0 else f"{slug}-{suffix}")
        result.add(title)
    return result


def sdk_link(root: Path, source: Path, raw: str, locks: dict):
    """Resolve SDK links from their owning lock, without requiring installation."""
    path = source.parent / raw
    if ".desen" not in path.parts:
        return None
    index = path.parts.index(".desen")
    owner = Path(os.path.abspath(Path(*path.parts[:index])))
    suffix = path.parts[index + 1:]
    if not suffix or suffix[0] not in {"sdk", "dependencies"}:
        return None
    if not owner.is_relative_to(root):
        raise ValueError("SDK owner escapes repository")
    lock_path = owner / "desen-source.lock.json"
    if lock_path not in locks:
        try:
            lock = json.loads(lock_path.read_text())
            bundle = lock["dependency_bundle"]
            bundle_path = PurePosixPath(bundle)
            if (lock.get("format") != 1 or bundle_path.parts[:2] != (".desen", "dependencies")
                    or len(bundle_path.parts) != 3 or ".." in bundle_path.parts
                    or bundle_path.as_posix() != bundle or "\\" in bundle):
                raise ValueError("invalid dependency_bundle")
            files = {}
            for item in lock["files"]:
                name = item["path"]
                relative = PurePosixPath(name)
                if (relative.is_absolute() or not relative.parts or ".." in relative.parts
                        or relative.as_posix() != name or "\\" in name or name in files
                        or not re.fullmatch(r"[0-9a-f]{64}", item["sha256"])
                        or type(item["bytes"]) is not int or item["bytes"] < 0):
                    raise ValueError("invalid or duplicate SDK file record")
                files[name] = item
            if not files:
                raise ValueError("empty SDK file inventory")
            locks[lock_path] = bundle_path, files
        except (OSError, ValueError, KeyError, TypeError) as error:
            raise ValueError(f"invalid SDK lock {lock_path.relative_to(root)}: {error}") from error
    bundle_path, files = locks[lock_path]
    if suffix[0] == "sdk":
        relative_parts = suffix[1:]
    elif suffix[:2] == bundle_path.parts[1:]:
        relative_parts = suffix[2:]
    else:
        raise ValueError("SDK link does not select the locked dependency bundle; use .desen/sdk")
    if ".." in relative_parts:
        raise ValueError("SDK link escapes its locked source path")
    relative = PurePosixPath(*relative_parts).as_posix()
    record = files.get(relative)
    directory = relative == "." or any(name.startswith(relative + "/") for name in files)
    if record is None and not directory:
        raise ValueError("SDK target is absent from the locked file inventory")
    bundle = owner / bundle_path
    alias = owner / ".desen/sdk"
    if bundle.resolve() != bundle:
        raise ValueError("locked SDK installation escapes its declared source path")
    if (alias.exists() or alias.is_symlink()) and alias.resolve() != bundle:
        raise ValueError("SDK alias differs from the locked dependency bundle")
    if not bundle.exists():
        return None, record is not None
    if suffix[0] == "sdk" and not alias.is_symlink():
        raise ValueError("installed SDK alias is missing; run the owning bootstrap installer")
    target = bundle.joinpath(*relative_parts)
    if not target.exists() or target.resolve() != target:
        raise ValueError("installed SDK target is missing or is a symlink")
    if record is not None:
        if (not target.is_file() or target.stat().st_size != record["bytes"]
                or hashlib.sha256(target.read_bytes()).hexdigest() != record["sha256"]):
            raise ValueError("installed SDK target differs from its locked SHA-256 or byte count")
    elif not target.is_dir():
        raise ValueError("installed SDK directory differs from the locked inventory")
    return target, record is not None


def link_errors(root: Path):
    errors, evidence = [], []
    locks = {}
    for path in markdown_files(root):
        label = path.relative_to(root).as_posix()
        text = path.read_text()
        values, _ = metadata(text)
        body = visible(text)
        for match in list(INLINE_LINK.finditer(body)) + list(REFERENCE.finditer(body)):
            destination = match[1].strip("<>")
            parts = urlsplit(destination)
            if parts.scheme or parts.netloc:
                continue
            raw = unquote(parts.path)
            try:
                sdk = sdk_link(root, path, raw, locks) if raw else None
            except ValueError as error:
                errors.append(f"{label}: {error}: {destination}")
                continue
            if sdk is not None and sdk[0] is None:
                evidence.append(f"{SDK_INVENTORY}{label}: {destination}")
                if parts.fragment and sdk[1]:
                    evidence.append(f"{SDK_FRAGMENT}{label}: {destination}")
                continue
            target = (path.parent / raw).resolve() if raw else path
            if not target.is_relative_to(root):
                if values.get("status") == "historical":
                    evidence.append(f"{label}: external historical reference {destination}")
                else:
                    errors.append(f"{label}: local link escapes repository: {destination}")
                continue
            relative = target.relative_to(root).as_posix()
            retired = ("app/", "services/app/", "sites/", "trials/")
            if values.get("status") != "historical" and relative.startswith(retired):
                errors.append(f"{label}: retired source ownership link {destination}")
            if not target.exists():
                if runtime_path(root, target, {"target", "artifacts", "storage", ".private", ".local"}):
                    evidence.append(f"{label}: unavailable local evidence {destination}")
                else:
                    errors.append(f"{label}: missing link {destination}")
                continue
            fragment = unquote(parts.fragment)
            if fragment and target.is_file():
                if re.fullmatch(r"L\d+(?:-L\d+)?", fragment):
                    line = int(re.match(r"L(\d+)", fragment)[1])
                    if line > len(target.read_text().splitlines()):
                        errors.append(f"{label}: line anchor exceeds file: {destination}")
                elif target.suffix == ".md" and fragment not in headings(target.read_text()):
                    errors.append(f"{label}: missing heading {destination}")
    return errors, sorted(set(evidence))


def read_map(root: Path):
    return json.loads((root / "tools/knowledge/map.json").read_text())


def map_errors(root: Path):
    errors = []
    try:
        data = read_map(root)
    except (OSError, ValueError) as error:
        return [f"tools/knowledge/map.json: {error}"]
    if data.get("format") != 1 or not isinstance(data.get("topics"), list) or not data["topics"]:
        return ["tools/knowledge/map.json: expected format 1 and nonempty topics"]
    seen = set()
    for item in data["topics"]:
        topic = item.get("topic")
        if not isinstance(topic, str) or not topic or topic in seen:
            errors.append("source map: missing or duplicate topic")
        seen.add(topic)
        for key in ("document", "sources", "checks"):
            values = [item.get(key)] if key == "document" else item.get(key)
            if not isinstance(values, list) or not values:
                errors.append(f"source map {topic}: missing {key}")
                continue
            for value in values:
                if not isinstance(value, str) or Path(value).is_absolute() or ".." in Path(value).parts:
                    errors.append(f"source map {topic}: invalid {key} path {value!r}")
                elif not (root / value).exists():
                    errors.append(f"source map {topic}: missing {key} {value}")
        doc = item.get("document")
        if isinstance(doc, str) and (root / doc).is_file():
            values, _ = metadata((root / doc).read_text())
            if values.get("status") == "historical":
                errors.append(f"source map {topic}: historical document is not a current authority")
    if not errors:
        expected = render_map(data)
        output = root / "docs/source-map.md"
        if not output.is_file() or output.read_text() != expected:
            errors.append("docs/source-map.md: stale; run tools/knowledge/check.py --write-map")
    return errors


def render_map(data):
    def link(path):
        return f"[{path}]({os.path.relpath(path, 'docs')})"
    lines = ["---", "type: generated", "status: current", "scope: core", "---", "",
             "# İş, kural, kod ve test haritası", "",
             "Yapacağın işin satırından başla: önce yetkili belgeyi, sonra ilgili kaynak ve testi oku. "
             "Bu tablo yönlendirmedir; spec, uygulanan kapsam ve gerçek test makbuzunun yerini almaz. "
             "Uygulama ayrıntıları kendi kasasında kalır.", "",
             "<!-- tools/knowledge/map.json tarafından üretilir; check.py --write-map ile yenilenir. -->", "",
             "| İş | Yetkili giriş | Kaynak | Kontrol |", "| --- | --- | --- | --- |"]
    for item in data["topics"]:
        lines.append("| " + " | ".join([item["topic"], link(item["document"]),
                     "<br>".join(link(path) for path in item["sources"]),
                     "<br>".join(link(path) for path in item["checks"])]) + " |")
    lines += ["", "## Kullanım", "",
              "Dar kontrolü seçtikten sonra [test rehberindeki](tests.md) gerekli ortak kapıyı uygula. "
              "Planlanan yeteneği uygulanmış sayma; [kapsam](engine-scope.md) ve açık insan kabulü ayrıca okunur. "
              "Kaynak sahipliği değişince JSON haritası ve yetkili belge aynı aşamada güncellenir.", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--write-map", action="store_true", help="Regenerate the source map from its JSON data")
    parser.add_argument("--json", action="store_true", help="Print the full result as JSON")
    args = parser.parse_args()
    root = args.root.resolve()
    if args.write_map:
        (root / "docs/source-map.md").write_text(render_map(read_map(root)))
    links, evidence = link_errors(root)
    errors = metadata_errors(root) + links + map_errors(root)
    inventory = [item[len(SDK_INVENTORY):] for item in evidence if item.startswith(SDK_INVENTORY)]
    fragments = [item[len(SDK_FRAGMENT):] for item in evidence if item.startswith(SDK_FRAGMENT)]
    evidence = [item for item in evidence if not item.startswith((SDK_INVENTORY, SDK_FRAGMENT))]
    result = {"errors": errors, "unavailable_local_evidence": evidence,
              "inventory_verified_sdk_links": inventory, "unverified_sdk_fragments": fragments,
              "markdown_files": len(markdown_files(root)), "vault_documents": len(list(vault_documents(root)))}
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        for error in errors:
            print("knowledge: " + error, file=sys.stderr)
        if evidence:
            print(f"knowledge: {len(evidence)} unavailable local evidence references (use --json for paths)")
        if inventory:
            print(f"knowledge: {len(inventory)} SDK links checked against locks without installation")
        if fragments:
            print(f"knowledge: {len(fragments)} SDK fragments need installation to check (use --json for paths)")
        if not errors:
            print(f"knowledge: ok ({result['vault_documents']} vault documents, {result['markdown_files']} Markdown files)")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
