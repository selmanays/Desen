//! The Script property (UAX #24), for the values text shaping itemizes
//! runs by: the scripts with a language system in BUNDLED_FONTS, plus
//! Common and Inherited. Every other script is `Other`.

use super::script_tables::SCRIPTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Script {
    Common,
    Inherited,
    Latin,
    Greek,
    Cyrillic,
    /// Any other script, and Unknown.
    Other,
}

/// The Script value of `c`.
pub fn script(c: char) -> Script {
    let cp = u32::from(c);
    let index = SCRIPTS.partition_point(|&(_, hi, _)| hi < cp);
    match SCRIPTS.get(index) {
        Some(&(lo, _, value)) if lo <= cp => value,
        _ => Script::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_sorted_and_disjoint() {
        assert!(SCRIPTS.windows(2).all(|w| w[0].1 < w[1].0));
        assert!(SCRIPTS.iter().all(|&(lo, hi, _)| lo <= hi));
    }

    #[test]
    fn scripts_of_sample_characters() {
        assert_eq!(script('a'), Script::Latin);
        assert_eq!(script('ğ'), Script::Latin);
        assert_eq!(script('\u{130}'), Script::Latin);
        assert_eq!(script('Ω'), Script::Greek);
        assert_eq!(script('\u{3E2}'), Script::Other, "Coptic letters in the Greek and Coptic block");
        assert_eq!(script('Ж'), Script::Cyrillic);
        assert_eq!(script(' '), Script::Common);
        assert_eq!(script('1'), Script::Common);
        assert_eq!(script('\u{2026}'), Script::Common);
        assert_eq!(script('\u{301}'), Script::Inherited);
        assert_eq!(script('\u{E01}'), Script::Other, "Thai");
        assert_eq!(script('\u{10FFFD}'), Script::Other);
    }
}
