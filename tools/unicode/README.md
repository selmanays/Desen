# Unicode data tools

The engine pins Unicode 16.0.0 (spec 07 §14.10). The official UCD 16.0.0
files are not available offline, so `extract_ucd.py` rebuilds the subset the
engine needs from local sources, in the official file formats, under
`data/`. `gen_tables.py` reads only those files and writes the Rust tables
`crates/desen-core/src/unicode/tables.rs` (sorted, non-overlapping code point
ranges searched with a binary search). Any file in `data/` can be replaced by
the official UCD 16.0.0 file of the same name without code changes: the
parser reads `range ; value` and `range ; property ; value` lines and applies
`# @missing:` lines first, in file order.

The data is under the Unicode License v3; see `NOTICE`.

## Commands

```
python3 tools/unicode/extract_ucd.py         # macOS only: rewrite data/ from local sources
python3 tools/unicode/gen_tables.py          # rewrite tables.rs from data/
python3 tools/unicode/gen_tables.py --check  # fail if tables.rs is stale (scripts/check.sh)
python3 tools/unicode/gen_text_tables.py      # rewrite case_tables.rs and script_tables.rs from data/
python3 tools/unicode/gen_text_tables.py --check
python3 tools/unicode/import_conformance.py  # rebuild the official UAX #29 test lines
node tools/unicode/gen_corpus.mjs            # rebuild the Intl.Segmenter corpus (Node 24)
python3 tools/unicode/gen_line_corpus.py     # macOS only: rebuild the ICU line break corpus
```

The test data lives in `crates/desen-core/src/unicode/testdata/`.

## Provenance per property

| File in `data/` | Property | Source |
|---|---|---|
| `DerivedGeneralCategory.txt` | General_Category | Python 3.14 `unicodedata` (UCD 16.0.0). Exact. |
| `EastAsianWidth.txt` | East_Asian_Width | Python 3.14 `unicodedata` (UCD 16.0.0), including the 16.0 `@missing` defaults. Exact. |
| `GraphemeBreakProperty.txt` | Grapheme_Cluster_Break | macOS ICU (`/usr/lib/libicucore.dylib`, Unicode 17.0) via ctypes, for code points assigned in 16.0 only. |
| `WordBreakProperty.txt` | Word_Break | macOS ICU, as above. |
| `DerivedCoreProperties.txt` | Indic_Conjunct_Break (only) | macOS ICU, as above, with Linker and Consonant kept only in the six 16.0 scripts (see below). |
| `LineBreak.txt` | Line_Break | macOS ICU, as above, with the 17.0 class HH mapped back to BA (in 16.0 every HH code point was BA). |
| `emoji-data.txt` | Extended_Pictographic and Emoji_Presentation (only) | Node 24 (ICU 77.1, Unicode 16.0) regular expression `\p{Extended_Pictographic}`, via `node_props.mjs`. Exact, including reserved code points. |
| `PropList.txt` | Ideographic (only) | Node 24 `\p{Ideographic}`. Exact. |
| `Scripts.txt` | Script: Hiragana, Bengali, Devanagari, Gujarati, Malayalam, Oriya, Telugu; and Latin, Greek, Cyrillic, Common, Inherited for text itemization (only) | Node 24 `\p{Script=…}`. Exact. |
| `UnicodeData.txt` | Simple_Uppercase_Mapping and Simple_Lowercase_Mapping (fields 12 and 13 only) | macOS ICU `u_toupper` and `u_tolower` via ctypes, for code points assigned in 16.0 and mapping to code points assigned in 16.0 (17.0 added U+A7D2, the capital of U+A7D3). Checked against Python 3.14 `str.upper`/`str.lower` (UCD 16.0.0) wherever those return one character: the simple and full mappings differ only in SpecialCasing.txt, whose unconditional entries map to several characters. `case.rs` tests them again against Rust's `char` case data (Unicode 16.0.0 in the pinned toolchain). |
| `CaseFolding.txt` | Default simple case folding (C and S mappings) | macOS ICU `u_foldCase` with default options via ctypes, restricted to code points and destinations assigned in 16.0. Full and Turkic mappings are omitted. |

How the ICU 17 values are restricted to 16.0 (`value_16` in `extract_ucd.py`):

- A code point assigned in 16.0 (per Python) takes ICU's value. The script
  stops if any such code point has a different General_Category in ICU,
  except U+0295, which moved from Ll to Lo in 17.0 and is a letter either
  way.
- `CHANGED_IN_17` lists assigned code points whose break property changed in
  17.0, with their 16.0 value. The `Intl.Segmenter` corpus (below) found
  them: U+11A3A ZANABAZAR SQUARE CLUSTER-INITIAL LETTER RA is
  Grapheme_Cluster_Break Prepend in 16.0, and U+00B8 CEDILLA is Word_Break
  Other in 16.0 (ALetter in ICU 17).
- Indic_Conjunct_Break Linker and Consonant exist in 16.0 only for Bengali,
  Devanagari, Gujarati, Malayalam, Oriya and Telugu; 17.0 added scripts such
  as Myanmar. Elsewhere a 17.0 Linker or Consonant becomes Extend when its
  Grapheme_Cluster_Break is Extend or ZWJ (U+1039 MYANMAR SIGN VIRAMA joins
  as Extend in 16.0) and None otherwise. The corpus confirms this for every
  code point.
- A code point unassigned in 16.0 takes the 16.0 `@missing` default of its
  file (listed in `MISSING`), whatever ICU says: Other for the break
  properties, XX for Line_Break except the ID ranges (CJK blocks,
  U+1F000..U+1FAFF, U+1FC00..U+1FFFD) and PR for U+20A0..U+20CF, None for
  Indic_Conjunct_Break. The reserved Default_Ignorable_Code_Point ranges are
  Grapheme_Cluster_Break Control, as GraphemeBreakProperty.txt lists them.
  ICU is not consulted here because 17.0 changed reserved code points: for
  example the reserved Extended_Pictographic code points in U+1F800..U+1F8FF
  have Line_Break XX in ICU 17 but ID (their `@missing` default) in 16.0.
  The script checks that every reserved Extended_Pictographic code point of
  16.0 falls in an ID default range.
- Private-use code points take the UCD values (Apple's ICU gives some of
  them its own properties).
- ICU values that no longer exist in 16.0 (E_Base, E_Modifier, Glue_After_Zwj)
  stop the script.

Line_Break is the one property with no Unicode 16.0 oracle: its values are
ICU 17's for code points assigned in 16.0. Apart from the HH split, a code
point whose Line_Break changed between 16.0 and 17.0 carries its 17.0 value
(the corpus found such changes for the other break properties, so some are
likely). Replace `data/LineBreak.txt` with the official UCD 16.0.0 file when
it is available and regenerate.

## Verification

- `import_conformance.py` rebuilds the test lines of the official Unicode
  16.0.0 `GraphemeBreakTest.txt` and `WordBreakTest.txt` into
  `crates/desen-core/src/unicode/testdata/`, from the copy of their cases in
  the unicode-segmentation 1.12.0 crate found in the local Cargo registry
  (its `tests/testdata/mod.rs` is generated from those files and names them).
  The crate is only read for this data; nothing depends on it. The Rust tests
  in `conformance.rs` run every line, and the official files can replace the
  rebuilt ones unchanged.
- `gen_corpus.mjs` writes `IntlSegmenterCorpus.txt` there from Node's
  `Intl.Segmenter` (ICU 77.1, Unicode 16.0): every code point in fixed
  templates of contexts (compressed into ranges with equal results), all
  triples of break class representatives, emoji ZWJ, modifier, flag, tag and
  keycap sequences, Hangul, Indic conjuncts, and Latin, Turkish and other
  text with punctuation and numbers. Grapheme boundaries, word boundaries
  and `isWordLike` are compared exactly. ICU departs from UAX #29 on purpose
  for scripts it segments with dictionaries (Line_Break SA, Han, Hiragana,
  Katakana, Hangul syllables): those characters are swept only in isolated
  contexts, explicit word lines that put one next to a letter or digit are
  left out, and the Han characters whose Word_Break is not Other (U+3005,
  U+303B, U+16FE3, U+16FF0, U+16FF1) have no word comparison.
- There is no local Unicode 16.0 line break oracle. Line breaking is tested
  with hand-written cases from the rules of UAX #14 16.0 (in `line.rs`), and
  cross-checked against macOS ICU, whose rules are Unicode 17.0's:
  `gen_line_corpus.py` writes `IcuLineCorpus.txt` with ICU's breaks for all
  pairs of Line_Break class representatives (adjacent, and with a space or a
  combining mark between) and triples of a smaller set, about 28,000
  strings. It leaves out the strings where ICU is known to differ from the
  16.0 default rules: CLDR's per-language quotation mark tailoring (English
  treats U+201C/U+201D/U+2018/U+2019 as opening and closing punctuation,
  French U+00AB/U+00BB), and LB21a, which names HY and HH in 17.0 where
  16.0 names HY and BA (a Hebrew letter before U+00AD). Over about 340,000
  strings these were the only differences, apart from LB20a before a Hebrew
  letter, where the implementation now follows ICU (see `line.rs`). The
  cross-check validates the rules only: the classes on both sides are ICU's.


## Unicode16 bidirectional input

`gen_bidi.py --extract --output-root /absolute/empty/stage` reads only the
already installed Node-linked ICU77.1 public C API. It requires actual ICU
77.1.0.0, Unicode16.0.0.0 and Python unicodedata16.0.0, cross-checks every
assigned Bidi_Class, and records the actual binary/header hashes and linkage.
It neither downloads nor installs anything. Extraction writes into a new
explicit stage and never overwrites existing evidence.

The generated `data/Bidi16.json` includes the complete Bidi_Class ranges,
canonical bracket pairs, mirror characters, Bidi_Mirrored and Bidi_Control.
The runtime uses generated Rust constants and has no ICU or Node dependency.
`python3 -B tools/unicode/gen_bidi.py --output-root . --check` deterministically
checks `bidi_tables.rs` from this checked-in input without loading ICU. Omitting
`--check` refreshes that generated source after an intentional input update.

`IcuBidi16.jsonl` is a local differential corpus of all23class representative
triples with both supplied paragraph bases and explicit isolate/override/
bracket/supplementary/depth cases. It records UTF8 byte/scalar/UTF16 mappings.
It is not the official full UAX9 BidiTest conformance suite and does not by
itself prove font shaping, glyph mirroring, caret or line-fragment behavior.
