#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! General authored navigation/overlay roots through the existing public Engine.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, TickOutput, Viewport};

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

const HOME: &str = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  state.local: { $presses = 0 }\n  interaction.keyboard.key(\"o\"): open detail\n  interaction.pointer.press: increment $presses\n";
fn dialog(extra: &str) -> String {
    format!(
        "page detail\n\nthing detail\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 40\n  accessibility.label: \"Dialog\"\n  state.local: {{ $presses = 0 }}\n  interaction.pointer.press: increment $presses\n{extra}\n  thing child\n    geometry.size: 20\n    interaction.focus.focusable: true\n    accessibility.label: \"Child\"\n"
    )
}
#[test]
fn an_overlay_defaults_trap_per_leaf_even_when_navigation_is_authored() {
    let detail = dialog(
        "  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  interaction.focus.focus-scope.navigation: horizontal-arrows",
    );
    let (mut engine, _) = start(HOME, &detail);
    key(&mut engine, 10.0, 1, "o");
    assert_eq!(
        engine.focused(),
        Some(engine.find("screens/detail.dsn#detail/child").expect("actual mounted overlay focus target"))
    );
}
#[test]
fn an_overlay_preserves_an_explicit_false_trap_instead_of_replacing_the_whole_scope() {
    let detail = dialog(
        "  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  interaction.focus.focus-scope.trap: false",
    );
    let (mut engine, _) = start(HOME, &detail);
    key(&mut engine, 10.0, 1, "o");
    assert_eq!(
        engine.focused(),
        Some(engine.find("screens/detail.dsn#detail").expect("actual mounted overlay focus target"))
    );
}
#[test]
fn opening_an_overlay_without_authored_autofocus_uses_its_actual_entry_member() {
    let detail = dialog("");
    let (mut engine, _) = start(HOME, &detail);
    key(&mut engine, 10.0, 1, "o");
    assert_eq!(
        engine.focused(),
        Some(engine.find("screens/detail.dsn#detail/child").expect("actual mounted overlay focus target"))
    );
}
#[test]
fn an_outside_press_targets_the_actual_overlay_root_without_a_synthetic_box() {
    let detail = dialog("");
    let (mut engine, _) = start(HOME, &detail);
    key(&mut engine, 10.0, 1, "o");
    let root = engine.find("screens/detail.dsn#detail").unwrap();
    let bounds = engine.bounds(root).unwrap();
    assert_eq!((bounds.width, bounds.height), (40.0, 40.0));
    engine.send(Message {
        t: 20.0,
        body: MessageBody::Input(desen_frame::Input {
            id: 2,
            kind: desen_frame::InputKind::Pointer(desen_frame::PointerInput {
                kind: desen_frame::PointerPhase::Down,
                pointer: 1,
                pointer_type: desen_frame::PointerType::Mouse,
                button: Some(desen_frame::PointerButton::Primary),
                buttons: vec![desen_frame::PointerButton::Primary],
                position: desen_frame::Point { x: 150.0, y: 150.0 },
                pressure: 0.0,
                modifiers: Modifiers::default(),
            }),
        }),
    });
    tick(&mut engine, 20.0);
    assert_eq!(engine.state("screens/detail.dsn#detail", "presses"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/home.dsn#home", "presses"), Some(Value::Number(0.0)));
    let bounds = engine.bounds(root).unwrap();
    assert_eq!((bounds.width, bounds.height), (40.0, 40.0));
}
