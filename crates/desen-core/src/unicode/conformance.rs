//! Segmentation conformance: the official Unicode 16.0.0 UAX #29 tests
//! (tools/unicode/import_conformance.py), the differential corpus from
//! `Intl.Segmenter` (tools/unicode/gen_corpus.mjs), and the UAX #14
//! cross-check against macOS ICU (tools/unicode/gen_line_corpus.py).

use super::props::{
    grapheme_break, indic_conjunct_break, is_complex_context, is_extended_pictographic,
    is_ideographic_or_hiragana, word_break,
};
use super::{
    BreakKind, grapheme_boundaries, graphemes, is_grapheme_boundary, is_word_boundary,
    line_break_opportunities, next_grapheme_boundary, next_word_boundary, prev_grapheme_boundary,
    prev_word_boundary, words,
};

/// A test line `÷ 0020 × 0308 ÷ 0020 ÷`: the text and its boundaries as
/// byte offsets.
fn parse(line: &str) -> Option<(String, Vec<usize>)> {
    let body = line.split('#').next().unwrap_or_default().trim();
    if body.is_empty() {
        return None;
    }
    let mut text = String::new();
    let mut boundaries = Vec::new();
    for token in body.split_whitespace() {
        match token {
            "÷" => boundaries.push(text.len()),
            "×" => {}
            hex => text.push(char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap()),
        }
    }
    Some((text, boundaries))
}

/// Checks the random-access functions against the boundary list.
fn check_random_access(
    text: &str,
    all: &[usize],
    is_boundary: fn(&str, usize) -> bool,
    next: fn(&str, usize) -> Option<usize>,
    prev: fn(&str, usize) -> Option<usize>,
) {
    for offset in 0..=text.len() {
        if text.is_char_boundary(offset) {
            assert_eq!(is_boundary(text, offset), all.contains(&offset), "{text:?} at {offset}");
        }
        let expected_next = all.iter().copied().find(|&b| b > offset);
        assert_eq!(next(text, offset), expected_next, "next in {text:?} from {offset}");
        let expected_prev = all.iter().copied().rev().find(|&b| b < offset);
        assert_eq!(prev(text, offset), expected_prev, "prev in {text:?} from {offset}");
    }
}

#[test]
fn grapheme_break_test() {
    let mut count = 0;
    for line in include_str!("testdata/GraphemeBreakTest.txt").lines() {
        let Some((text, expected)) = parse(line) else { continue };
        let actual: Vec<usize> = grapheme_boundaries(&text).collect();
        assert_eq!(actual, expected, "{line}");
        let backward: Vec<usize> = graphemes(&text).rev().map(|(offset, _)| offset).collect();
        let forward: Vec<usize> = graphemes(&text).map(|(offset, _)| offset).collect();
        assert_eq!(backward.into_iter().rev().collect::<Vec<_>>(), forward, "{line}");
        check_random_access(
            &text,
            &expected,
            is_grapheme_boundary,
            next_grapheme_boundary,
            prev_grapheme_boundary,
        );
        count += 1;
    }
    assert!(count > 1000, "{count}");
}

#[test]
fn word_break_test() {
    let mut count = 0;
    for line in include_str!("testdata/WordBreakTest.txt").lines() {
        let Some((text, expected)) = parse(line) else { continue };
        let mut actual = vec![0];
        actual.extend(words(&text).map(|segment| segment.end()));
        assert_eq!(actual, expected, "{line}");
        check_random_access(&text, &expected, is_word_boundary, next_word_boundary, prev_word_boundary);
        count += 1;
    }
    assert!(count > 1800, "{count}");
}

/// A template line `@name 0061 X 0061`: `None` stands for the swept code
/// point.
fn template(line: &str) -> Vec<Option<char>> {
    line.split_whitespace()
        .skip(1)
        .map(|token| match token {
            "X" => None,
            hex => Some(char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap()),
        })
        .collect()
}

fn instantiate(template: &[Option<char>], c: char) -> String {
    template.iter().map(|slot| slot.unwrap_or(c)).collect()
}

/// The code point index of each byte offset that starts a character.
fn index_of(text: &str, offset: usize) -> usize {
    text.get(..offset).unwrap().chars().count()
}

/// Inner boundaries as a bit set over code point indices.
fn bits(text: &str, offsets: impl Iterator<Item = usize>) -> u128 {
    offsets
        .filter(|&offset| offset > 0 && offset < text.len())
        .fold(0, |set, offset| set | 1u128 << index_of(text, offset))
}

fn grapheme_bits(text: &str) -> u128 {
    bits(text, grapheme_boundaries(text))
}

/// Word boundaries and word-like segment starts as bit sets.
fn word_bits(text: &str) -> (u128, u128) {
    let boundaries = bits(text, words(text).map(|segment| segment.end()));
    let like = words(text)
        .filter(|segment| segment.word_like)
        .fold(0, |set, segment| set | 1u128 << index_of(text, segment.offset));
    (boundaries, like)
}

fn hex_bits(field: &str) -> u128 {
    u128::from_str_radix(field, 16).unwrap()
}

/// Every code point in the sweep ranges, and every explicit line, against
/// `Intl.Segmenter` (tools/unicode/gen_corpus.mjs).
#[test]
fn intl_segmenter_corpus() {
    let mut templates = std::collections::BTreeMap::new();
    let (mut swept, mut explicit) = (0, 0);
    let mut failures = Vec::new();
    for line in include_str!("testdata/IntlSegmenterCorpus.txt").lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('@') {
            let name = rest.split_whitespace().next().unwrap();
            templates.insert(name.to_string(), template(line));
        } else if let Some(rest) = line.strip_prefix("G ") {
            let (text, expected) = parse(rest).unwrap();
            let actual: Vec<usize> = grapheme_boundaries(&text).collect();
            if actual != expected {
                failures.push(format!("{line}: got {actual:?}"));
            }
            explicit += 1;
        } else if let Some(rest) = line.strip_prefix("W ") {
            let (marked, flags) = rest.rsplit_once(" ; ").unwrap();
            let (text, expected) = parse(marked).unwrap();
            let mut actual = vec![0];
            actual.extend(words(&text).map(|segment| segment.end()));
            let actual_flags: String =
                words(&text).map(|segment| if segment.word_like { '1' } else { '0' }).collect();
            if actual != expected || actual_flags != flags {
                failures.push(format!("{line}: got {actual:?} {actual_flags}"));
            }
            explicit += 1;
        } else {
            let fields: Vec<&str> = line.split(';').collect();
            let [range, g, mode, w, l] = fields[..] else { panic!("{line}") };
            let (lo, hi) = range.split_once("..").unwrap_or((range, range));
            let (lo, hi) = (u32::from_str_radix(lo, 16).unwrap(), u32::from_str_radix(hi, 16).unwrap());
            let word_template = match mode {
                "s" => Some(&templates["word"]),
                "i" => Some(&templates["word-isolated"]),
                _ => None,
            };
            let mut checked = Vec::new();
            for cp in lo..=hi {
                let c = char::from_u32(cp).unwrap();
                swept += 1;
                // Code points with the same properties segment alike, so
                // each distinct signature in a range is checked once.
                let signature = (
                    grapheme_break(c),
                    indic_conjunct_break(c),
                    is_extended_pictographic(c),
                    word_break(c),
                    is_ideographic_or_hiragana(c),
                    is_complex_context(c),
                );
                if checked.contains(&signature) {
                    continue;
                }
                checked.push(signature);
                let actual = grapheme_bits(&instantiate(&templates["grapheme"], c));
                if actual != hex_bits(g) {
                    failures.push(format!("U+{cp:04X} graphemes: got {actual:x}, expected {g}"));
                }
                let Some(word_template) = word_template else { continue };
                let (actual_w, actual_l) = word_bits(&instantiate(word_template, c));
                if (actual_w, actual_l) != (hex_bits(w), hex_bits(l)) {
                    failures
                        .push(format!("U+{cp:04X} words: got {actual_w:x};{actual_l:x}, expected {w};{l}"));
                }
            }
        }
    }
    let shown: Vec<&String> = failures.iter().take(400).collect();
    assert!(failures.is_empty(), "{} failures:\n{shown:#?}", failures.len());
    assert_eq!(swept, 0x110000 - 0x800);
    assert!(explicit > 10_000, "{explicit}");
}

/// Line breaks between every two adjacent code points against ICU, which
/// left out the strings where its rules are not Unicode 16.0's.
#[test]
fn icu_line_corpus() {
    let mut count = 0;
    let mut failures = Vec::new();
    for line in include_str!("testdata/IcuLineCorpus.txt").lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut text = String::new();
        let mut expected = Vec::new();
        for token in line.split_whitespace() {
            match token {
                "×" | "÷" | "!" => expected.push((text.len(), token)),
                hex => text.push(char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap()),
            }
        }
        let opportunities = line_break_opportunities(&text);
        let actual: Vec<(usize, &str)> = expected
            .iter()
            .map(|&(offset, _)| {
                let found = opportunities.iter().find(|o| o.offset == offset);
                let mark = match found.map(|o| o.kind) {
                    Some(BreakKind::Mandatory) => "!",
                    Some(BreakKind::Allowed) => "÷",
                    None => "×",
                };
                (offset, mark)
            })
            .collect();
        if actual != expected {
            failures.push(format!("{line}: got {actual:?}"));
        }
        count += 1;
    }
    let shown: Vec<&String> = failures.iter().take(100).collect();
    assert!(failures.is_empty(), "{} failures:\n{shown:#?}", failures.len());
    assert!(count > 25_000, "{count}");
}

/// SplitMix64, for reproducible random texts.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Random texts from characters every rule cares about keep the API's
/// invariants and never panic.
#[test]
fn random_texts_keep_invariants() {
    use super::{next_word_end, next_word_start, prev_word_start, word_at};
    const POOL: &[char] = &[
        'a',
        'Z',
        'ı',
        'İ',
        '1',
        '٣',
        ' ',
        '\u{3000}',
        '\t',
        '\r',
        '\n',
        '\u{85}',
        '\u{2028}',
        '.',
        ',',
        ':',
        '\'',
        '"',
        '“',
        '”',
        '«',
        '»',
        '(',
        ')',
        '[',
        '!',
        '?',
        '-',
        '\u{2010}',
        '\u{AD}',
        '_',
        '$',
        '%',
        '/',
        '…',
        '—',
        '\u{A0}',
        '\u{200B}',
        '\u{2060}',
        '\u{200D}',
        '\u{301}',
        '\u{308}',
        '\u{FE0F}',
        '\u{600}',
        '\u{903}',
        '\u{915}',
        '\u{94D}',
        '\u{937}',
        '\u{5D0}',
        '\u{E01}',
        '\u{E31}',
        '\u{1100}',
        '\u{1161}',
        '\u{11A8}',
        '\u{AC00}',
        '中',
        'ひ',
        'カ',
        'ー',
        '😀',
        '👍',
        '\u{1F3FD}',
        '\u{1F1F9}',
        '\u{1F1F7}',
        '\u{E0067}',
        '\u{E007F}',
        '\u{1B05}',
        '\u{1B44}',
        '\u{25CC}',
        '\u{FFFC}',
        '\u{378}',
        '\u{E000}',
        '\u{10FFFF}',
        '\u{1FAFF}',
    ];
    let mut random = Random(0x5EED);
    for _ in 0..2000 {
        let len = random.below(24);
        let text: String = (0..len).map(|_| POOL[random.below(POOL.len())]).collect();

        let clusters: Vec<(usize, &str)> = graphemes(&text).collect();
        assert_eq!(clusters.iter().map(|(_, g)| *g).collect::<String>(), text);
        let mut backward: Vec<(usize, &str)> = graphemes(&text).rev().collect();
        backward.reverse();
        assert_eq!(backward, clusters, "{text:?}");
        let mut grapheme_all: Vec<usize> = clusters.iter().map(|(offset, _)| *offset).collect();
        grapheme_all.push(text.len());
        grapheme_all.dedup();
        check_random_access(
            &text,
            &grapheme_all,
            is_grapheme_boundary,
            next_grapheme_boundary,
            prev_grapheme_boundary,
        );

        let segments: Vec<_> = words(&text).collect();
        assert_eq!(segments.iter().map(|s| s.text).collect::<String>(), text);
        let mut word_all = vec![0];
        word_all.extend(segments.iter().map(|s| s.end()));
        word_all.dedup();
        check_random_access(&text, &word_all, is_word_boundary, next_word_boundary, prev_word_boundary);
        for offset in 0..=text.len() + 1 {
            if let Some(segment) = word_at(&text, offset) {
                let at = offset.min(text.len() - 1);
                assert!(segment.offset <= at && at < segment.end(), "{text:?} {offset}");
            }
            let starts = segments.iter().filter(|s| s.word_like).map(|s| s.offset);
            let prev =
                starts.clone().filter(|&start| start < offset.min(text.len())).next_back().unwrap_or(0);
            assert_eq!(prev_word_start(&text, offset), prev, "{text:?} {offset}");
            let ends = segments.iter().filter(|s| s.word_like).map(|s| s.end());
            let next_end = ends.clone().find(|&end| end > offset).unwrap_or(text.len());
            assert_eq!(next_word_end(&text, offset), next_end, "{text:?} {offset}");
            let next_start = starts.clone().find(|&start| start > offset).unwrap_or(text.len());
            assert_eq!(next_word_start(&text, offset), next_start, "{text:?} {offset}");
        }

        let breaks = line_break_opportunities(&text);
        if text.is_empty() {
            assert!(breaks.is_empty());
            continue;
        }
        assert!(breaks.windows(2).all(|pair| pair[0].offset < pair[1].offset), "{text:?}");
        assert!(breaks.iter().all(|b| b.offset > 0 && text.is_char_boundary(b.offset)), "{text:?}");
        let last = breaks.last().unwrap();
        assert_eq!((last.offset, last.kind), (text.len(), BreakKind::Mandatory));
    }
}
