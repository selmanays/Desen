//! Native host admission uses the normal public Core, with no private test imports.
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

// Existing public InputResult Debug is compilable on the old Frame ABI.
// Its first missing admission field is only a capability-absence boundary;
// later claim-priority assertions are not all independently reached RED.
#[test]
fn native_drag_admission_follows_the_actual_dispatched_claim_without_starting_drag() -> Result<(), String> {
    for (extra, expected) in [
        ("", true),
        ("    interaction.pointer.press: prevent\n", false),
        ("    manipulation.movable.axis: both\n", false),
    ] {
        let source = payload_source("hidden").replace(
            "    manipulation.draggable.effect: copy\n",
            &format!("    manipulation.draggable.effect: copy\n{extra}"),
        );
        let mut engine = running_app(&source)?;
        let out = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, false)?;
        assert_eq!(out.inputs.len(), 1);
        assert_eq!(out.inputs[0].id, 51);
        let observed = format!("{:?}", out.inputs[0]);
        assert!(
            observed.contains(&format!("native_drag_ready: {expected}")),
            "BASE first boundary is the absent admission capability; current exact claim outcome: {extra}: {observed}"
        );
        assert!(
            !out.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))),
            "a Down admission never starts drag lifecycle or opens a native transfer"
        );
        assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
        assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    }
    Ok(())
}
