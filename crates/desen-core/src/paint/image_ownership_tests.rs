//! Existing Engine API and real allocator counts: history retains FileRefs,
//! while only actual image uses retain decoded buffers.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::{FileRef, Value};
use desen_frame::{
    Frame, Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, Resource,
    TickOutput, Viewport,
};
const ROOT: &str = "screens/app.dsn#app";
fn frame(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}
fn key(engine: &mut Engine, t: f64, name: &str) {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Key(KeyInput {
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
}
fn image_count(frame: &Frame) -> usize {
    frame.resources.add.iter().filter(|resource| matches!(resource, Resource::Image(_))).count()
}
fn run(bytes: &[u8], copies: usize) -> isize {
    let mut state = Vec::new();
    let mut pick = Vec::new();
    let mut clear = Vec::new();
    let mut history = Vec::new();
    let mut children = String::new();
    let names = ["first", "second"];
    for &name in names.iter().take(copies) {
        state.push(format!("${name}: file?"));
        history.push(format!("${name}"));
        clear.push(format!("set ${name} = none"));
        pick.push(format!("let ${name}Picked = self.data.package.files[\"assets/images/{name}.png\"], match ${name}Picked {{ file: set ${name} = ${name}Picked, _: [] }}"));
        children.push_str(&format!("\n  thing {name}\n    geometry.size: 16\n    content.image: ${name}\n    content.image.sampling: pixelated\n"));
    }
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 32\n  geometry.size.height: 16\n  layout.flow: horizontal\n  state.local: {{ {} }}\n  state.history: {{ {} }}\n  state.derived: {{ $canUndo = self.state.history.can-undo }}\n  interaction.keyboard.key(\"F1\"): [{}]\n  interaction.keyboard.key(\"F2\"): [{}]\n  interaction.keyboard.key(\"F3\"): undo $first\n{children}",
        state.join(", "),
        history.join(", "),
        pick.join(", "),
        clear.join(", ")
    );
    let mut entries = vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
    ];
    entries.extend(
        names
            .iter()
            .take(copies)
            .map(|name| Entry { path: format!("assets/images/{name}.png"), bytes: bytes.to_vec() }),
    );
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    drop(load);
    let mut environment = default_environment();
    environment.viewport = Viewport { width: 32.0, height: 16.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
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
    drop(frame(&mut engine, 3.0));
    key(&mut engine, 4.0, "F1");
    let shown = frame(&mut engine, 5.0);
    assert_eq!(
        image_count(shown.frame.as_ref().expect("image assignment paints")),
        1,
        "distinct FileRefs of the same content share one Frame resource"
    );
    let image_id = shown
        .frame
        .as_ref()
        .unwrap()
        .resources
        .add
        .iter()
        .find_map(|resource| match resource {
            Resource::Image(image) => Some(image.id),
            _ => None,
        })
        .unwrap();
    drop(shown);
    let Some(Value::File(retained)) = engine.state(ROOT, "first") else {
        panic!("the real assigned FileRef")
    };
    if copies == 2 {
        let Some(Value::File(second)) = engine.state(ROOT, "second") else { panic!("second real FileRef") };
        assert!(!FileRef::ptr_eq(&retained, &second), "equal source bytes are distinct native FileRefs");
    }
    let before = desen_counting_allocator::held();
    key(&mut engine, 6.0, "F2");
    let cleared = frame(&mut engine, 7.0);
    assert_eq!(engine.state(ROOT, "first"), Some(Value::None));
    assert_eq!(engine.state(ROOT, "canUndo"), Some(Value::Boolean(true)));
    assert!(cleared.frame.as_ref().expect("clearing images paints").resources.remove.contains(&image_id));
    drop(cleared);
    let freed = before - desen_counting_allocator::held();
    // History and this local still hold the native file. Neither is an
    // active consumer of a decoded raster. Undo restores the real identity.
    key(&mut engine, 8.0, "F3");
    let restored = frame(&mut engine, 9.0);
    assert_eq!(image_count(restored.frame.as_ref().unwrap()), 1);
    let Some(Value::File(again)) = engine.state(ROOT, "first") else { panic!("undo restores a file") };
    assert!(FileRef::ptr_eq(&retained, &again));
    freed
}
#[test]
fn image_rasters_leave_with_actual_uses_while_history_keeps_file_identity() {
    let small = run(SMALL, 1);
    let large = run(LARGE, 1);
    assert_eq!(
        large - small,
        ((512 * 512 - 16 * 16) * 4) as isize,
        "only output pixel capacity scales with image area; no tolerance or new component budget"
    );
}
#[test]
fn equal_bytes_in_two_native_file_references_share_one_owned_raster() {
    let small = run(SMALL, 2);
    let large = run(LARGE, 2);
    assert_eq!(
        large - small,
        ((512 * 512 - 16 * 16) * 4) as isize,
        "two actual users release exactly one shared pixel buffer"
    );
}
const SMALL: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 16, 0, 0, 0, 16, 8, 0, 0, 0, 0,
    58, 152, 160, 189, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96, 24, 5, 200, 0, 0, 1, 16, 0, 1, 160,
    147, 17, 165, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const LARGE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 2, 0, 0, 0, 2, 0, 8, 0, 0, 0, 0, 209,
    19, 139, 38, 0, 0, 1, 21, 73, 68, 65, 84, 120, 156, 237, 193, 49, 1, 0, 0, 0, 194, 160, 245, 79, 237,
    105, 9, 160, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 224, 6, 2, 60, 0, 1, 45, 81, 176, 88, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];

#[test]
fn frozen_exit_retains_actual_image_slots_until_its_last_painted_use_ends() {
    fn image_uses(frame: &Frame, id: u64) -> usize {
        fn visit(layer: &desen_frame::Layer, id: u64) -> usize {
            layer
                .parts
                .iter()
                .map(|part| match &part.kind {
                    desen_frame::PartKind::Image(image) => usize::from(image.image == id),
                    desen_frame::PartKind::Layer(layer) => visit(layer, id),
                    _ => 0,
                })
                .sum()
        }
        visit(&frame.root, id)
    }
    let source = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 32\n  geometry.size.height: 16\n  layout.flow: horizontal\n  state.local: { $show = true }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing live\n    geometry.size: 16\n    content.image: live\n\n  thing leaving\n    existence.mounted: $show\n    geometry.size: 16\n    content.image: departing\n    appearance.fill.image: departing\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n";
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.as_bytes().to_vec() },
        Entry { path: "assets/images/live.png".into(), bytes: SMALL.to_vec() },
        Entry { path: "assets/images/departing.png".into(), bytes: LARGE.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    let mut environment = default_environment();
    environment.viewport = Viewport { width: 32.0, height: 16.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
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
    let initial = frame(&mut engine, 3.0);
    let initial_frame = initial.frame.as_ref().expect("authored images paint");
    let departing = initial_frame
        .resources
        .add
        .iter()
        .find_map(|resource| match resource {
            Resource::Image(image) if image.width == 512 => Some(image.id),
            _ => None,
        })
        .expect("actual departing decoded resource");
    let live = initial_frame
        .resources
        .add
        .iter()
        .find_map(|resource| match resource {
            Resource::Image(image) if image.width == 16 => Some(image.id),
            _ => None,
        })
        .expect("actual live sibling decoded resource");
    assert_eq!(
        image_uses(initial_frame, departing),
        2,
        "content and fill use the same actual decoded resource through separate paint slots"
    );
    assert_eq!(image_uses(initial_frame, live), 1);
    key(&mut engine, 10.0, "x");
    let gone = frame(&mut engine, 12.0);
    assert!(engine.find("screens/app.dsn#app/leaving").is_none(), "the source is truly unmounted");
    // Removing the source can leave the first frozen pose visually unchanged.
    // In that case the shell keeps the actual last published frame (engine contract 3.2.14).
    let gone_frame = gone.frame.as_ref().unwrap_or(initial_frame);
    assert_eq!(image_uses(gone_frame, departing), 2, "frozen content and fill remap their real image slots");
    assert!(!gone_frame.resources.remove.contains(&departing), "the frozen paint still owns a real use");
    drop(gone);
    drop(initial);
    let middle = frame(&mut engine, 62.0);
    let middle_frame = middle.frame.as_ref().expect("the actual opacity exit paints");
    assert_eq!(image_uses(middle_frame, departing), 2);
    assert_eq!(image_uses(middle_frame, live), 1);
    assert!(!middle_frame.resources.remove.contains(&departing));
    drop(middle);
    let ended = frame(&mut engine, 112.0);
    let ended_frame = ended.frame.as_ref().expect("removing the last ghost changes paint");
    assert_eq!(image_uses(ended_frame, departing), 0);
    assert_eq!(image_uses(ended_frame, live), 1);
    assert!(
        ended_frame.resources.remove.contains(&departing),
        "the resource is released at its real last use"
    );
    assert!(!ended_frame.resources.remove.contains(&live));
}
