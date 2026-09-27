//! Line break opportunities (UAX #14, Unicode 16.0.0 default rules LB1–LB31).
//!
//! The text is first read as units: a base character with the combining
//! marks and ZWJs that LB9 attaches to it, classed after LB1 and LB10. The
//! rules are then applied in order at each unit start; context rules look at
//! neighbouring units and at per-unit summaries computed in one pass, so the
//! whole paragraph takes linear time.

use super::props::{
    GeneralCategory, LineBreak as L, general_category, is_east_asian, is_extended_pictographic, line_break,
};

/// Whether a line must or may break at an opportunity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BreakKind {
    /// A hard break: after a line terminator, and at the end of the text.
    Mandatory,
    /// A place where a line may wrap.
    Allowed,
}

/// A position before which a line may or must break.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineBreakOpportunity {
    /// The byte offset of the break in the text.
    pub offset: usize,
    /// Whether the break is mandatory.
    pub kind: BreakKind,
}

/// The line break opportunities of `text` in increasing order. The end of a
/// non-empty text is always a mandatory break (LB3); the start never is a
/// break (LB2). Complex-context scripts (Line_Break SA) break only where the
/// rules allow without a dictionary.
pub fn line_break_opportunities(text: &str) -> Vec<LineBreakOpportunity> {
    let units = units(text);
    let mut out = Vec::new();
    let Some(last) = units.len().checked_sub(1) else {
        return out;
    };
    let summary = Summary::new(&units);
    for i in 1..=last {
        if let Some(kind) = decide(&units, &summary, i) {
            let offset = units.get(i).map_or(text.len(), |u| u.start);
            out.push(LineBreakOpportunity { offset, kind });
        }
    }
    out.push(LineBreakOpportunity { offset: text.len(), kind: BreakKind::Mandatory });
    out
}

/// A base character with the characters LB9 attaches to it.
#[derive(Clone, Copy, Debug)]
struct Unit {
    start: usize,
    /// The class after LB1, LB9 and LB10.
    class: L,
    base: char,
    ends_with_zwj: bool,
}

/// LB1: resolve the classes the default algorithm does not use directly.
fn resolved_class(c: char) -> L {
    match line_break(c) {
        L::Ai | L::Sg | L::Xx => L::Al,
        L::Sa => match general_category(c) {
            GeneralCategory::Mn | GeneralCategory::Mc => L::Cm,
            _ => L::Al,
        },
        L::Cj => L::Ns,
        class => class,
    }
}

fn units(text: &str) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    for (start, c) in text.char_indices() {
        let class = resolved_class(c);
        if matches!(class, L::Cm | L::Zwj) {
            // LB9: attach to any base but a line terminator, space or ZW.
            if let Some(unit) = units.last_mut() {
                let attaches =
                    !matches!(resolved_class(unit.base), L::Bk | L::Cr | L::Lf | L::Nl | L::Sp | L::Zw);
                if attaches {
                    unit.ends_with_zwj = class == L::Zwj;
                    continue;
                }
            }
        }
        units.push(Unit {
            start,
            // LB10: a mark with no base is alphabetic.
            class: if matches!(class, L::Cm | L::Zwj) { L::Al } else { class },
            base: c,
            ends_with_zwj: class == L::Zwj,
        });
    }
    units
}

/// Context that rules look back over, one entry per unit.
struct Summary {
    /// The index of the last unit at or before this one that is not SP.
    non_space: Vec<Option<usize>>,
    /// Whether the units up to this one end with `NU (SY | IS)*`.
    number: Vec<bool>,
    /// The number of consecutive RI units ending at this one.
    flags: Vec<usize>,
}

impl Summary {
    fn new(units: &[Unit]) -> Self {
        let mut non_space = Vec::with_capacity(units.len());
        let mut number = Vec::with_capacity(units.len());
        let mut flags = Vec::with_capacity(units.len());
        let (mut last_non_space, mut in_number, mut run) = (None, false, 0);
        for (i, unit) in units.iter().enumerate() {
            if unit.class != L::Sp {
                last_non_space = Some(i);
            }
            in_number = match unit.class {
                L::Nu => true,
                L::Sy | L::Is => in_number,
                _ => false,
            };
            run = if unit.class == L::Ri { run + 1 } else { 0 };
            non_space.push(last_non_space);
            number.push(in_number);
            flags.push(run);
        }
        Summary { non_space, number, flags }
    }
}

fn is_dotted_circle(unit: &Unit) -> bool {
    unit.base == '\u{25CC}'
}

/// AK, [◌] or AS (LB28a).
fn is_aksara(unit: &Unit) -> bool {
    matches!(unit.class, L::Ak | L::As) || is_dotted_circle(unit)
}

/// The rules LB4–LB31 at the start of unit `i` (`i >= 1`): `None` for no
/// break.
fn decide(units: &[Unit], summary: &Summary, i: usize) -> Option<BreakKind> {
    use BreakKind::{Allowed, Mandatory};
    let (Some(a), Some(b)) = (units.get(i - 1), units.get(i)) else {
        return Some(Mandatory);
    };
    let before = i.checked_sub(2).and_then(|k| units.get(k));
    let after = units.get(i + 1);
    let after2 = units.get(i + 2);
    let class_of = |unit: Option<&Unit>| unit.map(|u| u.class);
    // The last unit before this position that is not SP, for `X SP* ×`.
    let non_space =
        summary.non_space.get(i - 1).copied().flatten().and_then(|k| units.get(k).map(|u| (k, u)));
    let (ac, bc) = (a.class, b.class);

    // LB4, LB5: hard line breaks.
    if ac == L::Bk {
        return Some(Mandatory);
    }
    if ac == L::Cr && bc == L::Lf {
        return None;
    }
    if matches!(ac, L::Cr | L::Lf | L::Nl) {
        return Some(Mandatory);
    }
    // LB6, LB7.
    if matches!(bc, L::Bk | L::Cr | L::Lf | L::Nl | L::Sp | L::Zw) {
        return None;
    }
    // LB8: ZW SP* ÷
    if non_space.is_some_and(|(_, u)| u.class == L::Zw) {
        return Some(Allowed);
    }
    // LB8a: ZWJ ×
    if a.ends_with_zwj {
        return None;
    }
    // LB11, LB12, LB12a.
    if ac == L::Wj || bc == L::Wj || ac == L::Gl {
        return None;
    }
    if bc == L::Gl && !matches!(ac, L::Sp | L::Ba | L::Hy) {
        return None;
    }
    // LB13: × CL, × CP, × EX, × SY
    if matches!(bc, L::Cl | L::Cp | L::Ex | L::Sy) {
        return None;
    }
    // LB14: OP SP* ×
    if non_space.is_some_and(|(_, u)| u.class == L::Op) {
        return None;
    }
    // LB15a: (sot | BK | CR | LF | NL | OP | QU | GL | SP | ZW) [Pi & QU] SP* ×
    if let Some((k, quote)) = non_space
        && quote.class == L::Qu
        && general_category(quote.base) == GeneralCategory::Pi
    {
        let opener = k.checked_sub(1).and_then(|j| units.get(j)).is_none_or(|u| {
            matches!(u.class, L::Bk | L::Cr | L::Lf | L::Nl | L::Op | L::Qu | L::Gl | L::Sp | L::Zw)
        });
        if opener {
            return None;
        }
    }
    // LB15b: × [Pf & QU] (SP | GL | WJ | CL | QU | CP | EX | IS | SY | BK | CR | LF | NL | ZW | eot)
    if bc == L::Qu
        && general_category(b.base) == GeneralCategory::Pf
        && after.is_none_or(|u| {
            matches!(
                u.class,
                L::Sp
                    | L::Gl
                    | L::Wj
                    | L::Cl
                    | L::Qu
                    | L::Cp
                    | L::Ex
                    | L::Is
                    | L::Sy
                    | L::Bk
                    | L::Cr
                    | L::Lf
                    | L::Nl
                    | L::Zw
            )
        })
    {
        return None;
    }
    // LB15c: SP ÷ IS NU
    if ac == L::Sp && bc == L::Is && class_of(after) == Some(L::Nu) {
        return Some(Allowed);
    }
    // LB15d: × IS
    if bc == L::Is {
        return None;
    }
    // LB16: (CL | CP) SP* × NS
    if bc == L::Ns && non_space.is_some_and(|(_, u)| matches!(u.class, L::Cl | L::Cp)) {
        return None;
    }
    // LB17: B2 SP* × B2
    if bc == L::B2 && non_space.is_some_and(|(_, u)| u.class == L::B2) {
        return None;
    }
    // LB18: SP ÷
    if ac == L::Sp {
        return Some(Allowed);
    }
    // LB19: × [QU - Pi], [QU - Pf] ×
    if bc == L::Qu && general_category(b.base) != GeneralCategory::Pi {
        return None;
    }
    if ac == L::Qu && general_category(a.base) != GeneralCategory::Pf {
        return None;
    }
    // LB19a: unless surrounded by East Asian characters, no break around QU.
    if bc == L::Qu && (!is_east_asian(a.base) || after.is_none_or(|u| !is_east_asian(u.base))) {
        return None;
    }
    if ac == L::Qu && (!is_east_asian(b.base) || before.is_none_or(|u| !is_east_asian(u.base))) {
        return None;
    }
    // LB20: ÷ CB, CB ÷
    if ac == L::Cb || bc == L::Cb {
        return Some(Allowed);
    }
    // LB20a: (sot | BK | CR | LF | NL | SP | ZW | CB | GL) (HY | U+2010) × (AL | HL)
    if (ac == L::Hy || a.base == '\u{2010}')
        && matches!(bc, L::Al | L::Hl)
        && before
            .is_none_or(|u| matches!(u.class, L::Bk | L::Cr | L::Lf | L::Nl | L::Sp | L::Zw | L::Cb | L::Gl))
    {
        return None;
    }
    // LB21: × BA, × HY, × NS, BB ×
    if matches!(bc, L::Ba | L::Hy | L::Ns) || ac == L::Bb {
        return None;
    }
    // LB21a: HL (HY | [BA - $EastAsian]) × [^HL]
    if class_of(before) == Some(L::Hl)
        && (ac == L::Hy || (ac == L::Ba && !is_east_asian(a.base)))
        && bc != L::Hl
    {
        return None;
    }
    // LB21b: SY × HL
    if ac == L::Sy && bc == L::Hl {
        return None;
    }
    // LB22: × IN
    if bc == L::In {
        return None;
    }
    let alphabetic = |class: L| matches!(class, L::Al | L::Hl);
    // LB23, LB23a, LB24.
    if (alphabetic(ac) && bc == L::Nu) || (ac == L::Nu && alphabetic(bc)) {
        return None;
    }
    if (ac == L::Pr && matches!(bc, L::Id | L::Eb | L::Em))
        || (matches!(ac, L::Id | L::Eb | L::Em) && bc == L::Po)
    {
        return None;
    }
    if (matches!(ac, L::Pr | L::Po) && alphabetic(bc)) || (alphabetic(ac) && matches!(bc, L::Pr | L::Po)) {
        return None;
    }
    // LB25: numbers.
    let number_before = |k: Option<usize>| k.and_then(|k| summary.number.get(k)).copied().unwrap_or(false);
    if matches!(bc, L::Po | L::Pr) {
        if number_before(Some(i - 1)) {
            return None;
        }
        if matches!(ac, L::Cl | L::Cp) && number_before(i.checked_sub(2)) {
            return None;
        }
    }
    if matches!(ac, L::Po | L::Pr) {
        if bc == L::Nu {
            return None;
        }
        let opens_number =
            matches!((class_of(after), class_of(after2)), (Some(L::Nu), _) | (Some(L::Is), Some(L::Nu)));
        if bc == L::Op && opens_number {
            return None;
        }
    }
    if bc == L::Nu && (matches!(ac, L::Hy | L::Is) || number_before(Some(i - 1))) {
        return None;
    }
    // LB26, LB27: Korean syllable blocks.
    let korean = |class: L| matches!(class, L::Jl | L::Jv | L::Jt | L::H2 | L::H3);
    if (ac == L::Jl && matches!(bc, L::Jl | L::Jv | L::H2 | L::H3))
        || (matches!(ac, L::Jv | L::H2) && matches!(bc, L::Jv | L::Jt))
        || (matches!(ac, L::Jt | L::H3) && bc == L::Jt)
    {
        return None;
    }
    if (korean(ac) && bc == L::Po) || (ac == L::Pr && korean(bc)) {
        return None;
    }
    // LB28: (AL | HL) × (AL | HL)
    if alphabetic(ac) && alphabetic(bc) {
        return None;
    }
    // LB28a: Brahmic orthographic syllables.
    if ac == L::Ap && is_aksara(b) {
        return None;
    }
    if is_aksara(a) && matches!(bc, L::Vf | L::Vi) {
        return None;
    }
    if ac == L::Vi && before.is_some_and(is_aksara) && (bc == L::Ak || is_dotted_circle(b)) {
        return None;
    }
    if is_aksara(a) && is_aksara(b) && class_of(after) == Some(L::Vf) {
        return None;
    }
    // LB29: IS × (AL | HL)
    if ac == L::Is && alphabetic(bc) {
        return None;
    }
    // LB30: (AL | HL | NU) × [OP - $EastAsian], [CP - $EastAsian] × (AL | HL | NU)
    if matches!(ac, L::Al | L::Hl | L::Nu) && bc == L::Op && !is_east_asian(b.base) {
        return None;
    }
    if ac == L::Cp && !is_east_asian(a.base) && matches!(bc, L::Al | L::Hl | L::Nu) {
        return None;
    }
    // LB30a: pairs of regional indicators.
    if ac == L::Ri && bc == L::Ri && summary.flags.get(i - 1).is_some_and(|n| n % 2 == 1) {
        return None;
    }
    // LB30b: EB × EM, [ExtPict & Cn] × EM
    if bc == L::Em
        && (ac == L::Eb
            || (is_extended_pictographic(a.base) && general_category(a.base) == GeneralCategory::Cn))
    {
        return None;
    }
    // LB31
    Some(Allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text with `÷` at each allowed break and `!` at each mandatory
    /// one.
    fn marked(text: &str) -> String {
        let breaks = line_break_opportunities(text);
        let mut out = String::new();
        let mut next = breaks.iter().peekable();
        for (offset, c) in text.char_indices() {
            while let Some(b) = next.next_if(|b| b.offset == offset) {
                out.push(if b.kind == BreakKind::Mandatory { '!' } else { '÷' });
            }
            out.push(c);
        }
        for b in next {
            out.push(if b.kind == BreakKind::Mandatory { '!' } else { '÷' });
        }
        out
    }

    #[test]
    fn empty_and_end_of_text() {
        assert!(line_break_opportunities("").is_empty());
        assert_eq!(marked("a"), "a!");
        assert_eq!(
            line_break_opportunities("ab"),
            [LineBreakOpportunity { offset: 2, kind: BreakKind::Mandatory }]
        );
    }

    #[test]
    fn spaces_and_words() {
        assert_eq!(marked("The quick  brown fox."), "The ÷quick  ÷brown ÷fox.!");
        assert_eq!(marked("İstanbul'da ödedi"), "İstanbul'da ÷ödedi!");
        assert_eq!(marked(" a"), " ÷a!");
    }

    #[test]
    fn hard_breaks() {
        assert_eq!(marked("a\nb"), "a\n!b!");
        assert_eq!(marked("a\r\nb"), "a\r\n!b!");
        assert_eq!(marked("a\rb"), "a\r!b!");
        assert_eq!(marked("a \n\nb"), "a \n!\n!b!");
        assert_eq!(marked("a\u{85}b\u{2028}c\u{B}d"), "a\u{85}!b\u{2028}!c\u{B}!d!");
        assert_eq!(marked("a\n"), "a\n!");
    }

    #[test]
    fn zero_width_space_and_joiners() {
        assert_eq!(marked("a\u{200B}b"), "a\u{200B}÷b!");
        assert_eq!(marked("a\u{200B}  b"), "a\u{200B}  ÷b!");
        assert_eq!(marked("a\u{2060}b c"), "a\u{2060}b ÷c!");
        assert_eq!(marked("a\u{A0}b"), "a\u{A0}b!");
        assert_eq!(marked("a \u{A0}b"), "a ÷\u{A0}b!");
        assert_eq!(marked("a-\u{A0}b"), "a-÷\u{A0}b!");
        assert_eq!(marked("中\u{200D}中"), "中\u{200D}中!");
        assert_eq!(marked(" \u{200D}中"), " ÷\u{200D}中!");
    }

    #[test]
    fn combining_marks() {
        assert_eq!(marked("e\u{301} f\u{301}"), "e\u{301} ÷f\u{301}!");
        // A mark after a space stands alone as AL (LB10).
        assert_eq!(marked("a \u{301}b"), "a ÷\u{301}b!");
        // Marks take their base's class: an ideograph still breaks.
        assert_eq!(marked("中\u{301}中"), "中\u{301}÷中!");
    }

    #[test]
    fn punctuation() {
        assert_eq!(marked("(a) [b]"), "(a) ÷[b]!");
        assert_eq!(marked("( a )"), "( a )!");
        assert_eq!(marked("Hey! You?"), "Hey! ÷You?!");
        assert_eq!(marked("a / b"), "a / ÷b!");
        assert_eq!(marked("and/or"), "and/÷or!");
        // LB22 keeps an ellipsis with what precedes it only.
        assert_eq!(marked("a…b"), "a…÷b!");
        assert_eq!(marked("a — b"), "a ÷— ÷b!");
        assert_eq!(marked("——  ——"), "——  ——!");
        assert_eq!(marked("」 、"), "」 、!");
    }

    #[test]
    fn infix_separators() {
        assert_eq!(marked("a, b"), "a, ÷b!");
        assert_eq!(marked("a ,b"), "a ,b!");
        assert_eq!(marked("costs .5"), "costs ÷.5!");
        assert_eq!(marked("e.g. this"), "e.g. ÷this!");
    }

    #[test]
    fn quotation_marks() {
        // LB18 (SP ÷) precedes LB19, so an ambiguous quote may start a line.
        assert_eq!(marked("say \"hi\" now"), "say ÷\"hi\" ÷now!");
        assert_eq!(marked("« hi »"), "« hi »!");
        assert_eq!(marked("a “ b” c"), "a ÷“ b” ÷c!");
        assert_eq!(marked("a “b” c"), "a ÷“b” ÷c!");
        // Between East Asian characters a quotation mark may break.
        assert_eq!(marked("中“中”中"), "中÷“中”÷中!");
        assert_eq!(marked("a“中"), "a“中!");
        assert_eq!(marked("中”a"), "中”a!");
    }

    #[test]
    fn hyphens() {
        assert_eq!(marked("well-known"), "well-÷known!");
        assert_eq!(marked("a -b"), "a ÷-b!");
        assert_eq!(marked("-b"), "-b!");
        assert_eq!(marked("‐b ‐c"), "‐b ÷‐c!");
        assert_eq!(marked("a -\u{5D0}"), "a ÷-\u{5D0}!");
        assert_eq!(marked("a -1"), "a ÷-1!");
        assert_eq!(marked("a -("), "a ÷-÷(!");
        assert_eq!(marked("a\u{AD}b"), "a\u{AD}÷b!");
        assert_eq!(marked("´a"), "´a!");
        // Hebrew + hyphen + non-Hebrew stays together; + Hebrew may break.
        assert_eq!(marked("\u{5D0}-a"), "\u{5D0}-a!");
        assert_eq!(marked("\u{5D0}-\u{5D1}"), "\u{5D0}-÷\u{5D1}!");
        // LB21a in 16.0 covers BA too, so a soft hyphen after Hebrew as well.
        assert_eq!(marked("\u{5D0}\u{AD}a"), "\u{5D0}\u{AD}a!");
        assert_eq!(marked("\u{5D0}\u{AD}\u{5D1}"), "\u{5D0}\u{AD}÷\u{5D1}!");
        // But not an East Asian BA.
        assert_eq!(marked("\u{5D0}\u{3000}a"), "\u{5D0}\u{3000}÷a!");
        assert_eq!(marked("/\u{5D0}"), "/\u{5D0}!");
    }

    #[test]
    fn numbers() {
        assert_eq!(marked("$(12.35)"), "$(12.35)!");
        assert_eq!(marked("12.35%"), "12.35%!");
        assert_eq!(marked("(12)%"), "(12)%!");
        assert_eq!(marked("-12"), "-12!");
        assert_eq!(marked("$.5"), "$.5!");
        assert_eq!(marked("$(.5)"), "$(.5)!");
        assert_eq!(marked("1,234.5/6"), "1,234.5/6!");
        assert_eq!(marked("a/1"), "a/÷1!");
        assert_eq!(marked("12a"), "12a!");
        assert_eq!(marked("€5 5€"), "€5 ÷5€!");
        assert_eq!(marked("中%"), "中%!");
        assert_eq!(marked("$中"), "$中!");
    }

    #[test]
    fn east_asian() {
        assert_eq!(marked("中文字"), "中÷文÷字!");
        assert_eq!(marked("中文。中"), "中÷文。÷中!");
        assert_eq!(marked("ァア"), "ァ÷ア!");
        assert_eq!(marked("アー"), "アー!");
        assert_eq!(marked("中（中）中"), "中÷（中）÷中!");
        assert_eq!(marked("a(b)c"), "a(b)c!");
        assert_eq!(marked("中(中)中"), "中÷(中)÷中!");
    }

    #[test]
    fn korean() {
        assert_eq!(marked("한국어"), "한÷국÷어!");
        assert_eq!(marked("\u{1100}\u{1161}\u{11A8}"), "\u{1100}\u{1161}\u{11A8}!");
        assert_eq!(marked("가\u{11A8}"), "가\u{11A8}!");
        assert_eq!(marked("각\u{1161}"), "각÷\u{1161}!");
        assert_eq!(marked("한 국"), "한 ÷국!");
        assert_eq!(marked("$한%"), "$한%!");
    }

    #[test]
    fn complex_context_scripts() {
        // SA letters are AL and SA marks CM: no dictionary breaks.
        assert_eq!(marked("ภาษาไทย ไทย"), "ภาษาไทย ÷ไทย!");
    }

    #[test]
    fn brahmic_aksaras() {
        // Balinese AK VI AK: a conjunct.
        assert_eq!(marked("\u{1B05}\u{1B44}\u{1B13}"), "\u{1B05}\u{1B44}\u{1B13}!");
        // AK AK VI: the virama links to what follows, not to the first AK.
        assert_eq!(marked("\u{1B13}\u{1B13}\u{1B44}"), "\u{1B13}÷\u{1B13}\u{1B44}!");
        // AK AK: may break.
        assert_eq!(marked("\u{1B13}\u{1B13}"), "\u{1B13}÷\u{1B13}!");
        // Batak AS AS VF: a final virama closes the syllable.
        assert_eq!(marked("\u{1BC0}\u{1BC0}\u{1BF2}"), "\u{1BC0}\u{1BC0}\u{1BF2}!");
        assert_eq!(marked("\u{1BC0}\u{1BC0}"), "\u{1BC0}÷\u{1BC0}!");
        // Brahmi AP × AS: a prefixed consonant sign.
        assert_eq!(marked("\u{11003}\u{11066}"), "\u{11003}\u{11066}!");
        // The dotted circle acts as an aksara.
        assert_eq!(marked("\u{25CC}\u{1B44}\u{25CC}"), "\u{25CC}\u{1B44}\u{25CC}!");
    }

    #[test]
    fn emoji() {
        assert_eq!(marked("😀😀"), "😀÷😀!");
        assert_eq!(marked("👍🏽"), "👍🏽!");
        assert_eq!(marked("👨\u{200D}👩"), "👨\u{200D}👩!");
        assert_eq!(marked("\u{1FAFF}🏽"), "\u{1FAFF}🏽!", "unassigned ExtPict × EM");
        assert_eq!(marked("🇹🇷🇩🇪🇫"), "🇹🇷÷🇩🇪÷🇫!");
        assert_eq!(marked("a😀"), "a÷😀!");
    }

    #[test]
    fn contingent_break() {
        assert_eq!(marked("a\u{FFFC}b"), "a÷\u{FFFC}÷b!");
    }

    #[test]
    fn deep_space_runs_stay_linear() {
        let text = "(".to_string() + &" ".repeat(10_000) + "a";
        let breaks = line_break_opportunities(&text);
        assert_eq!(breaks.len(), 1);
    }
}
