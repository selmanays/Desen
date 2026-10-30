#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Native navigation presentation through the actual public Engine/Frame API.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_frame::{
    KeyInput, KeyPhase, Launch, Layer, Load, Message, MessageBody, Modifiers, Paint, PartKind, Rgba8,
    TickOutput, Viewport,
};

const MANIFEST: &str =
    "desen 1\n\npackage test/layers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
fn start_extra(home: &str, detail: &str, extra: Option<(&str, &str)>) -> (Engine, TickOutput) {
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: home.as_bytes().to_vec() },
        Entry { path: "pages/detail.dsn".into(), bytes: detail.as_bytes().to_vec() },
    ];
    if let Some((path, source)) = extra {
        entries.push(Entry { path: path.into(), bytes: source.as_bytes().to_vec() });
    }
    entries.push(Entry { path: "assets/images/blue.png".into(), bytes: PNG_BLUE.to_vec() });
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

const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);

const GREEN: Rgba8 = Rgba8::new(0, 255, 0, 255);

fn picture(layer: &Layer) -> Option<desen_frame::ImagePart> {
    layer.parts.iter().find_map(|part| match &part.kind {
        PartKind::Image(image) => Some(*image),
        PartKind::Layer(child) => picture(child),
        _ => None,
    })
}
fn last_frame<'a>(out: &'a TickOutput, previous: &'a TickOutput) -> &'a desen_frame::Frame {
    out.frame.as_ref().or(previous.frame.as_ref()).expect("actual last displayed Frame")
}
#[test]
fn replacing_or_popping_a_partial_fade_preserves_the_actual_native_pose_and_last_image_owner() {
    for replace in [true, false] {
        let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  appearance.fill.color: #FF0000\n  state.local: { $uid: text=uid() }\n  interaction.keyboard.key(\"n\"): navigate detail\n";
        let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  content.image: blue\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n  interaction.keyboard.key(\"r\"): navigate finish replace\n";
        let finish = "page finish\n\nthing finish\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #00FF00\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
        let (mut engine, _) = start_extra(home, detail, Some(("pages/finish.dsn", finish)));
        let home_id = engine.find("screens/home.dsn#home").expect("real original home");
        let uid = engine.state("screens/home.dsn#home", "uid").expect("actual mount uid");
        let entered = key(&mut engine, 10.0, 1, "n");
        let before = tick(&mut engine, 60.0);
        let original = before.frame.as_ref().expect("actual half-entered Frame");
        assert_eq!(paint_alpha(&original.root, 1.0, BLUE), Some(0.5));
        let image = picture(&original.root).expect("real decoded native image part");
        assert!(
            [&entered, &before].into_iter().filter_map(|out| out.frame.as_ref()).any(|frame| {
                frame.resources.add.iter().any(|resource| {
                    matches!(resource,desen_frame::Resource::Image(value)
                if value.id==image.image && value.width==1 && value.height==1 && value.pixels==[0,0,255,255])
                })
            }),
            "the retained resource is the actual source PNG pixels"
        );
        let changed = if replace {
            key(&mut engine, 60.0, 2, "r")
        } else {
            engine.send(Message {
                t: 60.0,
                body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
            });
            tick(&mut engine, 60.0)
        };
        assert!(
            engine.find("screens/detail.dsn#detail").is_none(),
            "both operations really unmount the outgoing source"
        );
        let displayed = last_frame(&changed, &before);
        assert_eq!(
            paint_alpha(&displayed.root, 1.0, BLUE),
            Some(0.5),
            "the outgoing native pose starts from its real half-entered opacity"
        );
        assert_eq!(picture(&displayed.root).expect("retained native picture").image, image.image);
        assert!(!displayed.resources.remove.contains(&image.image));
        let middle = tick(&mut engine, 110.0);
        let frame = middle.frame.as_ref().expect("actual transition midpoint");
        assert_eq!(paint_alpha(&frame.root, 1.0, BLUE), Some(if replace { 0.5 } else { 0.25 }));
        assert_eq!(picture(&frame.root).expect("same live frozen image lease").image, image.image);
        assert!(!frame.resources.remove.contains(&image.image));
        if replace {
            assert_eq!(paint_alpha(&frame.root, 1.0, GREEN), Some(0.5));
            assert!(engine.find("screens/finish.dsn#finish").is_some());
        } else {
            assert_eq!(engine.find("screens/home.dsn#home"), Some(home_id));
            assert_eq!(engine.state("screens/home.dsn#home", "uid"), Some(uid));
        }
        let end = tick(&mut engine, 160.0);
        let frame = end.frame.as_ref().expect("actual terminal removal frame");
        assert_eq!(paint_alpha(&frame.root, 1.0, BLUE), None);
        assert!(picture(&frame.root).is_none());
        assert!(
            frame.resources.remove.contains(&image.image),
            "only the terminal last owner releases the actual native resource"
        );
        assert!(!end.schedule.vsync);
    }
}

const PNG_BLUE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31,
    21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96, 96, 248, 255, 31, 0, 3, 2, 1, 255, 230, 119,
    11, 174, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
