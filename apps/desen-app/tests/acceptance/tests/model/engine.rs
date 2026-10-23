use super::{account as app_account, compile::playground_package};
use desen_core::engine::default_environment;
use desen_core::engine::{Engine, Reply};
use desen_frame::*;
fn environment(width: f64, height: f64, density: f64) -> desen_frame::EnvironmentValues {
    let mut env = default_environment();
    env.viewport = Viewport { width, height, safe_area: env.viewport.safe_area };
    env.density = density;
    env
}

fn launch(t: f64, width: f64, height: f64) -> Message {
    Message {
        t,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: environment(width, height, 1.0),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    }
}

fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    match engine.send(Message { t, body: MessageBody::Tick }) {
        Reply::Tick(out) => *out,
        other => panic!("a tick answers with a tick, got {other:?}"),
    }
}

fn press(t: f64, id: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    let mut message = pointer(t, id, kind, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
        p.button = Some(desen_frame::PointerButton::Primary);
        if kind == PointerPhase::Down {
            p.buttons = vec![desen_frame::PointerButton::Primary];
        }
    }
    message
}

fn click(engine: &mut Engine, t: f64, id: u64, x: f32, y: f32) {
    engine.send(press(t, id, PointerPhase::Down, x, y));
    engine.send(press(t + 0.1, id + 1, PointerPhase::Up, x, y));
}

fn pinch(t: f64, id: u64, phase: desen_frame::GesturePhase, scale: f32, at: Point) -> Message {
    let gesture = desen_frame::GestureInput {
        kind: desen_frame::GestureKind::Pinch,
        phase,
        scale,
        angle: 0.0,
        position: at,
    };
    Message { t, body: MessageBody::Input(Input { id, kind: InputKind::Gesture(gesture) }) }
}

fn answer_app_requests(engine: &mut Engine, time: &mut f64, account: &mut app_account::Fixture) {
    for _ in 0..8 {
        *time += 0.1;
        let out = tick(engine, *time);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        if out.requests.is_empty() {
            return;
        }
        for request in out.requests {
            if matches!(
                request,
                Request::Navigation { .. }
                    | Request::Cursor { kind: Cursor::Default | Cursor::Pointer, image: None }
            ) || matches!(
                &request,
                Request::TextInput(session)
                    if session.phase == desen_frame::TextInputPhase::Open && !session.editable
            ) {
                continue;
            }
            let Request::Http(request) = request else { panic!("normal HTTP fixture request: {request:?}") };
            for response in account.responses(&request) {
                *time += 0.1;
                engine.send(Message { t: *time, body: MessageBody::Response(response) });
            }
        }
    }
    panic!("account fixture did not settle");
}

#[test]
fn a_pinch_zooms_the_playground_canvas_about_its_centre() {
    use desen_core::interaction::scroll::ScrollTree;
    use desen_frame::GesturePhase::{Begin, Change, End};
    use desen_frame::{DataPart, DataReply, StoreOperation};

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package");
    let archive = desen_core::base::archive::archive_folder(&dir).unwrap();
    let files = archive.clone().into_entries().into_iter().map(|e| (e.path, e.bytes)).collect();
    let package = playground_package();
    let mut engine = Engine::new();
    let load =
        Load { archive: archive.to_bytes(), hash: None, bindings: Some(app_account::bindings(&package)) };
    let Reply::Load(result) = engine.send(Message { t: 1.0, body: MessageBody::Load(load) }) else {
        panic!("a load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    engine.send(launch(2.0, 1280.0, 800.0));
    let mut time = 3.0;
    let mut account = app_account::Fixture::default();
    answer_app_requests(&mut engine, &mut time, &mut account);
    let import = engine.find("screens/projects.dsn#projects/actions/import").unwrap();
    let rect = engine.bounds(import).unwrap();
    click(
        &mut engine,
        time + 1.0,
        1,
        (rect.x + rect.width / 2.0) as f32,
        (rect.y + rect.height / 2.0) as f32,
    );
    time += 2.0;
    let out = tick(&mut engine, time);
    let request = out
        .requests
        .iter()
        .find_map(|request| match request {
            Request::Store { id, operation: StoreOperation::Open, .. } => Some(*id),
            _ => None,
        })
        .expect("the chosen folder request");
    time += 0.1;
    engine.send(Message {
        t: time,
        body: MessageBody::Data(DataReply {
            request,
            part: DataPart::End { value: app_account::files(files) },
        }),
    });
    answer_app_requests(&mut engine, &mut time, &mut account);
    let page = engine
        .find("screens/playground.dsn#playground/editor/.sidebar/pages-panel/page[\"playground\"]")
        .unwrap();
    let rect = engine.bounds(page).unwrap();
    click(
        &mut engine,
        time + 1.0,
        2,
        (rect.x + rect.width / 2.0) as f32,
        (rect.y + rect.height / 2.0) as f32,
    );
    time += 2.0;
    answer_app_requests(&mut engine, &mut time, &mut account);
    let workspace =
        engine.find("screens/playground.dsn#playground/editor/.stage/workspace").expect("the canvas");
    let canvas =
        |engine: &Engine| desen_core::engine::tree::Tree::new(engine.pipeline()).scroller(workspace).unwrap();
    let before = canvas(&engine);
    let v = before.viewport;
    let centre = Point { x: (v.x + v.width / 2.0) as f32, y: (v.y + v.height / 2.0) as f32 };
    for (id, (phase, scale)) in
        [(Begin, 1.0), (Change, 1.5), (Change, 2.0), (End, 2.0)].into_iter().enumerate()
    {
        engine.send(pinch(time + 1.0 + id as f64, id as u64 + 3, phase, scale, centre));
    }
    let out = tick(&mut engine, time + 10.0);
    let consumed: Vec<bool> = out.inputs.iter().map(|r| r.consumed).collect();
    assert_eq!(consumed, [true; 4]);
    let after = canvas(&engine);
    assert_eq!(after.zoom, before.effective_zoom() * 2.0);
    // The world point under the centre stays where it was (S6).
    let p = (f64::from(centre.x) - v.x, f64::from(centre.y) - v.y);
    let world = |s: &desen_core::interaction::scroll::Scroller| {
        (s.offset.x + p.0 / s.effective_zoom(), s.offset.y + p.1 / s.effective_zoom())
    };
    let (a, b) = (world(&before), world(&after));
    assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9, "{a:?} {b:?}");
    assert_ne!(after.offset, before.offset);
}

#[test]
fn loads_the_playground() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package");
    let archive = desen_core::base::archive::archive_folder(&dir).unwrap();
    let loaded = desen_core::engine::load::load_document(&desen_frame::Load {
        archive: archive.to_bytes(),
        hash: None,
        bindings: None,
    })
    .unwrap();
    assert!(loaded.package.screen("playground").is_some());
    assert_eq!(loaded.package.templates().count(), 19);
}

fn pointer(t: f64, id: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Pointer(PointerInput {
                kind,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: None,
                buttons: Vec::new(),
                position: Point { x, y },
                pressure: 0.0,
                modifiers: Modifiers::default(),
            }),
        }),
    }
}
