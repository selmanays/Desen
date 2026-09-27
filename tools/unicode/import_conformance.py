#!/usr/bin/env python3
"""Write the Unicode 16.0.0 GraphemeBreakTest.txt and WordBreakTest.txt test lines.

The official files are not available offline. The unicode-segmentation 1.12.0
crate, when present in the local Cargo registry, carries every test case of
both official Unicode 16.0.0 files in tests/testdata/mod.rs (generated from
them by its scripts/unicode.py). This script turns those cases back into the
official line format (`÷ 0020 × 0308 ÷`) under
crates/desen-core/src/unicode/testdata/. The official files can replace the
output as they are: the Rust tests skip comments.

Usage: tools/unicode/import_conformance.py [path/to/unicode-segmentation-1.12.0]
"""
import ast
import glob
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "crates/desen-core/src/unicode/testdata")


def find_crate():
    if len(sys.argv) > 1:
        return sys.argv[1]
    home = os.path.expanduser("~/.cargo/registry/src")
    found = sorted(glob.glob(os.path.join(home, "*", "unicode-segmentation-1.12.0")))
    if not found:
        sys.exit("unicode-segmentation-1.12.0 is not in the local Cargo registry")
    return found[0]


def table(source, name):
    """The Python value of the Rust constant `name` (strings with \\u{..} escapes)."""
    start = source.index(f"pub const {name}:")
    body = source[source.index("= &[", start) + 2:source.index("];", start) + 1]
    body = body.replace("&[", "[")
    body = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: "\\U%08x" % int(m.group(1), 16), body)
    return ast.literal_eval(body)


def line(segments):
    parts = []
    for segment in segments:
        parts.append(" × ".join(f"{ord(c):04X}" for c in segment))
    return "÷ " + " ÷ ".join(parts) + " ÷"


def write(name, header, cases):
    lines = [
        f"# {name} (test lines only)",
        "# Unicode 16.0.0 conformance test cases for UAX #29, rebuilt by",
        "# tools/unicode/import_conformance.py from the copy of the official file",
        f"# carried by the unicode-segmentation 1.12.0 crate. {header}",
        "# Unicode License v3; see tools/unicode/NOTICE.",
        "",
    ]
    lines += [line(segments) for segments in cases]
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, name), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def main():
    crate = find_crate()
    with open(os.path.join(crate, "tests/testdata/mod.rs"), encoding="utf-8") as f:
        source = f.read()
    if "Public/16.0.0/ucd/auxiliary/GraphemeBreakTest.txt" not in source:
        sys.exit("the crate's test data is not from Unicode 16.0.0")
    graphemes = [segments for _, segments in table(source, "TEST_SAME")]
    graphemes += [extended for _, extended, _ in table(source, "TEST_DIFF")]
    words = [segments for _, segments in table(source, "TEST_WORD")]
    write("GraphemeBreakTest.txt", "Extended grapheme clusters.", graphemes)
    write("WordBreakTest.txt", "Word boundaries.", words)


if __name__ == "__main__":
    main()
