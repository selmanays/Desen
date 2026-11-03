// Prints Unicode properties that Node's regular expressions expose from its
// ICU data, as JSON ranges. Node 24 ships ICU 77.1 with Unicode 16.0, so these
// are exact Unicode 16.0.0 values. Used by extract_ucd.py.
// Usage: node tools/unicode/node_props.mjs

const unicode = process.versions.unicode;
if (unicode !== "16.0") {
  throw new Error(`Node's Unicode version is ${unicode}, expected 16.0`);
}

const PROPERTIES = {
  Extended_Pictographic: /^\p{Extended_Pictographic}$/u,
  Emoji_Presentation: /^\p{Emoji_Presentation}$/u,
  Ideographic: /^\p{Ideographic}$/u,
  "Script=Hiragana": /^\p{Script=Hiragana}$/u,
  "Script=Bengali": /^\p{Script=Bengali}$/u,
  "Script=Devanagari": /^\p{Script=Devanagari}$/u,
  "Script=Gujarati": /^\p{Script=Gujarati}$/u,
  "Script=Malayalam": /^\p{Script=Malayalam}$/u,
  "Script=Oriya": /^\p{Script=Oriya}$/u,
  "Script=Telugu": /^\p{Script=Telugu}$/u,
  "Script=Latin": /^\p{Script=Latin}$/u,
  "Script=Greek": /^\p{Script=Greek}$/u,
  "Script=Cyrillic": /^\p{Script=Cyrillic}$/u,
  "Script=Common": /^\p{Script=Common}$/u,
  "Script=Inherited": /^\p{Script=Inherited}$/u,
};

const out = { unicode, icu: process.versions.icu };
for (const [name, re] of Object.entries(PROPERTIES)) {
  const ranges = [];
  let start = -1;
  for (let cp = 0; cp <= 0x110000; cp++) {
    const surrogate = cp >= 0xd800 && cp <= 0xdfff;
    const has = cp < 0x110000 && !surrogate && re.test(String.fromCodePoint(cp));
    if (has && start < 0) start = cp;
    if (!has && start >= 0) {
      ranges.push([start, cp - 1]);
      start = -1;
    }
  }
  out[name] = ranges;
}
process.stdout.write(JSON.stringify(out));
