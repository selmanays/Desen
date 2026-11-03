#!/usr/bin/env python3
"""Write the Unicode 16.0.0 property files in tools/unicode/data/ from local sources.

No official UCD 16.0.0 files are available offline, so this script rebuilds the
subset the engine needs in the official file formats (see README.md for the
provenance of each property). gen_tables.py reads only those files, so an
official UCD 16.0.0 file can replace any of them without code changes.

Sources:
- Python's unicodedata (UCD 16.0.0): General_Category, East_Asian_Width, and
  which code points are assigned in 16.0.
- macOS ICU (/usr/lib/libicucore.dylib, Unicode 17.0) through ctypes:
  Grapheme_Cluster_Break, Word_Break, Line_Break and Indic_Conjunct_Break,
  taken only where the 16.0 value is known to be the same (see value_16
  below); and the simple case mappings and default simple folding.
- Node (ICU 77.1, Unicode 16.0) regular expressions through node_props.mjs:
  Extended_Pictographic, Ideographic and the Script values used here.

Usage: tools/unicode/extract_ucd.py   (macOS only)
"""
import ctypes
import json
import os
import subprocess
import sys
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "data")
MAX = 0x10FFFF

# ICU property enums (uchar.h).
UCHAR_GENERAL_CATEGORY = 0x1005
UCHAR_LINE_BREAK = 0x1008
UCHAR_GRAPHEME_CLUSTER_BREAK = 0x1012
UCHAR_WORD_BREAK = 0x1014
UCHAR_INDIC_CONJUNCT_BREAK = 0x101A
U_SHORT_PROPERTY_NAME = 0
U_LONG_PROPERTY_NAME = 1

# The @missing lines of the Unicode 16.0.0 files: later lines override earlier
# ones. They give the value of every code point unassigned in 16.0 except the
# explicitly listed reserved ones handled in value_16.
MISSING = {
    "gcb": [((0, MAX), "Other")],
    "wb": [((0, MAX), "Other")],
    "lb": [
        ((0, MAX), "XX"),
        ((0x3400, 0x4DBF), "ID"),
        ((0x4E00, 0x9FFF), "ID"),
        ((0xF900, 0xFAFF), "ID"),
        ((0x20000, 0x2FFFD), "ID"),
        ((0x30000, 0x3FFFD), "ID"),
        ((0x1F000, 0x1FAFF), "ID"),
        ((0x1FC00, 0x1FFFD), "ID"),
        ((0x20A0, 0x20CF), "PR"),
    ],
    "ea": [
        ((0, MAX), "N"),
        ((0x3400, 0x4DBF), "W"),
        ((0x4E00, 0x9FFF), "W"),
        ((0xF900, 0xFAFF), "W"),
        ((0x20000, 0x2FFFD), "W"),
        ((0x30000, 0x3FFFD), "W"),
    ],
    "incb": [((0, MAX), "None")],
    "gc": [((0, MAX), "Cn")],
}

# Reserved Default_Ignorable_Code_Point ranges; GraphemeBreakProperty.txt lists
# them explicitly as Control (UAX #29 Table 2, Control).
RESERVED_DEFAULT_IGNORABLE = [
    (0x2065, 0x2065), (0xFFF0, 0xFFF8), (0xE0000, 0xE0000), (0xE0002, 0xE001F),
    (0xE0080, 0xE00FF), (0xE01F0, 0xE0FFF),
]

# Private-use values from the UCD. Apple's ICU assigns its own properties to
# some private-use code points, so these are never read from ICU.
PRIVATE_USE = {"gcb": "Other", "wb": "Other", "lb": "XX", "incb": "None"}

# Unicode 17.0 split Unambiguous_Hyphen (HH) out of Break_After (BA); in 16.0
# every HH code point was BA.
LB_17_TO_16 = {"HH": "BA"}

# The scripts whose consonants and viramas have Indic_Conjunct_Break Consonant
# and Linker in Unicode 16.0 (UAX #44). 17.0 added more scripts.
INCB_SCRIPTS = ["Bengali", "Devanagari", "Gujarati", "Malayalam", "Oriya", "Telugu"]

# The scripts paragraph shaping itemizes runs by (text/paragraph/script.rs):
# the ones with a language system in BUNDLED_FONTS, and Common and Inherited.
TEXT_SCRIPTS = ["Latin", "Greek", "Cyrillic", "Common", "Inherited"]

# Code points assigned in 16.0 whose break property value changed in 17.0,
# with their 16.0 value. The differential corpus from Intl.Segmenter
# (gen_corpus.mjs, Unicode 16.0) found them.
CHANGED_IN_17 = {
    "gcb": {0x11A3A: "Prepend"},  # ZANABAZAR SQUARE CLUSTER-INITIAL LETTER RA
    "wb": {0x00B8: "Other"},  # CEDILLA
}

# Code points whose General_Category differs between 16.0 and 17.0 while both
# assign them. U+0295 moved from Ll to Lo; it is a letter either way, so its
# break properties are unchanged.
GC_CHANGED_IN_17 = {0x0295}


def missing_value(prop, cp):
    value = None
    for (lo, hi), v in MISSING[prop]:
        if lo <= cp <= hi:
            value = v
    return value


class Icu:
    def __init__(self):
        lib = ctypes.CDLL("/usr/lib/libicucore.dylib")
        self.get = lib.u_getIntPropertyValue
        self.get.restype = ctypes.c_int32
        self.get.argtypes = [ctypes.c_int32, ctypes.c_int32]
        self.name = lib.u_getPropertyValueName
        self.name.restype = ctypes.c_char_p
        self.name.argtypes = [ctypes.c_int32, ctypes.c_int32, ctypes.c_int32]
        version = (ctypes.c_uint8 * 4)()
        lib.u_getUnicodeVersion(version)
        self.version = ".".join(str(x) for x in version[:3])
        self.cache = {}

    def value(self, prop, cp, choice):
        key = (prop, self.get(cp, prop), choice)
        if key not in self.cache:
            raw = self.name(prop, key[1], choice)
            if raw is None:
                sys.exit(f"ICU has no name for value {key[1]} of property {prop:#x}")
            self.cache[key] = raw.decode()
        return self.cache[key]


ICU_PROPS = {
    "gcb": (UCHAR_GRAPHEME_CLUSTER_BREAK, U_LONG_PROPERTY_NAME),
    "wb": (UCHAR_WORD_BREAK, U_LONG_PROPERTY_NAME),
    "lb": (UCHAR_LINE_BREAK, U_SHORT_PROPERTY_NAME),
    "incb": (UCHAR_INDIC_CONJUNCT_BREAK, U_LONG_PROPERTY_NAME),
}


def value_16(icu, prop, cp, gc16):
    """The Unicode 16.0 value of an ICU-sourced property."""
    if gc16 == "Co":
        return PRIVATE_USE[prop]
    if gc16 == "Cn":
        # Unassigned in 16.0: the 16.0 files give the @missing default, and
        # list only the reserved default-ignorable ranges as Control. ICU 17 is
        # not consulted: 17.0 changed some reserved code points (for example
        # Extended_Pictographic ones in U+1F800..U+1F8FF lost Line_Break ID).
        if prop == "gcb" and any(lo <= cp <= hi for lo, hi in RESERVED_DEFAULT_IGNORABLE):
            return "Control"
        return missing_value(prop, cp)
    if cp in CHANGED_IN_17.get(prop, {}):
        return CHANGED_IN_17[prop][cp]
    code, choice = ICU_PROPS[prop]
    value = icu.value(code, cp, choice)
    if prop == "lb":
        value = LB_17_TO_16.get(value, value)
    return value


def node_props():
    out = subprocess.run(
        ["node", os.path.join(HERE, "node_props.mjs")],
        check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)


def ranges_of(values, default_of):
    """Merge code points into (lo, hi, value) runs, dropping default values."""
    out = []
    for cp, v in enumerate(values):
        if v == default_of(cp):
            continue
        if out and out[-1][1] == cp - 1 and out[-1][2] == v:
            out[-1][1] = cp
        else:
            out.append([cp, cp, v])
    return out


def fmt_range(lo, hi):
    return f"{lo:04X}" if lo == hi else f"{lo:04X}..{hi:04X}"


def header(name, source, icu_version, extra=()):
    lines = [
        f"# {name}",
        "# Unicode 16.0.0 subset rebuilt for the Desen engine by",
        "# tools/unicode/extract_ucd.py; see tools/unicode/README.md.",
        f"# Source: {source}",
        "# This is not the official UCD file; an official UCD 16.0.0 file of the",
        "# same name can replace it.",
        f"# ICU Unicode version at extraction: {icu_version}",
        f"# Python unicodedata version: {unicodedata.unidata_version}",
    ]
    lines += list(extra)
    lines.append("")
    return lines


def write(path, lines):
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def write_enumerated(path, name, source, icu, prop, values, prop_field=None):
    lines = header(name, source, icu.version)
    for (lo, hi), v in MISSING[prop]:
        field = f"{prop_field}; " if prop_field else ""
        lines.append(f"# @missing: {lo:04X}..{hi:04X}; {field}{v}")
    lines.append("")
    for lo, hi, v in ranges_of(values, lambda cp: missing_value(prop, cp)):
        field = f"{prop_field}; " if prop_field else ""
        lines.append(f"{fmt_range(lo, hi):<14} ; {field}{v}")
    write(path, lines)


def write_binary(path, name, source, icu_version, entries):
    lines = header(name, source, icu_version)
    for prop, ranges in entries:
        lines.append(f"# Property: {prop}")
        for lo, hi in ranges:
            lines.append(f"{fmt_range(lo, hi):<14} ; {prop}")
        lines.append("")
    write(path, lines)


def write_case_mappings(path, icu, gc16):
    """UnicodeData.txt with only the code point and the simple uppercase and
    lowercase mapping fields (12 and 13) filled, for code points that have one.

    ICU's u_toupper and u_tolower are the simple mappings. They are taken for
    code points assigned in 16.0 only, and only to code points assigned in
    16.0 (17.0 gave U+A7D3 its new capital U+A7D2). They must agree with
    Python's (UCD 16.0) full mappings wherever those are a single character:
    the full mappings differ from the simple ones only in SpecialCasing.txt,
    whose unconditional entries all map to several characters.
    """
    lib = ctypes.CDLL("/usr/lib/libicucore.dylib")
    upper, lower = lib.u_toupper, lib.u_tolower
    for f in (upper, lower):
        f.restype = ctypes.c_int32
        f.argtypes = [ctypes.c_int32]
    lines = header(
        "UnicodeData.txt (simple uppercase and lowercase mappings only)",
        f"macOS ICU (Unicode {icu.version}) u_toupper and u_tolower, restricted to Unicode 16.0.0 "
        "code points and checked against Python's str.upper and str.lower",
        icu.version,
        ["# Fields other than 0, 12 and 13 are left empty."],
    )
    for cp in range(MAX + 1):
        if gc16[cp] in ("Cn", "Cs", "Co"):
            continue
        up, low = upper(cp), lower(cp)
        up = up if gc16[up] != "Cn" else cp
        low = low if gc16[low] != "Cn" else cp
        for name, mapped, full in (("upper", up, chr(cp).upper()), ("lower", low, chr(cp).lower())):
            if len(full) == 1 and ord(full) != mapped:
                sys.exit(f"U+{cp:04X}: ICU simple {name} U+{mapped:04X}, Python U+{ord(full):04X}")
        if up == cp and low == cp:
            continue
        fields = [f"{cp:04X}"] + [""] * 14
        fields[12] = f"{up:04X}" if up != cp else ""
        fields[13] = f"{low:04X}" if low != cp else ""
        lines.append(";".join(fields))
    write(path, lines)


def write_case_folding(path, icu, gc16):
    lib = ctypes.CDLL("/usr/lib/libicucore.dylib")
    fold = lib.u_foldCase
    fold.restype = ctypes.c_int32
    fold.argtypes = [ctypes.c_int32, ctypes.c_uint32]
    lines = header(
        "CaseFolding.txt (default simple folding only)",
        f"macOS ICU (Unicode {icu.version}) u_foldCase, restricted to Unicode 16.0.0 code points",
        icu.version,
        ["# C rows contain the default simple mapping; full and Turkic mappings are omitted."],
    )
    for cp in range(MAX + 1):
        if gc16[cp] in ("Cn", "Cs", "Co"):
            continue
        mapped = fold(cp, 0)
        if mapped != cp and gc16[mapped] != "Cn":
            lines.append(f"{cp:04X}; C; {mapped:04X};")
    write(path, lines)


def main():
    if unicodedata.unidata_version != "16.0.0":
        sys.exit(f"Python's unicodedata is {unicodedata.unidata_version}, expected 16.0.0")
    icu = Icu()
    node = node_props()
    gc16 = [unicodedata.category(chr(cp)) for cp in range(MAX + 1)]
    gc17 = [icu.value(UCHAR_GENERAL_CATEGORY, cp, U_SHORT_PROPERTY_NAME) for cp in range(MAX + 1)]
    for cp in range(MAX + 1):
        if gc16[cp] not in ("Cn", "Co") and gc16[cp] != gc17[cp] and cp not in GC_CHANGED_IN_17:
            sys.exit(f"U+{cp:04X}: General_Category {gc16[cp]} in 16.0 but {gc17[cp]} in ICU")
    props = {}
    for prop in ICU_PROPS:
        props[prop] = [value_16(icu, prop, cp, gc16[cp]) for cp in range(MAX + 1)]
    # LineBreak.txt gives reserved Extended_Pictographic code points ID; the
    # @missing ranges must cover every one for the defaults above to hold.
    for lo, hi in node["Extended_Pictographic"]:
        for cp in range(lo, hi + 1):
            if gc16[cp] == "Cn" and props["lb"][cp] != "ID":
                sys.exit(f"U+{cp:04X}: reserved Extended_Pictographic outside the ID defaults")
    # Outside the 16.0 scripts, a 17.0 Linker or Consonant was Extend in 16.0
    # when its Grapheme_Cluster_Break is Extend or ZWJ (like U+1039 MYANMAR
    # SIGN VIRAMA), and None otherwise.
    conjunct = set()
    for name in INCB_SCRIPTS:
        for lo, hi in node[f"Script={name}"]:
            conjunct.update(range(lo, hi + 1))
    for cp, value in enumerate(props["incb"]):
        if value in ("Linker", "Consonant") and cp not in conjunct:
            props["incb"][cp] = "Extend" if props["gcb"][cp] in ("Extend", "ZWJ") else "None"
    unexpected = {"E_Base", "E_Base_GAZ", "E_Modifier", "Glue_After_Zwj"}
    for prop in ("gcb", "wb"):
        bad = unexpected.intersection(props[prop])
        if bad:
            sys.exit(f"{prop}: obsolete values from ICU: {sorted(bad)}")

    os.makedirs(DATA, exist_ok=True)
    icu_src = f"macOS ICU (Unicode {icu.version}) restricted to Unicode 16.0.0 code points"
    write_enumerated(
        os.path.join(DATA, "DerivedGeneralCategory.txt"), "DerivedGeneralCategory.txt",
        f"Python {sys.version.split()[0]} unicodedata (UCD {unicodedata.unidata_version})",
        icu, "gc", gc16)
    write_enumerated(
        os.path.join(DATA, "GraphemeBreakProperty.txt"), "GraphemeBreakProperty.txt",
        icu_src, icu, "gcb", props["gcb"])
    write_enumerated(
        os.path.join(DATA, "WordBreakProperty.txt"), "WordBreakProperty.txt",
        icu_src, icu, "wb", props["wb"])
    write_enumerated(
        os.path.join(DATA, "LineBreak.txt"), "LineBreak.txt",
        icu_src + "; Unicode 17.0 HH mapped back to BA", icu, "lb", props["lb"])
    ea = [unicodedata.east_asian_width(chr(cp)) for cp in range(MAX + 1)]
    write_enumerated(
        os.path.join(DATA, "EastAsianWidth.txt"), "EastAsianWidth.txt",
        f"Python {sys.version.split()[0]} unicodedata (UCD {unicodedata.unidata_version})",
        icu, "ea", ea)
    write_enumerated(
        os.path.join(DATA, "DerivedCoreProperties.txt"), "DerivedCoreProperties.txt (InCB only)",
        icu_src, icu, "incb", props["incb"], prop_field="InCB")
    node_src = f"Node regular expressions (ICU {node['icu']}, Unicode {node['unicode']})"
    write_binary(
        os.path.join(DATA, "emoji-data.txt"), "emoji-data.txt (Extended_Pictographic and Emoji_Presentation only)",
        node_src, icu.version, [
            ("Extended_Pictographic", node["Extended_Pictographic"]),
            ("Emoji_Presentation", node["Emoji_Presentation"]),
        ])
    write_binary(
        os.path.join(DATA, "PropList.txt"), "PropList.txt (Ideographic only)",
        node_src, icu.version, [("Ideographic", node["Ideographic"])])
    write_binary(
        os.path.join(DATA, "Scripts.txt"),
        "Scripts.txt (Hiragana, the InCB scripts and the text itemization scripts only)",
        node_src, icu.version,
        [(name, node[f"Script={name}"]) for name in ["Hiragana"] + INCB_SCRIPTS + TEXT_SCRIPTS])
    write_case_mappings(os.path.join(DATA, "UnicodeData.txt"), icu, gc16)
    write_case_folding(os.path.join(DATA, "CaseFolding.txt"), icu, gc16)


if __name__ == "__main__":
    main()
