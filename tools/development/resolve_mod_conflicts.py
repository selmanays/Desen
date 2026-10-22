#!/usr/bin/env python3
"""Resolve git conflicts in module-list files by keeping the union of lines.

Only for conflicts whose sides are plain `pub mod x;` / `mod x;` lines (and
blank lines); anything else is left untouched and reported.
Usage: tools/development/resolve_mod_conflicts.py <file>...
"""
import re
import sys

MOD = re.compile(r"^\s*(pub\s+)?mod\s+[a-z_0-9]+;\s*$")


def resolve(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    out, i, ok = [], 0, True
    while i < len(lines):
        line = lines[i]
        if line.startswith("<<<<<<< "):
            ours, theirs, j = [], [], i + 1
            while not lines[j].startswith("======="):
                ours.append(lines[j]); j += 1
            j += 1
            while not lines[j].startswith(">>>>>>> "):
                theirs.append(lines[j]); j += 1
            block = [l for l in ours + theirs if l.strip()]
            if all(MOD.match(l) for l in block):
                merged = []
                for l in block:
                    if l not in merged:
                        merged.append(l)
                out.extend(sorted(merged, key=lambda l: l.split("mod", 1)[1]))
            else:
                ok = False
                out.extend(lines[i:j + 1])
            i = j + 1
            continue
        out.append(line)
        i += 1
    # Keep `pub mod` lines of one contiguous block sorted.
    open(path, "w", encoding="utf-8").write("\n".join(out))
    return ok


if __name__ == "__main__":
    bad = [p for p in sys.argv[1:] if not resolve(p)]
    if bad:
        sys.exit("unresolved non-module conflicts in: " + ", ".join(bad))
