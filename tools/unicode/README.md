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
python3 tools/unicode/extract_ucd.py      # macOS only: rewrite data/ from local sources
python3 tools/unicode/gen_tables.py       # rewrite tables.rs from data/
python3 tools/unicode/gen_tables.py --check   # fail if tables.rs is stale (scripts/check.sh)
```

## Provenance per property

| File in `data/` | Property | Source |
|---|---|---|
| `DerivedGeneralCategory.txt` | General_Category | Python 3.14 `unicodedata` (UCD 16.0.0). Exact. |
| `EastAsianWidth.txt` | East_Asian_Width | Python 3.14 `unicodedata` (UCD 16.0.0), including the 16.0 `@missing` defaults. Exact. |
| `GraphemeBreakProperty.txt` | Grapheme_Cluster_Break | macOS ICU (`/usr/lib/libicucore.dylib`, Unicode 17.0) via ctypes, for code points assigned in 16.0 only. |
| `WordBreakProperty.txt` | Word_Break | macOS ICU, as above. |
| `DerivedCoreProperties.txt` | Indic_Conjunct_Break (only) | macOS ICU, as above. |
| `LineBreak.txt` | Line_Break | macOS ICU, as above, with the 17.0 class HH mapped back to BA (in 16.0 every HH code point was BA). |
| `emoji-data.txt` | Extended_Pictographic (only) | Node 24 (ICU 77.1, Unicode 16.0) regular expression `\p{Extended_Pictographic}`, via `node_props.mjs`. Exact, including reserved code points. |
| `PropList.txt` | Ideographic (only) | Node 24 `\p{Ideographic}`. Exact. |
| `Scripts.txt` | Script=Hiragana (only) | Node 24 `\p{Script=Hiragana}`. Exact. |

How the ICU 17 values are restricted to 16.0 (`value_16` in `extract_ucd.py`):

- A code point assigned in 16.0 (per Python) takes ICU's value. The script
  stops if any such code point has a different General_Category in ICU,
  except U+0295, which moved from Ll to Lo in 17.0 and is a letter either
  way.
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
ICU 17's for 16.0 code points. Apart from the HH split, a code point whose
Line_Break changed between 16.0 and 17.0 would carry its 17.0 value. Replace
`data/LineBreak.txt` with the official UCD 16.0.0 file when it is available
and regenerate.

## Verification

- `import_conformance.py` rebuilds the test lines of the official Unicode
  16.0.0 `GraphemeBreakTest.txt` and `WordBreakTest.txt` into
  `crates/desen-core/src/unicode/testdata/`, from the copy of their cases in
  the unicode-segmentation 1.12.0 crate found in the local Cargo registry
  (its `tests/testdata/mod.rs` is generated from those files and names them).
  The crate is only read for this data; nothing depends on it. The Rust tests
  in `conformance.rs` run every line, and the official files can replace the
  rebuilt ones unchanged.
- There is no local Unicode 16.0 line break oracle; line breaking is tested
  with hand-written cases from the rules of UAX #14 16.0.
