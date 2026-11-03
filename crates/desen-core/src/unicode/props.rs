//! Character property lookups over the generated Unicode 16.0.0 tables.

use core::cmp::Ordering;

use super::tables;

/// The General_Category property (UAX #44 §5.7.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum GeneralCategory {
    /// Uppercase letter.
    Lu,
    /// Lowercase letter.
    Ll,
    /// Titlecase letter.
    Lt,
    /// Modifier letter.
    Lm,
    /// Other letter.
    Lo,
    /// Nonspacing mark.
    Mn,
    /// Spacing mark.
    Mc,
    /// Enclosing mark.
    Me,
    /// Decimal number.
    Nd,
    /// Letter number.
    Nl,
    /// Other number.
    No,
    /// Connector punctuation.
    Pc,
    /// Dash punctuation.
    Pd,
    /// Open punctuation.
    Ps,
    /// Close punctuation.
    Pe,
    /// Initial quote punctuation.
    Pi,
    /// Final quote punctuation.
    Pf,
    /// Other punctuation.
    Po,
    /// Math symbol.
    Sm,
    /// Currency symbol.
    Sc,
    /// Modifier symbol.
    Sk,
    /// Other symbol.
    So,
    /// Space separator.
    Zs,
    /// Line separator.
    Zl,
    /// Paragraph separator.
    Zp,
    /// Control.
    Cc,
    /// Format.
    Cf,
    /// Surrogate.
    Cs,
    /// Private use.
    Co,
    /// Unassigned.
    Cn,
}

impl GeneralCategory {
    /// L: Lu, Ll, Lt, Lm or Lo.
    pub fn is_letter(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Lu | Ll | Lt | Lm | Lo)
    }

    /// M: Mn, Mc or Me.
    pub fn is_mark(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Mn | Mc | Me)
    }

    /// N: Nd, Nl or No.
    pub fn is_number(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Nd | Nl | No)
    }

    /// P: Pc, Pd, Ps, Pe, Pi, Pf or Po.
    pub fn is_punctuation(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Pc | Pd | Ps | Pe | Pi | Pf | Po)
    }

    /// S: Sm, Sc, Sk or So.
    pub fn is_symbol(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Sm | Sc | Sk | So)
    }

    /// Z: Zs, Zl or Zp.
    pub fn is_separator(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Zs | Zl | Zp)
    }

    /// C: Cc, Cf, Cs, Co or Cn.
    pub fn is_other(self) -> bool {
        use GeneralCategory::*;
        matches!(self, Cc | Cf | Cs | Co | Cn)
    }
}

/// Grapheme_Cluster_Break (UAX #29 Table 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum GraphemeBreak {
    Other,
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    RegionalIndicator,
    Prepend,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
}

/// Indic_Conjunct_Break (UAX #44, used by UAX #29 GB9c).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum IndicConjunctBreak {
    None,
    Linker,
    Consonant,
    Extend,
}

/// Word_Break (UAX #29 Table 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WordBreak {
    Other,
    Cr,
    Lf,
    Newline,
    Extend,
    Zwj,
    RegionalIndicator,
    Format,
    Katakana,
    HebrewLetter,
    ALetter,
    SingleQuote,
    DoubleQuote,
    MidNumLet,
    MidLetter,
    MidNum,
    Numeric,
    ExtendNumLet,
    WSegSpace,
}

/// Line_Break (UAX #14 Table 1), named by its short alias.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LineBreak {
    Bk,
    Cr,
    Lf,
    Cm,
    Nl,
    Sg,
    Wj,
    Zw,
    Gl,
    Sp,
    Zwj,
    B2,
    Ba,
    Bb,
    Hy,
    Cb,
    Cl,
    Cp,
    Ex,
    In,
    Ns,
    Op,
    Qu,
    Is,
    Nu,
    Po,
    Pr,
    Sy,
    Ai,
    Ak,
    Al,
    Ap,
    As,
    Cj,
    Eb,
    Em,
    H2,
    H3,
    Hl,
    Id,
    Jl,
    Jv,
    Jt,
    Ri,
    Sa,
    Vf,
    Vi,
    Xx,
}

fn find<T>(table: &[(u32, u32, T)], c: char) -> Option<&T> {
    let cp = u32::from(c);
    table
        .binary_search_by(|&(lo, hi, _)| {
            if hi < cp {
                Ordering::Less
            } else if lo > cp {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, _, value)| value)
}

fn contains(table: &[(u32, u32)], c: char) -> bool {
    let cp = u32::from(c);
    table
        .binary_search_by(|&(lo, hi)| {
            if hi < cp {
                Ordering::Less
            } else if lo > cp {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// The General_Category of `c`.
pub fn general_category(c: char) -> GeneralCategory {
    find(tables::GENERAL_CATEGORY, c).copied().unwrap_or(GeneralCategory::Cn)
}

/// Whether `c` has Extended_Pictographic=Yes (UTS #51).
pub fn is_extended_pictographic(c: char) -> bool {
    contains(tables::EXTENDED_PICTOGRAPHIC, c)
}

/// Unicode16 Emoji_Presentation; font coverage is a separate native fact.
pub(crate) fn is_emoji_presentation(c: char) -> bool {
    contains(tables::EMOJI_PRESENTATION, c)
}

pub(super) fn grapheme_break(c: char) -> GraphemeBreak {
    find(tables::GRAPHEME_BREAK, c).copied().unwrap_or(GraphemeBreak::Other)
}

pub(super) fn indic_conjunct_break(c: char) -> IndicConjunctBreak {
    find(tables::INDIC_CONJUNCT_BREAK, c).copied().unwrap_or(IndicConjunctBreak::None)
}

pub(super) fn word_break(c: char) -> WordBreak {
    find(tables::WORD_BREAK, c).copied().unwrap_or(WordBreak::Other)
}

pub(super) fn line_break(c: char) -> LineBreak {
    find(tables::LINE_BREAK, c).copied().unwrap_or(LineBreak::Xx)
}

/// East_Asian_Width is F, W or H (UAX #14's `$EastAsian`).
pub(super) fn is_east_asian(c: char) -> bool {
    contains(tables::EAST_ASIAN, c)
}

/// Ideographic, or Script Hiragana: characters that make a word on their
/// own even though their Word_Break is Other.
pub(super) fn is_ideographic_or_hiragana(c: char) -> bool {
    contains(tables::IDEOGRAPHIC_OR_HIRAGANA, c)
}

/// Line_Break SA: letters of scripts like Thai that UAX #14 and ICU treat
/// as complex context (dictionary-segmented).
pub(super) fn is_complex_context(c: char) -> bool {
    line_break(c) == LineBreak::Sa
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_categories() {
        assert_eq!(general_category('a'), GeneralCategory::Ll);
        assert_eq!(general_category('İ'), GeneralCategory::Lu);
        assert_eq!(general_category('ǅ'), GeneralCategory::Lt);
        assert_eq!(general_category('\u{0301}'), GeneralCategory::Mn);
        assert_eq!(general_category('7'), GeneralCategory::Nd);
        assert_eq!(general_category('«'), GeneralCategory::Pi);
        assert_eq!(general_category('»'), GeneralCategory::Pf);
        assert_eq!(general_category('€'), GeneralCategory::Sc);
        assert_eq!(general_category(' '), GeneralCategory::Zs);
        assert_eq!(general_category('\u{2028}'), GeneralCategory::Zl);
        assert_eq!(general_category('\u{0}'), GeneralCategory::Cc);
        assert_eq!(general_category('\u{200D}'), GeneralCategory::Cf);
        assert_eq!(general_category('\u{E000}'), GeneralCategory::Co);
        assert_eq!(general_category('\u{10FFFF}'), GeneralCategory::Cn);
        // Unicode 16.0 additions: Garay and Tulu-Tigalari letters.
        assert_eq!(general_category('\u{10D50}'), GeneralCategory::Lu);
        assert_eq!(general_category('\u{11380}'), GeneralCategory::Lo);
        // U+0295 is Ll in 16.0 (Lo only from 17.0).
        assert_eq!(general_category('\u{0295}'), GeneralCategory::Ll);
        assert!(general_category('x').is_letter());
        assert!(general_category('\u{0903}').is_mark());
        assert!(general_category('½').is_number());
        assert!(general_category('-').is_punctuation());
        assert!(general_category('+').is_symbol());
        assert!(general_category('\u{3000}').is_separator());
        assert!(general_category('\u{FFFF}').is_other());
    }

    #[test]
    fn extended_pictographic() {
        assert!(is_extended_pictographic('😀'));
        assert!(is_extended_pictographic('©'));
        assert!(is_extended_pictographic('\u{1FAFF}'), "reserved emoji code points count");
        assert!(!is_extended_pictographic('a'));
        assert!(!is_extended_pictographic('\u{1F1E6}'), "regional indicators do not");
    }

    #[test]
    fn break_properties() {
        assert_eq!(grapheme_break('\r'), GraphemeBreak::Cr);
        assert_eq!(grapheme_break('\u{E0080}'), GraphemeBreak::Control);
        assert_eq!(grapheme_break('\u{AC00}'), GraphemeBreak::Lv);
        assert_eq!(indic_conjunct_break('\u{094D}'), IndicConjunctBreak::Linker);
        assert_eq!(indic_conjunct_break('\u{0915}'), IndicConjunctBreak::Consonant);
        assert_eq!(word_break('\''), WordBreak::SingleQuote);
        assert_eq!(word_break('ş'), WordBreak::ALetter);
        assert_eq!(line_break('\u{2010}'), LineBreak::Ba, "HH is a Unicode 17.0 class");
        assert_eq!(line_break('\u{3400}'), LineBreak::Id);
        assert_eq!(line_break('\u{20CF}'), LineBreak::Pr, "reserved currency symbols");
        assert_eq!(line_break('\u{E0080}'), LineBreak::Xx);
        assert!(is_east_asian('\u{3000}'));
        assert!(!is_east_asian('a'));
        assert!(is_ideographic_or_hiragana('漢'));
        assert!(is_ideographic_or_hiragana('〆'));
        assert!(is_ideographic_or_hiragana('ひ'));
        assert!(!is_ideographic_or_hiragana('カ'));
        assert!(!is_ideographic_or_hiragana('\u{2E80}'), "radicals are not ideographs");
        assert!(is_complex_context('ก'));
        assert!(!is_complex_context('a'));
    }
}
