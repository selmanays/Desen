#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! General authored navigation/overlay roots through the existing public Engine.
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
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: home.as_bytes().to_vec() },
        Entry { path: "pages/detail.dsn".into(), bytes: detail.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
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
const RED: Rgba8 = Rgba8::new(255, 0, 0, 255);
const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);

#[test]
fn overlay_open_and_close_keep_the_real_underlay_mount_and_exclude_overlay_from_history() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: #FF0000\n  state.local: { $uid: text = uid(), $hits = 0 }\n  interaction.keyboard.key(\"o\"): open detail { amount: 7 }\n  interaction.keyboard.key(\"h\"): increment $hits\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  navigation.transition: instant\n  geometry.position: absolute\n  geometry.position.x: 20\n  geometry.position.y: 30\n  geometry.size.width: 60\n  geometry.size.height: 40\n  appearance.fill.color: #0000FF\n  accessibility.label: \"Dialog\"\n  state.derived: { $current = self.navigation.current, $history = self.navigation.history }\n  structure.parameters: { $amount: number }\n  interaction.keyboard.key(\"c\"): close\n";
    let (mut engine, initial) = start(home, detail);
    let original = engine.find("screens/home.dsn#home").unwrap();
    let uid = engine.state("screens/home.dsn#home", "uid");
    assert_eq!(alpha(&initial, RED), Some(1.0));
    let opened = key(&mut engine, 10.0, 1, "o");
    assert_eq!(alpha(&opened, RED), Some(1.0), "opening a real overlay keeps its authored underlay");
    assert_eq!(alpha(&opened, BLUE), Some(1.0), "the overlay is its authored root, with no editor box");
    assert_eq!(engine.find("screens/home.dsn#home"), Some(original));
    let current = engine.state("screens/detail.dsn#detail", "current").unwrap();
    let Value::Record(current) = current else { panic!("current record") };
    assert_eq!(current.get("overlay"), Some(&Value::Boolean(true)));
    let Value::Record(arguments) = current.get("arguments").unwrap() else { panic!("actual arguments") };
    assert_eq!(arguments.get("amount"), Some(&Value::Number(7.0)));
    assert!(
        matches!(engine.state("screens/detail.dsn#detail", "history"), Some(Value::List(items)) if items.len() == 1)
    );
    key(&mut engine, 11.0, 2, "h");
    assert_eq!(
        engine.state("screens/home.dsn#home", "hits"),
        Some(Value::Number(0.0)),
        "only the top layer accepts keyboard input"
    );
    key(&mut engine, 20.0, 3, "c");
    assert!(engine.find("screens/detail.dsn#detail").is_none());
    assert_eq!(engine.find("screens/home.dsn#home"), Some(original));
    assert_eq!(engine.state("screens/home.dsn#home", "uid"), uid, "closing reveals the same state owner");
    key(&mut engine, 21.0, 4, "h");
    assert_eq!(engine.state("screens/home.dsn#home", "hits"), Some(Value::Number(1.0)));
}

#[test]
fn fade_push_and_pop_paint_both_authored_screens_and_retire_the_unmounted_outgoing_owner() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: #FF0000\n  state.local: { $hits = 0 }\n  interaction.keyboard.key(\"n\"): navigate detail\n  interaction.keyboard.key(\"h\"): increment $hits\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
    let (mut engine, initial) = start(home, detail);
    let original = engine.find("screens/home.dsn#home").unwrap();
    assert_eq!(alpha(&initial, RED), Some(1.0), "launch never animates the entry");
    key(&mut engine, 10.0, 1, "n");
    let middle = tick(&mut engine, 60.0);
    assert_eq!(alpha(&middle, RED), Some(1.0));
    assert_eq!(alpha(&middle, BLUE), Some(0.5), "the actual incoming layer samples its authored easing");
    tick(&mut engine, 110.0);
    assert!(
        engine.find("screens/home.dsn#home").is_none(),
        "covered destination leaves layout after the visual transition"
    );
    engine.send(Message {
        t: 120.0,
        body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
    });
    tick(&mut engine, 120.0);
    assert!(
        engine.find("screens/detail.dsn#detail").is_none(),
        "pop unmounts immediately; only immutable paint can remain"
    );
    assert_eq!(engine.find("screens/home.dsn#home"), Some(original));
    key(&mut engine, 130.0, 3, "h");
    assert_eq!(
        engine.state("screens/home.dsn#home", "hits"),
        Some(Value::Number(1.0)),
        "only the incoming runtime accepts input during pop"
    );
    let middle = tick(&mut engine, 170.0);
    assert_eq!(alpha(&middle, RED), Some(1.0));
    assert_eq!(alpha(&middle, BLUE), Some(0.5), "the outgoing actual Frame is sampled in reverse");
    let end = tick(&mut engine, 220.0);
    assert_eq!(alpha(&end, BLUE), None);
    assert!(!end.schedule.vsync, "the final visual owner does not keep polling");
}
