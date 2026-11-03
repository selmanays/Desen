//! Exact BUNDLED_FONTS weight/coverage contracts (07 section17, TX1–TX4).
use super::*;
use crate::unicode::{GeneralCategory, general_category};

#[test]
fn bundled_mono_bold_has_a_real_weight_and_different_outlines() {
    let registry = FontRegistry::bundled().unwrap();
    let regular = registry.select(BundledFamily::Mono, 400.0, false).unwrap();
    let bold = registry.select(BundledFamily::Mono, 700.0, false).unwrap();
    assert_eq!(registry.entry(bold).unwrap().weight, 700, "the actual selected weight must be700");
    assert_ne!(regular, bold, "bold is a real font face, never a relabeled regular");
    let a = registry.face(regular).unwrap();
    let b = registry.face(bold).unwrap();
    assert_ne!(
        a.outline(a.glyph_index('M').unwrap()).unwrap(),
        b.outline(b.glyph_index('M').unwrap()).unwrap()
    );
}

#[test]
fn bundled_family_faces_and_native_fallback_cover_the_required_unicode_blocks() {
    const COMMON: &[(u32, u32)] = &[
        (0x0000, 0x007f),
        (0x0080, 0x00ff),
        (0x0100, 0x017f),
        (0x0180, 0x024f),
        (0x1e00, 0x1eff),
        (0x0370, 0x03ff),
        (0x0400, 0x04ff),
        (0x2000, 0x206f),
        (0x20a0, 0x20cf),
        (0x2100, 0x214f),
        (0x2150, 0x218f),
        (0x2190, 0x21ff),
    ];
    let registry = FontRegistry::bundled().unwrap();
    for (family, weights, italics) in [
        (BundledFamily::Sans, &[400, 500, 600, 700][..], &[false, true][..]),
        (BundledFamily::Mono, &[400, 700][..], &[false][..]),
    ] {
        let mut blocks = COMMON.to_vec();
        if family == BundledFamily::Mono {
            blocks.extend([(0x2500, 0x257f), (0x2580, 0x259f)]);
        }
        let text: String = blocks
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter_map(char::from_u32)
            .filter(|&c| {
                !matches!(
                    general_category(c),
                    GeneralCategory::Cc
                        | GeneralCategory::Cf
                        | GeneralCategory::Cs
                        | GeneralCategory::Co
                        | GeneralCategory::Cn
                )
            })
            .collect();
        for &weight in weights {
            for &italic in italics {
                let mut paragraph = Paragraph::new(
                    &registry,
                    &text,
                    &TextStyle {
                        family,
                        weight: f64::from(weight),
                        italic,
                        size: 16.0,
                        ..TextStyle::default()
                    },
                    ParagraphKind::Text,
                );
                paragraph.admit(TextBox::default()).unwrap();
                let mut glyphs = Vec::new();
                let mut lines = Vec::new();
                paragraph.write_glyphs(crate::paint::Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
                assert!(!glyphs.is_empty());
                assert!(
                    glyphs.iter().all(|glyph| glyph.glyph != 0),
                    "native {family:?} weight{weight} italic{italic}: required characters cannot emit .notdef"
                );
                assert!(
                    glyphs.iter().all(|glyph| registry.entry(FaceId(glyph.face)).unwrap().family == family),
                    "required coverage must come from the authored family before another family"
                );
            }
        }
    }
}

#[test]
fn bundled_emoji_shapes_every_unicode16_rgi_sequence_through_the_native_color_pipeline() {
    let corpus = include_str!("../../unicode/testdata/EmojiTest16.txt");
    assert!(corpus.contains("# Version: 16.0"));
    let registry = FontRegistry::bundled().unwrap();
    let emoji = registry.select(BundledFamily::Emoji, 400.0, false).unwrap();
    let face = registry.face(emoji).unwrap();
    let mut count = 0;
    for line in corpus.lines() {
        let Some((codes, annotation)) = line.split_once(';') else { continue };
        if annotation.split('#').next().unwrap().trim() != "fully-qualified" {
            continue;
        }
        count += 1;
        let text: String = codes
            .split_whitespace()
            .map(|word| char::from_u32(u32::from_str_radix(word, 16).unwrap()).unwrap())
            .collect();
        let shaped = shape(face, 1000.0, &text, &ShapeOptions::default().with_clusters(&[0]));
        assert!(shaped.error.is_none(), "{codes}: {:?}", shaped.error);
        let mut colored = Vec::new();
        for glyph in &shaped.glyphs {
            assert_ne!(glyph.glyph.0, 0, "{codes}: an RGI emoji is not .notdef");
            match face.color_layers(glyph.glyph).unwrap() {
                Some(layers) => {
                    assert!(
                        layers.iter().any(|layer| !layer.commands.is_empty()),
                        "{codes}: actual colored outlines"
                    );
                    colored.push(glyph);
                }
                None => {
                    let source = text[glyph.source..].chars().next().unwrap();
                    assert!(
                        matches!(source, '\u{FE0F}' | '\u{200D}' | '\u{E0020}'..='\u{E007F}'),
                        "{codes}: only an unconsumed emoji control may be invisible"
                    );
                    assert_eq!(
                        (glyph.advance, glyph.x_offset, glyph.y_offset),
                        (0.0, 0.0, 0.0),
                        "{codes}: an invisible control cannot add spacing"
                    );
                    assert!(
                        face.outline(glyph.glyph).unwrap().is_empty(),
                        "{codes}: an unconsumed control cannot draw a component"
                    );
                }
            }
        }
        assert_eq!(colored.len(), 1, "{codes}: one actual colored emoji, never separate components");
        assert!(colored[0].advance > 0.0 && colored[0].advance.is_finite(), "{codes}: real emoji metrics");
        assert_eq!(shaped.advance, colored[0].advance, "{codes}: no invisible spacing");
        let mut native = Paragraph::new(&registry, &text, &TextStyle::default(), ParagraphKind::Text);
        native.admit(TextBox::default()).unwrap();
        let mut glyphs = Vec::new();
        let mut lines = Vec::new();
        native.write_glyphs(crate::paint::Point64::new(0.0, 0.0), &mut glyphs, &mut lines);
        assert_eq!(glyphs.len(), shaped.glyphs.len(), "{codes}: native/direct shaping identity");
        for (native, direct) in glyphs.iter().zip(&shaped.glyphs) {
            assert_eq!((native.face, native.glyph), (emoji.0, u32::from(direct.glyph.0)), "{codes}");
        }
        assert!(
            (native.max_content_width() - shaped.advance * native.size() / 1000.0).abs() < 1e-9,
            "{codes}: native/direct advances agree"
        );
    }
    assert_eq!(count, 3781, "the complete official Unicode16 fully-qualified RGI set is checked");
}
