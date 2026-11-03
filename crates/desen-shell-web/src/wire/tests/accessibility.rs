//! BASE-compatible admission test: all Rust types below existed before this
//! producer. The first old-producer failure is strict unknown input tag14;
//! the later real Engine cursor/readout checks are GREEN depth coverage.
use super::super::codec::Writer;
use super::super::decode_message;
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::*;

fn cursor(time: f64, id: u64, node: Option<&str>) -> Result<Message, super::super::WireError> {
    let mut wire = Writer::new();
    wire.f64(time);
    wire.u8(2);
    wire.varint(id);
    wire.u8(14);
    wire.option(node, Writer::str);
    decode_message(&wire.finish())
}
fn tick(engine: &mut Engine, time: f64) {
    let Reply::Tick(out) = engine.send(Message { t: time, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}
#[test]
fn strict_platform_cursor_fact_reaches_the_native_readout_without_keyboard_focus() {
    const ROOT: &str = "screens/cursor.dsn#cursor";
    const CONTROL: &str = "screens/cursor.dsn#cursor/control";
    const EDITOR: &str = "screens/cursor.dsn#cursor/editor";
    let admitted = cursor(7.0, 2, Some(CONTROL));
    assert!(admitted.is_ok(), "a real platform AT cursor fact must be admitted: {admitted:?}");
    let source = r#"page cursor
thing cursor
  structure.screen: true
  geometry.size: 200
  state.local: { $text = "Actual text" }
  thing control
    geometry.size: 30
    accessibility.label: "Actual control"
    state.derived: { $at = self.accessibility.focus }
  thing editor
    geometry.size: 50
    input.type: line
    input.value: $text
    accessibility.label: "Actual editor"
"#;
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/cursor\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: cursor\n"
                    .to_vec(),
        },
        Entry { path: "pages/cursor.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    tick(&mut engine, 3.0);
    engine.send(Message {
        t: 4.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Assist(AssistInput { node: EDITOR.into(), action: AssistAction::Focus }),
        }),
    });
    tick(&mut engine, 5.0);
    assert_eq!(engine.identity(engine.focused().unwrap()).as_deref(), Some(EDITOR));
    assert_eq!(engine.state(CONTROL, "at"), Some(Value::Boolean(false)));
    engine.send(admitted.unwrap());
    tick(&mut engine, 8.0);
    assert_eq!(engine.state(CONTROL, "at"), Some(Value::Boolean(true)));
    assert_eq!(
        engine.identity(engine.focused().unwrap()).as_deref(),
        Some(EDITOR),
        "AT cursor must not move keyboard focus"
    );
    engine.send(cursor(9.0, 3, Some(&format!("{ROOT}/never-mounted"))).unwrap());
    tick(&mut engine, 10.0);
    assert_eq!(
        engine.state(CONTROL, "at"),
        Some(Value::Boolean(true)),
        "stale/unoffered identity cannot replace the cursor"
    );
    engine.send(cursor(11.0, 4, None).unwrap());
    tick(&mut engine, 12.0);
    assert_eq!(engine.state(CONTROL, "at"), Some(Value::Boolean(false)));
    assert_eq!(engine.identity(engine.focused().unwrap()).as_deref(), Some(EDITOR));
}
