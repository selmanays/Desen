"""Unicode16 bidi INPUT extraction and deterministic Rust table generation.

Root reviews and runs --extract --output-root ARTIFACT_ROOT. No networking,
download, installation or runtime dependency: only Node's already installed
ICU77.1 public C API is read. Ordinary --check never loads ICU or Node.
"""
from pathlib import Path
import argparse
import ctypes as C
import hashlib
import itertools
import json
import re
import shutil
import subprocess
import unicodedata as U

ALIASES = "L R EN ES ET AN CS B S WS ON LRE LRO AL RLE RLO PDF NSM BN FSI LRI RLI PDI".split()
ICU = Path("/opt/homebrew/opt/icu4c@77")
DATA = Path("tools/unicode/data/Bidi16.json")
TABLES = Path("crates/desen-core/src/unicode/bidi_tables.rs")
ORACLE = Path("crates/desen-core/src/unicode/testdata/IcuBidi16.jsonl")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def ranges(values):
    out = []
    start = 0
    value = values[0]
    for index, own in enumerate(values[1:], 1):
        if own != value:
            out.append([start, index - 1, value])
            start, value = index, own
    out.append([start, len(values) - 1, value])
    return out


def installed_icu():
    node = Path(shutil.which("node") or "")
    if not node.is_file():
        raise RuntimeError("existing Node binary unavailable")
    linkage = subprocess.check_output(["/usr/bin/otool", "-L", str(node)], text=True)
    library = ICU / "lib/libicuuc.77.dylib"
    if str(library) not in linkage or "current version 77.1.0" not in linkage:
        raise RuntimeError("actual Node is not linked to approved ICU77.1")
    header = ICU / "include/unicode/uchar.h"
    if '#define U_UNICODE_VERSION "16.0"' not in header.read_text():
        raise RuntimeError("installed ICU header is not Unicode16")
    if U.unidata_version != "16.0.0":
        raise RuntimeError("Python independent Unicode16 crosscheck unavailable")
    lib = C.CDLL(str(library))
    def bind(name, result, arguments):
        fn = getattr(lib, name + "_77")
        fn.restype, fn.argtypes = result, arguments
        return fn
    version = bind("u_getVersion", None, [C.POINTER(C.c_uint8)])
    unicode_version = bind("u_getUnicodeVersion", None, [C.POINTER(C.c_uint8)])
    actual, data = (C.c_uint8 * 4)(), (C.c_uint8 * 4)()
    version(actual)
    unicode_version(data)
    if list(actual) != [77, 1, 0, 0] or list(data) != [16, 0, 0, 0]:
        raise RuntimeError("actual loaded ICU/data version differs")
    provenance = {"unicode": "16.0.0", "ICU": list(actual), "python_ucd": U.unidata_version,
                  "node": str(node), "node_sha256": digest(node), "otool": linkage,
                  "library": str(library), "library_sha256": digest(library),
                  "headers": {str(p): digest(p) for p in
                              [header, ICU / "include/unicode/ubidi.h", ICU / "include/unicode/uversion.h"]}}
    return bind, provenance


def oracle(bind, text, base):
    opened = bind("ubidi_open", C.c_void_p, [])
    close = bind("ubidi_close", None, [C.c_void_p])
    set_para = bind("ubidi_setPara", None,
                    [C.c_void_p, C.POINTER(C.c_uint16), C.c_int32, C.c_uint8,
                     C.POINTER(C.c_uint8), C.POINTER(C.c_int32)])
    get_levels = bind("ubidi_getLevels", C.POINTER(C.c_uint8), [C.c_void_p, C.POINTER(C.c_int32)])
    get_visual = bind("ubidi_getVisualMap", None,
                      [C.c_void_p, C.POINTER(C.c_int32), C.POINTER(C.c_int32)])
    # ICU uses UTF16 code units; Desen public Paragraph offsets are UTF8 bytes.
    encoded = text.encode("utf-16-le")
    units = (C.c_uint16 * (len(encoded) // 2)).from_buffer_copy(encoded)
    unit_to_scalar, scalar_to_unit, byte_offsets = [], [], []
    at = 0
    for index, ch in enumerate(text):
        scalar_to_unit.append(len(unit_to_scalar))
        unit_to_scalar.extend([index] * (2 if ord(ch) > 0xffff else 1))
        byte_offsets.append(at)
        at += len(ch.encode("utf-8"))
    value = opened()
    if not value:
        raise RuntimeError("ubidi_open failed")
    try:
        status = C.c_int32(0)
        set_para(value, units, len(units), base, None, C.byref(status))
        if status.value > 0:
            raise RuntimeError("ubidi_setPara error " + str(status.value))
        levels = get_levels(value, C.byref(status))
        if status.value > 0 or not levels:
            raise RuntimeError("ubidi_getLevels failed")
        scalar_levels = [int(levels[u]) for u in scalar_to_unit]
        for unit, scalar in enumerate(unit_to_scalar):
            if int(levels[unit]) != scalar_levels[scalar]:
                raise RuntimeError("ICU split a scalar's UTF16 level")
        order = (C.c_int32 * len(units))()
        get_visual(value, order, C.byref(status))
        if status.value > 0:
            raise RuntimeError("ubidi_getVisualMap failed")
        visual = []
        for unit in order:
            if unit < 0 or unit >= len(unit_to_scalar):
                raise RuntimeError("unexpected inserted/removed unit in default ICU mapping")
            scalar = unit_to_scalar[unit]
            if not visual or visual[-1] != scalar:
                visual.append(scalar)
        if sorted(visual) != list(range(len(text))):
            raise RuntimeError("ICU scalar visual map is not a permutation")
        return {"text": text, "base": base, "levels": scalar_levels,
                "visual_scalars": visual, "utf8_offsets": byte_offsets,
                "scalar_to_utf16": scalar_to_unit}
    finally:
        close(value)


def extract(root):
    bind, provenance = installed_icu()
    direction = bind("u_charDirection", C.c_int32, [C.c_int32])
    pair = bind("u_getBidiPairedBracket", C.c_int32, [C.c_int32])
    prop = bind("u_getIntPropertyValue", C.c_int32, [C.c_int32, C.c_int32])
    mirror = bind("u_charMirror", C.c_int32, [C.c_int32])
    is_mirrored = bind("u_isMirrored", C.c_int8, [C.c_int32])
    binary = bind("u_hasBinaryProperty", C.c_int8, [C.c_int32, C.c_int32])
    classes, mirrored, controls, brackets, mirrors, representatives = [], [], [], [], [], {}
    for cp in range(0x110000):
        value = int(direction(cp))
        if not 0 <= value < len(ALIASES):
            raise RuntimeError("unknown ICU bidi class")
        classes.append(value)
        python = U.bidirectional(chr(cp))
        if python and python != ALIASES[value]:
            raise RuntimeError(f"independent UCD16 class mismatch U+{cp:04X}: {python}/{ALIASES[value]}")
        if python and U.category(chr(cp)) not in ("Cn", "Cs"):
            representatives.setdefault(value, chr(cp))
        kind = int(prop(cp, 0x1015))  # uchar.h: UCHAR_BIDI_PAIRED_BRACKET_TYPE.
        if kind:
            mate = int(pair(cp))
            # BD16 canonical-equivalent brackets compare as the same bracket.
            canonical = U.normalize("NFD", chr(cp))
            canonical_mate = U.normalize("NFD", chr(mate))
            if len(canonical) != 1 or len(canonical_mate) != 1:
                raise RuntimeError("non-scalar canonical bracket equivalence")
            brackets.append([cp, ord(canonical), ord(canonical_mate), kind])
        mapped = int(mirror(cp))
        if mapped != cp:
            mirrors.append([cp, mapped])
        mirrored.append(bool(is_mirrored(cp)))
        controls.append(bool(binary(cp, 2)))  # uchar.h: UCHAR_BIDI_CONTROL.
    if set(representatives) != set(range(len(ALIASES))):
        raise RuntimeError("missing class witness")
    data = {"unicode": "16.0.0", "aliases": ALIASES, "classes": ranges(classes),
            "brackets": brackets, "mirrors": mirrors,
            "mirrored": [[a, b] for a, b, value in ranges(mirrored) if value],
            "controls": [[a, b] for a, b, value in ranges(controls) if value],
            "provenance": provenance}
    write(root / DATA, json.dumps(data, ensure_ascii=True, indent=2) + "\n")
    cases = set()
    reps = [representatives[n] for n in range(len(ALIASES))]
    for group in itertools.product(reps, repeat=3):
        cases.add("".join(group))
    cases.update(["a\u202eWi\u202cz", "a\u202eb\u2066Wi\u2069c\u202cz",
                  "אבג 12 (ab)", "a\u2068אב 12\u2069z", "a\u2067אב\u2069z",
                  "a\u202eWi\nCD", "a\U0001f600אב\u0301z", "אב(12[ab])גד",
                  "a\u202e" * 127 + "Wi" + "\u202c" * 127,
                  "a\u2067" * 127 + "Wi" + "\u2069" * 127,
                  "(" * 65 + "אב" + ")" * 65])
    lines = [json.dumps(oracle(bind, text, base), ensure_ascii=True)
             for text in sorted(cases) for base in (0, 1)]
    write(root / ORACLE, "\n".join(lines) + "\n")
    generate(root, False)


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x") as f:
        f.write(text)


def generate(root, check):
    data = json.loads((root / DATA).read_text())
    if data["unicode"] != "16.0.0" or data["aliases"] != ALIASES:
        raise RuntimeError("wrong Unicode/class input")
    values = data["classes"]
    if values[0][0] != 0 or values[-1][1] != 0x10ffff or any(
        a[1] + 1 != b[0] for a, b in zip(values, values[1:])
    ):
        raise RuntimeError("incomplete bidi classification input")
    text = "// Generated from checked Unicode16 INPUT by tools/unicode/gen_bidi.py.\n"
    text += "// Input SHA256: " + digest(root / DATA) + "\n"
    for name, key, types in [("CLASSES", "classes", "u32, u32, u8"),
                             ("BRACKETS", "brackets", "u32, u32, u32, u8"),
                             ("MIRRORS", "mirrors", "u32, u32"),
                             ("MIRRORED", "mirrored", "u32, u32"),
                             ("CONTROLS", "controls", "u32, u32")]:
        text += "#[rustfmt::skip]\n"
        text += f"pub(super) static {name}: &[({types})] = &[\n"
        text += "".join("    (" + ", ".join(str(v) for v in row) + "),\n" for row in data[key])
        text += "];\n"
    target = root / TABLES
    if check:
        if target.read_text() != text:
            raise RuntimeError("stale Unicode16 bidi table")
    else:
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-root", type=Path, required=True)
    parser.add_argument("--extract", action="store_true")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.extract and args.check:
        parser.error("--extract and --check are separate operations")
    if args.extract:
        extract(args.output_root)
    else:
        generate(args.output_root, args.check)
