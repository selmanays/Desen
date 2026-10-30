#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Native navigation presentation through the actual public Engine/Frame API.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    KeyInput, KeyPhase, Launch, Layer, Load, Message, MessageBody, Modifiers, Paint, PartKind, Rgba8,
    TickOutput, Viewport,
};

const MANIFEST: &str =
    "desen 1\n\npackage test/layers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
fn start(home: &str, detail: &str) -> (Engine, TickOutput) {
    start_extra(home, detail, None)
}
fn start_extra(home: &str, detail: &str, extra: Option<(&str, &str)>) -> (Engine, TickOutput) {
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: home.as_bytes().to_vec() },
        Entry { path: "pages/detail.dsn".into(), bytes: detail.as_bytes().to_vec() },
    ];
    if let Some((path, source)) = extra {
        entries.push(Entry { path: path.into(), bytes: source.as_bytes().to_vec() });
    }
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("real load")
    };
    assert!(
        load.ok && load.diagnostics.is_empty(),
        "the authored layer package must load: {:?}",
        load.diagnostics
    );
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: 300.0, height: 220.0, safe_area: environment.viewport.safe_area };
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let initial = tick(&mut engine, 3.0);
    (engine, initial)
}
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("real tick") };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    *out
}
fn key(engine: &mut Engine, t: f64, id: u64, name: &str) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(desen_frame::Input {
            id,
            kind: desen_frame::InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    tick(engine, t)
}
fn paint_alpha(layer: &Layer, inherited: f32, color: Rgba8) -> Option<f32> {
    let alpha = inherited * layer.opacity;
    layer.parts.iter().find_map(|part| match &part.kind {
        PartKind::Rect(rect) if rect.fill == Some(Paint::Solid(color)) => Some(alpha),
        PartKind::Layer(child) => paint_alpha(child, alpha, color),
        _ => None,
    })
}
fn alpha(out: &TickOutput, color: Rgba8) -> Option<f32> {
    out.frame.as_ref().and_then(|frame| paint_alpha(&frame.root, 1.0, color))
}
const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);

const GREEN: Rgba8 = Rgba8::new(0, 255, 0, 255);
const RED: Rgba8 = Rgba8::new(255, 0, 0, 255);
#[test]
fn a_rapid_push_preserves_the_real_prior_presentation_chain_until_each_source_is_covered() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: #FF0000\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n  interaction.keyboard.key(\"m\"): navigate finish\n";
    let finish = "page finish\n\nthing finish\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #00FF00\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
    let (mut engine, _) = start_extra(home, detail, Some(("pages/finish.dsn", finish)));
    key(&mut engine, 10.0, 1, "n");
    let before = tick(&mut engine, 60.0);
    assert_eq!(alpha(&before, RED), Some(1.0));
    assert_eq!(alpha(&before, BLUE), Some(0.5));
    let interrupted = key(&mut engine, 60.0, 2, "m");
    assert!(
        engine.find("screens/finish.dsn#finish").is_some(),
        "the third incoming source is actual mounted input owner"
    );
    let displayed = interrupted.frame.as_ref().or(before.frame.as_ref()).expect("actual last painted Frame");
    assert_eq!(
        paint_alpha(&displayed.root, 1.0, RED),
        Some(1.0),
        "a new zero-progress push cannot drop the real underlying destination"
    );
    assert_eq!(paint_alpha(&displayed.root, 1.0, BLUE), Some(0.5));
    let middle = tick(&mut engine, 110.0);
    assert_eq!(
        alpha(&middle, RED),
        None,
        "the first interrupted transition releases its own obsolete underlay"
    );
    assert_eq!(alpha(&middle, BLUE), Some(1.0));
    assert_eq!(alpha(&middle, GREEN), Some(0.5));
    let end = tick(&mut engine, 160.0);
    assert_eq!(alpha(&end, BLUE), None);
    assert_eq!(alpha(&end, GREEN), Some(1.0));
    assert!(!end.schedule.vsync);
}
#[test]
fn a_real_overlay_owns_input_while_the_underlying_navigation_keeps_its_actual_clock() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: #FF0000\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  state.local: { $hits=0 }\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n  interaction.keyboard.key(\"o\"): open sheet\n  interaction.keyboard.key(\"h\"): increment $hits\n";
    let sheet = "page sheet\n\nthing sheet\n  structure.screen: true\n  geometry.size: 40\n  appearance.fill.color: #00FF00\n  accessibility.label: \"Dialog\"\n  interaction.keyboard.key(\"x\"): close\n";
    let (mut engine, _) = start_extra(home, detail, Some(("pages/sheet.dsn", sheet)));
    key(&mut engine, 10.0, 1, "n");
    key(&mut engine, 20.0, 2, "o");
    let middle = tick(&mut engine, 60.0);
    let overlay = engine.find("screens/sheet.dsn#sheet").expect("real top overlay source");
    assert_eq!(engine.bounds(overlay).expect("authored overlay box").width, 40.0);
    assert_eq!(alpha(&middle, RED), Some(1.0));
    assert_eq!(alpha(&middle, BLUE), Some(0.5));
    assert_eq!(alpha(&middle, GREEN), Some(1.0));
    key(&mut engine, 65.0, 3, "h");
    assert_eq!(engine.state("screens/detail.dsn#detail", "hits"), Some(Value::Number(0.0)));
    key(&mut engine, 70.0, 4, "x");
    assert!(engine.find("screens/sheet.dsn#sheet").is_none());
    key(&mut engine, 80.0, 5, "h");
    assert_eq!(engine.state("screens/detail.dsn#detail", "hits"), Some(Value::Number(1.0)));
    let end = tick(&mut engine, 110.0);
    assert_eq!(alpha(&end, RED), None);
    assert_eq!(alpha(&end, BLUE), Some(1.0));
    assert!(!end.schedule.vsync);
}
#[test]
fn a_covered_destination_timer_keeps_its_original_owner_and_changes_the_actual_midpoint_paint() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: $color\n  state.local: { $uid: text=uid(), $ticks=0, $color: color=#FF0000 }\n  lifecycle.mount: after 40ms do [increment $ticks, set $color=#00FF00]\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
    let (mut engine, _) = start(home, detail);
    let uid = engine.state("screens/home.dsn#home", "uid").expect("real original uid");
    key(&mut engine, 10.0, 1, "n");
    let middle = tick(&mut engine, 60.0);
    assert_eq!(engine.state("screens/home.dsn#home", "ticks"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/home.dsn#home", "uid"), Some(uid.clone()));
    assert_eq!(
        alpha(&middle, GREEN),
        Some(1.0),
        "covered source paint reflects its actual timer action, not a frozen copy"
    );
    assert_eq!(alpha(&middle, BLUE), Some(0.5));
    tick(&mut engine, 110.0);
    engine.send(Message {
        t: 120.0,
        body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
    });
    tick(&mut engine, 120.0);
    assert_eq!(engine.state("screens/home.dsn#home", "uid"), Some(uid));
    assert_eq!(engine.state("screens/home.dsn#home", "ticks"), Some(Value::Number(1.0)));
}
