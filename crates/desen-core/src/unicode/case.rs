//! Simple case mapping (Unicode 16.0.0 UnicodeData.txt fields 12 and 13):
//! one character to one character, independent of locale and context, as
//! `input.formatting.case` requires (schema/03 I5).

use super::case_tables::{FOLD, LOWER, UPPER};

fn lookup(table: &[(u32, u32)], c: char) -> char {
    let cp = u32::from(c);
    match table.binary_search_by_key(&cp, |&(from, _)| from) {
        Ok(index) => table.get(index).and_then(|&(_, to)| char::from_u32(to)).unwrap_or(c),
        Err(_) => c,
    }
}

/// Simple_Lowercase_Mapping: `c` itself when it has none.
pub fn simple_lowercase(c: char) -> char {
    lookup(&LOWER, c)
}

/// Simple_Uppercase_Mapping: `c` itself when it has none.
pub fn simple_uppercase(c: char) -> char {
    lookup(&UPPER, c)
}

/// Default simple case folding (Unicode 16.0.0 CaseFolding.txt, C and S).
pub fn simple_case_fold(c: char) -> char {
    lookup(&FOLD, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_and_map_to_chars() {
        for table in [&UPPER[..], &LOWER[..]] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
            assert!(
                table
                    .iter()
                    .all(|&(from, to)| char::from_u32(from).is_some() && char::from_u32(to).is_some())
            );
            assert!(table.iter().all(|&(from, to)| from != to));
        }
    }

    #[test]
    fn simple_mappings_ignore_locale_and_special_casing() {
        assert_eq!(simple_lowercase('I'), 'i', "no Turkish dotless i");
        assert_eq!(simple_uppercase('i'), 'I');
        assert_eq!(simple_lowercase('\u{130}'), 'i', "İ lowercases to i, without the combining dot");
        assert_eq!(simple_uppercase('\u{131}'), 'I', "ı uppercases to I");
        assert_eq!(simple_uppercase('ß'), 'ß', "no one-character uppercase");
        assert_eq!(simple_uppercase('\u{1C5}'), '\u{1C4}', "ǅ");
        assert_eq!(simple_lowercase('\u{1C5}'), '\u{1C6}');
        assert_eq!(simple_lowercase('Σ'), 'σ', "no final sigma");
        assert_eq!(simple_uppercase('ç'), 'Ç');
        assert_eq!(simple_uppercase('ğ'), 'Ğ');
        assert_eq!(simple_uppercase('\u{A7D3}'), '\u{A7D3}', "its capital is new in 17.0");
        assert_eq!(simple_uppercase('1'), '1');
    }

    /// Rust's `char` case data is Unicode 16.0.0 in this toolchain: where
    /// its full mapping is a single character, it is the simple mapping.
    #[test]
    fn agrees_with_rust_where_the_full_mapping_is_one_char() {
        assert_eq!(char::UNICODE_VERSION, (16, 0, 0));
        let one = |mut it: core::iter::Peekable<std::vec::IntoIter<char>>| -> Option<char> {
            let first = it.next()?;
            it.peek().is_none().then_some(first)
        };
        let mut checked = 0;
        for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
            let lower: Vec<char> = c.to_lowercase().collect();
            if let Some(l) = one(lower.into_iter().peekable()) {
                assert_eq!(simple_lowercase(c), l, "lowercase of U+{:04X}", u32::from(c));
                checked += 1;
            }
            let upper: Vec<char> = c.to_uppercase().collect();
            if let Some(u) = one(upper.into_iter().peekable()) {
                assert_eq!(simple_uppercase(c), u, "uppercase of U+{:04X}", u32::from(c));
            }
        }
        assert!(checked > 1_000_000);
    }
}
