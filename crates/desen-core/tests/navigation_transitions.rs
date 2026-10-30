#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Native navigation presentation through the actual public Engine/Frame API.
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
const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);

fn colored_bounds(layer: &Layer, matrix: [f32; 9], color: Rgba8) -> Option<(f32, f32)> {
    let mut joined = [0.0; 9];
    for row in 0..3 {
        for column in 0..3 {
            for k in 0..3 {
                joined[row * 3 + column] += matrix[row * 3 + k] * layer.transform[k * 3 + column];
            }
        }
    }
    layer.parts.iter().find_map(|part| match &part.kind {
        PartKind::Rect(rect) if rect.fill == Some(Paint::Solid(color)) => {
            let (x, y) = (rect.bounds.x, rect.bounds.y);
            let w = joined[6] * x + joined[7] * y + joined[8];
            Some((
                (joined[0] * x + joined[1] * y + joined[2]) / w,
                (joined[3] * x + joined[4] * y + joined[5]) / w,
            ))
        }
        PartKind::Layer(child) => colored_bounds(child, joined, color),
        _ => None,
    })
}
#[test]
fn a_covered_pushed_destination_keeps_live_state_and_paint_but_its_settled_readout() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: $size\n  appearance.fill.color: $color\n  state.local: { $uid: text = uid(), $size = 200, $color: color = #FF0000 }\n  state.derived: { $width = self.geometry.space.bounds(world).width }\n  logic.when(self.responsive.preference.contrast == more): [set $color = #00FF00, set $size = 240]\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  navigation.transition: fade\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
    let (mut engine, _) = start(home, detail);
    let original = engine.find("screens/home.dsn#home").expect("real home");
    let uid = engine.state("screens/home.dsn#home", "uid").expect("mounted uid");
    key(&mut engine, 10.0, 1, "n");
    engine.send(Message {
        t: 40.0,
        body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
            contrast: Some(desen_frame::Contrast::More),
            ..desen_frame::EnvironmentUpdate::default()
        }),
    });
    let midpoint = tick(&mut engine, 60.0);
    assert_eq!(engine.state("screens/home.dsn#home", "size"), Some(Value::Number(240.0)));
    assert_eq!(engine.state("screens/home.dsn#home", "width"), Some(Value::Number(200.0)));
    assert_eq!(engine.find("screens/home.dsn#home"), Some(original));
    assert_eq!(
        alpha(&midpoint, Rgba8::new(0, 255, 0, 255)),
        Some(1.0),
        "the covered PUSH owner paints its live state, not a frozen replica"
    );
    assert_eq!(alpha(&midpoint, BLUE), Some(0.5));
    assert_eq!(engine.bounds(original).expect("retained painted source box").width, 200.0);
    tick(&mut engine, 110.0);
    assert!(engine.find("screens/home.dsn#home").is_none());
    engine.send(Message {
        t: 120.0,
        body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
    });
    tick(&mut engine, 120.0);
    assert_eq!(engine.find("screens/home.dsn#home"), Some(original));
    assert_eq!(engine.state("screens/home.dsn#home", "uid"), Some(uid));
    assert_eq!(engine.bounds(original).expect("uncovered source layout").width, 240.0);
}
#[test]
fn an_end_push_uses_the_actual_authored_width_and_mirrors_with_root_direction() {
    for (direction, expected) in [("ltr", 100.0), ("rtl", -100.0)] {
        let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  interaction.keyboard.key(\"n\"): navigate detail\n";
        let detail = format!(
            "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  layout.direction: {direction}\n  appearance.fill.color: #0000FF\n  navigation.transition: push\n  navigation.transition.push.from: end\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n"
        );
        let instant: String = detail
            .lines()
            .filter(|line| {
                !line.trim_start().starts_with("navigation.transition.duration:")
                    && !line.trim_start().starts_with("navigation.transition.easing:")
            })
            .map(|line| format!("{line}\n"))
            .collect();
        let instant = instant.replacen("navigation.transition: push", "navigation.transition: instant", 1);
        let (mut baseline, _) = start(home, &instant);
        let baseline_out = key(&mut baseline, 10.0, 1, "n");
        let baseline_frame = baseline_out.frame.as_ref().expect("independent instant Frame");
        let (base_x, base_y) = colored_bounds(&baseline_frame.root, desen_frame::IDENTITY, BLUE)
            .expect("independent authored blue source");
        let baseline_root = baseline.find("screens/detail.dsn#detail").expect("instant source root");
        let settled = baseline.bounds(baseline_root).expect("independent normal layout");
        let (mut engine, _) = start(home, &detail);
        key(&mut engine, 10.0, 1, "n");
        let midpoint = tick(&mut engine, 60.0);
        let frame = midpoint.frame.as_ref().expect("native midpoint Frame");
        assert_eq!(
            colored_bounds(&frame.root, desen_frame::IDENTITY, BLUE),
            Some((base_x + expected, base_y))
        );
        let detail = engine.find("screens/detail.dsn#detail").expect("actual incoming screen");
        assert_eq!(
            engine.bounds(detail).expect("settled layout"),
            settled,
            "navigation never rewrites settled source geometry"
        );
    }
}
#[test]
fn a_bottom_push_uses_the_real_authored_height_and_retires_the_pop_snapshot() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 80\n  appearance.fill.color: #0000FF\n  navigation.transition: push\n  navigation.transition.push.from: bottom\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n";
    let (mut engine, _) = start(home, detail);
    key(&mut engine, 10.0, 1, "n");
    let midpoint = tick(&mut engine, 60.0);
    assert_eq!(
        colored_bounds(
            &midpoint.frame.as_ref().expect("native entering frame").root,
            desen_frame::IDENTITY,
            BLUE
        ),
        Some((0.0, 40.0))
    );
    tick(&mut engine, 110.0);
    engine.send(Message {
        t: 120.0,
        body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
    });
    tick(&mut engine, 120.0);
    assert!(
        engine.find("screens/detail.dsn#detail").is_none(),
        "pop unmounts its real source before painting the immutable native owner"
    );
    let midpoint = tick(&mut engine, 170.0);
    assert_eq!(
        colored_bounds(
            &midpoint.frame.as_ref().expect("native departing frame").root,
            desen_frame::IDENTITY,
            BLUE
        ),
        Some((0.0, 40.0))
    );
    let end = tick(&mut engine, 220.0);
    assert_eq!(alpha(&end, BLUE), None);
    assert!(!end.schedule.vsync);
}

#[test]
fn fixed_native_branches_keep_their_authored_identity_through_incoming_and_departing_projection() {
    let home = "page home\n\nthing home\n  structure.screen: true\n  navigation.transition: instant\n  geometry.size: 200\n  interaction.keyboard.key(\"n\"): navigate detail\n";
    let detail = "page detail\n\nthing detail\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #0000FF\n  navigation.transition: push\n  navigation.transition.duration: 100ms\n  navigation.transition.easing: linear\n\n  thing fixed\n    geometry.position: fixed\n    geometry.position.x: 5\n    geometry.position.y: 7\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n";
    let green = Rgba8::new(0, 255, 0, 255);
    let (mut engine, _) = start(home, detail);
    key(&mut engine, 10.0, 1, "n");
    let fixed = engine.find("screens/detail.dsn#detail/fixed").expect("real fixed owner");
    let midpoint = tick(&mut engine, 60.0);
    assert_eq!(
        colored_bounds(
            &midpoint.frame.as_ref().expect("incoming actual frame").root,
            desen_frame::IDENTITY,
            green
        ),
        Some((105.0, 7.0))
    );
    assert_eq!(engine.bounds(fixed).expect("authored fixed box").x, 5.0);
    tick(&mut engine, 110.0);
    engine.send(Message {
        t: 120.0,
        body: MessageBody::Input(desen_frame::Input { id: 2, kind: desen_frame::InputKind::Back }),
    });
    tick(&mut engine, 120.0);
    assert!(engine.find("screens/detail.dsn#detail/fixed").is_none());
    let midpoint = tick(&mut engine, 170.0);
    assert_eq!(
        colored_bounds(
            &midpoint.frame.as_ref().expect("departing actual fixed branch").root,
            desen_frame::IDENTITY,
            green
        ),
        Some((105.0, 7.0))
    );
    let end = tick(&mut engine, 220.0);
    assert_eq!(alpha(&end, green), None);
    assert!(!end.schedule.vsync);
}
