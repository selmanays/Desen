//! Real running lifecycle.update through the public Engine boundary.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply};
use crate::value::Value;
use desen_frame::{
    Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, TickOutput,
};

const UPDATE_HOME: &str = "screens/home.dsn#home";
fn update_output(engine: &mut Engine, time: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t: time, body: MessageBody::Tick }) else {
        panic!("actual tick output")
    };
    *out
}
fn update_loaded(source: &str) -> Engine {
    let manifest =
        "desen 1\n\npackage test/lifecycle-update\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: home\n";
    let entries = [("package.dsn", manifest), ("pages/home.dsn", source)]
        .into_iter()
        .map(|(path, source)| Entry { path: path.into(), bytes: source.as_bytes().to_vec() })
        .collect();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual load")
    };
    assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    let mut environment = crate::engine::default_environment();
    environment.viewport.width = 240.0;
    environment.viewport.height = 160.0;
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let first = update_output(&mut engine, 3.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    engine
}
fn update_key(engine: &mut Engine, key: &str, time: f64, id: u64) -> TickOutput {
    for (offset, phase) in [(0_u64, KeyPhase::Down), (1, KeyPhase::Up)] {
        engine.send(Message {
            t: time + offset as f64,
            body: MessageBody::Input(Input {
                id: id + offset,
                kind: InputKind::Key(KeyInput {
                    kind: phase,
                    key: key.into(),
                    physical: key.into(),
                    text: None,
                    repeat: false,
                    modifiers: Modifiers::default(),
                    clipboard: None,
                }),
            }),
        });
    }
    update_output(engine, time + 2.0)
}
#[test]
fn lifecycle_update_observes_new_geometry_and_runs_once_per_actual_frame() {
    let source = r#"page home
thing home
  structure.screen: true
  geometry.size.width: 240
  geometry.size.height: 160
  state.local: { $width = 30, $x = 0, $calls = 0, $seen = 0, $position = 0 }
  interaction.keyboard.key("g"): [set $width = 50, set $x = 7]
  interaction.keyboard.key("h"): [set $width = 70, set $x = 9]

  thing panel
    geometry.position: absolute
    geometry.position.x: $x
    geometry.size.width: $width
    geometry.size.height: 20
    lifecycle.update: [increment $calls, set $seen = self.geometry.space.bounds(local).width, set $position = self.geometry.space.bounds(world).x, increment $width]
"#;
    let mut engine = update_loaded(source);
    assert_eq!(engine.state(UPDATE_HOME, "calls"), Some(Value::Number(0.0)), "first layout is not update");
    let out = update_key(&mut engine, "g", 10.0, 1);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.state(UPDATE_HOME, "calls"),
        Some(Value::Number(1.0)),
        "real changed border box must dispatch update"
    );
    assert_eq!(
        engine.state(UPDATE_HOME, "seen"),
        Some(Value::Number(50.0)),
        "handler sees the new pass geometry"
    );
    assert_eq!(engine.state(UPDATE_HOME, "position"), Some(Value::Number(7.0)));
    assert_eq!(
        engine.state(UPDATE_HOME, "width"),
        Some(Value::Number(51.0)),
        "feedback write happened, without a second same-frame update"
    );
    let quiet = update_output(&mut engine, 13.0);
    assert!(quiet.diagnostics.is_empty());
    assert_eq!(engine.state(UPDATE_HOME, "calls"), Some(Value::Number(1.0)), "quiet tick is not update");
    let out = update_key(&mut engine, "h", 20.0, 3);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.state(UPDATE_HOME, "calls"),
        Some(Value::Number(2.0)),
        "new actual frame has its own update"
    );
    assert_eq!(engine.state(UPDATE_HOME, "seen"), Some(Value::Number(70.0)));
    assert_eq!(engine.state(UPDATE_HOME, "position"), Some(Value::Number(9.0)));
    assert_eq!(engine.state(UPDATE_HOME, "width"), Some(Value::Number(71.0)));
}
#[test]
fn lifecycle_update_precedes_visibility_and_listeners_follow_the_target() {
    let source = r#"page home
thing home
  structure.screen: true
  geometry.size.width: 240
  geometry.size.height: 160
  state.local: { $width = 40, $outside = 0, $show = false, $log: list<text> = [] }
  interaction.keyboard.key("g"): [set $width = 60, set $outside = 300, set $show = true]

  thing panel
    geometry.size.width: $width
    geometry.size.height: 40
    lifecycle.update: add "panel" to $log

    thing cell
      geometry.position: absolute
      geometry.position.x: $outside
      geometry.size: 10
      lifecycle.update: add "cell" to $log
      lifecycle.disappear: add "gone" to $log

    thing listener
      events.listen.cell.lifecycle.update: add "heard" to $log

  thing entering
    geometry.position: absolute
    geometry.position.x: 100
    geometry.size: 10
    existence.visible: $show
    lifecycle.appear: add "enter" to $log
"#;
    let mut engine = update_loaded(source);
    assert_eq!(engine.state(UPDATE_HOME, "log"), Some(Value::list(Vec::new())));
    let out = update_key(&mut engine, "g", 10.0, 1);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let expected = ["panel", "cell", "heard", "gone", "enter"].into_iter().map(Value::text).collect();
    assert_eq!(
        engine.state(UPDATE_HOME, "log"),
        Some(Value::list(expected)),
        "update tree order then disappear/appear, with ordinary listeners"
    );
}
#[test]
fn lifecycle_update_keeps_handler_savepoints_and_other_targets() {
    let source = r#"page home
thing home
  structure.screen: true
  geometry.size.width: 240
  geometry.size.height: 160
  state.local: { $width = 40, $first = 0, $second = 0, $zero = 0, $failed = 0 }
  interaction.keyboard.key("g"): set $width = 60
  interaction.keyboard.key("h"): [set $zero = 1, set $width = 70]

  thing broken
    geometry.size.width: $width
    geometry.size.height: 20
    lifecycle.update: [increment $first, set $failed = 1 / $zero]

  thing other
    geometry.position.y: 30
    geometry.size.width: $width
    geometry.size.height: 20
    lifecycle.update: increment $second
"#;
    let mut engine = update_loaded(source);
    let failed = update_key(&mut engine, "g", 10.0, 1);
    assert!(
        failed.diagnostics.iter().any(|d| d.code == "R7004"),
        "real update failure must be reported: {:?}",
        failed.diagnostics
    );
    assert_eq!(
        engine.state(UPDATE_HOME, "first"),
        Some(Value::Number(0.0)),
        "the failing handler savepoint rolled back"
    );
    assert_eq!(engine.state(UPDATE_HOME, "failed"), Some(Value::Number(0.0)));
    assert_eq!(
        engine.state(UPDATE_HOME, "second"),
        Some(Value::Number(1.0)),
        "another target still receives its update"
    );
    let recovered = update_key(&mut engine, "h", 20.0, 3);
    assert!(recovered.diagnostics.is_empty(), "{:?}", recovered.diagnostics);
    assert_eq!(engine.state(UPDATE_HOME, "first"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(UPDATE_HOME, "second"), Some(Value::Number(2.0)));
    assert_eq!(engine.state(UPDATE_HOME, "failed"), Some(Value::Number(1.0)));
}
#[test]
fn lifecycle_update_unmount_and_remount_keep_real_generation_and_initial_baseline() {
    let source = r#"page home
thing home
  structure.screen: true
  geometry.size.width: 240
  geometry.size.height: 160
  state.local: { $width = 40, $show = true, $calls = 0, $gone = 0 }
  interaction.keyboard.key("g"): set $width = 60
  interaction.keyboard.key("h"): set $show = true
  interaction.keyboard.key("i"): set $width = 80

  thing panel
    geometry.size.width: $width
    geometry.size.height: 20
    existence.mounted: $show
    lifecycle.update: [increment $calls, set $show = false]
    lifecycle.destroy: increment $gone
"#;
    let mut engine = update_loaded(source);
    let first = engine.find("screens/home.dsn#home/panel").expect("actual first mount");
    let out = update_key(&mut engine, "g", 10.0, 1);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state(UPDATE_HOME, "calls"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(UPDATE_HOME, "gone"), Some(Value::Number(1.0)));
    assert!(
        engine.find("screens/home.dsn#home/panel").is_none(),
        "update's real maintenance unmounted the target"
    );
    let out = update_key(&mut engine, "h", 20.0, 3);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let second = engine.find("screens/home.dsn#home/panel").expect("actual remount");
    assert_ne!(first, second, "native generation cannot be reused");
    assert_eq!(
        engine.state(UPDATE_HOME, "calls"),
        Some(Value::Number(1.0)),
        "remount establishes an initial baseline, not an update"
    );
    let out = update_key(&mut engine, "i", 30.0, 5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state(UPDATE_HOME, "calls"), Some(Value::Number(2.0)));
    assert_eq!(engine.state(UPDATE_HOME, "gone"), Some(Value::Number(2.0)));
}
