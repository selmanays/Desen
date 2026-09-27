// Writes the differential segmentation corpus the Rust tests compare the
// grapheme and word segmenters against:
// crates/desen-core/src/unicode/testdata/IntlSegmenterCorpus.txt.
//
// The oracle is Intl.Segmenter of Node 24 (ICU 77.1, Unicode 16.0). ICU's
// word segmentation departs from UAX #29 on purpose for the scripts it
// segments with dictionaries (Line_Break SA, Han, Hiragana, Word_Break
// Katakana and Hangul syllables): no word line with two of those characters
// next to each other, or one next to a letter, is compared. Those characters
// are swept in isolated contexts only.
//
// Usage: node tools/unicode/gen_corpus.mjs

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../..");
const DATA = path.join(HERE, "data");
const OUT = path.join(ROOT, "crates/desen-core/src/unicode/testdata/IntlSegmenterCorpus.txt");

if (process.versions.unicode !== "16.0") {
  throw new Error(`Node's Unicode version is ${process.versions.unicode}, expected 16.0`);
}

const graphemeSegmenter = new Intl.Segmenter("en", { granularity: "grapheme" });
const wordSegmenter = new Intl.Segmenter("en", { granularity: "word" });

// Code point sets read from the UCD files in data/ (membership only).
function rangesOf(file, value) {
  const out = [];
  for (const line of fs.readFileSync(path.join(DATA, file), "utf8").split("\n")) {
    const body = line.split("#")[0].trim();
    if (!body) continue;
    const fields = body.split(";").map((f) => f.trim());
    if (value !== null && fields[fields.length - 1] !== value) continue;
    const [lo, hi] = fields[0].split("..").map((x) => parseInt(x, 16));
    out.push([lo, hi ?? lo]);
  }
  return out;
}
const complexContext = rangesOf("LineBreak.txt", "SA");
const katakana = rangesOf("WordBreakProperty.txt", "Katakana");
const wordBreakListed = rangesOf("WordBreakProperty.txt", null);
const inRanges = (ranges, cp) => ranges.some(([lo, hi]) => lo <= cp && cp <= hi);
const HAN_OR_HIRAGANA = /^[\p{Script=Han}\p{Script=Hiragana}]$/u;
const HAN = /^\p{Script=Han}$/u;

function isDictionary(cp) {
  return (
    HAN_OR_HIRAGANA.test(String.fromCodePoint(cp)) ||
    inRanges(complexContext, cp) ||
    inRanges(katakana, cp) ||
    (cp >= 0xac00 && cp <= 0xd7a3)
  );
}

// Han-script characters whose Word_Break is not Other (like U+3005 and the
// marks U+16FF0..U+16FF1) are, in ICU, dictionary characters but no ideographs:
// ICU segments and classifies them its own way, so their word lines are not
// compared at all.
function wordUncomparable(cp) {
  return HAN.test(String.fromCodePoint(cp)) && inRanges(wordBreakListed, cp);
}

// Templates: code points, with X standing for the swept code point. LF
// separates the contexts; both segmenters always break around it.
const X = -1;
const LF = 0x0a;
function template(...contexts) {
  const out = [];
  contexts.forEach((context, i) => {
    if (i > 0) out.push(LF);
    out.push(...context);
  });
  return out;
}
const GRAPHEME_SWEEP = template(
  [X],
  [0x61, X, 0x61],
  [X, X],
  [X, 0x308],
  [0x1f600, 0x200d, X],
  [X, 0x200d, 0x1f600],
  [0x1f600, X, 0x200d, 0x1f600],
  [0x915, 0x94d, X],
  [0x915, X, 0x915],
  [0x915, 0x94d, X, 0x915],
  [0x1100, X],
  [X, 0x1161],
  [X, 0x11a8],
  [0x1f1e6, X],
);
const WORD_SWEEP = template(
  [X],
  [0x61, X, 0x61],
  [0x31, X, 0x31],
  [X, X],
  [0x5d0, X, 0x5d0],
  [0x5d0, X],
  [0x5f, X, 0x5f],
  [0x20, X, 0x20],
  [0x200d, X],
  [X, 0x308],
  [0x1f1e6, X],
  [0x61, X],
  [X, 0x61],
  [0x61, 0x3a, X],
  [0x31, 0x2c, X],
  [X, 0x27],
  [X, 0x22, 0x5d0],
);
const WORD_ISOLATED = template([X], [0x20, X, 0x20]);

function instantiate(tpl, cp) {
  return String.fromCodePoint(...tpl.map((c) => (c === X ? cp : c)));
}

// Boundaries and word-like segment starts as bit sets over code point
// indices (bit i: before the i-th code point; 0 and the end are implied).
function codePointIndex(text) {
  const index = new Map();
  let i = 0;
  for (let u = 0; u < text.length; ) {
    index.set(u, i);
    u += text.codePointAt(u) > 0xffff ? 2 : 1;
    i += 1;
  }
  index.set(text.length, i);
  return index;
}

function graphemeBits(text) {
  const index = codePointIndex(text);
  let bits = 0n;
  for (const { index: u } of graphemeSegmenter.segment(text)) {
    if (u > 0) bits |= 1n << BigInt(index.get(u));
  }
  return bits;
}

function wordBits(text) {
  const index = codePointIndex(text);
  let bits = 0n;
  let like = 0n;
  for (const { index: u, isWordLike } of wordSegmenter.segment(text)) {
    const i = BigInt(index.get(u));
    if (u > 0) bits |= 1n << i;
    if (isWordLike) like |= 1n << i;
  }
  return [bits, like];
}

function hex(cp) {
  return cp.toString(16).toUpperCase().padStart(4, "0");
}

function templateLine(name, tpl) {
  return `@${name} ${tpl.map((c) => (c === X ? "X" : hex(c))).join(" ")}`;
}

function sweep() {
  const lines = [];
  let run = null;
  const flush = () => {
    if (!run) return;
    const range = run.lo === run.hi ? hex(run.lo) : `${hex(run.lo)}..${hex(run.hi)}`;
    lines.push(`${range};${run.key}`);
  };
  for (let cp = 0; cp <= 0x10ffff; cp++) {
    if (cp >= 0xd800 && cp <= 0xdfff) continue;
    const g = graphemeBits(instantiate(GRAPHEME_SWEEP, cp));
    const isolated = isDictionary(cp);
    let word = "-;-;-";
    if (!wordUncomparable(cp)) {
      const [w, l] = wordBits(instantiate(isolated ? WORD_ISOLATED : WORD_SWEEP, cp));
      word = `${isolated ? "i" : "s"};${w.toString(16)};${l.toString(16)}`;
    }
    const key = `${g.toString(16)};${word}`;
    if (run && run.key === key && run.hi === cp - 1) {
      run.hi = cp;
    } else {
      flush();
      run = { lo: cp, hi: cp, key };
    }
  }
  flush();
  return lines;
}

// Explicit strings.
function marked(text, segments) {
  const parts = [];
  for (const { segment } of segments) {
    parts.push([...segment].map((c) => hex(c.codePointAt(0))).join(" × "));
  }
  return parts.length ? `÷ ${parts.join(" ÷ ")} ÷` : "÷";
}

function graphemeLine(text) {
  return `G ${marked(text, graphemeSegmenter.segment(text))}`;
}

function wordLine(text) {
  const segments = [...wordSegmenter.segment(text)];
  const flags = segments.map((s) => (s.isWordLike ? "1" : "0")).join("");
  return `W ${marked(text, segments)} ; ${flags}`;
}

// Whether ICU's dictionary segmentation could touch a word line: a
// dictionary character next to another one or to a letter or digit.
function dictionaryAffected(text) {
  const cps = [...text].map((c) => c.codePointAt(0));
  const wordy = /^[\p{L}\p{N}\p{M}_]$/u;
  for (let i = 0; i < cps.length; i++) {
    if (!isDictionary(cps[i])) continue;
    for (const j of [i - 1, i + 1]) {
      if (j >= 0 && j < cps.length && wordy.test(String.fromCodePoint(cps[j]))) return true;
    }
  }
  return false;
}

// Representatives of the break classes (UAX #29 Tables 2 and 3), with the
// Extended_Pictographic and Indic_Conjunct_Break subclasses.
const GRAPHEME_CLASSES = [
  0x20, 0x0d, 0x0a, 0x01, 0x34f, 0x200d, 0x1f1e6, 0x600, 0x903, 0x1100, 0x1160, 0x11a8, 0xac00, 0xac01,
  0x231a, 0xa9, 0x915, 0x94d, 0x93c, 0x1f3fb, 0x378, 0xe0020,
];
const WORD_CLASSES = [
  0x01, 0x0d, 0x0a, 0x0b, 0x41, 0x3a, 0x2c, 0x2e, 0x30, 0x5f, 0x1f1e6, 0x5d0, 0x22, 0x27, 0x231a, 0x20,
  0xad, 0x300, 0x200d, 0x2018, 0x378, 0x3031,
];

function combinations(classes, length) {
  let out = [[]];
  for (let n = 0; n < length; n++) {
    out = out.flatMap((prefix) => classes.map((c) => [...prefix, c]));
  }
  return out.map((cps) => String.fromCodePoint(...cps));
}

const TEXTS = [
  // Latin and Turkish text with punctuation and numbers.
  "The quick (\"brown\") fox can't jump 32.3 feet, right?",
  "İstanbul'da 1.234,56 TL ödedi; ığüşöç ĞÜŞİÖÇ.",
  "Iı İi — “Merhaba”, dedi. «Ça va?» ‘single’ 'quotes'",
  "e.g. U.S.A. 3.14 3,14 1,000.5 v1.2.3 a1b2 2024-09-27 10:30 +90 (555) 123-4567",
  "snake_case __init__ camelCase kebab-case x_1 _ __ a_́b",
  "don't o'clock rock'n'roll l'été d’accord",
  "email@example.com https://example.com/path?q=1&r=2#frag",
  "a­b soft­hyphen zero​width word⁠joiner nbsp space",
  "tab\there  two  spaces　ideographic em",
  "line\nbreak\r\ncrlf\rcr\u0085nel ls ps\u000bvt\u000cff",
  "combining é à́̂ ́lead",
  "Ελληνικά κείμενο, Кириллица текст. עברית: שלום'ם \"א\"ב",
  "العربية ١٢٣ ۴۵۶ عربى، نص؛ فارسی",
  "हिन्दी क्षत्रिय क्‍ष প্রত্যয় ગુજરાતી ଓଡ଼ିଆ తెలుగు മലയാളം",
  "123abc abc123 12.34.56 ...  ..a a..b",
  "$12.50 12% €5 5€ #hashtag @mention ~tilde^caret",
  "(parens) [brackets] {braces} <angles> 'x' \"y\"",
  // Emoji: ZWJ sequences, modifiers, flags, tags, keycaps.
  "👨‍👩‍👧‍👦 👩🏽‍💻 🧑🏿‍🤝‍🧑🏻 🏳️‍🌈 🏴‍☠️ ❤️‍🔥",
  "👍🏽👍 🇹🇷🇩🇪🇫 🇺🇸🇬🇧 🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f} 1️⃣ #️⃣",
  "😀😃😄 a😀b 😀́ ‍😀 😀‍ a‍😀 ☺︎ ☺️ ©‍😀",
  "🇹́🇷 🇦🇧🇨🇩🇪 🇦‍🇧 x🇦🇧y",
  // Hangul.
  "한국어 텍스트 각 ᄀ가 각ᆨ 각ᅡ",
  // Indic conjuncts (GB9c) with ZWJ, nukta and extends.
  "क्ष क़‍्ष क््ष क्‍ष क्́ष",
  "ক্ষ ક્ષ କ୍ଷ క్ష ക്ഷ क् ्ष",
  // Prepend and spacing marks.
  "؀123 ؀ ؀\n का ൎക",
  // Isolated dictionary-script characters (words of their own).
  "漢 ひ カ 가 ก ລ",
];

function explicit() {
  const lines = [];
  for (const text of [...combinations(GRAPHEME_CLASSES, 3), ...TEXTS]) lines.push(graphemeLine(text));
  for (const text of [...combinations(WORD_CLASSES, 3), ...TEXTS]) {
    if (!dictionaryAffected(text)) lines.push(wordLine(text));
  }
  return lines;
}

const header = [
  "# IntlSegmenterCorpus.txt",
  `# Differential UAX #29 test corpus from Intl.Segmenter: Node ${process.versions.node},`,
  `# ICU ${process.versions.icu}, Unicode ${process.versions.unicode}. Generated by`,
  "# tools/unicode/gen_corpus.mjs; do not edit. Unicode License v3 (tools/unicode/NOTICE).",
  "#",
  "# @grapheme, @word and @word-isolated are templates; X is the swept code point.",
  "# A sweep line `lo..hi;G;m;W;L` holds for every code point in the range: G",
  "# the grapheme boundaries of @grapheme, W the word boundaries and L the",
  "# word-like segment starts of @word (m = s) or @word-isolated (m = i), each a",
  "# hex bit set over code point indices (bit i: before the i-th code point).",
  "# m = - marks code points whose words are not compared (see gen_corpus.mjs).",
  "# `G ÷ 0061 × 0308 ÷` lines give grapheme boundaries; `W ... ; 10` lines word",
  "# boundaries and whether each segment is word-like.",
  "",
  templateLine("grapheme", GRAPHEME_SWEEP),
  templateLine("word", WORD_SWEEP),
  templateLine("word-isolated", WORD_ISOLATED),
  "",
];

const body = [...sweep(), "", ...explicit()];
fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, [...header, ...body].join("\n") + "\n");
