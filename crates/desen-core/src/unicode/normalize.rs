//! Canonical normalization (NFC and NFD, UAX #15) for Unicode 16.0.0.
//!
//! Tables come from `tools/unicode/gen_normalization.py`; Hangul syllables are
//! composed and decomposed algorithmically.

use std::borrow::Cow;

use super::normalize_tables::{COMBINING_CLASSES, COMPOSITIONS, DECOMPOSED, DECOMPOSITIONS};

#[cfg(test)]
std::thread_local! {
    pub(crate) static NFC_FAST_COPY_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

/// Text below U+0300 is always in NFC (the generator checks this).
const NFC_FAST_LIMIT: char = '\u{300}';

/// The canonical combining class of `c`.
pub fn combining_class(c: char) -> u8 {
    let cp = c as u32;
    match COMBINING_CLASSES.binary_search_by(|&(first, last, _)| {
        if last < cp {
            core::cmp::Ordering::Less
        } else if first > cp {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    }) {
        Ok(index) => COMBINING_CLASSES.get(index).map_or(0, |&(_, _, class)| class),
        Err(_) => 0,
    }
}

fn push_decomposed(c: char, out: &mut Vec<char>) {
    let cp = c as u32;
    if (S_BASE..S_BASE + S_COUNT).contains(&cp) {
        let index = cp - S_BASE;
        let l = L_BASE + index / N_COUNT;
        let v = V_BASE + (index % N_COUNT) / T_COUNT;
        let t = T_BASE + index % T_COUNT;
        out.extend(char::from_u32(l));
        out.extend(char::from_u32(v));
        if t != T_BASE {
            out.extend(char::from_u32(t));
        }
        return;
    }
    let decomposed = DECOMPOSITIONS
        .binary_search_by_key(&cp, |&(key, _, _)| key)
        .ok()
        .and_then(|index| DECOMPOSITIONS.get(index))
        .and_then(|&(_, start, length)| {
            let start = usize::from(start);
            DECOMPOSED.get(start..start + usize::from(length))
        });
    match decomposed {
        Some(chars) => out.extend(chars.iter().filter_map(|&d| char::from_u32(d))),
        None => out.push(c),
    }
}

/// Sorts every run of non-starters by combining class, stably.
fn canonical_order(chars: &mut [char]) {
    let mut start = 0;
    while start < chars.len() {
        let run_end = chars[start..]
            .iter()
            .position(|&c| combining_class(c) == 0)
            .map_or(chars.len(), |offset| start + offset);
        if run_end > start + 1 {
            chars[start..run_end].sort_by_key(|&c| combining_class(c));
        }
        start = run_end + 1;
    }
}

fn decompose(text: &str) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        push_decomposed(c, &mut out);
    }
    canonical_order(&mut out);
    out
}

fn compose_pair(first: char, second: char) -> Option<char> {
    let (a, b) = (first as u32, second as u32);
    if (L_BASE..L_BASE + L_COUNT).contains(&a) && (V_BASE..V_BASE + V_COUNT).contains(&b) {
        return char::from_u32(S_BASE + ((a - L_BASE) * V_COUNT + (b - V_BASE)) * T_COUNT);
    }
    if (S_BASE..S_BASE + S_COUNT).contains(&a)
        && (a - S_BASE).is_multiple_of(T_COUNT)
        && (T_BASE + 1..T_BASE + T_COUNT).contains(&b)
    {
        return char::from_u32(a + (b - T_BASE));
    }
    COMPOSITIONS
        .binary_search_by_key(&(a, b), |&(x, y, _)| (x, y))
        .ok()
        .and_then(|index| COMPOSITIONS.get(index))
        .and_then(|&(_, _, composite)| char::from_u32(composite))
}

fn compose(chars: &mut Vec<char>) {
    let mut starter: Option<usize> = None;
    let mut last_class: Option<u8> = None;
    let mut write = 0;
    for read in 0..chars.len() {
        let c = chars[read];
        let class = combining_class(c);
        if let Some(s) = starter {
            // Blocked when a character between the starter and `c` has class
            // 0 or a class at least as high as `c`'s.
            let blocked = match last_class {
                None => false,
                Some(last) => last == 0 || last >= class,
            };
            if !blocked && let Some(composite) = compose_pair(chars[s], c) {
                chars[s] = composite;
                continue;
            }
        }
        if class == 0 {
            starter = Some(write);
            last_class = None;
        } else {
            last_class = Some(class);
        }
        chars[write] = c;
        write += 1;
    }
    chars.truncate(write);
}

/// NFD: the canonical decomposition of `text`.
pub fn nfd(text: &str) -> String {
    if text.is_ascii() {
        return text.to_string();
    }
    decompose(text).into_iter().collect()
}

/// NFC: the canonical composition of `text`.
pub fn nfc(text: &str) -> String {
    match nfc_borrowed(text) {
        Cow::Borrowed(text) => {
            #[cfg(test)]
            NFC_FAST_COPY_BYTES.with(|bytes| bytes.set(bytes.get() + text.len()));
            text.to_string()
        }
        Cow::Owned(text) => text,
    }
}

/// Borrows text only when the existing fast check proves it is NFC.
pub(crate) fn nfc_borrowed(text: &str) -> Cow<'_, str> {
    if is_nfc_fast(text) {
        return Cow::Borrowed(text);
    }
    let mut chars = decompose(text);
    compose(&mut chars);
    Cow::Owned(chars.into_iter().collect())
}

/// True when `text` is certainly NFC without normalizing it.
fn is_nfc_fast(text: &str) -> bool {
    text.chars().all(|c| c < NFC_FAST_LIMIT)
}

/// True when `text` is in NFC.
pub fn is_nfc(text: &str) -> bool {
    is_nfc_fast(text) || nfc(text) == text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_and_decomposes_latin() {
        assert_eq!(nfc("e\u{301}"), "\u{E9}");
        assert_eq!(nfd("\u{E9}"), "e\u{301}");
        assert_eq!(nfc("\u{212B}"), "\u{C5}");
        assert_eq!(nfd("\u{1E69}"), "s\u{323}\u{307}");
        assert_eq!(nfc("s\u{307}\u{323}"), "\u{1E69}");
    }

    #[test]
    fn handles_hangul() {
        assert_eq!(nfd("\u{AC01}"), "\u{1100}\u{1161}\u{11A8}");
        assert_eq!(nfc("\u{1100}\u{1161}\u{11A8}"), "\u{AC01}");
        assert_eq!(nfc("\u{1100}\u{1161}"), "\u{AC00}");
    }

    #[test]
    fn keeps_exclusions_decomposed() {
        // U+0958 is a composition exclusion.
        assert_eq!(nfc("\u{915}\u{93C}"), "\u{915}\u{93C}");
        assert_eq!(nfc("\u{958}"), "\u{915}\u{93C}");
    }

    #[test]
    fn classes() {
        assert_eq!(combining_class('a'), 0);
        assert_eq!(combining_class('\u{301}'), 230);
        assert_eq!(combining_class('\u{316}'), 220);
    }
}
