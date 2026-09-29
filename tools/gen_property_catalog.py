#!/usr/bin/env python3
"""Generate the Turkish property catalog from the validated schema and UX annotations.

Usage: tools/gen_property_catalog.py [--check] [--docs DIR]
The annotations contain presentation advice, never a second ontology.
"""

import argparse
import collections
import json
import os
import re
import sys

sys.dont_write_bytecode = True

import gen_schema


def base_type(ty):
    value = (ty or "").removesuffix("?")
    return value[1:-1] if value.startswith("(") and value.endswith(")") else value


def value_control(entry, source, ty=None):
    ty = entry["type"] if ty is None else ty
    base = base_type(ty)
    if base in source["type_controls"]:
        return source["type_controls"][base]
    key = base
    if base == "boolean" and ty.endswith("?"):
        key = "optional_boolean"
    elif base == "length":
        key = "px_length" if "px only" in entry["tags"].flags else "length"
    elif base not in source["controls"]:
        symbols = gen_schema.split_top(base, "|")
        if entry["options"].startswith("enum ") or (
            len(symbols) > 1 and all(re.fullmatch(r"[a-z][a-z0-9-]*", s) for s in symbols)
        ):
            key = "enum"
        elif base.startswith("list<"):
            key = "list"
        elif base.startswith("map<") or base.startswith("{"):
            key = "record"
        else:
            raise ValueError(f"{entry['path']}: no control classification for {ty!r}")
    return source["controls"][key]


def control(entry, source):
    cls = entry["class"]
    if cls in ("leaf", "mode-group"):
        return value_control(entry, source)
    if cls == "group":
        if entry["composite"]:
            key = "composite_group"
        elif entry["shorthand"]:
            detail = value_control(entry, source, entry["shorthand"]).split(" — ", 1)[1]
            return source["controls"]["shorthand_prefix"] + detail
        else:
            key = "active_group" if entry["activators"] else "group"
    elif cls == "handler":
        key = "keyed_handler" if "key " in entry["options"] else "handler"
    elif cls == "alias":
        detail = value_control(entry, source, entry["shorthand"]).split(" — ", 1)[1]
        return source["controls"]["alias_prefix"] + detail + source["controls"]["alias_suffix"]
    else:
        key = cls
    return source["controls"][key]


def mechanical_constraints(entry, source):
    labels = source["labels"]
    parts = []
    if entry["class"] in ("leaf", "mode-group", "readout"):
        parts.append(labels["absence"].format(value=entry["default"]))
    if entry["static"]:
        parts.append("`static`")
    if entry["bind"] != "no":
        parts.append(labels["bind"].format(value=entry["bind"]))
    if entry["range"]:
        parts.append(labels["range"].format(value=entry["range"]))
    for field in ("covers", "composite", "activators", "requires"):
        if entry[field]:
            parts.append(labels[field] + ", ".join(f"`{value}`" for value in entry[field]))
    if entry["options"]:
        parts.append(labels["options"].format(value=entry["options"]))
    if entry["gesture"]:
        parts.append(labels["gesture"])
    if entry["permission"]:
        parts.append(labels["permission"].format(value=entry["permission"]))
    return parts


def assignable(entry):
    return entry["class"] in ("leaf", "mode-group", "alias", "handler", "declaration") or (
        entry["class"] == "group" and (entry["shorthand"] or entry["composite"])
    ) or entry["path"] == "structure.each"


def cell(text):
    return text.replace("|", "\\|")


def render(entries, by_path, source):
    for path, annotation in source["overrides"].items():
        entry = by_path.get(path)
        if entry is None:
            raise ValueError(f"annotation for unknown path {path!r}")
        if annotation["class"] != entry["class"] or annotation["type"] != entry["type"]:
            raise ValueError(f"{path}: annotation class/type is stale; review its design advice")
    domains = [entry for entry in entries if "." not in entry["path"]]
    if set(source["domains"]) != {entry["path"] for entry in domains}:
        raise ValueError("domain names do not match the schema")
    counts = {
        "count": len(entries),
        "assignable": sum(bool(assignable(entry)) for entry in entries),
    }
    lines = [f"<!-- {source['labels']['generated']} -->", ""]
    lines.extend(line.format(**counts) for line in source["introduction"])
    lines.extend(["", "## Dizin", "", source["labels"]["index_header"], "|---|---:|---:|---:|"])
    grouped = collections.defaultdict(list)
    for entry in entries:
        grouped[entry["path"].split(".")[0]].append(entry)
    for domain in domains:
        name = domain["path"]
        group = grouped[name]
        title = f"{domain['order']:02} · {name}"
        lines.append(
            f"| [{title}](#domain-{name}) — {source['domains'][name]} | {len(group)} | "
            f"{sum(bool(assignable(e)) for e in group)} | {sum(e['class'] == 'readout' for e in group)} |"
        )
    lines.extend(["", source["labels"]["total"].format(**counts)])
    for domain in domains:
        name = domain["path"]
        lines.extend([
            "", f'<a id="domain-{name}"></a>', "",
            f"## {domain['order']:02} · {name} — {source['domains'][name]}", "",
            source["labels"]["domain_source"].format(number=domain["row"].file[:2], file=domain["row"].file, domain=name),
            "", source["labels"]["table_header"], "|---|---|---|---|",
        ])
        for entry in grouped[name]:
            path = entry["path"]
            annotation = source["overrides"].get(path, {})
            advice = annotation.get("control") or control(entry, source)
            schema = f"`{entry['class']}`"
            ty = entry["type"] or entry["shorthand"]
            if ty:
                schema += f"<br>`{ty}`"
            constraints = mechanical_constraints(entry, source) + annotation.get("notes", [])
            path_cell = "&emsp;" * path.count(".") + f"`{path}`"
            lines.append("| " + " | ".join(map(cell, [path_cell, schema, advice, "<br>".join(constraints) or "—"])) + " |")
    lines.extend(["", "## Kapsam ve bakım", "", *source["maintenance"], ""])
    return "\n".join(lines)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate annotation key {key!r}")
        result[key] = value
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--docs", default=os.path.join(gen_schema.ROOT, "docs"))
    args = parser.parse_args()
    try:
        with open(os.path.join(args.docs, "property-catalog-source.json"), encoding="utf-8") as file:
            source = json.load(file, object_pairs_hook=unique_object)
        entries, by_path = gen_schema.load_schema(args.docs)
        text = render(entries, by_path, source)
        output = os.path.join(args.docs, "property-catalog.md")
        if args.check:
            if gen_schema.read(output) != text:
                sys.exit("property-catalog.md is stale; run tools/gen_property_catalog.py")
        else:
            with open(output, "w", encoding="utf-8") as file:
                file.write(text)
    except (ValueError, KeyError) as error:
        sys.exit(f"gen_property_catalog: {error}")


if __name__ == "__main__":
    main()
