//! Tests of fonts and shaping against the bundled faces.
//!
//! Reference values come from two independent implementations:
//! `tools/font_reference.py` (hmtx + HVAR advances and glyf + gvar bounds)
//! and macOS CoreText (`CTLine` at 1000 px with `opsz` 18 and `GRAD` 0),
//! which also gives kerning and mark positions. The bundled faces have
//! 1000 units per em, so at 1000 px a px is a font unit.

mod builder;
mod bundled_contract;
mod font_layout;
pub(super) mod raster;

use std::sync::OnceLock;

use desen_frame::Command;

use super::*;

fn fonts() -> &'static BundledFonts {
    static FONTS: OnceLock<BundledFonts> = OnceLock::new();
    FONTS.get_or_init(|| BundledFonts::load().unwrap())
}

fn sans(weight: f64) -> &'static Face {
    fonts().select(BundledFamily::Sans, weight, false).unwrap()
}

fn sans_italic(weight: f64) -> &'static Face {
    fonts().select(BundledFamily::Sans, weight, true).unwrap()
}

fn mono() -> &'static Face {
    fonts().select(BundledFamily::Mono, 400.0, false).unwrap()
}

fn latin() -> ShapeOptions<'static> {
    ShapeOptions::script(b"latn")
}

fn glyph(face: &Face, c: char) -> GlyphId {
    face.glyph_index(c).unwrap_or_else(|| panic!("{c:?} is not mapped"))
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!((actual - expected).abs() < 1e-3, "{what}: {actual} != {expected}");
}

#[test]
fn bundled_faces_load_with_their_instances() {
    let faces: Vec<_> = fonts().faces().collect();
    assert_eq!(faces.len(), BUNDLED_FONTS.len());
    for (bundled, face) in &faces {
        if bundled.component.0 == 0 {
            assert!(face.font().glyph_count() > 600, "{bundled:?}");
        } else {
            assert!(face.font().glyph_count() > 0, "a coverage source has real glyphs: {bundled:?}");
        }
        match (bundled.family, bundled.component.0) {
            (BundledFamily::Sans, 0) => {
                assert_eq!(face.font().axes().len(), 3);
                let wght = face.font().axes().iter().position(|a| a.tag == Tag(*b"wght")).unwrap();
                // fvar: wght 400..700, avar remaps 500 and 600.
                let expected = match bundled.weight {
                    400 => 0,
                    500 => 8099,
                    600 => 12242,
                    _ => 16384,
                };
                assert_eq!(face.coords()[wght], expected, "{bundled:?}");
                assert_eq!(face.coords().iter().filter(|&&c| c != 0).count(), usize::from(expected != 0));
            }
            _ => assert!(face.font().axes().is_empty()),
        }
    }
    assert!(!sans(400.0).is_synthetic_oblique());
    assert!(!sans_italic(700.0).is_synthetic_oblique());
    assert!(fonts().select(BundledFamily::Mono, 400.0, true).unwrap().is_synthetic_oblique());
    // Both required Mono weights are actual distinct font faces.
    assert!(!std::ptr::eq(fonts().select(BundledFamily::Mono, 700.0, false).unwrap(), mono()));
    assert!(std::ptr::eq(sans(450.0), sans(500.0)));
    assert!(std::ptr::eq(sans(300.0), sans(400.0)));
    assert!(std::ptr::eq(sans(900.0), sans(700.0)));
}

#[test]
fn cmap_maps_ascii_and_turkish_letters() {
    let turkish = "çğıİöşüÇĞÖŞÜ";
    for (bundled, face) in fonts().faces() {
        if bundled.family == BundledFamily::Emoji {
            // Exact unmodified approved OpenMoji16.0.0 cmap.
            assert_eq!(face.glyph_index('😀'), Some(GlyphId(2117)));
            assert_eq!(face.glyph_index('\u{200D}'), Some(GlyphId(26)));
            assert_eq!(face.glyph_index('\u{FE0F}'), Some(GlyphId(25)));
            assert_eq!(face.glyph_index('\u{1FAE8}'), Some(GlyphId(3635)));
            assert_eq!(face.glyph_index('\u{1FAE9}'), Some(GlyphId(3636)));
            assert_eq!(face.glyph_index('\u{10FFFD}'), None);
            continue;
        }
        // The existing Latin primaries and LGC coverage keep all original
        // Latin assertions. Symbol/Coptic/Math-only sources are exercised by
        // the complete native BUNDLED_FONTS block contract, not Latin glyphs.
        if bundled.component.0 > 1 {
            continue;
        }
        for c in (0x20u8..0x7F).map(char::from).chain(turkish.chars()) {
            assert!(face.glyph_index(c).is_some(), "{bundled:?} does not map {c:?}");
        }
        assert_ne!(face.glyph_index('ı'), face.glyph_index('i'));
        assert_ne!(face.glyph_index('İ'), face.glyph_index('I'));
        assert_eq!(face.glyph_index('\u{10FFFD}'), None);
    }
    assert_eq!(glyph(sans(400.0), 'A'), GlyphId(1));
    assert_eq!(glyph(mono(), 'A'), GlyphId(36));
}

/// Every point's extent and the stored `glyf` box agree at the default
/// instance, and every contour is closed.
fn check_outlines(face: &Face, step: usize) {
    let font = face.font();
    let units = face.units_per_em();
    for g in (0..font.glyph_count()).step_by(step).map(GlyphId) {
        let raw = face.raw_outline(g).unwrap();
        let commands = face.outline(g).unwrap();
        let stored = font.stored_glyph_bounds(g).unwrap();
        let Some(stored) = stored else {
            assert!(commands.is_empty(), "glyph {g:?}");
            continue;
        };
        if raw.points.is_empty() {
            continue;
        }
        let min_x = raw.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = raw.points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = raw.points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = raw.points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        // Scaled composite components may round their stored box by a unit.
        let tolerance = 1.0;
        for (value, bound) in [(min_x, stored[0]), (min_y, stored[1]), (max_x, stored[2]), (max_y, stored[3])]
        {
            assert!((value - f64::from(bound)).abs() <= tolerance, "glyph {g:?}: {value} vs {stored:?}");
        }
        let mut open = false;
        for command in &commands {
            let points: &[desen_frame::Point] = match command {
                Command::Move(p) => {
                    assert!(!open, "glyph {g:?}: Move inside an open contour");
                    open = true;
                    &[*p]
                }
                Command::Line(p) => &[*p],
                Command::Quad(c, p) => &[*c, *p],
                Command::Cubic(..) | Command::Conic(..) => panic!("TrueType outlines are quadratic"),
                Command::Close => {
                    assert!(open, "glyph {g:?}: Close without Move");
                    open = false;
                    &[]
                }
            };
            for p in points {
                assert!(open);
                let (x, y) = (f64::from(p.x) * units, -f64::from(p.y) * units);
                assert!(x >= min_x - 0.01 && x <= max_x + 0.01 && y >= min_y - 0.01 && y <= max_y + 0.01);
            }
        }
        assert!(!open, "glyph {g:?}: unclosed contour");
        assert_eq!(commands.iter().filter(|c| matches!(c, Command::Move(_))).count(), raw.contour_ends.len());
    }
}

#[test]
fn outlines_are_closed_and_match_stored_bounds() {
    check_outlines(mono(), 1);
    check_outlines(sans(400.0), 1);
    check_outlines(sans_italic(400.0), 1);
}

#[test]
fn outlines_at_varied_instances_resolve() {
    // Every glyph of the most varied faces resolves without error.
    for face in [sans(500.0), sans(700.0), sans_italic(600.0)] {
        for g in (0..face.font().glyph_count()).map(GlyphId) {
            face.outline(g).unwrap();
        }
    }
}

fn bounds(face: &Face, c: char) -> [f64; 4] {
    let raw = face.raw_outline(glyph(face, c)).unwrap();
    let xs = raw.points.iter().map(|p| p.x);
    let ys = raw.points.iter().map(|p| p.y);
    [
        xs.clone().fold(f64::INFINITY, f64::min),
        ys.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.fold(f64::NEG_INFINITY, f64::max),
    ]
}

#[test]
fn variable_instances_match_the_reference_script() {
    // tools/font_reference.py crates/desen-core/fonts/google-sans.ttf 700 "AVTo gåİ%"
    let bold = sans(700.0);
    let expected: [(char, f64, [f64; 4]); 7] = [
        ('A', 722.0, [15.0, 0.0, 707.0, 716.0]),
        ('V', 686.0, [15.0, 0.0, 671.0, 716.0]),
        ('T', 579.0, [22.0, 0.0, 557.0, 716.0]),
        ('o', 613.0, [35.0, -16.0, 578.0, 526.0]),
        ('g', 622.0, [35.0, -232.0, 559.0, 526.0]),
        ('å', 560.0, [35.0, -16.0, 504.0, 800.0]),
        ('İ', 297.0, [73.0, 0.0, 223.0, 930.0]),
    ];
    for (c, advance, expected_bounds) in expected {
        assert_close(bold.advance(glyph(bold, c)), advance, &format!("advance of {c}"));
        for (actual, expected) in bounds(bold, c).iter().zip(expected_bounds) {
            assert_close(*actual, expected, &format!("bounds of {c}"));
        }
    }
    // tools/font_reference.py crates/desen-core/fonts/google-sans-italic.ttf 600 "AVTo gåİ%"
    let italic = sans_italic(600.0);
    let expected: [(char, f64, [f64; 4]); 6] = [
        ('A', 707.6011962890625, [-30.0, 0.0, 647.6011962890625, 716.0]),
        ('T', 566.865234375, [83.0224609375, 0.0, 625.865234375, 716.0]),
        ('g', 618.427001953125, [-1.7359619140625, -232.0, 599.6798095703125, 526.0]),
        ('å', 551.6798095703125, [16.2640380859375, -15.7471923828125, 515.438232421875, 798.7359619140625]),
        ('İ', 281.348388671875, [34.494384765625, 0.0, 313.359619140625, 921.438232421875]),
        ('%', 840.382080078125, [84.0, -16.0, 792.382080078125, 732.0]),
    ];
    for (c, advance, expected_bounds) in expected {
        assert_close(italic.advance(glyph(italic, c)), advance, &format!("italic advance of {c}"));
        for (actual, expected) in bounds(italic, c).iter().zip(expected_bounds) {
            assert_close(*actual, expected, &format!("italic bounds of {c}"));
        }
    }
}

#[test]
fn bold_differs_from_regular() {
    let (regular, bold) = (sans(400.0), sans(700.0));
    let o = glyph(regular, 'o');
    assert_eq!(regular.advance(o), 594.0);
    assert_eq!(bold.advance(o), 613.0);
    assert_ne!(regular.outline(o).unwrap(), bold.outline(o).unwrap());
    // The stroke of `l` is wider in bold.
    let l = glyph(regular, 'l');
    let width = |face: &Face| {
        let raw = face.raw_outline(l).unwrap();
        let xs = raw.points.iter().map(|p| p.x);
        xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min)
    };
    assert!(width(bold) > width(regular) + 20.0);
}

#[test]
fn the_script_selects_the_language_system() {
    let face = sans(400.0);
    let first_advance = |options: &ShapeOptions<'_>| shape(face, 1000.0, "AV", options).glyphs[0].advance;
    // Google Sans keeps the A–V pair in a Latin-only lookup.
    assert_eq!(first_advance(&ShapeOptions::default()), 590.0);
    assert_eq!(first_advance(&ShapeOptions::script(b"DFLT")), 670.0);
    // A script the font does not list falls back to DFLT.
    assert_eq!(first_advance(&ShapeOptions::script(b"zzzz")), 670.0);
}

#[test]
fn kerning_matches_coretext() {
    // (weight, italic, [A, V] advances in "AV", [T, o] advances in "To").
    let expected: [(f64, bool, [f64; 2], [f64; 2]); 6] = [
        (400.0, false, [590.0, 633.0], [460.0, 594.0]),
        (500.0, false, [610.762, 659.199], [484.222, 603.392]),
        (600.0, false, [621.382, 672.601], [496.612, 608.197]),
        (700.0, false, [632.0, 686.0], [509.0, 613.0]),
        (400.0, true, [573.0, 632.0], [461.0, 593.0]),
        (700.0, true, [626.0, 686.0], [509.0, 612.0]),
    ];
    for (weight, italic, av, to) in expected {
        let face = if italic { sans_italic(weight) } else { sans(weight) };
        for (text, advances) in [("AV", av), ("To", to)] {
            let run = shape(face, 1000.0, text, &latin());
            let actual: Vec<f64> = run.glyphs.iter().map(|g| g.advance).collect();
            for (a, e) in actual.iter().zip(advances) {
                assert!(
                    (a - e).abs() < 1e-3,
                    "{text} at {weight} italic {italic}: {actual:?} vs {advances:?}"
                );
            }
        }
    }
    // Without kerning the pair is wider.
    let face = sans(400.0);
    let unkerned = face.advance(glyph(face, 'A')) + face.advance(glyph(face, 'V'));
    assert_eq!(unkerned, 670.0 + 633.0);
}

#[test]
fn shaping_a_word_matches_coretext() {
    let expected = [
        (sans(400.0), 7787.0),
        (sans(500.0), 8053.935),
        (sans(600.0), 8190.484),
        (sans(700.0), 8327.0),
        (sans_italic(400.0), 7816.0),
        (sans_italic(700.0), 8366.0),
    ];
    for (face, total) in expected {
        let run = shape(face, 1000.0, "Hamburgefonstiv", &latin());
        assert!((run.advance - total).abs() < 2e-3, "{} vs {total}", run.advance);
    }
    // Liberation Mono: every advance is 1229 units of 2048.
    let run = shape(mono(), 2048.0, "Hamburgefonstiv", &latin());
    assert!(run.glyphs.iter().all(|g| g.advance == 1229.0));
}

#[test]
fn shaping_a_sentence_builds_clusters_for_carets() {
    let face = sans(400.0);
    let text = "AVATAR ğüşiöç İzmir";
    let run = shape(face, 16.0, text, &latin());
    assert_eq!(run.glyphs.len(), text.chars().count());
    assert_eq!(run.clusters.len(), text.chars().count());
    let sum: f64 = run.glyphs.iter().map(|g| g.advance).sum();
    assert_close(run.advance, sum, "total advance");
    // Clusters tile the text and the glyphs.
    let mut offset = 0;
    let mut glyph_index = 0;
    for cluster in &run.clusters {
        assert_eq!(cluster.start, offset);
        assert_eq!(cluster.glyph_start, glyph_index);
        offset = cluster.end;
        glyph_index = cluster.glyph_end;
    }
    assert_eq!(offset, text.len());
    // "AVATAR" is kerned: CoreText gives 3484 units at 1000 px.
    let avatar = shape(face, 1000.0, "AVATAR", &latin());
    assert!((avatar.advance - 3484.0).abs() < 1e-9);
    // Carets and hit testing: 'ğ' starts at byte 7 and is two bytes long.
    let g = run.cluster_at(7).unwrap();
    assert_eq!(run.cluster_at(8), Some(g));
    let cluster = run.clusters[g];
    assert_eq!((cluster.start, cluster.end), (7, 9));
    assert_eq!(run.caret_x(7), cluster.x);
    assert_eq!(run.caret_x(8), cluster.x, "inside a cluster snaps to its start");
    assert_eq!(run.caret_x(text.len()), run.advance);
    assert_eq!(run.hit_test(cluster.x + cluster.advance * 0.25), 7);
    assert_eq!(run.hit_test(cluster.x + cluster.advance * 0.75), 9);
    assert_eq!(run.hit_test(-5.0), 0);
    assert_eq!(run.hit_test(run.advance + 5.0), text.len());
    // The same run through the positions iterator.
    let positions: Vec<_> = run.positions().collect();
    assert_eq!(positions[0].1, 0.0);
    assert_close(positions[1].1, run.glyphs[0].advance, "second pen position");
}

#[test]
fn caller_clusters_group_characters() {
    let face = sans(400.0);
    // "e" + combining acute is one grapheme cluster, followed by "x".
    let text = "e\u{301}x";
    let run = shape(face, 1000.0, text, &latin().with_clusters(&[0, 3, 99]));
    assert_eq!(run.clusters.len(), 2);
    assert_eq!((run.clusters[0].start, run.clusters[0].end), (0, 3));
    assert_eq!((run.clusters[0].glyph_start, run.clusters[0].glyph_end), (0, 2));
    assert_eq!(run.glyphs[1].cluster, 0);
    assert_eq!(run.hit_test(run.clusters[0].advance * 0.9), 3);
    // Boundaries inside a character are ignored.
    let run = shape(face, 1000.0, "ğa", &latin().with_clusters(&[1, 2]));
    assert_eq!(run.clusters.iter().map(|c| c.start).collect::<Vec<_>>(), vec![0, 2]);
}

#[test]
fn marks_attach_to_their_base_like_coretext() {
    let face = sans(400.0);
    // CoreText: q (600 units) then the acute at pen 106, the diaeresis
    // stacked on it at (102, 226).
    let run = shape(face, 1000.0, "q\u{301}\u{308}", &latin());
    let acute = run.glyphs[1];
    let diaeresis = run.glyphs[2];
    assert_eq!(face.glyph_class(acute.glyph), GlyphClass::Mark);
    assert_eq!((acute.glyph, diaeresis.glyph), (GlyphId(2017), GlyphId(2014)));
    assert_eq!(run.glyphs[0].advance, 600.0);
    assert_eq!((acute.advance, diaeresis.advance), (0.0, 0.0));
    let pen = run.glyphs[0].advance;
    assert_close(pen + acute.x_offset, 106.0, "acute x");
    assert_close(acute.y_offset, 0.0, "acute y");
    assert_close(pen + diaeresis.x_offset, 102.0, "diaeresis x");
    assert_close(diaeresis.y_offset, -226.0, "diaeresis y (downward positive)");
    assert_close(run.advance, 600.0, "marks add no advance");
}

#[test]
fn metrics_come_from_hhea_os2_and_post() {
    let face = sans(400.0);
    let m = face.metrics();
    assert_eq!((m.units_per_em, m.ascender, m.descender, m.line_gap), (1000.0, 966.0, -286.0, 0.0));
    assert_eq!((m.x_height, m.cap_height), (Some(510.0), Some(716.0)));
    assert_eq!((m.underline_position, m.underline_thickness), (-160.0, 84.0));
    let line = face.line_metrics(16.0);
    assert_close(line.ascent, 15.456, "ascent");
    assert_close(line.descent, 4.576, "descent");
    assert_close(line.height(), 20.032, "TX5 natural line height");
    let mono_line = mono().line_metrics(2048.0);
    assert_eq!((mono_line.ascent, mono_line.descent, mono_line.line_gap), (1705.0, 615.0, 0.0));
    // Bold keeps the vertical metrics (MVAR has no entry for them).
    assert_eq!(sans(700.0).line_metrics(16.0), line);
}

#[test]
fn synthetic_oblique_shears_outlines_by_twelve_degrees() {
    let upright = mono();
    let oblique = fonts().select(BundledFamily::Mono, 400.0, true).unwrap();
    let l = glyph(upright, 'l');
    let (a, b) = (upright.outline(l).unwrap(), oblique.outline(l).unwrap());
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        if let (Command::Move(p) | Command::Line(p), Command::Move(q) | Command::Line(q)) = (a, b) {
            let expected = f64::from(p.x) - SYNTHETIC_OBLIQUE_SHEAR * f64::from(p.y);
            assert!((f64::from(q.x) - expected).abs() < 1e-5);
            assert_eq!(p.y, q.y);
        }
    }
    assert!((SYNTHETIC_OBLIQUE_SHEAR - 12f64.to_radians().tan()).abs() < 1e-15);
    assert_eq!(upright.advance(l), oblique.advance(l));
}

#[test]
fn fallback_picks_the_first_face_covering_a_cluster() {
    let chain = [mono(), sans(400.0)];
    assert_eq!(fallback_face("a", &chain), 0);
    // Liberation Mono has no Thai; Google Sans does.
    assert!(!mono().covers("\u{0E01}"));
    assert_eq!(fallback_face("\u{0E01}", &chain), 1);
    // A cluster is covered only when every character is.
    assert_eq!(fallback_face("a\u{0E01}", &chain), 1);
    assert_eq!(fallback_face("\u{10FFFD}", &chain), 0);
    let run = shape(chain[0], 10.0, "\u{10FFFD}", &latin());
    assert_eq!(run.glyphs[0].glyph, GlyphId::NOTDEF);
    assert!(run.glyphs[0].advance > 0.0);
}

#[test]
fn degenerate_sizes_shape_to_zero() {
    let face = sans(400.0);
    for size in [0.0, -3.0, f64::NAN, f64::INFINITY] {
        let run = shape(face, size, "abc", &latin());
        assert_eq!(run.advance, 0.0);
    }
    let empty = shape(face, 16.0, "", &latin());
    assert!(empty.glyphs.is_empty() && empty.clusters.is_empty());
    assert_eq!(empty.caret_x(0), 0.0);
    assert_eq!(empty.hit_test(3.0), 0);
}

// ---------------------------------------------------------------------------
// Built fonts: composites, off-curve contours, the kern table, malformed data

fn square(x: i16, y: i16, size: i16) -> Vec<(i16, i16, bool)> {
    vec![(x, y, true), (x, y + size, true), (x + size, y + size, true), (x + size, y, true)]
}

fn test_font() -> Vec<u8> {
    use builder::{Placement, TestFont, Transform, composite_glyph, simple_glyph};
    let notdef = simple_glyph(&[&square(50, 0, 400)]);
    let a = simple_glyph(&[&square(0, 0, 100)]);
    let scaled =
        composite_glyph(&[(1, Placement::Offset(200, 50), Transform::Scale(0.5))], [200, 50, 250, 100]);
    // Rotated 90° counter-clockwise: x' = -y, y' = x.
    let rotated = composite_glyph(
        &[(1, Placement::Offset(300, 0), Transform::Matrix([0.0, 1.0, -1.0, 0.0]))],
        [200, 0, 300, 100],
    );
    // The second square's point 0 meets the first square's point 2.
    let matched = composite_glyph(
        &[(1, Placement::Offset(0, 0), Transform::None), (1, Placement::Match(2, 0), Transform::None)],
        [0, 0, 200, 200],
    );
    let circle = simple_glyph(&[&[(0, 100, false), (100, 100, false), (100, 0, false), (0, 0, false)]]);
    TestFont {
        units_per_em: 1000,
        cmap: vec![('A', 1), ('B', 2), ('C', 3), ('D', 4), ('O', 5)],
        advances: vec![500, 600, 700, 800, 900, 1000],
        glyphs: vec![notdef, a, scaled, rotated, matched, circle],
        kern: vec![(1, 2, -50), (2, 1, 30)],
    }
    .build()
}

fn built_face() -> Face {
    let font = Font::from_shared(test_font().into()).unwrap();
    Face::new(font, &[]).unwrap()
}

fn points(face: &Face, g: u16) -> Vec<(f64, f64)> {
    face.raw_outline(GlyphId(g)).unwrap().points.iter().map(|p| (p.x, p.y)).collect()
}

#[test]
fn composite_glyphs_apply_offsets_and_transforms() {
    let face = built_face();
    assert_eq!(points(&face, 1), vec![(0.0, 0.0), (0.0, 100.0), (100.0, 100.0), (100.0, 0.0)]);
    assert_eq!(points(&face, 2), vec![(200.0, 50.0), (200.0, 100.0), (250.0, 100.0), (250.0, 50.0)]);
    assert_eq!(points(&face, 3), vec![(300.0, 0.0), (200.0, 0.0), (200.0, 100.0), (300.0, 100.0)]);
    let matched = points(&face, 4);
    assert_eq!(matched.len(), 8);
    assert_eq!(matched[4], (100.0, 100.0));
    assert_eq!(matched[6], (200.0, 200.0));
    assert_eq!(face.raw_outline(GlyphId(4)).unwrap().contour_ends, vec![3, 7]);
    assert_eq!(
        face.outline(GlyphId(2)).unwrap(),
        vec![
            Command::Move(desen_frame::Point { x: 0.2, y: -0.05 }),
            Command::Line(desen_frame::Point { x: 0.2, y: -0.1 }),
            Command::Line(desen_frame::Point { x: 0.25, y: -0.1 }),
            Command::Line(desen_frame::Point { x: 0.25, y: -0.05 }),
            Command::Close,
        ]
    );
}

#[test]
fn outputs_never_hold_negative_zero() {
    let face = built_face();
    let positive_if_zero = |v: f32| v != 0.0 || v.is_sign_positive();
    let mut zeros = 0;
    for command in face.outline(GlyphId(1)).unwrap() {
        if let Command::Move(p) | Command::Line(p) = command {
            assert!(positive_if_zero(p.x) && positive_if_zero(p.y), "{p:?}");
            zeros += usize::from(p.y == 0.0);
        }
    }
    assert!(zeros > 0, "the square has points on the baseline");
    let run = shape(&face, 10.0, "AB", &latin());
    assert!(run.glyphs.iter().all(|g| g.y_offset.is_sign_positive()));
}

#[test]
fn off_curve_only_contours_start_at_an_implied_point() {
    let face = built_face();
    let p = |x: f32, y: f32| desen_frame::Point { x, y };
    assert_eq!(
        face.outline(GlyphId(5)).unwrap(),
        vec![
            Command::Move(p(0.0, -0.05)),
            Command::Quad(p(0.0, -0.1), p(0.05, -0.1)),
            Command::Quad(p(0.1, -0.1), p(0.1, -0.05)),
            Command::Quad(p(0.1, 0.0), p(0.05, 0.0)),
            Command::Quad(p(0.0, 0.0), p(0.0, -0.05)),
            Command::Close,
        ]
    );
}

#[test]
fn the_kern_table_applies_without_gpos() {
    let face = built_face();
    let run = shape(&face, 1000.0, "ABA", &latin());
    let advances: Vec<f64> = run.glyphs.iter().map(|g| g.advance).collect();
    // A 600 − 50, B 700 + 30, A 600.
    assert_eq!(advances, vec![550.0, 730.0, 600.0]);
    // Unmapped characters draw .notdef with its advance.
    let run = shape(&face, 1000.0, "Z", &latin());
    assert_eq!((run.glyphs[0].glyph, run.glyphs[0].advance), (GlyphId::NOTDEF, 500.0));
}

#[test]
fn cyclic_and_exploding_composites_are_errors() {
    use builder::{Placement, TestFont, Transform, composite_glyph, simple_glyph};
    let fan_out = |glyph: u16| {
        let components: Vec<_> =
            (0..200).map(|_| (glyph, Placement::Offset(0, 0), Transform::None)).collect();
        composite_glyph(&components, [0, 0, 0, 0])
    };
    let font = TestFont {
        units_per_em: 1000,
        cmap: vec![('A', 1), ('B', 2)],
        advances: vec![500; 5],
        glyphs: vec![
            simple_glyph(&[&square(0, 0, 100)]),
            composite_glyph(&[(1, Placement::Offset(10, 0), Transform::None)], [0, 0, 0, 0]),
            fan_out(3),
            fan_out(4),
            Vec::new(),
        ],
        kern: Vec::new(),
    }
    .build();
    let face = Face::new(Font::from_shared(font.into()).unwrap(), &[]).unwrap();
    assert_eq!(face.outline(GlyphId(1)), Err(FontError::Malformed("glyf: composite glyphs nest too deeply")));
    assert_eq!(face.outline(GlyphId(2)), Err(FontError::Malformed("glyf: too many components")));
    assert_eq!(face.outline(GlyphId(3)).unwrap(), Vec::new());
    assert_eq!(face.outline(GlyphId(9)), Err(FontError::GlyphOutOfRange(GlyphId(9))));
    // Shaping still works: advances come from hmtx.
    assert_eq!(shape(&face, 1000.0, "AB", &latin()).advance, 1000.0);
}

#[test]
fn long_runs_of_marks_stay_linear() {
    let face = sans(400.0);
    let text: String = std::iter::once('q').chain(std::iter::repeat_n('\u{301}', 5000)).collect();
    let run = shape(face, 1000.0, &text, &latin());
    assert_eq!(run.glyphs.len(), 5001);
    assert_close(run.advance, 600.0, "marks add no advance");
    // The first mark attaches to the q, the next stacks on it (mkmk).
    assert_close(run.glyphs[0].advance + run.glyphs[1].x_offset, 106.0, "first acute");
    assert!(run.glyphs[2].y_offset < run.glyphs[1].y_offset);
    assert!(run.glyphs.iter().all(|g| g.x_offset.is_finite() && g.y_offset.is_finite()));
}

/// Parses, draws and shapes everything a font offers; errors are fine,
/// panics are not.
fn exercise(bytes: Vec<u8>) {
    let Ok(font) = Font::from_shared(bytes.into()) else { return };
    let Ok(face) = Face::new(font, &[(Tag(*b"wght"), 700.0)]) else { return };
    for g in (0..face.font().glyph_count().min(800)).map(GlyphId) {
        let _ = face.outline(g);
        let _ = face.advance(g);
    }
    let _ = shape(&face, 12.0, "AVATAR q\u{301}\u{308} Türkçe ÅBCDOZ", &latin());
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[test]
fn truncated_fonts_never_panic() {
    let bytes = test_font();
    for len in 0..bytes.len() {
        exercise(bytes[..len].to_vec());
    }
    assert!(matches!(Font::from_shared(Vec::new().into()), Err(FontError::Malformed(_))));
    assert!(matches!(Font::from_static(b"OTTO\0\0\0\0\0\0\0\0"), Err(FontError::Unsupported(_))));
    assert!(matches!(Font::from_static(b"ttcf\0\0\0\0\0\0\0\0"), Err(FontError::Unsupported(_))));
}

#[test]
fn corrupted_fonts_never_panic() {
    let mut random = SplitMix64(0x5EED);
    let built = test_font();
    for _ in 0..2000 {
        let mut bytes = built.clone();
        for _ in 0..1 + random.next() % 8 {
            let at = (random.next() % bytes.len() as u64) as usize;
            bytes[at] = random.next() as u8;
        }
        exercise(bytes);
    }
    let mono = bundled::MONO_REGULAR_BYTES;
    for _ in 0..60 {
        let mut bytes = mono.to_vec();
        for _ in 0..1 + random.next() % 32 {
            let at = (random.next() % bytes.len() as u64) as usize;
            bytes[at] = random.next() as u8;
        }
        exercise(bytes);
    }
}

#[test]
fn corrupted_variation_and_layout_tables_never_panic() {
    // Mutate only inside gvar, HVAR, GPOS and GDEF of the variable font, so
    // the damage reaches the variation and positioning code.
    let original = bundled::SANS_UPRIGHT_BYTES;
    let font = Font::from_static(original).unwrap();
    let ranges: Vec<(usize, usize)> = [b"gvar", b"HVAR", b"GPOS", b"GDEF", b"MVAR", b"avar", b"fvar"]
        .iter()
        .map(|tag| {
            let count = u16::from_be_bytes([original[4], original[5]]) as usize;
            (0..count)
                .map(|i| &original[12 + i * 16..28 + i * 16])
                .find(|record| &record[..4] == *tag)
                .map(|r| {
                    let offset = u32::from_be_bytes([r[8], r[9], r[10], r[11]]) as usize;
                    let len = u32::from_be_bytes([r[12], r[13], r[14], r[15]]) as usize;
                    (offset, len)
                })
                .unwrap()
        })
        .collect();
    assert!(font.has_table(Tag(*b"gvar")));
    let mut random = SplitMix64(7);
    for round in 0..24 {
        let mut bytes = original.to_vec();
        let (offset, len) = ranges[round % ranges.len()];
        // Headers and the first records hold the offsets worth breaking.
        let window = len.min(4096);
        for _ in 0..1 + random.next() % 16 {
            let at = offset + (random.next() % window as u64) as usize;
            bytes[at] = random.next() as u8;
        }
        exercise(bytes);
    }
}

// ---------------------------------------------------------------------------
// Looking at the glyphs

#[test]
fn render_sample_lines_to_png() {
    let lines: [(&Face, &str); 8] = [
        (sans(400.0), "Hamburgefonstiv AVATAR To çğıİöşü"),
        (sans(500.0), "Hamburgefonstiv AVATAR To çğıİöşü"),
        (sans(700.0), "Hamburgefonstiv AVATAR To çğıİöşü"),
        (sans_italic(400.0), "Hamburgefonstiv AVATAR To çğıİöşü"),
        (sans_italic(700.0), "Hamburgefonstiv AVATAR To çğıİöşü"),
        (mono(), "fn main() { let x = 42; } // ğü"),
        (fonts().select(BundledFamily::Mono, 400.0, true).unwrap(), "oblique mono: ÇĞİÖŞÜ {}"),
        (sans(400.0), "marks: q\u{301} q\u{301}\u{308} x\u{303} e\u{323} \u{10FFFD}"),
    ];
    let size = 28.0;
    let mut canvas = raster::Canvas::new(640, 40 * lines.len() + 10);
    for (row, (face, text)) in lines.iter().enumerate() {
        let baseline = 32.0 + 40.0 * row as f32;
        let run = shape(face, f64::from(size), text, &latin());
        for (g, x, y) in run.positions() {
            let commands = face.outline(g).unwrap();
            canvas.fill(&commands, size, 10.0 + x as f32, baseline + y as f32);
        }
    }
    let ink: f32 = canvas.coverage.iter().sum();
    assert!(ink > 1000.0, "the sample lines drew ink");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/text-tests");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("glyphs.png"), canvas.png()).unwrap();
}
