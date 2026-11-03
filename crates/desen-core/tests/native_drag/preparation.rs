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
    running_app_for_shell(source, desen_frame::ShellKind::Web)
}

fn running_app_for_shell(source: &str, shell: desen_frame::ShellKind) -> Result<Engine, String> {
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
    environment.shell = shell;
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

fn preparation_debug(out: &TickOutput) -> Vec<String> {
    out.requests
        .iter()
        .map(|request| format!("{request:?}"))
        .filter(|request| request.starts_with("DragPrepare("))
        .collect()
}
fn metadata_u64(description: &str, field: &str) -> Result<u64, String> {
    let pattern = format!("{field}: ");
    description
        .split_once(&pattern)
        .and_then(|(_, rest)| rest.split(',').next())
        .and_then(|value| value.trim().parse().ok())
        .ok_or_else(|| format!("actual preparation metadata lacks {field}: {description}"))
}
fn native_begin(engine: &mut Engine, t: f64, id: u64, epoch: u64) -> Result<TickOutput, String> {
    use desen_frame::{DataPart, DataReply, ReplyValue};
    engine.send(Message {
        t,
        body: MessageBody::Data(DataReply {
            request: id,
            part: DataPart::Update {
                value: ReplyValue::Record(vec![
                    ("kind".into(), ReplyValue::Text("native-drag-begin".into())),
                    ("input".into(), ReplyValue::Text("51".into())),
                    ("pointer".into(), ReplyValue::Text("1".into())),
                    ("source-epoch".into(), ReplyValue::Text(epoch.to_string())),
                    (
                        "position".into(),
                        ReplyValue::Record(vec![
                            ("x".into(), ReplyValue::Number(120.0)),
                            ("y".into(), ReplyValue::Number(20.0)),
                        ]),
                    ),
                ]),
            },
        }),
    });
    tick(engine, t + 0.5)
}

// Old public Engine/Request Debug/DataReply APIs compile unchanged. BASE's
// first boundary is absent preparation capability, not every later branch.
#[test]
fn web_press_prepares_one_frozen_transport_without_starting_a_native_or_local_drag() -> Result<(), String> {
    let mut engine = running_app(&snapshot_source())?;
    let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, false)?;
    let preparations = preparation_debug(&down);
    assert_eq!(
        preparations.len(),
        1,
        "a completed real Web press publishes one preparation; BASE has none: {down:?}"
    );
    assert!(!down.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    let id = metadata_u64(&preparations[0], "id")?;
    let epoch = metadata_u64(&preparations[0], "source_epoch")?;
    snapshot_key(&mut engine, 20.0, 52, "g")?;
    let begun = native_begin(&mut engine, 30.0, id, epoch)?;
    assert!(begun.diagnostics.is_empty(), "{:?}", begun.diagnostics);
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)));
    native_begin(&mut engine, 32.0, id, epoch)?;
    assert_eq!(
        engine.state(APP, "events"),
        Some(texts(&["start"])),
        "the native receipt consumes this reservation once"
    );
    engine.send(Message {
        t: 35.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: id,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Bool(true) },
        }),
    });
    tick(&mut engine, 35.5)?;
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "end"])));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));
    // These are additional GREEN-depth controls under the SAME first actual
    // preparation admission assertion; no new independently failing test.
    super::selection::prepared_selected_text_begins_once(false)?;
    super::selection::prepared_selected_text_begins_once(true)?;
    Ok(())
}

#[test]
fn processed_cancel_retires_the_prepared_same_press_native_reservation() -> Result<(), String> {
    let mut engine = running_app(&snapshot_source())?;
    let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, false)?;
    let preparations = preparation_debug(&down);
    assert_eq!(preparations.len(), 1, "BASE has no completed press transport preparation");
    let id = metadata_u64(&preparations[0], "id")?;
    let epoch = metadata_u64(&preparations[0], "source_epoch")?;
    let cancel = dnd_pointer(&mut engine, 12.0, 52, PointerPhase::Cancel, 20.0, 20.0, false)?;
    assert!(cancel.requests.iter().any(
        |request| matches!(request, desen_frame::Request::RequestCancel { id: cancelled } if *cancelled == id)
    ));
    native_begin(&mut engine, 20.0, id, epoch)?;
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    Ok(())
}

fn native_stage(
    engine: &mut Engine,
    t: f64,
    request: u64,
    epoch: u64,
    kind: &str,
    at: Point,
) -> Result<TickOutput, String> {
    use desen_frame::{DataPart, DataReply, ReplyValue};
    engine.send(Message {
        t,
        body: MessageBody::Data(DataReply {
            request,
            part: DataPart::Update {
                value: ReplyValue::Record(vec![
                    ("kind".into(), ReplyValue::Text(kind.into())),
                    ("input".into(), ReplyValue::Text("51".into())),
                    ("pointer".into(), ReplyValue::Text("1".into())),
                    ("source-epoch".into(), ReplyValue::Text(epoch.to_string())),
                    (
                        "position".into(),
                        ReplyValue::Record(vec![
                            ("x".into(), ReplyValue::Number(f64::from(at.x))),
                            ("y".into(), ReplyValue::Number(f64::from(at.y))),
                        ]),
                    ),
                ]),
            },
        }),
    });
    let out = tick(engine, t + 0.5)?;
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    Ok(out)
}

// Existing public Request/Debug/DataReply APIs compile on the current BASE.
// First RED is absent native data preparation, not all later guard branches.
#[test]
fn native_touch_provider_query_keeps_stationary_lift_free_of_drag_lifecycle() -> Result<(), String> {
    let mut engine = running_app_for_shell(&snapshot_source(), desen_frame::ShellKind::Native)?;
    let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, true)?;
    let data = preparation_debug(&down);
    assert_eq!(data.len(), 1, "native completed press needs data-only preparation; BASE has none");
    assert!(data[0].contains("mode: Data"), "{}", data[0]);
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    let id = metadata_u64(&data[0], "id")?;
    let epoch = metadata_u64(&data[0], "source_epoch")?;
    tick(&mut engine, 600.0)?;
    let query = native_stage(&mut engine, 610.0, id, epoch, "native-drag-query", Point { x: 20.0, y: 20.0 })?;
    let query = preparation_debug(&query);
    assert_eq!(query.len(), 1);
    assert!(query[0].contains("mode: Query"), "{}", query[0]);
    assert_eq!(metadata_u64(&query[0], "id")?, id);
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])), "provider query is not ClaimStart");
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    dnd_pointer(&mut engine, 620.0, 52, PointerPhase::Up, 20.0, 20.0, true)?;
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])), "stationary lift/release has no start/end");
    assert_eq!(engine.state(APP, "clicks"), Some(Value::Number(0.0)));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    Ok(())
}

#[test]
fn native_query_uses_current_frame_and_waits_for_real_native_slop_admission() -> Result<(), String> {
    let source = snapshot_source()
        .replace("manipulation.draggable.preview: hidden", "manipulation.draggable.preview: snapshot")
        .replace("$show = true", "$show = true, $width = 50")
        .replace("geometry.size: 50", "geometry.size.width: $width\n    geometry.size.height: 50")
        .replace("set $late = true]", "set $late = true, set $width = 80]");
    let mut engine = running_app_for_shell(&source, desen_frame::ShellKind::Native)?;
    let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 20.0, 20.0, true)?;
    let data = preparation_debug(&down);
    assert_eq!(data.len(), 1, "BASE has no native data-only transport preparation");
    let id = metadata_u64(&data[0], "id")?;
    let epoch = metadata_u64(&data[0], "source_epoch")?;
    snapshot_key(&mut engine, 30.0, 52, "g")?;
    tick(&mut engine, 600.0)?;
    let queried =
        native_stage(&mut engine, 610.0, id, epoch, "native-drag-query", Point { x: 20.0, y: 20.0 })?;
    let prepared = queried
        .requests
        .iter()
        .find_map(|q| match q {
            desen_frame::Request::DragPrepare(q) => Some(q),
            _ => None,
        })
        .ok_or("actual native query did not produce current preview")?;
    assert!(format!("{prepared:?}").contains("mode: Query"));
    assert_eq!(prepared.offer.id, id);
    assert_eq!(prepared.offer.text.as_deref(), Some("pressed"));
    assert_eq!(prepared.offer.effect, desen_frame::DragEffect::Copy);
    let image = prepared.offer.image.as_ref().ok_or("native query lacks real current image metadata")?;
    assert_eq!(image.bounds[2] - image.bounds[0], 80.0, "native preview is current, never press-frozen50");
    assert!(prepared.preview.is_some());
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    native_stage(&mut engine, 615.0, id, epoch, "native-drag-custody", Point { x: 20.0, y: 20.0 })?;
    dnd_pointer(&mut engine, 620.0, 53, PointerPhase::Cancel, 20.0, 20.0, true)?;
    let stationary =
        native_stage(&mut engine, 625.0, id, epoch, "native-drag-begin", Point { x: 20.0, y: 20.0 })?;
    assert!(
        stationary.requests.iter().any(|q| {
            let q = format!("{q:?}");
            q.starts_with("DragAdmission") && q.contains("started: false")
        }),
        "stationary native begin must not authorize text/File loading"
    );
    assert_eq!(engine.state(APP, "events"), Some(texts(&[])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    let moving =
        native_stage(&mut engine, 635.0, id, epoch, "native-drag-begin", Point { x: 120.0, y: 20.0 })?;
    assert!(moving.requests.iter().any(|q| {
        let q = format!("{q:?}");
        q.starts_with("DragAdmission") && q.contains("started: true")
    }));
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)));
    native_stage(&mut engine, 637.0, id, epoch, "native-drag-begin", Point { x: 125.0, y: 20.0 })?;
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    engine.send(Message {
        t: 640.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: id,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Bool(true) },
        }),
    });
    tick(&mut engine, 640.5)?;
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "end"])));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));
    Ok(())
}

// Existing public APIs only. BASE first fails absent Native Data preparation;
// same-id forwarding, current query geometry and terminal custody are deeper GREEN controls.
#[test]
fn native_source_query_routes_same_owner_frozen_data_and_current_frame_through_public_ids()
-> Result<(), String> {
    use desen_frame::{DataPart, DataReply, PartContent, ReplyValue, Request};
    for file_payload in [true, false] {
        let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $open: handle<list<file>>?, $file: file?, $late = false }
  interaction.keyboard.key("f"): set $open = invoke system.file.open()
  interaction.keyboard.key("g"): set $late = true
  network.response($open): if event.status == success then set $file = event.result[0]

  thing portal
    existence.mounted: $file != none
    geometry.position.x: 40
    geometry.position.y: 30
    geometry.size.width: 80
    geometry.size.height: 50
    geometry.transform.origin: 0%
    geometry.transform.scale: 2
    layout.distribution.padding: 5
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
    structure.package.parameters: { bundle: { file: $file, late: $late } }
"#;
        let child = format!(
            r#"page inner

thing inner
  structure.screen: true
  structure.parameters: {{ $bundle: any }}
  geometry.size.width: 50
  geometry.size.height: 30
  accessibility.label: "Actual native source"
  appearance.fill.color: #0000FF
  state.local: {{ $starts = 0 }}
  manipulation.draggable.effect: $bundle.late ? move : copy
  manipulation.draggable.preview: snapshot
  manipulation.payload: {}
  manipulation.draggable.start: [increment $starts, invoke system.store.read(store: $starts == 1 ? "child-start-once" : "duplicate-start")]
  manipulation.draggable.end: invoke system.store.read(store: event.dropped ? "child-accepted" : "child-rejected")
"#,
            if file_payload { "$bundle.file" } else { "$bundle.late ? \"later\" : \"pressed\"" }
        );
        let host_manifest =
            "desen 1\n\npackage test/app\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: app\n";
        let child_manifest =
            "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: inner\n";
        let archive = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: host_manifest.as_bytes().to_vec() },
            Entry { path: "pages/app.dsn".into(), bytes: host.as_bytes().to_vec() },
            Entry {
                path: "embedded/acme/widget@0.1.0/package.dsn".into(),
                bytes: child_manifest.as_bytes().to_vec(),
            },
            Entry {
                path: "embedded/acme/widget@0.1.0/pages/inner.dsn".into(),
                bytes: child.as_bytes().to_vec(),
            },
        ])
        .map_err(|e| e.to_string())?
        .to_bytes();
        let mut engine = Engine::new();
        let Reply::Load(loaded) = engine
            .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            return Err("real embedded archive did not return Load".into());
        };
        assert!(loaded.ok, "valid native Source fixture: {loaded:#?}");
        let mut environment = default_environment();
        environment.shell = desen_frame::ShellKind::Native;
        environment.density = 2.0;
        environment.viewport =
            Viewport { width: 400.0, height: 300.0, safe_area: environment.viewport.safe_area };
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
        tick(&mut engine, 2.0)?;
        let first = snapshot_key(&mut engine, 4.0, 100, "f")?;
        let first_id = first
            .requests
            .iter()
            .find_map(|q| match q {
                Request::FileOpen { id, .. } => Some(*id),
                _ => None,
            })
            .ok_or("real host FileOpen missing")?;
        let deliver_file = |engine: &mut Engine, t, request, reference| -> Result<TickOutput, String> {
            engine.send(Message {
                t,
                body: MessageBody::Data(DataReply {
                    request,
                    part: DataPart::End {
                        value: ReplyValue::List(vec![ReplyValue::File(desen_frame::File {
                            reference,
                            name: format!("actual-{reference}.bin"),
                            mime_type: "application/octet-stream".into(),
                            size: 19,
                            bytes: None,
                        })]),
                    },
                }),
            });
            tick(engine, t + 0.5)
        };
        deliver_file(&mut engine, 5.0, first_id, 5401)?;
        tick(&mut engine, 7.0)?;
        tick(&mut engine, 8.0)?;
        let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 70.0, 60.0, true)?;
        let data = down.requests.iter().find_map(|q| match q {
            Request::DragPrepare(q) => Some(q),
            _ => None,
        });
        assert!(
            data.is_some(),
            "actual Native child data-only preparation is the first BASE boundary: {down:?}"
        );
        let data = data.unwrap();
        assert!(format!("{data:?}").contains("mode: Data"));
        let id = data.offer.id;
        let epoch = data.source_epoch;
        assert!(id > first_id, "host request already consumed public ledger id");
        assert_eq!((data.offer.input, data.offer.pointer), (51, 1));
        assert_eq!(data.offer.effect, desen_frame::DragEffect::Copy);
        assert!(data.preview.is_none(), "data preparation must not freeze native source/image");
        // The actual source content starts at host(50,40), scales by2 and
        // the actual device density is2: device(140,120) is child(10,10).
        let to_local = |m: desen_frame::Transform, p: Point| {
            let z = m[6] * p.x + m[7] * p.y + m[8];
            Point { x: (m[0] * p.x + m[1] * p.y + m[2]) / z, y: (m[3] * p.x + m[4] * p.y + m[5]) / z }
        };
        let local = to_local(data.to_local, Point { x: 140.0, y: 120.0 });
        assert_eq!(local, Point { x: 10.0, y: 10.0 }, "inverse is current child Frame's physical basis");
        snapshot_key(&mut engine, 20.0, 101, "g")?;
        let replacement = snapshot_key(&mut engine, 30.0, 102, "f")?;
        let replacement = replacement
            .requests
            .iter()
            .find_map(|q| match q {
                Request::FileOpen { id, .. } => Some(*id),
                _ => None,
            })
            .ok_or("real replacement FileOpen missing")?;
        deliver_file(&mut engine, 35.0, replacement, 5402)?;
        tick(&mut engine, 600.0)?;
        let query =
            native_stage(&mut engine, 610.0, id, epoch, "native-drag-query", Point { x: 140.0, y: 120.0 })?;
        let query = query
            .requests
            .iter()
            .find_map(|q| match q {
                Request::DragPrepare(q) => Some(q),
                _ => None,
            })
            .ok_or("Source query/current Frame reply missing")?;
        assert_eq!(query.offer.id, id, "repeated child request must reuse its original public route");
        assert!(format!("{query:?}").contains("mode: Query"));
        assert_eq!(query.offer.effect, desen_frame::DragEffect::Copy);
        if file_payload {
            assert_eq!(query.offer.files.len(), 1);
            let PartContent::File(file) = &query.offer.files[0].source else {
                return Err("opaque child capability became fake copied bytes".into());
            };
            assert_eq!((file.reference, file.size, file.bytes.as_ref()), (5401, 19, None));
            assert_eq!(file.name, "actual-5401.bin");
            assert_eq!(query.offer.text, None);
        } else {
            assert_eq!(query.offer.text.as_deref(), Some("pressed"));
            assert!(query.offer.files.is_empty());
        }
        let image = query.offer.image.as_ref().ok_or("actual Source query image missing")?;
        assert_eq!(image.bounds[2] - image.bounds[0], 200.0);
        assert_eq!(image.bounds[3] - image.bounds[1], 120.0);
        assert!(query.preview.is_some());
        let still = to_local(query.to_local, Point { x: 140.0, y: 120.0 });
        assert_eq!(still, local);
        let moved = to_local(query.to_local, Point { x: 220.0, y: 120.0 });
        assert_eq!(moved, Point { x: 30.0, y: 10.0 });
        native_stage(&mut engine, 615.0, id, epoch, "native-drag-custody", Point { x: 140.0, y: 120.0 })?;
        dnd_pointer(&mut engine, 620.0, 52, PointerPhase::Cancel, 70.0, 60.0, true)?;
        let stationary =
            native_stage(&mut engine, 625.0, id, epoch, "native-drag-begin", Point { x: 140.0, y: 120.0 })?;
        assert!(stationary.requests.iter().any(|q| {
            let q = format!("{q:?}");
            q.starts_with("DragAdmission")
                && q.contains(&format!("id: {id},"))
                && q.contains("started: false")
        }));
        assert!(!stationary.requests.iter().any(|q| matches!(q, Request::Store { store: Some(_), .. })));
        let moving =
            native_stage(&mut engine, 635.0, id, epoch, "native-drag-begin", Point { x: 220.0, y: 120.0 })?;
        assert!(moving.requests.iter().any(|q| {
            let q = format!("{q:?}");
            q.starts_with("DragAdmission") && q.contains(&format!("id: {id},")) && q.contains("started: true")
        }));
        let stores: Vec<_> = moving
            .requests
            .iter()
            .filter_map(|q| match q {
                Request::Store { store: Some(store), .. } => Some(store.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(stores, ["child-start-once"]);
        let repeated =
            native_stage(&mut engine, 637.0, id, epoch, "native-drag-begin", Point { x: 220.0, y: 120.0 })?;
        assert!(!repeated.requests.iter().any(|q| matches!(q, Request::Store { store: Some(_), .. })));
        engine.send(Message {
            t: 640.0,
            body: MessageBody::Data(DataReply {
                request: id,
                part: DataPart::End { value: ReplyValue::Bool(true) },
            }),
        });
        let ended = tick(&mut engine, 640.5)?;
        let stores: Vec<_> = ended
            .requests
            .iter()
            .filter_map(|q| match q {
                Request::Store { store: Some(store), .. } => Some(store.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(stores, ["child-accepted"]);
    }
    Ok(())
}

// Existing public native preparation/DataReply APIs. The first BASE failure
// is the real query image hotspot, after actual Source motion and density2.
#[test]
fn native_query_and_begin_keep_real_window_points_when_source_frame_basis_changes() -> Result<(), String> {
    use desen_frame::{DataPart, DataReply, ReplyValue, Request};
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $shift = 40, $scale = 2 }
  interaction.keyboard.key("g"): [set $shift = 100, set $scale = 3]
  interaction.keyboard.key("h"): [set $shift = 120, set $scale = 4]

  thing portal
    geometry.position.x: $shift
    geometry.position.y: 30
    geometry.size.width: 80
    geometry.size.height: 50
    geometry.transform.origin: 0%
    geometry.transform.scale: $scale
    layout.distribution.padding: 5
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 50
  geometry.size.height: 30
  appearance.fill.color: #0000FF
  accessibility.label: "Moving native source"
  state.local: { $starts = 0 }
  manipulation.draggable.effect: copy
  manipulation.draggable.preview: snapshot
  manipulation.payload: "pressed"
  manipulation.draggable.start: [increment $starts, invoke system.store.read(store: $starts == 1 ? "child-start-once" : "duplicate-start")]
  manipulation.draggable.end: invoke system.store.read(store: event.dropped ? "child-accepted" : "child-rejected")
"#;
    let manifest = |name: &str, entry: &str| {
        format!("desen 1\n\npackage {name}\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: {entry}\n")
    };
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: manifest("test/app", "app").into_bytes() },
        Entry { path: "pages/app.dsn".into(), bytes: host.as_bytes().to_vec() },
        Entry {
            path: "embedded/acme/widget@0.1.0/package.dsn".into(),
            bytes: manifest("acme/widget", "inner").into_bytes(),
        },
        Entry { path: "embedded/acme/widget@0.1.0/pages/inner.dsn".into(), bytes: child.as_bytes().to_vec() },
    ])
    .map_err(|e| e.to_string())?
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        return Err("actual dynamic Source archive did not Load".into());
    };
    assert!(loaded.ok, "valid Source fixture: {loaded:#?}");
    let mut environment = default_environment();
    environment.shell = desen_frame::ShellKind::Native;
    environment.density = 2.0;
    environment.viewport =
        Viewport { width: 400.0, height: 300.0, safe_area: environment.viewport.safe_area };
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
    tick(&mut engine, 2.0)?;
    tick(&mut engine, 3.0)?;
    let down = dnd_pointer(&mut engine, 10.0, 51, PointerPhase::Down, 70.0, 60.0, true)?;
    let data = down
        .requests
        .iter()
        .find_map(|q| match q {
            Request::DragPrepare(q) => Some(q),
            _ => None,
        })
        .ok_or("Native Data must exist before testing current-frame geometry")?;
    let id = data.offer.id;
    let epoch = data.source_epoch;
    let old_basis = data.to_local;
    snapshot_key(&mut engine, 30.0, 52, "g")?;
    tick(&mut engine, 600.0)?;
    // UIKit's actual view point70/60 multiplied once by actual density2.
    // It is NOT transformed by the earlier Data or Query inverse in the adapter.
    let window = Point { x: 140.0, y: 120.0 };
    let queried = native_stage(&mut engine, 610.0, id, epoch, "native-drag-query", window)?;
    let queried = queried
        .requests
        .iter()
        .find_map(|q| match q {
            Request::DragPrepare(q) => Some(q),
            _ => None,
        })
        .ok_or("actual current Source Query missing")?;
    let image = queried.offer.image.as_ref().ok_or("actual current Query image metadata missing")?;
    assert_eq!(
        image.position, window,
        "native hotspot is the real window point, never the old Data-local point through a new Source matrix"
    );
    assert_eq!(queried.offer.id, id);
    assert_eq!(queried.offer.text.as_deref(), Some("pressed"));
    assert_eq!(queried.offer.effect, desen_frame::DragEffect::Copy);
    assert_ne!(
        queried.to_local, old_basis,
        "the authored translation/scale really changed the physical basis"
    );
    assert_eq!(image.bounds[2] - image.bounds[0], 300.0);
    assert_eq!(image.bounds[3] - image.bounds[1], 180.0);
    assert!(queried.preview.is_some());
    native_stage(&mut engine, 615.0, id, epoch, "native-drag-custody", window)?;
    dnd_pointer(&mut engine, 620.0, 53, PointerPhase::Cancel, 70.0, 60.0, true)?;
    let stationary = native_stage(&mut engine, 625.0, id, epoch, "native-drag-begin", window)?;
    assert!(stationary.requests.iter().any(|q| {
        let q = format!("{q:?}");
        q.starts_with("DragAdmission") && q.contains("started: false")
    }));
    assert!(
        !stationary.requests.iter().any(|q| matches!(q, Request::Store { store: Some(_), .. })),
        "Source motion is not pointer movement or ClaimStart"
    );
    // A second actual Source-basis change after Query cannot make Begin use
    // the cached Query inverse or reselect the already frozen Value/effect.
    snapshot_key(&mut engine, 630.0, 54, "h")?;
    let moving =
        native_stage(&mut engine, 635.0, id, epoch, "native-drag-begin", Point { x: 500.0, y: 120.0 })?;
    assert!(moving.requests.iter().any(|q| {
        let q = format!("{q:?}");
        q.starts_with("DragAdmission") && q.contains("started: true")
    }));
    let stores: Vec<_> = moving
        .requests
        .iter()
        .filter_map(|q| match q {
            Request::Store { store: Some(store), .. } => Some(store.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(stores, ["child-start-once"]);
    engine.send(Message {
        t: 640.0,
        body: MessageBody::Data(DataReply {
            request: id,
            part: DataPart::End { value: ReplyValue::Bool(true) },
        }),
    });
    let ended = tick(&mut engine, 640.5)?;
    let stores: Vec<_> = ended
        .requests
        .iter()
        .filter_map(|q| match q {
            Request::Store { store: Some(store), .. } => Some(store.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(stores, ["child-accepted"]);
    Ok(())
}

#[test]
fn inline_picker_bytes_keep_the_original_file_grants_in_native_offers() -> Result<(), String> {
    use desen_frame::{DataPart, DataReply, File, PartContent, ReplyValue, Request, ShellKind};
    let source = r#"thing app
  structure.screen: true
  geometry.size.width: 320
  geometry.size.height: 200
  state.local: { $open: handle<list<file>>?, $files: list<file> = [] }
  interaction.keyboard.key("f"): set $open = invoke system.file.open(multiple: true)
  network.response($open): if event.status == success then set $files = event.result ?? []

  thing card
    geometry.size: 50
    manipulation.draggable.effect: copy
    manipulation.draggable.preview: hidden
    manipulation.payload: $files
"#;
    for shell in [ShellKind::Web, ShellKind::Native] {
        let mut engine = running_app_for_shell(source, shell)?;
        let opened = snapshot_key(&mut engine, 4.0, 100, "f")?;
        let request = opened
            .requests
            .iter()
            .find_map(|request| match request {
                Request::FileOpen { id, multiple: true, .. } => Some(*id),
                _ => None,
            })
            .ok_or("normal multiple FileOpen request missing")?;
        let files = vec![
            File {
                reference: 9101,
                name: "first.bin".into(),
                mime_type: "application/octet-stream".into(),
                size: 4,
                bytes: Some(vec![0, 1, 2, 3]),
            },
            File {
                reference: 9102,
                name: "second.txt".into(),
                mime_type: "text/plain".into(),
                size: 6,
                bytes: Some(b"second".to_vec()),
            },
        ];
        engine.send(Message {
            t: 5.0,
            body: MessageBody::Data(DataReply {
                request,
                part: DataPart::End {
                    value: ReplyValue::List(files.iter().cloned().map(ReplyValue::File).collect()),
                },
            }),
        });
        let settled = tick(&mut engine, 6.0)?;
        assert!(settled.diagnostics.is_empty(), "{settled:?}");
        let down = dnd_pointer(&mut engine, 10.0, 101, PointerPhase::Down, 10.0, 10.0, false)?;
        let offer = down
            .requests
            .iter()
            .find_map(|request| match request {
                Request::DragPrepare(prepared) => Some(&prepared.offer),
                Request::DragOffer(offer) => Some(offer.as_ref()),
                _ => None,
            })
            .ok_or("actual press did not prepare a native file offer")?;
        assert_eq!(offer.files.len(), 2);
        for (offered, original) in offer.files.iter().zip(&files) {
            let PartContent::File(grant) = &offered.source else {
                panic!(
                    "a picker file with inline bytes must keep its original host grant, not become a new blob: {:?}",
                    offered.source
                );
            };
            assert_eq!(grant.reference, original.reference);
            assert_eq!(grant.name, original.name);
            assert_eq!(grant.mime_type, original.mime_type);
            assert_eq!(grant.size, original.size);
            assert!(grant.bytes.is_none(), "the original platform file remains the data owner");
        }
    }
    Ok(())
}
