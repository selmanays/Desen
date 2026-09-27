//! The official Unicode 16.0.0 UAX #29 conformance tests
//! (tools/unicode/import_conformance.py).

use super::{
    grapheme_boundaries, graphemes, is_grapheme_boundary, is_word_boundary, next_grapheme_boundary,
    next_word_boundary, prev_grapheme_boundary, prev_word_boundary, words,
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
