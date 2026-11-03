//! Paragraph layout against the bundled faces. Google Sans has 1000 units
//! per em, so at size 1000 a px is a font unit; its `hhea` gives ascender
//! 966, descender −286 and no line gap.

use std::sync::OnceLock;

use super::*;
use crate::layout::{Direction, Length};
use crate::text::bundled::BundledFamily;
use crate::text::registry::FaceId;
use crate::text::shape::{ShapeOptions, shape};

fn fonts() -> &'static FontRegistry {
    static FONTS: OnceLock<FontRegistry> = OnceLock::new();
    FONTS.get_or_init(|| FontRegistry::bundled().unwrap())
}

fn style(size: f64) -> TextStyle {
    TextStyle { size, ..TextStyle::default() }
}

fn para(text: &str, style: &TextStyle) -> Paragraph {
    Paragraph::new(fonts(), text, style, ParagraphKind::Text)
}

fn laid(text: &str, style: &TextStyle, width: f64) -> Paragraph {
    let mut p = para(text, style);
    p.layout(TextBox::new(Some(width), None));
    p
}

fn line_texts(p: &Paragraph) -> Vec<&str> {
    p.lines().map(|l| &p.text()[l.start..l.end]).collect()
}

/// The advance of `text` in sans 400 at `size`, kerning included.
fn sans_advance(text: &str, size: f64) -> f64 {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    shape(face, size, text, &ShapeOptions::default()).advance
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[track_caller]
fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

// --- measurement ------------------------------------------------------------

#[test]
fn a_single_line_has_the_natural_line_height() {
    let p = para("Hamburgefonstiv", &style(16.0));
    assert_eq!(p.line_count(), 1);
    assert_close(p.max_content_width(), sans_advance("Hamburgefonstiv", 16.0));
    // TX5: (966 + 286 + 0) × 16 / 1000.
    assert_close(p.visible_height(), 20.032);
    assert_close(p.first_baseline().unwrap(), 15.456);
    let m = p.metrics();
    assert_eq!(m.lines, 1);
    assert_close(m.width, p.max_content_width());
    assert!(!p.truncated());
}

#[test]
fn empty_text_has_no_lines_but_an_input_keeps_one() {
    let p = para("", &style(16.0));
    assert_eq!((p.line_count(), p.visible_height(), p.max_content_width()), (0, 0.0, 0.0));
    assert_eq!(p.first_baseline(), None);
    assert_eq!(p.metrics(), TextMetrics::default());
    assert_eq!(p.caret(0, Affinity::Downstream), Caret::default());
    assert_eq!(p.hit(10.0, 10.0).offset, 0);

    let mut input = Paragraph::new(fonts(), "", &style(16.0), ParagraphKind::LineInput);
    input.layout(TextBox::new(Some(100.0), Some(40.0)));
    assert_eq!(input.line_count(), 1);
    assert_close(input.visible_height(), 20.032);
    let caret = input.caret(0, Affinity::Downstream);
    assert_close(caret.height, 20.032);
    assert_eq!(caret.x, 0.0);
}

#[test]
fn line_terminators_always_break() {
    let s = style(10.0);
    let p = para("ab\ncd\r\nef\u{2028}g", &s);
    assert_eq!(line_texts(&p), ["ab\n", "cd\r\n", "ef\u{2028}", "g"]);
    assert!(p.line(0).unwrap().hard && !p.line(3).unwrap().hard);
    assert_eq!(p.line(1).unwrap().caret_end, 5, "before the CRLF");
    // A final terminator opens an empty line.
    let p = para("ab\n", &s);
    assert_eq!(line_texts(&p), ["ab\n", ""]);
    assert_close(p.visible_height(), 2.0 * 12.52);
    // Wrapping off still breaks at terminators.
    let p = laid("ab\ncd", &TextStyle { wrapping: Wrapping::Off, ..s }, 1.0);
    assert_eq!(line_texts(&p), ["ab\n", "cd"]);
    assert_close(p.max_content_width(), sans_advance("ab", 10.0).max(sans_advance("cd", 10.0)));
}

#[test]
fn words_wrap_at_break_opportunities_and_spaces_hang() {
    let s = style(20.0);
    let hello_big = sans_advance("Hello big", 20.0);
    let p = laid("Hello big world", &s, hello_big + 1.0);
    assert_eq!(line_texts(&p), ["Hello big ", "world"]);
    let first = p.line(0).unwrap();
    assert_close(first.width, hello_big);
    assert_eq!(first.caret_end, 9, "a caret at the line end stops before the hanging space");
    assert!(!first.hard);
    // The width that fits the words exactly still fits them.
    let p = laid("Hello big world", &s, hello_big);
    assert_eq!(line_texts(&p), ["Hello big ", "world"]);
    // Many spaces hang, however wide they are.
    let p = laid("Hello          world", &s, sans_advance("world", 20.0) + 0.5);
    assert_eq!(line_texts(&p), ["Hello          ", "world"]);
}

#[test]
fn a_word_longer_than_its_line_breaks_between_graphemes() {
    let s = style(20.0);
    let width = sans_advance("Supercal", 20.0) + 0.1;
    let p = laid("a Supercalifragilistic", &s, width);
    let lines = line_texts(&p);
    // The long word first moves to its own line, then breaks.
    assert_eq!(lines[0], "a ");
    assert_eq!(lines[1], "Supercal");
    assert_eq!(lines.concat(), "a Supercalifragilistic");
    for line in p.lines() {
        assert!(line.width <= width + 1e-9, "{line:?}");
    }
    // At least one grapheme per line, however narrow the box.
    let p = laid("e\u{301}xy", &s, 1.0);
    assert_eq!(line_texts(&p), ["e\u{301}", "x", "y"]);
}

#[test]
fn characters_break_anywhere_and_off_never_wraps() {
    let s = TextStyle { wrapping: Wrapping::Characters, ..style(20.0) };
    let width = sans_advance("Hello b", 20.0) + 0.1;
    let p = laid("Hello big world", &s, width);
    assert_eq!(line_texts(&p), ["Hello b", "ig worl", "d"]);
    // Spaces still hang at a break.
    let p = laid("Hello    big", &s, sans_advance("Hello", 20.0) + 0.1);
    assert_eq!(line_texts(&p), ["Hello    ", "big"]);
    let s = TextStyle { wrapping: Wrapping::Off, ..style(20.0) };
    let p = laid("Hello big world", &s, 10.0);
    assert_eq!(line_texts(&p), ["Hello big world"]);
    assert_close(p.line(0).unwrap().width, sans_advance("Hello big world", 20.0));
}

#[test]
fn min_content_width_follows_the_wrapping() {
    let text = "a Supercalifragilistic b";
    let words = para(text, &style(20.0));
    assert_close(words.min_content_width(), sans_advance("Supercalifragilistic", 20.0));
    let chars = para("iWi", &TextStyle { wrapping: Wrapping::Characters, ..style(20.0) });
    assert_close(chars.min_content_width(), sans_advance("W", 20.0));
    let off = para(text, &TextStyle { wrapping: Wrapping::Off, ..style(20.0) });
    assert_close(off.min_content_width(), off.max_content_width());
    let clipped = para(text, &TextStyle { overflow: Overflow::Clip, ..style(20.0) });
    assert_eq!(clipped.min_content_width(), 0.0);
}

#[test]
fn breaking_at_the_max_content_width_gives_one_line_per_paragraph() {
    let texts = [
        "Hello big world",
        "AVATAR To Wa. Ta, ya!",
        "trailing spaces   \nnext line  ",
        "Şırnak'ın İğdır'daki çiçekleri ve ıhlamurları",
        "tabs\tand-hyphen-ated words",
    ];
    for text in texts {
        for (size, tracking) in [(11.0, 0.0), (13.0, 1.5), (17.3, -0.4)] {
            for wrapping in [Wrapping::Words, Wrapping::Characters] {
                let s = TextStyle { wrapping, tracking: Length::px(tracking), ..style(size) };
                let mut p = para(text, &s);
                let hard = text.matches('\n').count() + 1;
                p.layout(TextBox::new(Some(p.max_content_width()), None));
                assert_eq!(p.line_count(), hard, "{text:?} {size} {tracking} {wrapping:?}");
                let one = para(text.split('\n').next().unwrap(), &s);
                assert!(p.visible_height() >= one.visible_height());
            }
        }
    }
}

#[test]
fn tracking_goes_after_every_grapheme_but_a_lines_last() {
    let s = TextStyle { tracking: Length::px(2.0), ..style(10.0) };
    let p = para("abc\nde", &s);
    let a = sans_advance("abc", 10.0);
    assert_close(p.line(0).unwrap().width, a + 4.0);
    assert_close(p.max_content_width(), a + 4.0);
    // Percent of the size (TX5): 10% of 20 px.
    let s = TextStyle { tracking: Length::percent(10.0), ..style(20.0) };
    let p = para("ab", &s);
    assert_close(p.max_content_width(), sans_advance("ab", 20.0) + 2.0);
    // Carets sit after the tracking.
    let c = p.caret(1, Affinity::Downstream);
    let b = para("a", &style(20.0)).max_content_width();
    assert!(c.x > b + 1.9);
}

#[test]
fn line_height_multiples_split_the_leading_evenly() {
    let s = TextStyle { line_height: Some(2.0), ..style(10.0) };
    let p = para("x\ny", &s);
    assert_close(p.visible_height(), 40.0);
    // Glyph box 12.52 in a 20 px line: 3.74 above the ascent.
    assert_close(p.first_baseline().unwrap(), 3.74 + 9.66);
    assert_close(p.line(1).unwrap().baseline, 20.0 + 3.74 + 9.66);
    let s = TextStyle { line_height: Some(0.0), ..style(10.0) };
    let p = para("x", &s);
    assert_close(p.visible_height(), 0.0);
}

// --- alignment --------------------------------------------------------------

#[test]
fn alignment_places_lines_in_the_box() {
    let text = "Hi";
    let w = sans_advance(text, 10.0);
    let x_of = |alignment, direction| {
        let s = TextStyle { alignment, direction, ..style(10.0) };
        laid(text, &s, 100.0).line(0).unwrap().x
    };
    assert_eq!(x_of(TextAlign::Start, Direction::Ltr), 0.0);
    assert_close(x_of(TextAlign::Start, Direction::Rtl), 100.0 - w);
    assert_close(x_of(TextAlign::End, Direction::Ltr), 100.0 - w);
    assert_eq!(x_of(TextAlign::End, Direction::Rtl), 0.0);
    assert_eq!(x_of(TextAlign::Left, Direction::Rtl), 0.0);
    assert_close(x_of(TextAlign::Right, Direction::Ltr), 100.0 - w);
    assert_close(x_of(TextAlign::Center, Direction::Ltr), (100.0 - w) / 2.0);
    assert_close(x_of(TextAlign::Justify, Direction::Rtl), 100.0 - w);
    // A line wider than the box starts at its start edge.
    let s = TextStyle { alignment: TextAlign::Center, wrapping: Wrapping::Off, ..style(10.0) };
    assert_eq!(laid("a much longer line", &s, 20.0).line(0).unwrap().x, 0.0);
    // Unbounded, lines align in the widest line.
    let s = TextStyle { alignment: TextAlign::Right, ..style(10.0) };
    let p = para("a\nbbbb", &s);
    assert_close(p.line(0).unwrap().x, p.max_content_width() - sans_advance("a", 10.0));
    assert_eq!(p.line(1).unwrap().x, 0.0);
}

#[test]
fn justify_stretches_wrapped_lines_at_word_gaps() {
    let s = TextStyle { alignment: TextAlign::Justify, ..style(10.0) };
    let text = "aa bb cc dd ee ff gg hh\nii jj";
    let p = laid(text, &s, 40.0);
    let lines: Vec<LineInfo> = p.lines().collect();
    assert!(lines.len() >= 3);
    for (i, line) in lines.iter().enumerate() {
        let body = &text[line.start..line.end];
        if !line.hard && i + 1 < lines.len() {
            assert_close(line.width, 40.0);
            assert_eq!(line.x, 0.0);
            // The last grapheme's right edge meets the box edge.
            let caret = p.caret(line.caret_end, Affinity::Upstream);
            assert_close(caret.x, 40.0);
        } else {
            assert!(line.width < 40.0, "{body:?} is not stretched");
        }
    }
    // Without a gap a line aligns to start.
    let p = laid("abcdefghijklmnopqrstuvwxyz", &s, 30.0);
    assert!(p.lines().all(|l| l.x == 0.0 && l.width <= 30.0 + 1e-9));
}

// --- fallback and scripts ---------------------------------------------------

#[test]
fn each_grapheme_falls_back_to_the_first_covering_face() {
    let s = TextStyle { family: BundledFamily::Mono, ..style(16.0) };
    let mut p = para("a\u{E01}b", &s);
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    p.layout(TextBox::default());
    p.write_glyphs(Point64::default(), &mut glyphs, &mut lines);
    let mono = fonts().select(BundledFamily::Mono, 400.0, false).unwrap().0;
    let sans = fonts().select(BundledFamily::Sans, 400.0, false).unwrap().0;
    assert_eq!(glyphs.iter().map(|g| g.face).collect::<Vec<_>>(), [mono, sans, mono]);
    // TX5: the line covers both faces' boxes; sans rises higher than mono.
    let line = p.line(0).unwrap();
    assert_close(line.baseline, 15.456);
    assert_close(line.height, 15.456 + 4.8046875);
    // Nothing covers U+10FFFD: the requested family's .notdef.
    let p = para("\u{10FFFD}", &s);
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    assert_eq!((glyphs[0].face, glyphs[0].glyph), (mono, 0));
    // The real newly bundled Emoji covers this flag; ordinary Mono/Sans
    // fallback checks above remain unchanged.
    let flag = "\u{1F1F9}\u{1F1F7}";
    let emoji = fonts().select(BundledFamily::Emoji, 400.0, false).unwrap();
    assert!(fonts().face(emoji).unwrap().covers(flag));
    let p = para(flag, &s);
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    assert!(!glyphs.is_empty());
    assert!(glyphs.iter().all(|glyph| glyph.face == emoji.0 && glyph.glyph != 0));
    // One .notdef per uncovered cluster, however many code points it has.
    let uncovered = "\u{10FFFD}\u{0301}";
    assert_eq!(crate::unicode::grapheme_count(uncovered), 1);
    assert!(fonts().faces().iter().all(|f| !f.face.covers(uncovered)));
    let p = para(&format!("a{uncovered}b"), &s);
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    assert_eq!(glyphs.iter().map(|g| g.glyph == 0).collect::<Vec<_>>(), [false, true, false]);
    let mono_face = fonts().face(FaceId(mono)).unwrap();
    let notdef = mono_face.advance(crate::text::GlyphId::NOTDEF) * 16.0 / mono_face.units_per_em();
    assert_close(
        p.caret(1 + uncovered.len(), Affinity::Downstream).x - p.caret(1, Affinity::Downstream).x,
        notdef,
    );
    // Mono text with a bold request uses the real mono 700 (TX2),
    // with a synthetic oblique when no italic face exists (TX3).
    let s = TextStyle { family: BundledFamily::Mono, weight: 700.0, italic: true, ..style(16.0) };
    let p = para("x", &s);
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    let entry = fonts().entry(FaceId(glyphs[0].face)).unwrap();
    assert_eq!((entry.family, entry.weight), (BundledFamily::Mono, 700));
    assert!(entry.face.is_synthetic_oblique());
}

#[test]
fn runs_shape_with_their_script() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    for (text, tag) in [("ΤΑΥΤΟΤΗΤΑ", b"grek"), ("ТАРАС", b"cyrl"), ("AVATAR", b"latn")] {
        let expected = shape(face, 100.0, text, &ShapeOptions::script(tag)).advance;
        assert_close(para(text, &style(100.0)).max_content_width(), expected);
    }
    // Common characters join the script around them.
    let greek = shape(face, 100.0, "ΤΑ ΤΑ", &ShapeOptions::script(b"grek")).advance;
    assert_close(para("ΤΑ ΤΑ", &style(100.0)).max_content_width(), greek);
}

// --- carets, hit testing and selection ---------------------------------------

#[test]
fn carets_follow_lines_and_affinity() {
    let s = style(20.0);
    let text = "Hello big world";
    let p = laid(text, &s, sans_advance("Hello big", 20.0) + 1.0);
    let lh = 20.0 * 1.252;
    // Offset 10 is the soft wrap: downstream starts line 1, upstream ends
    // line 0 (after the hanging space).
    let down = p.caret(10, Affinity::Downstream);
    assert_eq!((down.line, down.x), (1, 0.0));
    assert_close(down.top, lh);
    let up = p.caret(10, Affinity::Upstream);
    assert_eq!(up.line, 0);
    // After the hanging space, stopped at the box edge.
    assert_close(up.x, sans_advance("Hello big", 20.0) + 1.0);
    assert_eq!(p.line_of(10, Affinity::Downstream), 1);
    assert_eq!(p.line_of(10, Affinity::Upstream), 0);
    // Inside a grapheme the caret snaps to its start.
    let p = para("ae\u{301}b", &s);
    assert_eq!(p.grapheme_count(), 3);
    assert_eq!((p.grapheme_offset(2), p.grapheme_offset(9)), (4, 5));
    assert_eq!((p.grapheme_index(2), p.grapheme_index(4), p.grapheme_index(99)), (1, 2, 3));
    assert_eq!(p.caret(2, Affinity::Downstream).x, p.caret(1, Affinity::Downstream).x);
    assert_close(p.caret(4, Affinity::Downstream).x, sans_advance("ae\u{301}", 20.0));
    // The end of the text, and past it.
    assert_close(p.caret(99, Affinity::Downstream).x, p.max_content_width());
    // An empty line after a terminator.
    let p = para("ab\n", &s);
    let c = p.caret(3, Affinity::Downstream);
    assert_eq!((c.line, c.x), (1, 0.0));
    assert_close(p.caret(2, Affinity::Downstream).x, sans_advance("ab", 20.0));
}

#[test]
fn carets_in_hanging_spaces_stop_at_the_box_edge() {
    let s = style(20.0);
    let width = sans_advance("world", 20.0) + 2.0;
    let p = laid("Hello          world", &s, width);
    assert_eq!(p.line_count(), 2);
    let c = p.caret(12, Affinity::Downstream);
    assert_eq!(c.line, 0);
    assert_close(c.x, width);
}

#[test]
fn hit_testing_finds_the_nearest_caret_position() {
    let s = style(20.0);
    let text = "Hello big world";
    let p = laid(text, &s, sans_advance("Hello big", 20.0) + 1.0);
    let lh = 20.0 * 1.252;
    assert_eq!(p.hit(-5.0, 5.0).offset, 0);
    let h_width = sans_advance("H", 20.0);
    assert_eq!(p.hit(h_width * 0.4, 5.0).offset, 0);
    assert_eq!(p.hit(h_width * 0.6, 5.0).offset, 1);
    // Past a wrapped line's end: before its hanging space.
    let h = p.hit(1000.0, 5.0);
    assert_eq!((h.offset, h.affinity), (9, Affinity::Downstream));
    // The second line, below the text, and above it.
    assert_eq!(p.hit(0.0, lh + 3.0).offset, 10);
    assert_eq!(p.hit(1000.0, 500.0).offset, text.len());
    assert_eq!(p.hit(1000.0, -500.0).offset, 9);
    // A word broken between graphemes has no hanging space: its end is
    // upstream.
    let p = laid("abcdefgh", &s, sans_advance("abcd", 20.0) + 0.5);
    assert_eq!(line_texts(&p), ["abcd", "efgh"]);
    let h = p.hit(1000.0, 5.0);
    assert_eq!((h.offset, h.affinity), (4, Affinity::Upstream));
    let c = p.caret(h.offset, h.affinity);
    assert_eq!(c.line, 0);
    // Every caret position hits back to itself.
    let p = laid("Şırnak'ın İğdır'daki çiçekleri", &s, 120.0);
    for (offset, _) in p.text().char_indices() {
        let c = p.caret(offset, Affinity::Downstream);
        let h = p.hit(c.x, c.top + c.height / 2.0);
        assert_eq!(h.offset, offset, "{c:?}");
    }
}

#[test]
fn selection_covers_lines_and_shows_selected_line_breaks() {
    let s = style(20.0);
    let text = "ab\n\ncd";
    let p = para(text, &s);
    let mut rects = Vec::new();
    p.selection_rects(1, 5, &mut rects);
    assert_eq!(rects.len(), 3);
    let space = sans_advance(" ", 20.0);
    assert_close(rects[0].x, sans_advance("a", 20.0));
    assert_close(rects[0].right(), sans_advance("ab", 20.0) + space);
    assert_eq!(rects[1].x, 0.0);
    assert_close(rects[1].width, space);
    assert_close(rects[2].right(), p.caret(5, Affinity::Downstream).x);
    assert_close(rects[2].y, 2.0 * 20.0 * 1.252);
    // Reversed ranges and empty ranges.
    let mut again = Vec::new();
    p.selection_rects(5, 1, &mut again);
    assert_eq!(rects, again);
    let mut none = Vec::new();
    p.selection_rects(2, 2, &mut none);
    assert!(none.is_empty());
}

// --- max-lines and overflow -------------------------------------------------

fn wrapped(overflow: Overflow, max_lines: Option<u32>, width: f64) -> Paragraph {
    let s = TextStyle { overflow, max_lines, ..style(20.0) };
    laid("one two three four five six seven", &s, width)
}

#[test]
fn max_lines_limit_the_visible_lines_and_fit_height() {
    let p = wrapped(Overflow::Visible, Some(2), 80.0);
    assert!(p.line_count() > 2);
    assert_eq!(p.visible_line_count(), 2);
    assert_close(p.visible_height(), 2.0 * 25.04);
    assert!(!p.truncated(), "visible overflow cuts nothing");
    let m = p.metrics();
    assert_eq!(m.lines, 2);
    // Visible overflow draws every line; clip only the visible ones.
    let count = |p: &Paragraph| {
        let mut lines = Vec::new();
        p.write_glyphs(Point64::default(), &mut Vec::new(), &mut lines);
        lines.len()
    };
    assert_eq!(count(&p), p.line_count());
    let clip = wrapped(Overflow::Clip, Some(2), 80.0);
    assert_eq!(count(&clip), 2);
    assert!(clip.truncated() && clip.clips());
}

#[test]
fn the_box_height_limits_the_visible_lines_but_one_always_shows() {
    let s = TextStyle { overflow: Overflow::Clip, ..style(20.0) };
    let mut p = para("one two three four five six seven", &s);
    p.layout(TextBox::new(Some(80.0), Some(60.0)));
    assert_eq!(p.visible_line_count(), 2);
    p.layout(TextBox::new(Some(80.0), Some(1.0)));
    assert_eq!(p.visible_line_count(), 1);
}

#[test]
fn ellipsis_ends_the_last_visible_line() {
    let p = wrapped(Overflow::Ellipsis, Some(2), 80.0);
    assert!(p.truncated());
    let last = p.line(1).unwrap();
    assert!(last.ellipsis && last.width <= 80.0 + 1e-9);
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut lines);
    assert_eq!(lines.len(), 2);
    let ellipsis_glyph = fonts()
        .face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap())
        .unwrap()
        .glyph_index('\u{2026}')
        .unwrap();
    let last_glyphs = &glyphs[lines[1].glyphs.clone()];
    assert_eq!(last_glyphs.last().unwrap().glyph, u32::from(ellipsis_glyph.0));
    // Single-line truncation: wrapping off with ellipsis.
    let s = TextStyle { wrapping: Wrapping::Off, overflow: Overflow::Ellipsis, ..style(20.0) };
    let p = laid("A long single line of text", &s, 100.0);
    let line = p.line(0).unwrap();
    assert!(line.ellipsis && line.width <= 100.0 + 1e-9 && p.truncated());
    // Text that fits is left alone.
    let p = laid("Short", &s, 100.0);
    assert!(!p.line(0).unwrap().ellipsis && !p.truncated());
}

#[test]
fn middle_ellipsis_keeps_both_ends_of_one_line() {
    let s = TextStyle { wrapping: Wrapping::Off, overflow: Overflow::MiddleEllipsis, ..style(20.0) };
    let text = "documents/2026/report-final.pdf";
    let p = laid(text, &s, 150.0);
    let line = p.line(0).unwrap();
    assert!(line.ellipsis && line.width <= 150.0 + 1e-9 && p.truncated());
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    let id = |c: char| u32::from(face.glyph_index(c).unwrap().0);
    assert_eq!(glyphs.first().unwrap().glyph, id('d'));
    assert_eq!(glyphs.last().unwrap().glyph, id('f'));
    assert!(glyphs.iter().any(|g| g.glyph == id('\u{2026}')));
    assert!(glyphs.windows(2).all(|w| w[0].x <= w[1].x), "glyphs stay in order");
    // Wrapped text shown on one line keeps its start and end too.
    let s = TextStyle { max_lines: Some(1), overflow: Overflow::MiddleEllipsis, ..style(20.0) };
    let p = laid("one two three four five six seven", &s, 150.0);
    assert_eq!(p.line_count(), 1);
    assert_eq!(p.visible_line_count(), 1);
    assert!(p.line(0).unwrap().width <= 150.0 + 1e-9);
}

#[test]
fn inputs_ignore_max_lines_and_overflow() {
    let s = TextStyle { max_lines: Some(1), overflow: Overflow::Ellipsis, ..style(20.0) };
    let mut p = Paragraph::new(fonts(), "one two three four five", &s, ParagraphKind::MultilineInput);
    p.layout(TextBox::new(Some(80.0), None));
    assert!(p.line_count() > 1);
    assert_eq!(p.visible_line_count(), p.line_count());
    assert!(!p.truncated());
    let mut p = Paragraph::new(fonts(), "one two three four five", &s, ParagraphKind::LineInput);
    p.layout(TextBox::new(Some(80.0), None));
    assert_eq!(p.line_count(), 1, "a line input never wraps");
    // Text taller than the box starts at the top, where scrolling starts.
    let s = TextStyle { vertical_alignment: VerticalAlign::Center, ..s };
    let mut p = Paragraph::new(fonts(), "one two three four five", &s, ParagraphKind::MultilineInput);
    p.layout(TextBox::new(Some(80.0), Some(30.0)));
    assert!(p.line_count() > 2);
    assert_eq!(p.line(0).unwrap().top, 0.0);
    p.layout(TextBox::new(Some(500.0), Some(45.04)));
    assert_close(p.line(0).unwrap().top, 10.0);
}

// --- vertical placement -----------------------------------------------------

#[test]
fn vertical_alignment_places_the_visible_block() {
    let top = |valign| {
        let s = TextStyle { vertical_alignment: valign, ..style(10.0) };
        let mut p = para("x", &s);
        p.layout(TextBox::new(Some(100.0), Some(32.52)));
        p.line(0).unwrap().top
    };
    assert_eq!(top(VerticalAlign::Top), 0.0);
    assert_close(top(VerticalAlign::Center), 10.0);
    assert_close(top(VerticalAlign::Bottom), 20.0);
    // TX11 metrics: the baseline from the content box top.
    let s = TextStyle { vertical_alignment: VerticalAlign::Bottom, ..style(10.0) };
    let mut p = para("x", &s);
    p.layout(TextBox::new(Some(100.0), Some(32.52)));
    assert_close(p.metrics().baseline, 20.0 + 9.66);
}

// --- glyphs and decorations -------------------------------------------------

#[test]
fn glyphs_are_positioned_for_paint() {
    let s = style(20.0);
    let text = "Hi you";
    let mut p = para(text, &s);
    p.layout(TextBox::new(Some(sans_advance("you", 20.0) + 1.0), None));
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    p.write_glyphs(Point64::new(5.0, 7.0), &mut glyphs, &mut lines);
    assert_eq!(lines.len(), 2);
    assert_close(lines[0].baseline, 7.0 + 19.32);
    assert_close(lines[1].baseline, 7.0 + 25.04 + 19.32);
    assert_eq!(glyphs.len(), text.chars().count());
    assert_eq!(glyphs[0].x, 5.0);
    assert_close(glyphs[1].x, 5.0 + p.caret(1, Affinity::Downstream).x);
    assert_eq!(glyphs[lines[1].glyphs.start].x, 5.0, "the second line starts at the left edge");
    // Size 0 draws nothing.
    let p = para(text, &style(0.0));
    let mut glyphs = Vec::new();
    p.write_glyphs(Point64::default(), &mut glyphs, &mut Vec::new());
    assert!(glyphs.is_empty());
    assert_eq!(p.max_content_width(), 0.0);
}

#[test]
fn decorations_span_the_range_on_each_line() {
    let s = style(20.0);
    let p = para("ab\ncd", &s);
    let mut spans = Vec::new();
    p.decorations(1, 5, DecorationLine::Underline, &mut spans);
    assert_eq!(spans.len(), 2);
    assert_close(spans[0].x, sans_advance("a", 20.0));
    assert_close(spans[0].width, sans_advance("ab", 20.0) - sans_advance("a", 20.0));
    // Google Sans post: underline top −160, thickness 84 units.
    assert_close(spans[0].offset, 3.2);
    assert_close(spans[0].thickness, 1.68);
    assert_eq!(spans[1].line, 1);
    let mut over = Vec::new();
    p.decorations(0, 1, DecorationLine::Overline, &mut over);
    assert_close(over[0].offset, -19.32);
}

// --- Turkish ----------------------------------------------------------------

#[test]
fn turkish_text_wraps_and_measures() {
    let text = "Şırnak'ın İğdır'daki çiçekleri ılık öğleden sonra açtı.";
    let s = style(16.0);
    let p = laid(text, &s, 140.0);
    let lines = line_texts(&p);
    assert!(lines.len() > 2);
    assert_eq!(lines.concat(), text);
    for line in p.lines() {
        assert!(line.width <= 140.0 + 1e-9);
        // Soft wraps come after spaces: words stay whole.
        let body = &text[line.start..line.end];
        assert!(line.hard || line.end == text.len() || body.ends_with(' '), "{body:?}");
    }
    // Dotted and dotless i are different glyphs.
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    assert_ne!(face.glyph_index('ı'), face.glyph_index('i'));
    assert_ne!(face.glyph_index('İ'), face.glyph_index('I'));
    assert!(close(p.max_content_width(), sans_advance(text, 16.0)));
}

// --- robustness -------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }
}

#[test]
fn random_paragraphs_keep_their_invariants() {
    let pieces = [
        "a",
        "Wo",
        "rd",
        " ",
        "  ",
        "\n",
        "\r\n",
        "\t",
        "-",
        "ğ",
        "İ",
        "e\u{301}",
        "\u{E01}",
        "Ω",
        "Ж",
        "\u{10FFFD}",
        "\u{200B}",
        "\u{A0}",
        "😀",
        "\u{1F1F9}\u{1F1F7}",
        "…",
        "x\u{308}\u{301}",
        "\u{2028}",
    ];
    let mut rng = Rng(7);
    for round in 0..300 {
        let mut text = String::new();
        for _ in 0..rng.next() % 40 {
            text.push_str(rng.pick(&pieces));
        }
        let s = TextStyle {
            secure: false,
            family: rng.pick(&[BundledFamily::Sans, BundledFamily::Mono]),
            package_family: None,
            weight: rng.pick(&[1.0, 400.0, 600.0, 1000.0, f64::NAN]),
            italic: rng.next().is_multiple_of(2),
            size: rng.pick(&[0.0, 7.5, 14.0, 31.0, f64::INFINITY, -3.0]),
            line_height: rng.pick(&[None, Some(0.0), Some(1.5), Some(f64::NAN)]),
            tracking: rng.pick(&[
                Length::ZERO,
                Length::px(3.0),
                Length::percent(-50.0),
                Length::px(f64::NAN),
            ]),
            alignment: rng.pick(&[TextAlign::Start, TextAlign::Center, TextAlign::Justify, TextAlign::End]),
            vertical_alignment: rng.pick(&[VerticalAlign::Top, VerticalAlign::Center, VerticalAlign::Bottom]),
            wrapping: rng.pick(&[Wrapping::Words, Wrapping::Characters, Wrapping::Off]),
            max_lines: rng.pick(&[None, Some(0), Some(1), Some(3)]),
            overflow: rng.pick(&[
                Overflow::Visible,
                Overflow::Clip,
                Overflow::Ellipsis,
                Overflow::MiddleEllipsis,
            ]),
            direction: rng.pick(&[Direction::Ltr, Direction::Rtl]),
        };
        let kind = rng.pick(&[ParagraphKind::Text, ParagraphKind::LineInput, ParagraphKind::MultilineInput]);
        let mut p = Paragraph::new(fonts(), &text, &s, kind);
        for width in [None, Some(0.0), Some(13.0), Some(57.5), Some(300.0), Some(f64::NAN)] {
            let height = rng.pick(&[None, Some(0.0), Some(30.0), Some(f64::INFINITY)]);
            p.layout(TextBox::new(width, height));
            let lines: Vec<LineInfo> = p.lines().collect();
            // Lines tile the text in order.
            if p.style().overflow != Overflow::MiddleEllipsis || !p.truncated() {
                let mut at = 0;
                for line in &lines {
                    assert_eq!(line.start, at, "round {round}: {text:?}");
                    assert!(line.start <= line.caret_end && line.caret_end <= line.end);
                    at = line.end;
                }
                assert_eq!(at, text.len(), "round {round}");
            }
            for l in &lines {
                assert!(
                    l.x.is_finite() && l.width.is_finite() && l.top.is_finite() && l.height >= -1e-9,
                    "round {round}: {text:?} {s:?} {kind:?} {width:?} {height:?} {l:?}"
                );
            }
            for offset in 0..=text.len() + 1 {
                for affinity in [Affinity::Upstream, Affinity::Downstream] {
                    let c = p.caret(offset, affinity);
                    assert!(c.x.is_finite() && c.top.is_finite() && c.height.is_finite());
                }
            }
            for (x, y) in [(-10.0, -10.0), (5.0, 5.0), (1e9, 1e9), (20.0, 40.0)] {
                let h = p.hit(x, y);
                assert!(h.offset <= text.len() && text.is_char_boundary(h.offset));
            }
            let mut rects = Vec::new();
            p.selection_rects(0, text.len(), &mut rects);
            assert!(rects.iter().all(|r| r.width > 0.0 && r.x.is_finite()));
            let mut glyphs = Vec::new();
            let mut glyph_lines = Vec::new();
            p.write_glyphs(Point64::default(), &mut glyphs, &mut glyph_lines);
            assert!(glyphs.iter().all(|g| g.x.is_finite() && g.dy.is_finite()));
            assert!(
                p.max_content_width().is_finite() && p.min_content_width() <= p.max_content_width() + 1e-9
            );
        }
    }
}

#[test]
fn long_texts_break_in_linear_time() {
    // A quadratic breaker would take minutes here.
    let word = "x".repeat(200_000);
    let spaced = "ab ".repeat(70_000);
    for (text, wrapping) in
        [(&word, Wrapping::Words), (&word, Wrapping::Characters), (&spaced, Wrapping::Words)]
    {
        let s = TextStyle { wrapping, ..style(10.0) };
        let p = laid(text, &s, 30.0);
        assert!(p.line_count() > 10_000);
        assert!(p.lines().all(|l| l.width <= 30.0 + 1e-9));
    }
}

// TX8: witnesses use actual bundled Latin glyph advances, not script coverage.
#[test]
fn bidi_rlo_places_logical_latin_graphemes_in_reverse_visual_order() {
    let s = style(32.0);
    assert!(sans_advance("W", 32.0) > sans_advance("i", 32.0));
    let text = "a\u{202e}Wi\u{202c}z";
    let p = para(text, &s);
    let w = text.find('W').unwrap();
    let i = text.find('i').unwrap();
    let before_w = p.caret(w, Affinity::Downstream);
    let before_i = p.caret(i, Affinity::Downstream);
    assert!(before_w.x > before_i.x, "RLO must reverse the actual W/i cells");
    let near_w_start = (3.0 * before_w.x + before_i.x) / 4.0;
    assert_eq!(p.hit_line(0, near_w_start).offset, w);
    assert_eq!(p.text(), text, "visual order never rewrites logical UTF-8 source");
}

#[test]
fn bidi_logical_selection_can_have_two_disjoint_visual_rectangles() {
    let text = "a\u{202e}Wi\u{202c}z";
    let p = para(text, &style(32.0));
    let mut rects = Vec::new();
    // The selected logical a+W straddles the unselected visual i.
    p.selection_rects(0, text.find('W').unwrap() + 1, &mut rects);
    assert_eq!(rects.len(), 2, "a logical selection is not necessarily one visual interval");
    rects.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert!(rects.iter().all(|r| r.width > 0.0 && r.height > 0.0));
    assert!(rects[0].x + rects[0].width < rects[1].x);
}

#[test]
fn bidi_isolate_keeps_its_latin_order_inside_an_outer_override() {
    let text = "a\u{202e}b\u{2066}Wi\u{2069}c\u{202c}z";
    let p = para(text, &style(32.0));
    let x = |ch| p.caret(text.find(ch).unwrap(), Affinity::Downstream).x;
    assert!(x('b') > x('c'), "the outer RLO reorders its own actual glyph cells");
    assert!(x('W') < x('i'), "LRI protects the inner logical Latin run from the override");
    let w = text.find('W').unwrap();
    assert_eq!(p.hit_line(0, (3.0 * x('W') + x('i')) / 4.0).offset, w);
    let reset = "a\u{202e}Wi\nCD";
    let q = para(reset, &style(32.0));
    assert!(
        q.caret(reset.find('C').unwrap(), Affinity::Downstream).x
            < q.caret(reset.find('D').unwrap(), Affinity::Downstream).x,
        "explicit levels reset at each hard paragraph"
    );
}

// --- actual OpenType ligature component geometry ----------------------------

fn actual_default_gdef_carets(glyph: u16) -> Vec<f64> {
    // Independent bytes from the actual bundled face, at its default axes.
    // This witness deliberately does not call the new production caret API.
    let bytes = crate::text::bundled::SANS_UPRIGHT_BYTES;
    let u16_at = |at: usize| u16::from_be_bytes(bytes[at..at + 2].try_into().unwrap());
    let u32_at = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let record =
        (0..usize::from(u16_at(4))).map(|i| 12 + i * 16).find(|&at| &bytes[at..at + 4] == b"GDEF").unwrap();
    let table = u32_at(record + 8);
    let list = table + usize::from(u16_at(table + 8));
    let coverage = list + usize::from(u16_at(list));
    let index = match u16_at(coverage) {
        1 => (0..usize::from(u16_at(coverage + 2))).find(|&i| u16_at(coverage + 4 + i * 2) == glyph).unwrap(),
        2 => (0..usize::from(u16_at(coverage + 2)))
            .find_map(|i| {
                let at = coverage + 4 + i * 6;
                let (start, end) = (u16_at(at), u16_at(at + 2));
                (start <= glyph && glyph <= end).then(|| usize::from(u16_at(at + 4) + glyph - start))
            })
            .unwrap(),
        _ => panic!("actual GDEF coverage format"),
    };
    let lig = list + usize::from(u16_at(list + 4 + index * 2));
    (0..usize::from(u16_at(lig)))
        .map(|i| {
            let caret = lig + usize::from(u16_at(lig + 2 + i * 2));
            assert!(matches!(u16_at(caret), 1 | 3), "actual coordinate witness");
            f64::from(i16::from_be_bytes(bytes[caret + 2..caret + 4].try_into().unwrap()))
        })
        .collect()
}

#[test]
fn ligature_components_keep_actual_gdef_carets_and_hit_selection() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    let run = shape(face, 1000.0, "fi", &ShapeOptions::default());
    assert!(run.error.is_none());
    assert_eq!(run.glyphs.len(), 1, "actual bundled GSUB ligature witness");
    let carets = actual_default_gdef_carets(run.glyphs[0].glyph.0);
    assert_eq!(carets, [320.0]);
    let p = para("fi", &style(1000.0));
    assert!(p.error().is_none());
    assert_close(p.caret(1, Affinity::Downstream).x, carets[0]);
    assert_close(p.caret(2, Affinity::Downstream).x, run.advance);
    assert_eq!(p.hit(carets[0], 10.0).offset, 1);
    let mut selected = Vec::new();
    p.selection_rects(0, 1, &mut selected);
    assert_eq!(selected.len(), 1);
    assert_close(selected[0].width, carets[0]);
    selected.clear();
    p.selection_rects(1, 2, &mut selected);
    assert_eq!(selected.len(), 1);
    assert_close(selected[0].x, carets[0]);
    assert_close(selected[0].width, run.advance - carets[0]);
}

#[test]
fn ligature_components_keep_both_actual_ffi_boundaries() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    let run = shape(face, 1000.0, "ffi", &ShapeOptions::default());
    assert!(run.error.is_none());
    assert_eq!(run.glyphs.len(), 1, "actual bundled three-component ligature");
    let carets = actual_default_gdef_carets(run.glyphs[0].glyph.0);
    assert_eq!(carets, [320.0, 636.0]);
    let p = para("ffi", &style(1000.0));
    assert_close(p.caret(1, Affinity::Downstream).x, carets[0]);
    assert_close(p.caret(2, Affinity::Downstream).x, carets[1]);
    assert_eq!(p.hit(carets[1], 10.0).offset, 2);
    let mut selected = Vec::new();
    p.selection_rects(1, 2, &mut selected);
    assert_eq!(selected.len(), 1);
    assert_close(selected[0].x, carets[0]);
    assert_close(selected[0].width, carets[1] - carets[0]);
}

#[test]
fn ligature_character_wrap_reshapes_real_line_fragments() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    let f = shape(face, 1000.0, "f", &ShapeOptions::default());
    let i = shape(face, 1000.0, "i", &ShapeOptions::default());
    let fi = shape(face, 1000.0, "fi", &ShapeOptions::default());
    assert_eq!((f.glyphs.len(), i.glyphs.len(), fi.glyphs.len()), (1, 1, 1));
    let limit = f.advance.max(i.advance);
    assert!(fi.advance > limit, "actual ligature exceeds either component");
    let s = TextStyle { wrapping: Wrapping::Characters, ..style(1000.0) };
    let mut p = laid("fi", &s, limit);
    assert_eq!(line_texts(&p), ["f", "i"]);
    let (mut glyphs, mut lines) = (Vec::new(), Vec::new());
    p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
    assert_eq!(
        glyphs.iter().map(|g| g.glyph).collect::<Vec<_>>(),
        [u32::from(f.glyphs[0].glyph.0), u32::from(i.glyphs[0].glyph.0)]
    );
    assert_close(p.line(0).unwrap().width, f.advance);
    assert_close(p.line(1).unwrap().width, i.advance);
    assert_close(p.caret(1, Affinity::Upstream).x, f.advance);
    assert_close(p.caret(1, Affinity::Downstream).x, 0.0);
    assert_eq!(p.hit(i.advance, p.line(1).unwrap().top + 10.0).offset, 2);
    // Relayout restores the whole real ligature; fragments cannot leak into
    // the shape cache or retarget a frozen paragraph's immutable font.
    p.layout(TextBox::new(None, None));
    glyphs.clear();
    lines.clear();
    p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
    assert_eq!(glyphs.iter().map(|g| g.glyph).collect::<Vec<_>>(), [u32::from(fi.glyphs[0].glyph.0)]);
    assert_close(p.caret(1, Affinity::Downstream).x, actual_default_gdef_carets(fi.glyphs[0].glyph.0)[0]);
}

fn actual_sans_without_caret_list() -> (FontRegistry, crate::text::PackageFamilyId) {
    use crate::text::package::{PackageFace, PackageFamily};
    use std::sync::Arc;
    let input = crate::text::bundled::SANS_UPRIGHT_BYTES;
    let u16_at = |v: &[u8], at: usize| u16::from_be_bytes(v[at..at + 2].try_into().unwrap());
    let u32_at = |v: &[u8], at: usize| u32::from_be_bytes(v[at..at + 4].try_into().unwrap()) as usize;
    let checksum = |data: &[u8]| {
        data.chunks(4).fold(0u32, |sum, chunk| {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    // A real default-instance static SFNT: ordinary default glyf/hmtx
    // stay, all variation tables are absent. Package variable fonts remain
    // rejected by L02; this fixture does not bypass that product boundary.
    let variation = [*b"fvar", *b"gvar", *b"HVAR", *b"VVAR", *b"MVAR", *b"avar", *b"STAT", *b"cvar"];
    let mut tables = std::collections::BTreeMap::new();
    for i in 0..usize::from(u16_at(input, 4)) {
        let at = 12 + i * 16;
        let tag: [u8; 4] = input[at..at + 4].try_into().unwrap();
        if variation.contains(&tag) {
            continue;
        }
        let start = u32_at(input, at + 8);
        let length = u32_at(input, at + 12);
        let mut data = input[start..start + length].to_vec();
        if &tag == b"head" {
            data[8..12].fill(0);
        }
        if &tag == b"GDEF" {
            data[8..10].fill(0);
        }
        tables.insert(tag, data);
    }
    let count = tables.len();
    let power = 1usize << count.ilog2();
    let mut bytes = vec![0u8; 12 + count * 16];
    bytes[..4].copy_from_slice(&input[..4]);
    bytes[4..6].copy_from_slice(&(count as u16).to_be_bytes());
    bytes[6..8].copy_from_slice(&((power * 16) as u16).to_be_bytes());
    bytes[8..10].copy_from_slice(&(power.ilog2() as u16).to_be_bytes());
    bytes[10..12].copy_from_slice(&((count * 16 - power * 16) as u16).to_be_bytes());
    let mut head = None;
    for (i, (tag, data)) in tables.iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let start = bytes.len();
        let at = 12 + i * 16;
        bytes[at..at + 4].copy_from_slice(tag);
        bytes[at + 4..at + 8].copy_from_slice(&checksum(data).to_be_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&(start as u32).to_be_bytes());
        bytes[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend_from_slice(data);
        if tag == b"head" {
            head = Some(start);
        }
    }
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    let adjustment = 0xb1b0_afbau32.wrapping_sub(checksum(&bytes));
    let head = head.unwrap();
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0_afba);
    let mut hash = crate::base::sha256::Sha256::new();
    hash.update(&bytes);
    let digest = hash.finish();
    let bytes: Arc<[u8]> = Arc::from(bytes);
    let face = crate::text::Face::new(crate::text::Font::from_shared(bytes.clone()).unwrap(), &[]).unwrap();
    assert!(face.font().axes().is_empty());
    assert!(!face.font().has_table(crate::text::Tag(*b"fvar")));
    let source = Arc::new(PackageFamily {
        package: "ligature-fixture".into(),
        name: "body".into(),
        digest,
        faces: vec![PackageFace { weight: 400, italic: false, face, bytes }],
    });
    let mut fonts = FontRegistry::bundled().unwrap();
    let family = fonts.register_package_family(source).unwrap();
    (fonts, family)
}

#[test]
fn ligature_missing_gdef_carets_use_actual_unligated_component_metrics() {
    let (fonts, family) = actual_sans_without_caret_list();
    let id = fonts.select_package(family, 400.0, false).unwrap();
    let face = fonts.face(id).unwrap();
    let f = shape(face, 1000.0, "f", &ShapeOptions::default());
    let i = shape(face, 1000.0, "i", &ShapeOptions::default());
    let fi = shape(face, 1000.0, "fi", &ShapeOptions::default());
    assert_eq!(fi.glyphs.len(), 1, "null caret metadata keeps real GSUB");
    assert!(f.advance > i.advance && i.advance > 0.0);
    let s = TextStyle { package_family: Some(family), ..style(1000.0) };
    let p = Paragraph::new(&fonts, "fi", &s, ParagraphKind::Text);
    let actual_component = fi.advance * f.advance / (f.advance + i.advance);
    assert_close(p.caret(1, Affinity::Downstream).x, actual_component);
    assert!(!close(actual_component, fi.advance / 2.0), "no invented equal advances");
    let mut selected = Vec::new();
    p.selection_rects(1, 2, &mut selected);
    assert_eq!(selected.len(), 1);
    assert_close(selected[0].width, fi.advance - actual_component);
}

#[test]
fn frozen_ligature_relayout_keeps_actual_font_ownership_until_last_drop() {
    let memory = crate::base::memory::Memory::default();
    let baseline = memory.current();
    let mut measurer = crate::text::TextMeasurer::new(FontRegistry::bundled().unwrap());
    measurer.install_package_fonts(&crate::text::package::PackageFonts::default(), memory.clone()).unwrap();
    let s = TextStyle { wrapping: Wrapping::Characters, ..style(1000.0) };
    measurer.set(1, &std::rc::Rc::from("fi"), &s, ParagraphKind::Text);
    let retained_font_lower = measurer.font_memory_bounds().0;
    assert!(retained_font_lower > baseline, "the actual parsed-font lower bound is nonempty");
    let mut p = measurer.paragraph(1).unwrap().clone();
    drop(measurer);
    assert!(memory.current() > baseline, "frozen paragraph retains actual font allocation, not only FaceId");
    assert!(
        memory.current() >= retained_font_lower,
        "frozen paragraph retains the actual parsed-font lower bound, not only line buffers or headers"
    );
    let mut q = p.clone();
    let retained = memory.current();
    let limit = sans_advance("f", 1000.0).max(sans_advance("i", 1000.0));
    p.layout(TextBox::new(Some(limit), None));
    q.layout(TextBox::new(Some(limit), None));
    assert_eq!(line_texts(&p), ["f", "i"]);
    assert_eq!(line_texts(&q), ["f", "i"]);
    let mut a = Vec::new();
    let mut b = Vec::new();
    let mut lines = Vec::new();
    p.write_glyphs(Point64::new(0.0, 0.0), &mut a, &mut lines);
    lines.clear();
    q.write_glyphs(Point64::new(0.0, 0.0), &mut b, &mut lines);
    assert_eq!(a, b);
    assert_eq!(a.len(), 2);
    assert!(memory.current() >= retained, "real layout buffers remain accounted");
    drop(q);
    assert!(memory.current() > baseline, "one immutable owner survives another paragraph drop");
    drop(p);
    assert_eq!(memory.current(), baseline, "final paragraph releases font and fragment capacities");
}

#[test]
fn odd_level_ligature_components_use_the_glyphs_physical_gdef_coordinates() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    for text in ["fi", "ffi"] {
        let run = shape(face, 1000.0, text, &ShapeOptions::default());
        assert!(run.error.is_none());
        assert_eq!(run.glyphs.len(), 1);
        let font_carets = actual_default_gdef_carets(run.glyphs[0].glyph.0);
        let displayed = format!("a\u{202e}{text}\u{202c}z");
        let first = displayed.find('f').unwrap();
        let p = para(&displayed, &style(1000.0));
        let left = sans_advance("a", 1000.0);
        assert_close(p.caret(first, Affinity::Downstream).x, left + run.advance);
        for logical_boundary in 1..text.len() {
            let physical = font_carets[text.len() - logical_boundary - 1];
            assert_close(p.caret(first + logical_boundary, Affinity::Downstream).x, left + physical);
            assert_eq!(p.hit(left + physical, 10.0).offset, first + logical_boundary);
        }
        assert_close(p.caret(first + text.len(), Affinity::Upstream).x, left);
        let (mut glyphs, mut lines) = (Vec::new(), Vec::new());
        p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
        let actual = glyphs.iter().find(|g| g.glyph == u32::from(run.glyphs[0].glyph.0)).unwrap();
        assert_close(actual.x, left + run.glyphs[0].x_offset);
        let mut selected = Vec::new();
        p.selection_rects(first, first + 1, &mut selected);
        assert_eq!(selected.len(), 1);
        assert_close(selected[0].x, left + font_carets[font_carets.len() - 1]);
        assert_close(selected[0].right(), left + run.advance);
    }
    // No GDEF means actual logical component metrics, not physical font
    // caret order. Reversing these weights again would be another bug.
    let (fonts, family) = actual_sans_without_caret_list();
    let face = fonts.face(fonts.select_package(family, 400.0, false).unwrap()).unwrap();
    let f = shape(face, 1000.0, "f", &ShapeOptions::default()).advance;
    let i = shape(face, 1000.0, "i", &ShapeOptions::default()).advance;
    let whole = shape(face, 1000.0, "fi", &ShapeOptions::default()).advance;
    let text = "\u{202e}fi\u{202c}";
    let s = TextStyle { package_family: Some(family), ..style(1000.0) };
    let p = Paragraph::new(&fonts, text, &s, ParagraphKind::Text);
    let start = text.find('f').unwrap();
    assert_close(p.caret(start + 1, Affinity::Downstream).x, whole * i / (f + i));
}

#[test]
fn a_middle_ellipsis_uses_actual_override_context_in_either_base_direction() {
    let face = fonts().face(fonts().select(BundledFamily::Sans, 400.0, false).unwrap()).unwrap();
    let id = |ch| u32::from(face.glyph_index(ch).unwrap().0);
    for (direction, control, expected) in
        [(Direction::Ltr, '\u{202e}', ['v', '…', 'a']), (Direction::Rtl, '\u{202d}', ['a', '…', 'v'])]
    {
        let text = format!("{control}abcdefghijklmnopqrstuv\u{202c}");
        let s = TextStyle {
            direction,
            alignment: TextAlign::Left,
            wrapping: Wrapping::Off,
            overflow: Overflow::MiddleEllipsis,
            ..style(1000.0)
        };
        // Preserve the actual original run's positioning/kerning. Isolated
        // glyph advances are not a substitute for these source intervals.
        let raw = para(&text, &TextStyle { overflow: Overflow::Visible, ..s });
        let first = text.find('a').unwrap();
        let last = text.find('v').unwrap();
        let a_width =
            (raw.caret(first + 1, Affinity::Downstream).x - raw.caret(first, Affinity::Downstream).x).abs();
        let v_width =
            (raw.caret(last + 1, Affinity::Upstream).x - raw.caret(last, Affinity::Downstream).x).abs();
        assert!(a_width > 0.0 && v_width > 0.0);
        let limit = a_width + v_width + sans_advance("…", 1000.0);
        let p = laid(&text, &s, limit);
        assert!(p.truncated());
        assert_eq!(p.visible_line_count(), 1);
        assert_close(p.line(0).unwrap().width, limit);
        let (mut glyphs, mut lines) = (Vec::new(), Vec::new());
        p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
        glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(
            glyphs.iter().map(|g| g.glyph).collect::<Vec<_>>(),
            expected.map(id),
            "the actual ellipsis belongs to the source override, not the paragraph base"
        );
        assert!(glyphs[0].x < glyphs[1].x && glyphs[1].x < glyphs[2].x);
    }
}

// A valid whole fi ligature shields the f-only recursive context. Cutting
// the actual source glyph reaches the existing GSUB depth error; no seam,
// fake result, work-budget change or unreachable missing API is used.
fn fragment_retry_gsub() -> Vec<u8> {
    let words = |values: &[u16]| values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>();
    let coverage = words(&[1, 1, 232]);
    let mut ligature = words(&[1, 8, 1, 14]);
    ligature.extend(&coverage);
    ligature.extend(words(&[1, 4, 392, 2, 241]));
    let mut recursive = words(&[3, 1, 1, 12, 0, 1]);
    recursive.extend(&coverage);
    let script = words(&[1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0]);
    let feature = words(&[1, 0x726c, 0x6967, 8, 0, 2, 0, 1]);
    let mut lookups = words(&[2, 0, 0]);
    for (index, (kind, subtable)) in [(4u16, ligature), (5u16, recursive)].into_iter().enumerate() {
        let at = lookups.len() as u16;
        lookups[2 + index * 2..4 + index * 2].copy_from_slice(&at.to_be_bytes());
        lookups.extend(words(&[kind, 0, 1, 8]));
        lookups.extend(subtable);
    }
    let mut table =
        words(&[1, 0, 10, (10 + script.len()) as u16, (10 + script.len() + feature.len()) as u16]);
    table.extend(script);
    table.extend(feature);
    table.extend(lookups);
    table
}
fn actual_fragment_retry_font() -> (FontRegistry, crate::text::PackageFamilyId) {
    use crate::text::package::{PackageFace, PackageFamily};
    use std::sync::Arc;
    let input = crate::text::bundled::SANS_UPRIGHT_BYTES;
    let u16_at = |v: &[u8], at: usize| u16::from_be_bytes(v[at..at + 2].try_into().unwrap());
    let u32_at = |v: &[u8], at: usize| u32::from_be_bytes(v[at..at + 4].try_into().unwrap()) as usize;
    let checksum = |data: &[u8]| {
        data.chunks(4).fold(0u32, |sum, chunk| {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    // A real default-instance static SFNT: ordinary default glyf/hmtx
    // stay, all variation tables are absent. Package variable fonts remain
    // rejected by L02; this fixture does not bypass that product boundary.
    let variation = [*b"fvar", *b"gvar", *b"HVAR", *b"VVAR", *b"MVAR", *b"avar", *b"STAT", *b"cvar"];
    let mut tables = std::collections::BTreeMap::new();
    for i in 0..usize::from(u16_at(input, 4)) {
        let at = 12 + i * 16;
        let tag: [u8; 4] = input[at..at + 4].try_into().unwrap();
        if variation.contains(&tag) {
            continue;
        }
        let start = u32_at(input, at + 8);
        let length = u32_at(input, at + 12);
        let mut data = input[start..start + length].to_vec();
        if &tag == b"head" {
            data[8..12].fill(0);
        }

        tables.insert(tag, data);
    }
    tables.insert(*b"GSUB", fragment_retry_gsub());
    let count = tables.len();
    let power = 1usize << count.ilog2();
    let mut bytes = vec![0u8; 12 + count * 16];
    bytes[..4].copy_from_slice(&input[..4]);
    bytes[4..6].copy_from_slice(&(count as u16).to_be_bytes());
    bytes[6..8].copy_from_slice(&((power * 16) as u16).to_be_bytes());
    bytes[8..10].copy_from_slice(&(power.ilog2() as u16).to_be_bytes());
    bytes[10..12].copy_from_slice(&((count * 16 - power * 16) as u16).to_be_bytes());
    let mut head = None;
    for (i, (tag, data)) in tables.iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let start = bytes.len();
        let at = 12 + i * 16;
        bytes[at..at + 4].copy_from_slice(tag);
        bytes[at + 4..at + 8].copy_from_slice(&checksum(data).to_be_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&(start as u32).to_be_bytes());
        bytes[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend_from_slice(data);
        if tag == b"head" {
            head = Some(start);
        }
    }
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    let adjustment = 0xb1b0_afbau32.wrapping_sub(checksum(&bytes));
    let head = head.unwrap();
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0_afba);
    let mut hash = crate::base::sha256::Sha256::new();
    hash.update(&bytes);
    let digest = hash.finish();
    let bytes: Arc<[u8]> = Arc::from(bytes);
    let face = crate::text::Face::new(crate::text::Font::from_shared(bytes.clone()).unwrap(), &[]).unwrap();
    assert!(face.font().axes().is_empty());
    assert!(!face.font().has_table(crate::text::Tag(*b"fvar")));
    let source = Arc::new(PackageFamily {
        package: "fragment-retry-fixture".into(),
        name: "body".into(),
        digest,
        faces: vec![PackageFace { weight: 400, italic: false, face, bytes }],
    });
    let mut fonts = FontRegistry::bundled().unwrap();
    let family = fonts.register_package_family(source).unwrap();
    (fonts, family)
}

fn retry_style(family: crate::text::PackageFamilyId) -> TextStyle {
    TextStyle { package_family: Some(family), wrapping: Wrapping::Words, ..style(1000.0) }
}

#[test]
fn actual_ligature_fragment_error_can_retry_a_valid_wider_box() {
    let (fonts, family) = actual_fragment_retry_font();
    let face = fonts.face(fonts.select_package(family, 400.0, false).unwrap()).unwrap();
    assert!(matches!(
        shape(face, 1000.0, "f", &ShapeOptions::default()).error,
        Some(crate::text::FontError::Limit(_))
    ));
    let whole = shape(face, 1000.0, "fi", &ShapeOptions::default());
    assert!(whole.error.is_none());
    assert_eq!(whole.glyphs.len(), 1);
    let mut p = Paragraph::new(&fonts, "fi", &retry_style(family), ParagraphKind::Text);
    assert!(p.error().is_none());
    p.layout(TextBox::new(Some(1.0), None));
    assert!(
        matches!(p.error(), Some(crate::text::FontError::Limit(_))),
        "actual selected narrow fragment fails"
    );
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
    assert!(glyphs.is_empty());
    p.layout(TextBox::new(None, None));
    assert!(p.error().is_none(), "a new valid box retries the same immutable source/style");
    p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
    assert_eq!(glyphs.iter().map(|g| g.glyph).collect::<Vec<_>>(), [392]);
    assert_close(p.line(0).unwrap().width, whole.advance);
    p.layout(TextBox::new(Some(1.0), None));
    assert!(p.error().is_some());
    p.layout(TextBox::new(None, None));
    assert!(p.error().is_none());
}

#[test]
fn late_measurer_fragment_failure_reports_then_matches_fresh_valid_placement() {
    let (fonts, family) = actual_fragment_retry_font();
    let mut warm = crate::text::TextMeasurer::new(fonts.clone());
    let mut fresh = crate::text::TextMeasurer::new(fonts);
    let s = retry_style(family);
    let text = std::rc::Rc::from("fi");
    warm.set(1, &text, &s, ParagraphKind::Text);
    fresh.set(1, &text, &s, ParagraphKind::Text);
    assert!(warm.place(1, TextBox::new(None, None)).is_some());
    assert!(
        warm.place(1, TextBox::new(Some(1.0), None)).is_none(),
        "actual late failure does not return paintable paragraph"
    );
    let failures = warm.take_failures();
    assert_eq!(failures.values.len(), 1);
    assert_eq!(failures.values[0].0, 1);
    assert!(matches!(failures.values[0].1, crate::text::FontError::Limit(_)));
    let (mut a, mut b, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    warm.place(1, TextBox::new(None, None)).expect("warm valid box retries").write_glyphs(
        Point64::new(0.0, 0.0),
        &mut a,
        &mut lines,
    );
    lines.clear();
    fresh.place(1, TextBox::new(None, None)).expect("fresh valid box").write_glyphs(
        Point64::new(0.0, 0.0),
        &mut b,
        &mut lines,
    );
    assert_eq!(a, b);
    assert_eq!(a.len(), 1);
    assert!(warm.take_failures().values.is_empty(), "recovered box has no stale pending source error");
}

// Actual long ligature with the original positioning tables retained.
fn long_ligature_gsub(count: usize) -> Vec<u8> {
    assert!((2..=u16::MAX as usize).contains(&count));
    let words = |values: &[u16]| values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>();
    let mut ligature = words(&[1, 8, 1, 14, 1, 1, 232, 1, 4, 392, count as u16]);
    ligature.extend((1..count).flat_map(|_| 241u16.to_be_bytes()));
    let script = words(&[1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0]);
    let feature = words(&[1, 0x726c, 0x6967, 8, 0, 1, 0]);
    let mut lookups = words(&[1, 4, 4, 0, 1, 8]);
    lookups.extend(ligature);
    let mut table =
        words(&[1, 0, 10, (10 + script.len()) as u16, (10 + script.len() + feature.len()) as u16]);
    table.extend(script);
    table.extend(feature);
    table.extend(lookups);
    table
}
fn actual_long_ligature_font(count: usize) -> (FontRegistry, crate::text::PackageFamilyId) {
    use crate::text::package::{PackageFace, PackageFamily};
    use std::sync::Arc;
    let input = crate::text::bundled::SANS_UPRIGHT_BYTES;
    let u16_at = |v: &[u8], at: usize| u16::from_be_bytes(v[at..at + 2].try_into().unwrap());
    let u32_at = |v: &[u8], at: usize| u32::from_be_bytes(v[at..at + 4].try_into().unwrap()) as usize;
    let checksum = |data: &[u8]| {
        data.chunks(4).fold(0u32, |sum, chunk| {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    // A real default-instance static SFNT: ordinary default glyf/hmtx
    // stay, all variation tables are absent. Package variable fonts remain
    // rejected by L02; this fixture does not bypass that product boundary.
    let variation = [*b"fvar", *b"gvar", *b"HVAR", *b"VVAR", *b"MVAR", *b"avar", *b"STAT", *b"cvar"];
    let mut tables = std::collections::BTreeMap::new();
    for i in 0..usize::from(u16_at(input, 4)) {
        let at = 12 + i * 16;
        let tag: [u8; 4] = input[at..at + 4].try_into().unwrap();
        if variation.contains(&tag) {
            continue;
        }
        let start = u32_at(input, at + 8);
        let length = u32_at(input, at + 12);
        let mut data = input[start..start + length].to_vec();
        if &tag == b"head" {
            data[8..12].fill(0);
        }

        tables.insert(tag, data);
    }
    tables.insert(*b"GSUB", long_ligature_gsub(count));
    let count = tables.len();
    let power = 1usize << count.ilog2();
    let mut bytes = vec![0u8; 12 + count * 16];
    bytes[..4].copy_from_slice(&input[..4]);
    bytes[4..6].copy_from_slice(&(count as u16).to_be_bytes());
    bytes[6..8].copy_from_slice(&((power * 16) as u16).to_be_bytes());
    bytes[8..10].copy_from_slice(&(power.ilog2() as u16).to_be_bytes());
    bytes[10..12].copy_from_slice(&((count * 16 - power * 16) as u16).to_be_bytes());
    let mut head = None;
    for (i, (tag, data)) in tables.iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let start = bytes.len();
        let at = 12 + i * 16;
        bytes[at..at + 4].copy_from_slice(tag);
        bytes[at + 4..at + 8].copy_from_slice(&checksum(data).to_be_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&(start as u32).to_be_bytes());
        bytes[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend_from_slice(data);
        if tag == b"head" {
            head = Some(start);
        }
    }
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    let adjustment = 0xb1b0_afbau32.wrapping_sub(checksum(&bytes));
    let head = head.unwrap();
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0_afba);
    let mut hash = crate::base::sha256::Sha256::new();
    hash.update(&bytes);
    let digest = hash.finish();
    let bytes: Arc<[u8]> = Arc::from(bytes);
    let face = crate::text::Face::new(crate::text::Font::from_shared(bytes.clone()).unwrap(), &[]).unwrap();
    assert!(face.font().axes().is_empty());
    assert!(!face.font().has_table(crate::text::Tag(*b"fvar")));
    let source = Arc::new(PackageFamily {
        package: "prefix-cost-fixture".into(),
        name: "body".into(),
        digest,
        faces: vec![PackageFace { weight: 400, italic: false, face, bytes }],
    });
    let mut fonts = FontRegistry::bundled().unwrap();
    let family = fonts.register_package_family(source).unwrap();
    (fonts, family)
}

#[test]
fn a_separable_shaped_suffix_is_not_reshaped_for_every_later_line() {
    for count in [32usize, 64, 128] {
        let (fonts, family) = actual_long_ligature_font(count);
        let face = fonts.face(fonts.select_package(family, 400.0, false).unwrap()).unwrap();
        assert!(face.font().has_table(crate::text::Tag(*b"GPOS")));
        let text = format!("f{}", "i".repeat(count - 1));
        let whole = shape(face, 1000.0, &text, &ShapeOptions::default());
        assert!(whole.error.is_none());
        assert_eq!(whole.glyphs.len(), 1);
        assert_eq!(whole.glyphs[0].glyph.0, 392);
        let one = shape(face, 1000.0, "i", &ShapeOptions::default());
        assert!(one.error.is_none());
        assert_eq!(one.glyphs.len(), 1);
        let s = TextStyle { package_family: Some(family), wrapping: Wrapping::Characters, ..style(1000.0) };
        let mut p = Paragraph::new(&fonts, &text, &s, ParagraphKind::Text);
        assert!(p.error().is_none());
        crate::text::shape::begin_shape_source_lengths();
        p.layout(TextBox::new(Some(one.advance), None));
        let work = crate::text::shape::take_shape_source_lengths();
        assert!(p.error().is_none());
        assert_eq!(p.line_count(), count);
        let (mut glyphs, mut lines) = (Vec::new(), Vec::new());
        p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
        assert_eq!(glyphs.len(), count);
        assert_eq!(glyphs[0].glyph, u32::from(face.glyph_index('f').unwrap().0));
        assert!(glyphs[1..].iter().all(|g| g.glyph == u32::from(face.glyph_index('i').unwrap().0)));
        // Short probes own at most f/fi. The one remaining long suffix is
        // shaped once; its actual independent glyph owners supply every
        // later subrange. This checks source work, not elapsed time or a
        // new product budget. A list of successively shorter suffix inputs
        // is the precise regression, even when GSUB itself skips them.
        assert_eq!(work.into_iter().filter(|&n| n > 2).collect::<Vec<_>>(), [count - 1]);
        // A new actual box must recover the original ligature and metrics;
        // no derived suffix replaces the reusable whole-text shape.
        p.layout(TextBox::default());
        assert!(p.error().is_none());
        assert_eq!(p.line_count(), 1);
        glyphs.clear();
        lines.clear();
        p.write_glyphs(Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].glyph, 392);
        assert_close(p.line(0).unwrap().width, whole.advance);
    }
}
