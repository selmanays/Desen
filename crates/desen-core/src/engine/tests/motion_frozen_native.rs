//! Real Engine -> native Frame controls for the shared frozen visual owner.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};

fn native_engine(properties: &str, targets: &str) -> (Engine, TickOutput, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $shown = true, $gone = 0 }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing box\n    existence.mounted: $shown\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    lifecycle.destroy: increment $gone\n{properties}    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n"
    );
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ];
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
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
    assert_eq!(rect(&initial, rgba(0xFF9900)).bounds.width, 10.0, "the real native baseline was painted");
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    (engine, initial, first)
}
fn rect(out: &TickOutput, color: Rgba8) -> desen_frame::RectPart {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect),
            _ => None,
        })
        .expect("actual authored/frozen rect")
}
fn any_layer(layer: &desen_frame::Layer, predicate: &dyn Fn(&desen_frame::Layer) -> bool) -> bool {
    predicate(layer)
        || layer.parts.iter().any(|part| match &part.kind {
            PartKind::Layer(child) => any_layer(child, predicate),
            _ => false,
        })
}
#[test]
fn frozen_border_channels_use_the_native_style_and_leave_child_spans_unchanged() {
    let (mut engine, initial, _) = native_engine(
        "    appearance.border.width: 2\n    appearance.border.color: #000000\n",
        "appearance.border.width: 6, appearance.border.color: #FFFFFF",
    );
    assert_eq!(
        frame_parts(&initial)
            .into_iter()
            .find_map(|part| match part {
                PartKind::Rect(rect) if rect.borders.top.width > 0.0 => Some(rect),
                _ => None,
            })
            .expect("actual separately painted native border")
            .borders
            .top
            .width,
        2.0
    );
    let middle = tick(&mut engine, 62.0);
    let body = frame_parts(&middle)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.borders.top.width > 0.0 => Some(rect),
            _ => None,
        })
        .expect("actual separately painted native border");
    assert_eq!(body.borders.top.width, 4.0);
    assert_eq!(body.borders.top.paint, FramePaint::Solid(Rgba8::new(128, 128, 128, 255)));
    let child = rect(&middle, rgba(0xFF9900));
    assert_eq!((child.bounds.x, child.bounds.width), (10.0, 10.0));
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
}
#[test]
fn a_zero_width_border_keeps_its_real_conditional_color_input_for_exit() {
    let (mut engine, _, _) =
        native_engine("    appearance.border.color: #FF0000\n", "appearance.border.width: 8");
    let middle = tick(&mut engine, 62.0);
    let body = frame_parts(&middle)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.borders.top.width > 0.0 => Some(rect),
            _ => None,
        })
        .expect("actual separately painted native border");
    assert_eq!(body.borders.top.width, 4.0);
    assert_eq!(body.borders.top.paint, FramePaint::Solid(rgba(0xFF0000)));
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
}
#[test]
fn frozen_percent_radius_resolves_against_the_real_animated_frame() {
    let (mut engine, initial, _) = native_engine(
        "    appearance.border.radius: 0\n",
        "appearance.border.radius: 50%, geometry.size.width: 40",
    );
    assert_eq!(rect(&initial, rgba(0x0000FF)).bounds.width, 100.0);
    let middle = tick(&mut engine, 62.0);
    let body = rect(&middle, rgba(0x0000FF));
    assert_eq!(body.bounds.width, 70.0);
    assert_eq!(body.radii, [desen_frame::Point { x: 15.0, y: 15.0 }; 4]);
    assert_eq!(rect(&middle, rgba(0xFF9900)).bounds.width, 10.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
}
#[test]
fn material_and_clip_switch_once_and_keep_their_real_quiet_deadline() {
    let (mut engine, _, first) =
        native_engine("", "appearance.fill.material: regular, appearance.clipping: true");
    assert!(first.frame.as_ref().is_some_and(|frame| any_layer(&frame.root, &|layer| {
        layer.backdrop.is_some()
    }) && any_layer(&frame.root, &|layer| {
        layer.clip.is_some()
    })));
    assert!(!first.schedule.vsync && first.schedule.due == Some(112.0));
    let ended = tick(&mut engine, 112.0);
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
    let quiet = tick(&mut engine, 122.0);
    assert!(quiet.frame.is_none() && !quiet.schedule.vsync);
}
#[test]
fn frozen_backdrop_blur_uses_the_same_native_resolver_as_live_paint() {
    let (mut engine, initial, _) =
        native_engine("    appearance.effect.backdrop-blur: 4\n", "appearance.effect.backdrop-blur: 12");
    assert!(initial.frame.as_ref().is_some_and(|frame| any_layer(&frame.root, &|layer| {
        layer.backdrop.as_ref().is_some_and(|backdrop| backdrop.blur == 4.0)
    })));
    let middle = tick(&mut engine, 62.0);
    assert!(middle.frame.as_ref().is_some_and(|frame| any_layer(&frame.root, &|layer| {
        layer.backdrop.as_ref().is_some_and(|backdrop| backdrop.blur == 8.0)
    })));
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
}

#[test]
fn frozen_gradient_channels_interpolate_actual_typed_stops_and_preserve_children() {
    let (mut engine, initial, _) = native_engine(
        "    appearance.fill.gradient: { kind: linear, angle: 0deg, stops: [{ at: 0, color: #000000 }, { at: 1, color: #000000 }] }\n",
        "appearance.fill.gradient: { kind: linear, angle: 90deg, stops: [{ at: 0, color: #FFFFFF }, { at: 1, color: #FFFFFF }] }",
    );
    let gradient = |out: &TickOutput| {
        frame_parts(out)
            .into_iter()
            .find_map(|part| match part {
                PartKind::Rect(rect) => match rect.fill {
                    Some(FramePaint::Gradient(gradient)) => Some(gradient),
                    _ => None,
                },
                _ => None,
            })
            .expect("actual native gradient")
    };
    assert!(gradient(&initial).stops.iter().all(|stop| stop.color == rgba(0x000000)));
    let middle = tick(&mut engine, 62.0);
    let actual = gradient(&middle);
    assert!(actual.stops.iter().all(|stop| stop.color == Rgba8::new(128, 128, 128, 255)));
    assert_eq!(rect(&middle, rgba(0xFF9900)).bounds.width, 10.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
}
