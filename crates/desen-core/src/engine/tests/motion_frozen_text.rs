//! Public Engine -> actual native glyph/resource exit controls.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
fn text_scene(properties: &str, targets: &str) -> (Engine, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $shown = true, $gone = 0 }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing box\n    existence.mounted: $shown\n    geometry.size.width: 180\n    geometry.size.height: 70\n    lifecycle.destroy: increment $gone\n{properties}    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.position.y: 50\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n"
    );
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ];
    let mut engine = Engine::new();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual native load")
    };
    assert!(result.ok && result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let initial = tick(&mut engine, 3.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    assert!(!text_parts(&initial).is_empty(), "real initial glyphs");
    (engine, initial)
}
fn text_parts(out: &TickOutput) -> Vec<desen_frame::TextPart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}
fn text_catalogue(outputs: &[&TickOutput]) -> BTreeMap<u64, desen_frame::GlyphResource> {
    outputs
        .iter()
        .filter_map(|out| out.frame.as_ref())
        .flat_map(|frame| &frame.resources.add)
        .filter_map(|resource| match resource {
            desen_frame::Resource::Glyph(glyph) => Some((glyph.id, glyph.clone())),
            _ => None,
        })
        .collect()
}
fn same_native_text(
    actual: &TickOutput,
    reference: &TickOutput,
    actual_catalogue: &BTreeMap<u64, desen_frame::GlyphResource>,
) {
    let expected_catalogue = text_catalogue(&[reference]);
    let actual = text_parts(actual);
    let expected = text_parts(reference);
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(&expected) {
        assert_eq!((a.size, &a.paint, &a.stroke), (b.size, &b.paint, &b.stroke));
        assert_eq!(a.glyphs.len(), b.glyphs.len());
        for (a, b) in a.glyphs.iter().zip(&b.glyphs) {
            assert_eq!((a.x, a.y), (b.x, b.y));
            let a = actual_catalogue.get(&a.glyph).expect("real emitted current glyph");
            let b = expected_catalogue.get(&b.glyph).expect("real emitted ordinary reference glyph");
            assert_eq!((&a.commands, &a.color_layers), (&b.commands, &b.color_layers));
        }
    }
}
fn assert_frozen_child(out: &TickOutput) {
    let child = frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(rect),
            _ => None,
        })
        .expect("actual unmodified frozen child");
    assert_eq!(
        (child.bounds.x, child.bounds.y, child.bounds.width, child.bounds.height),
        (10.0, 50.0, 10.0, 10.0)
    );
}
#[test]
fn frozen_text_fill_and_conditional_stroke_reuse_real_native_glyphs_and_release_them() {
    let (mut engine, initial) = text_scene(
        "    content.text.value: \"ab\"\n    content.text.size: 20\n    content.text.fill: #FF0000\n    content.text.stroke.color: #00FF00\n",
        "content.text.fill: #0000FF, content.text.stroke.width: 4",
    );
    let old: std::collections::BTreeSet<_> = text_parts(&initial)
        .into_iter()
        .flat_map(|part| part.glyphs.into_iter().map(|glyph| glyph.glyph))
        .collect();
    assert!(!old.is_empty());
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let parts = text_parts(&middle);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].paint, FramePaint::Solid(Rgba8::new(128, 0, 128, 255)));
    let stroke = parts[0].stroke.as_ref().expect("real zero-to-positive native stroke");
    assert_eq!(stroke.width, 2.0);
    assert_eq!(stroke.paint, FramePaint::Solid(rgba(0x00FF00)));
    let current: std::collections::BTreeSet<_> =
        parts.into_iter().flat_map(|part| part.glyphs.into_iter().map(|glyph| glyph.glyph)).collect();
    assert_eq!(current, old);
    assert!(
        middle.frame.as_ref().unwrap().resources.add.is_empty(),
        "only paint changed; old glyph resources are reused"
    );
    assert_frozen_child(&middle);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    let ended = tick(&mut engine, 112.0);
    assert!(ended.diagnostics.is_empty(), "{:?}", ended.diagnostics);
    assert!(text_parts(&ended).is_empty());
    let removed: std::collections::BTreeSet<_> =
        ended.frame.as_ref().expect("native removal frame").resources.remove.iter().copied().collect();
    assert!(old.is_subset(&removed));
}
#[test]
fn frozen_native_font_size_weight_italic_and_tracking_match_the_real_live_owner() {
    let (mut engine, initial) = text_scene(
        "    content.text.value: \"ABc\"\n    content.text.font: sans\n    content.text.size: 20\n    content.text.tracking: 0\n    content.text.weight: 400\n",
        "content.text.font: mono, content.text.size: 40, content.text.tracking: 4, content.text.weight: 700, content.text.italic: true",
    );
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (_, reference) = text_scene(
        "    content.text.value: \"ABc\"\n    content.text.font: mono\n    content.text.size: 30\n    content.text.tracking: 2\n    content.text.weight: 550\n    content.text.italic: true\n",
        "",
    );
    assert_eq!(text_parts(&middle)[0].size, 30.0);
    let catalogue = text_catalogue(&[&initial, &first, &middle]);
    same_native_text(&middle, &reference, &catalogue);
    assert_frozen_child(&middle);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
}
#[test]
fn frozen_native_value_runs_and_decorations_use_the_same_typed_paragraph_and_resources() {
    let (mut engine, initial) = text_scene(
        "    content.text.value: \"AB\"\n    content.text.size: 20\n",
        "content.text.value: \"ABC\", content.text.runs: [{ start: 0, end: 1, font: mono, fill: #0000FF, decoration: underline }], content.text.decoration.color: #FF0000, content.text.decoration.thickness: 2",
    );
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (_, reference) = text_scene(
        "    content.text.value: \"ABC\"\n    content.text.size: 20\n    content.text.runs: [{ start: 0, end: 1, font: mono, fill: #0000FF, decoration: underline }]\n    content.text.decoration.color: #FF000080\n    content.text.decoration.thickness: 2\n",
        "",
    );
    assert_eq!(text_parts(&middle).iter().map(|part| part.glyphs.len()).sum::<usize>(), 3);
    let catalogue = text_catalogue(&[&initial, &first, &middle]);
    same_native_text(&middle, &reference, &catalogue);
    let decorations = |out: &TickOutput| {
        frame_parts(out)
            .into_iter()
            .filter_map(|part| match part {
                PartKind::Path(path) if path.fill == Some(FramePaint::Solid(Rgba8::new(255, 0, 0, 128))) => {
                    Some(path)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let actual = decorations(&middle);
    assert!(!actual.is_empty(), "real native underline parts");
    assert_eq!(actual, decorations(&reference));
    assert_frozen_child(&middle);
}
