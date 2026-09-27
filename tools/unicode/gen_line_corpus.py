#!/usr/bin/env python3
"""Write the line break cross-check corpus from macOS ICU.

There is no Unicode 16.0 line break oracle offline. macOS ICU
(/usr/lib/libicucore.dylib) implements the UAX #14 rules of Unicode 17.0; this
script records its line breaks for all pairs of Line_Break class
representatives (adjacent, and with a space or a combining mark between) and
for triples of a smaller set, into
crates/desen-core/src/unicode/testdata/IcuLineCorpus.txt. The Rust tests check
the UAX #14 16.0 implementation against it.

Strings are left out where ICU is known not to give the Unicode 16.0 default
behavior:
- CLDR tailors quotation marks per language: the root and English rules
  treat U+201C..U+201D and U+2018..U+2019 as opening and closing punctuation,
  French treats U+00AB and U+00BB so. Strings with the English quotes are
  broken with the French rules and strings with the French quotes with the
  English rules; strings with both are left out.
- LB20a (a word-initial hyphen before a Hebrew letter) and LB21a (a Hebrew
  letter before a Break_After character such as U+00AD) changed in 17.0 with
  the class HH; strings with a hyphen before a Hebrew letter, or a Hebrew
  letter before a BA character, are left out. Hand-written tests cover them.
The characters' classes are ICU's, like the tables' (tools/unicode/data), so
this checks the rules, not the Line_Break data.

Usage: tools/unicode/gen_line_corpus.py   (macOS only)
"""
import ctypes
import itertools
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "crates/desen-core/src/unicode/testdata/IcuLineCorpus.txt")
UBRK_LINE = 2

# One representative per Line_Break class, with the subclasses the rules
# single out: Pi and Pf quotation marks, East Asian OP/CL/QU, U+2010, U+25CC,
# reserved Extended_Pictographic.
PAIRS = [
    0x000A, 0x000D, 0x0085, 0x000B, 0x0020, 0x200B, 0x2060, 0x00A0, 0x200D, 0x0301,
    0x0021, 0x0029, 0x005D, 0x0028, 0x005B, 0xFF08, 0xFF09, 0x0022, 0x0027, 0x00AB, 0x00BB,
    0x201C, 0x201D, 0x2018, 0x2019, 0x002C, 0x002E, 0x002F, 0x003A, 0x0025, 0x0024, 0x0023,
    0x002D, 0x2010, 0x00AD, 0x2014, 0x00B4, 0x2026, 0xFFFC, 0x0030, 0x0661, 0x0061, 0x05D0,
    0x4E2D, 0x3001, 0x3002, 0x3041, 0x30FC, 0x1100, 0x1161, 0x11A8, 0xAC00, 0xAC01, 0x1F600,
    0x1F466, 0x1F3FB, 0x1F1E6, 0x1FAFF, 0x1B05, 0x1B44, 0x1BC0, 0x1BF2, 0x11003, 0x25CC,
    0x0E01, 0x0E31, 0x3000, 0x2E3A, 0xE000,
]
TRIPLES = [
    0x0020, 0x0301, 0x200D, 0x0028, 0x0029, 0x0022, 0x201C, 0x201D, 0x002C, 0x002F, 0x0024,
    0x0025, 0x0030, 0x0061, 0x002D, 0x05D0, 0x4E2D, 0x3001, 0x1F1E6, 0x00A0, 0x2014, 0x1B05,
    0x1B44, 0x000A,
]
ENGLISH_QUOTES = {0x201C, 0x201D, 0x2018, 0x2019}
FRENCH_QUOTES = {0x00AB, 0x00BB}
HYPHENS = {0x002D, 0x2010}
MARKS = {0x0301, 0x0E31, 0x200D}
HEBREW = {0x05D0}
BREAK_AFTER = {0x00AD, 0x2010}


class Icu:
    def __init__(self):
        self.lib = ctypes.CDLL("/usr/lib/libicucore.dylib")
        lib = self.lib
        lib.ubrk_open.restype = ctypes.c_void_p
        lib.ubrk_open.argtypes = [
            ctypes.c_int, ctypes.c_char_p, ctypes.c_void_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_int)]
        lib.ubrk_setText.argtypes = [
            ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_int)]
        lib.ubrk_first.argtypes = [ctypes.c_void_p]
        lib.ubrk_next.argtypes = [ctypes.c_void_p]
        lib.ubrk_next.restype = ctypes.c_int32
        lib.ubrk_getRuleStatus.argtypes = [ctypes.c_void_p]
        lib.ubrk_getRuleStatus.restype = ctypes.c_int32
        version = (ctypes.c_uint8 * 4)()
        lib.u_getUnicodeVersion(version)
        self.version = ".".join(str(x) for x in version[:3])
        self.iterators = {}
        for locale in (b"en", b"fr"):
            status = ctypes.c_int(0)
            self.iterators[locale] = lib.ubrk_open(UBRK_LINE, locale, None, 0, ctypes.byref(status))
            if status.value > 0:
                sys.exit(f"ubrk_open failed: {status.value}")

    def marks(self, cps, locale):
        """The mark between each two adjacent code points: × ÷ or !."""
        text = "".join(chr(cp) for cp in cps)
        units = text.encode("utf-16-le")
        buffer = ctypes.create_string_buffer(units, len(units))
        status = ctypes.c_int(0)
        iterator = self.iterators[locale]
        self.lib.ubrk_setText(iterator, buffer, len(units) // 2, ctypes.byref(status))
        index = {}
        unit = 0
        for i, cp in enumerate(cps):
            index[unit] = i
            unit += 2 if cp > 0xFFFF else 1
        found = {}
        self.lib.ubrk_first(iterator)
        while True:
            at = self.lib.ubrk_next(iterator)
            if at == -1:
                break
            hard = 100 <= self.lib.ubrk_getRuleStatus(iterator) < 200
            if at in index:
                found[index[at]] = "!" if hard else "÷"
        return [found.get(i, "×") for i in range(1, len(cps))]


def next_base(cps, i):
    """The first code point after index i that is not a combining mark."""
    for cp in cps[i + 1:]:
        if cp not in MARKS:
            return cp
    return None


def locale_for(cps):
    english = any(cp in ENGLISH_QUOTES for cp in cps)
    french = any(cp in FRENCH_QUOTES for cp in cps)
    if english and french:
        return None
    for i, cp in enumerate(cps):
        following = next_base(cps, i)
        if cp in HYPHENS and following in HEBREW:
            return None
        if cp in HEBREW and following in BREAK_AFTER:
            return None
    return b"fr" if english else b"en"


def main():
    icu = Icu()
    strings = []
    for a, b in itertools.product(PAIRS, repeat=2):
        strings += [[a, b], [a, 0x20, b], [a, 0x301, b]]
    strings += [list(t) for t in itertools.product(TRIPLES, repeat=3)]
    lines = [
        "# IcuLineCorpus.txt",
        f"# Line breaks from macOS ICU (Unicode {icu.version}) for Line_Break class",
        "# representatives, as a cross-check of the UAX #14 16.0 rules. Generated by",
        "# tools/unicode/gen_line_corpus.py; do not edit. Unicode License v3",
        "# (tools/unicode/NOTICE). Between two code points: × no break, ÷ allowed,",
        "# ! mandatory. The break at the end of the text is not listed.",
        "",
    ]
    for cps in strings:
        locale = locale_for(cps)
        if locale is None:
            continue
        marks = icu.marks(cps, locale)
        parts = [f"{cps[0]:04X}"]
        for mark, cp in zip(marks, cps[1:]):
            parts += [mark, f"{cp:04X}"]
        lines.append(" ".join(parts))
    with open(OUT, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
