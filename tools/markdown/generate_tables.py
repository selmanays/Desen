#!/usr/bin/env python3
"""Regenerate Markdown tables from the installed Python standard library."""

from html.entities import html5
from pathlib import Path
import unicodedata


def rust_text(value):
    return '"' + ''.join(
        "\\u{%x}" % ord(char)
        if not " " <= char <= "~"
        else "\\" + char if char in '\\"' else char
        for char in value
    ) + '"'


if unicodedata.unidata_version != "16.0.0":
    raise SystemExit("Use a local Python with the engine's pinned Unicode 16.0.0 data.")

output = Path(__file__).resolve().parents[2] / "crates/desen-core/src/eval/library/markdown"
named = sorted((key[:-1], value) for key, value in html5.items() if key.endswith(";"))
(output / "entities.rs").write_text(
    "//! HTML named character references, including their required semicolon.\n"
    "//! Generated from the local Python standard library HTML5 entity data.\n\n"
    "pub(super) const NAMED: &[(&str, &str)] = &[\n"
    + ''.join(f"    ({rust_text(key)}, {rust_text(value)}),\n" for key, value in named)
    + "];\n"
)

folds = [(code, chr(code).casefold()) for code in range(0x110000)
         if len(chr(code).casefold()) > 1]
(output / "folding.rs").write_text(
    "//! Full Unicode 16.0.0 case folding expansions for reference labels.\n"
    "//! Generated from local Python Unicode 16.0.0 str.casefold data.\n\n"
    "pub(super) const FULL: &[(u32, &str)] = &[\n"
    + ''.join(f"    (0x{code:X}, {rust_text(value)}),\n" for code, value in folds)
    + "];\n"
)
