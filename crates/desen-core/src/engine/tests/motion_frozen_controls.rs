//! Public Engine -> native Frame controls for frozen control paint.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};

fn scene(properties: &str, targets: &str, child: &str, live: bool) -> (Engine, TickOutput) {
    let action = if live { "set $go = true" } else { "set $shown = false" };
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $shown = true, $go = false }}\n  interaction.keyboard.key(\"x\"): {action}\n\n  thing box\n    existence.mounted: $shown\n    geometry.size.width: 100\n    geometry.size.height: 100\n{properties}    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n{child}"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual package load")
    };
    assert!(result.ok && result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let initial = tick(&mut engine, 3.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    (engine, initial)
}
fn middle(engine: &mut Engine) -> TickOutput {
    engine.send(key(10.0, 1, "x", false));
    let first = tick(engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let out = tick(engine, 62.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn rect(out: &TickOutput, color: Rgba8) -> desen_frame::RectPart {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect),
            _ => None,
        })
        .expect("actual retained control rectangle")
}
fn text(out: &TickOutput) -> Vec<desen_frame::TextPart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}
fn clips(layer: &desen_frame::Layer, out: &mut Vec<desen_frame::Clip>) {
    if let Some(clip) = layer.clip {
        out.push(clip);
    }
    for part in &layer.parts {
        if let PartKind::Layer(child) = &part.kind {
            clips(child, out);
        }
    }
}
fn clip_rects(out: &TickOutput) -> Vec<desen_frame::Clip> {
    let mut clips_out = Vec::new();
    clips(&out.frame.as_ref().expect("actual native Frame").root, &mut clips_out);
    clips_out
}
fn same_glyphs(a: &TickOutput, b: &TickOutput) {
    let a = text(a);
    let b = text(b);
    assert!(!a.is_empty(), "actual displayed glyphs before close");
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!((&a.glyphs, a.size), (&b.glyphs, b.size));
    }
}
const INPUT: &str = "    accessibility.label: \"Input\"\n    input.type: line\n    input.value: \"abc\"\n    content.text.fill: #0000FF\n    interaction.focus.autofocus: true\n";

#[test]
fn frozen_scrollbar_paint_keeps_its_actual_axis_extent_and_clip() {
    let (mut engine, initial) = scene(
        "    appearance.fill.color: #0000FF\n    scroll.scrollable: true\n    scroll.scrollbar.visibility: visible\n    scroll.scrollbar.color: #000000\n    scroll.scrollbar.thickness: 2\n",
        "scroll.scrollbar.color: #FFFFFF, scroll.scrollbar.thickness: 6",
        "\n    thing child\n      geometry.size.width: 50\n      geometry.size.height: 300\n      appearance.fill.color: #FF9900\n",
        false,
    );
    let before = rect(&initial, rgba(0x000000));
    assert_eq!(
        (before.bounds.x, before.bounds.y, before.bounds.width, before.bounds.height),
        (96.0, 2.0, 2.0, 32.0)
    );
    let out = middle(&mut engine);
    let actual = rect(&out, Rgba8::new(128, 128, 128, 255));
    assert_eq!(
        (actual.bounds.x, actual.bounds.y, actual.bounds.width, actual.bounds.height),
        (94.0, 2.0, 4.0, 32.0)
    );
    assert_eq!(rect(&out, rgba(0xFF9900)).bounds, rect(&initial, rgba(0xFF9900)).bounds);
    assert!(!clip_rects(&initial).is_empty(), "real scroll clipping");
    assert_eq!(clip_rects(&out), clip_rects(&initial));
}
#[test]
fn frozen_focused_caret_paint_keeps_the_actual_caret_and_text_geometry() {
    let properties = format!("{INPUT}    input.caret.color: #000000\n    input.caret.width: 2\n");
    let (mut engine, initial) =
        scene(&properties, "input.caret.color: #FFFFFF, input.caret.width: 6", "", false);
    let before = rect(&initial, rgba(0x000000));
    assert_eq!(before.bounds.width, 2.0);
    let out = middle(&mut engine);
    let actual = rect(&out, Rgba8::new(128, 128, 128, 255));
    assert_eq!(
        (actual.bounds.x, actual.bounds.y, actual.bounds.height),
        (before.bounds.x, before.bounds.y, before.bounds.height)
    );
    assert_eq!(actual.bounds.width, 4.0);
    same_glyphs(&initial, &out);
    assert_eq!(clip_rects(&out), clip_rects(&initial));
    assert!(engine.focused().is_none(), "snapshot has no live editing focus");
}
#[test]
fn frozen_placeholder_paint_keeps_the_real_displayed_glyphs_and_resources() {
    let (mut engine, initial) = scene(
        "    accessibility.label: \"Input\"\n    input.type: line\n    input.value: \"\"\n    input.placeholder: \"Hint\"\n    input.placeholder-fill: #0000FF\n",
        "input.placeholder-fill: #FF0000",
        "",
        false,
    );
    assert!(text(&initial).iter().all(|p| p.paint == FramePaint::Solid(rgba(0x0000FF))));
    let out = middle(&mut engine);
    same_glyphs(&initial, &out);
    assert!(text(&out).iter().all(|p| p.paint == FramePaint::Solid(Rgba8::new(128, 0, 128, 255))));
    assert!(
        out.frame.as_ref().unwrap().resources.add.is_empty(),
        "paint-only change retains actual glyph resources"
    );
    assert_eq!(clip_rects(&out), clip_rects(&initial));
}
#[test]
fn inactive_control_leaves_do_not_invent_a_caret_placeholder_or_scrollbar() {
    let (mut engine, initial) = scene(
        "    appearance.fill.color: #0000FF\n",
        "input.placeholder-fill: #FF0000, input.caret.color: #FF0000, input.caret.width: 9, scroll.scrollbar.color: #FF0000, scroll.scrollbar.thickness: 9",
        "\n    thing child\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n",
        false,
    );
    let out = middle(&mut engine);
    assert!(out.frame.is_none(), "inactive controls reuse the actual unchanged Frame");
    let actual = frame_parts(if out.frame.is_some() { &out } else { &initial });
    let before = frame_parts(&initial);
    assert_eq!(actual, before, "inactive native fields add no fake control pixels or text");
    assert_eq!(actual.len(), 2);
    assert!(text(&out).is_empty());
}
#[test]
fn nullable_caret_color_uses_the_same_transparent_endpoint_live_and_frozen() {
    let live_properties = format!(
        "{INPUT}    input.caret.color: $go ? #FF0000 : none\n    motion.transition.properties: [input.caret.color]\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n"
    );
    let (mut live, live_before) = scene(&live_properties, "", "", true);
    let (mut frozen, frozen_before) = scene(INPUT, "input.caret.color: #FF0000", "", false);
    let a = rect(&live_before, rgba(0x0000FF));
    let b = rect(&frozen_before, rgba(0x0000FF));
    assert_eq!(a.bounds, b.bounds, "none uses actual text fill before motion");
    let live_out = middle(&mut live);
    let frozen_out = middle(&mut frozen);
    let sampled = Rgba8::new(255, 0, 0, 128);
    let a = rect(&live_out, sampled);
    let b = rect(&frozen_out, sampled);
    assert_eq!(a, b, "M8 samples none as target colour at zero alpha on both paths");
    assert_eq!(a.bounds.width, 2.0);
    assert_eq!(
        (a.bounds.x, a.bounds.y, a.bounds.height),
        (
            rect(&live_before, rgba(0x0000FF)).bounds.x,
            rect(&live_before, rgba(0x0000FF)).bounds.y,
            rect(&live_before, rgba(0x0000FF)).bounds.height
        )
    );
    same_glyphs(&live_before, &live_out);
    same_glyphs(&frozen_before, &frozen_out);
    assert_eq!(clip_rects(&live_out), clip_rects(&frozen_out));
}
