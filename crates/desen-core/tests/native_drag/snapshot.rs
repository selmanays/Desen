//! Approved post-press data uses the normal public Core and existing output APIs.
use std::rc::Rc;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
    PointerPhase, PointerType, TickOutput, Viewport,
};

const APP: &str = "screens/app.dsn#app";
const CARD: &str = "screens/app.dsn#app/card";

fn running_app(source: &str) -> Result<Engine, String> {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ];
    let archive = Archive::from_entries(entries).map_err(|error| error.to_string())?.to_bytes();
    let mut engine = Engine::new();
    let loaded = engine
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) });
    let Reply::Load(loaded) = loaded else {
        return Err(format!("normal Core load returned {loaded:?}"));
    };
    assert!(loaded.ok, "the exact authored fixture must load: {loaded:#?}");
    let mut environment = default_environment();
    environment.shell = desen_frame::ShellKind::Native;
    environment.viewport =
        Viewport { width: 400.0, height: 300.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let initial = tick(&mut engine, 2.0)?;
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    Ok(engine)
}

fn tick(engine: &mut Engine, t: f64) -> Result<TickOutput, String> {
    match engine.send(Message { t, body: MessageBody::Tick }) {
        Reply::Tick(out) => Ok(*out),
        other => Err(format!("a normal Core tick returned {other:?}")),
    }
}

fn text(value: &str) -> Value {
    Value::Text(Rc::from(value))
}

fn dnd_pointer(
    engine: &mut Engine,
    t: f64,
    id: u64,
    phase: PointerPhase,
    x: f32,
    y: f32,
    touch: bool,
) -> Result<TickOutput, String> {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Pointer(PointerInput {
                kind: phase,
                pointer: 1,
                pointer_type: if touch { PointerType::Touch } else { PointerType::Mouse },
                button: Some(PointerButton::Primary),
                buttons: if phase == PointerPhase::Up || phase == PointerPhase::Cancel {
                    Vec::new()
                } else {
                    vec![PointerButton::Primary]
                },
                position: Point { x, y },
                pressure: 0.5,
                modifiers: Modifiers::default(),
            }),
        }),
    });
    let out = tick(engine, t + 0.5)?;
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    Ok(out)
}
fn payload_source(preview: &str) -> String {
    format!(
        r#"thing app
  geometry.size.width: 320
  geometry.size.height: 200
  layout.flow: horizontal
  state.local: {{ $events: list<text> = [], $value: any, $accepted = false, $clicks = 0, $lock = false, $show = true }}
  state.derived: {{ $over = @target.manipulation.drag-over }}
  interaction.keyboard.key("l"): set $lock = true
  interaction.keyboard.key("h"): set $show = false

  thing card
    existence.mounted: $show
    geometry.size: 50
    appearance.fill.color: #0000FF
    interaction.focus.focusable: true
    accessibility.label: "Card"
    state.local: {{ $uid: text = uid() }}
    state.derived: {{ $dragging = self.manipulation.dragging }}
    manipulation.draggable.effect: copy
    manipulation.draggable.preview: {preview}
    manipulation.payload: "Card value"
    manipulation.draggable.start: set $events = concat($events, ["start"])
    manipulation.draggable.end: [set $events = concat($events, ["end"]), set $accepted = event.dropped]
    interaction.pointer.click: increment $clicks

  thing target
    geometry.size.width: 200
    geometry.size.height: 100
    accessibility.label: "Receiver"
    manipulation.editable: not $lock
    manipulation.droppable.accepts: [payload]
    manipulation.droppable.drop: [set $events = concat($events, ["drop"]), set $value = event.payload]
"#
    )
}
fn texts(values: &[&str]) -> Value {
    Value::list(values.iter().map(|value| text(value)).collect())
}

fn snapshot_key(engine: &mut Engine, t: f64, id: u64, key: &str) -> Result<TickOutput, String> {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Key(desen_frame::KeyInput {
                kind: desen_frame::KeyPhase::Down,
                key: key.into(),
                physical: key.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    tick(engine, t + 0.5)
}

fn snapshot_source() -> String {
    payload_source("hidden")
        .replace("$show = true", "$show = true, $offered = \"initial\", $late = false")
        .replace(
            "  interaction.keyboard.key(\"l\")",
            "  interaction.keyboard.key(\"g\"): [set $offered = \"later\", set $late = true]\n  interaction.keyboard.key(\"l\")",
        )
        .replace("manipulation.draggable.effect: copy", "manipulation.draggable.effect: $late ? move : copy")
        .replace("manipulation.payload: \"Card value\"", "manipulation.payload: $offered")
        .replace(
            "    interaction.pointer.click: increment $clicks",
            "    interaction.pointer.press: [set $offered = \"pressed\", set $late = false]\n    interaction.pointer.click: increment $clicks",
        )
}

// BASE compiles with the existing Engine/Request APIs. The first assertion
// reaches actual ClaimStart export data; later local-drop/lifetime checks are
// GREEN depth controls, not separate claimed BASE failures.
#[test]
fn post_press_text_and_effect_are_shared_by_local_and_native_mouse_and_touch_drag() -> Result<(), String> {
    for touch in [false, true] {
        let mut engine = running_app(&snapshot_source())?;
        let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, touch)?;
        assert_eq!(engine.state(APP, "offered"), Some(text("pressed")));
        assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
        assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
        assert!(!down.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))));
        snapshot_key(&mut engine, 20.0, 52, "g")?;
        assert_eq!(engine.state(APP, "offered"), Some(text("later")));
        if touch {
            let lift = tick(&mut engine, 1000.0)?;
            assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
            assert!(
                !lift.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_)))
            );
        }
        let at = if touch { 1010.0 } else { 30.0 };
        let active = dnd_pointer(&mut engine, at, 53, PointerPhase::Move, 120.0, 20.0, touch)?;
        let offers: Vec<_> = active
            .requests
            .iter()
            .filter_map(|request| match request {
                desen_frame::Request::DragOffer(offer) => Some(offer),
                _ => None,
            })
            .collect();
        assert_eq!(offers.len(), 1, "one actual native offer after the genuine claim: {offers:?}");
        let offer = offers[0];
        assert_eq!(
            offer.text.as_deref(),
            Some("pressed"),
            "the actual completed press owns the value, not later state at SLOP; touch={touch}"
        );
        assert_eq!(
            offer.effect,
            desen_frame::DragEffect::Copy,
            "local and native effects share the same post-press snapshot"
        );
        assert_eq!(offer.input, 51);
        assert_eq!(offer.pointer, 1);
        assert!(offer.image.is_none(), "authored hidden preview stays hidden");
        assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
        dnd_pointer(&mut engine, at + 2.0, 54, PointerPhase::Up, 120.0, 20.0, touch)?;
        assert_eq!(
            engine.state(APP, "value"),
            Some(text("pressed")),
            "the same frozen value reaches the actual local drop"
        );
        assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end"])));
        assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));
    }
    Ok(())
}

#[test]
fn a_post_press_file_snapshot_keeps_the_actual_grant_when_source_state_changes() -> Result<(), String> {
    let source = payload_source("hidden")
        .replace("$show = true", "$show = true, $files: list<file> = [], $file_slot = 0")
        .replace(
            "  interaction.keyboard.key(\"l\")",
            "  interaction.keyboard.key(\"g\"): set $file_slot = 1\n  interaction.keyboard.key(\"l\")",
        )
        .replace("manipulation.payload: \"Card value\"", "manipulation.payload: $files[$file_slot]")
        .replace(
            "manipulation.droppable.accepts: [payload]",
            "manipulation.droppable.accepts: [payload, files]",
        )
        .replace("set $value = event.payload]", "set $value = event.payload, set $files = event.files]");
    let mut engine = running_app(&source)?;
    let actual = |reference, name: &str, bytes: Vec<u8>| desen_frame::File {
        reference,
        name: name.into(),
        mime_type: "application/octet-stream".into(),
        size: bytes.len() as u64,
        bytes: Some(bytes),
    };
    engine.send(Message {
        t: 5.0,
        body: MessageBody::Input(Input {
            id: 40,
            kind: InputKind::Drop(desen_frame::DropInput {
                phase: desen_frame::DropPhase::Drop,
                position: Point { x: 120.0, y: 20.0 },
                offered: Vec::new(),
                modifiers: Modifiers::default(),
                text: None,
                files: vec![actual(71, "first.bin", vec![0, 127, 255]), actual(72, "second.bin", vec![9, 8])],
            }),
        }),
    });
    let admitted = tick(&mut engine, 6.0)?;
    assert!(admitted.diagnostics.is_empty(), "{:?}", admitted.diagnostics);
    let Some(Value::List(files)) = engine.state(APP, "files") else {
        return Err("actual incoming file capabilities".into());
    };
    assert_eq!(files.len(), 2);
    let Value::File(first) = &files[0] else { return Err("first actual immutable File capability".into()) };
    let first = first.clone();
    dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, false)?;
    snapshot_key(&mut engine, 20.0, 52, "g")?;
    let active = dnd_pointer(&mut engine, 30.0, 53, PointerPhase::Move, 120.0, 20.0, false)?;
    let offers: Vec<_> = active
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::DragOffer(offer) => Some(offer),
            _ => None,
        })
        .collect();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].files.len(), 1);
    assert_eq!(
        offers[0].files[0].name, "first.bin",
        "the actual press retains the first grant, not the later indexed file"
    );
    assert_eq!(offers[0].files[0].size, 3);
    assert_eq!(offers[0].effect, desen_frame::DragEffect::Copy);
    // Refusing optional platform transport must leave this same local gesture
    // and its immutable file payload alive. This is an existing-path depth
    // control, not a newly failing Core regression.
    engine.send(Message {
        t: 30.5,
        body: MessageBody::Data(desen_frame::DataReply {
            request: offers[0].id,
            part: desen_frame::DataPart::Error {
                kind: desen_frame::DataErrorKind::Unsupported,
                message: "the host cannot export files to another application".into(),
            },
        }),
    });
    let refused = tick(&mut engine, 31.0)?;
    assert!(refused.diagnostics.is_empty(), "{:?}", refused.diagnostics);
    dnd_pointer(&mut engine, 32.0, 54, PointerPhase::Up, 120.0, 20.0, false)?;
    let Some(Value::File(dropped)) = engine.state(APP, "value") else {
        return Err("the real local drop File capability".into());
    };
    assert!(
        desen_core::value::FileRef::ptr_eq(&first, &dropped),
        "snapshot and drop preserve the same immutable native file owner"
    );
    assert_eq!(first.bytes(), Some([0, 127, 255].as_slice()));
    assert_eq!(
        engine.state(APP, "files"),
        Some(Value::list(Vec::new())),
        "the source state may retire its refs while the actual dropped value remains valid"
    );
    Ok(())
}
