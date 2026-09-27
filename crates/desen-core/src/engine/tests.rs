//! The engine against a small fake scene: messages, frames, the layout
//! phase, readouts, paint, hit-testing and the cursor.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use desen_frame::{
    Cursor, EnvironmentUpdate, Input, InputKind, Launch, Layer, Load, LoadFailure, Message, MessageBody,
    Modifiers, Paint as FramePaint, PartKind, Point, PointerInput, PointerPhase, PointerType, Request, Rgba8,
    Size, TickOutput, Viewport,
};

use super::draw::Editing;
use super::scene::{Geometry, Scene, SceneThing, Space, ThingId};
use super::*;
use crate::paint::Point64;
use crate::value::{Color, Value};

type Rule = Box<dyn Fn(&Geometry<'_>) -> Value>;

struct FakeThing {
    id: ThingId,
    parent: Option<ThingId>,
    leaves: BTreeMap<&'static str, Value>,
    rules: BTreeMap<&'static str, Rule>,
}

/// A scene of fixed things whose leaves are values, or rules over the
/// geometry of the last layout pass.
#[derive(Default)]
struct Fake {
    things: Vec<FakeThing>,
    readouts: BTreeMap<(ThingId, String), Value>,
    layout_changes: usize,
}

impl Fake {
    fn add(&mut self, id: ThingId, parent: Option<ThingId>, leaves: &[(&'static str, Value)]) {
        self.things.push(FakeThing {
            id,
            parent,
            leaves: leaves.iter().cloned().collect(),
            rules: BTreeMap::new(),
        });
    }

    fn rule(&mut self, id: ThingId, path: &'static str, rule: Rule) {
        if let Some(thing) = self.things.iter_mut().find(|t| t.id == id) {
            thing.rules.insert(path, rule);
        }
    }

    fn set(&mut self, id: ThingId, path: &'static str, value: Value) {
        if let Some(thing) = self.things.iter_mut().find(|t| t.id == id) {
            thing.leaves.insert(path, value);
        }
    }

    fn readout(&self, id: ThingId, path: &str) -> Option<Value> {
        self.readouts.get(&(id, path.to_string())).cloned()
    }
}

fn default_of(path: &str) -> Value {
    let default = crate::schema::entry(path).map_or("none", |e| e.default);
    crate::syntax::parse_expr(default).unwrap_or(Value::None)
}

#[derive(Clone)]
struct Shared(Rc<RefCell<Fake>>);

impl Scene for Shared {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        out.clear();
        out.extend(self.0.borrow().things.iter().map(|t| SceneThing {
            id: t.id,
            parent: t.parent,
            each: None,
        }));
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str) -> Value {
        let fake = self.0.borrow();
        let Some(t) = fake.things.iter().find(|t| t.id == thing) else { return default_of(path) };
        if let Some(rule) = t.rules.get(path) {
            return rule(geometry);
        }
        t.leaves.get(path).cloned().unwrap_or_else(|| default_of(path))
    }

    fn set_readout(&mut self, _geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        let mut fake = self.0.borrow_mut();
        let old = fake.readouts.insert((thing, path.to_string()), value.clone());
        old.as_ref() != Some(&value)
    }

    fn layout_changed(&mut self) {
        self.0.borrow_mut().layout_changes += 1;
    }
}

fn sym(name: &str) -> Value {
    Value::Symbol(Rc::from(name))
}

fn text(value: &str) -> Value {
    Value::Text(Rc::from(value))
}

fn n(x: f64) -> Value {
    Value::Number(x)
}

fn hex(rgb: u32) -> Value {
    Value::Color(Color { r: (rgb >> 16) as u8, g: (rgb >> 8) as u8, b: rgb as u8, a: 255 })
}

fn rgba(rgb: u32) -> Rgba8 {
    Rgba8::new((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
}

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

/// A root with a fixed-size panel and a label in a vertical flow:
/// 1 root (400 × 300, white), 2 panel (120 × 40, blue), 3 label "Hello".
fn small_scene() -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.distribution.padding.top", n(10.0)),
            ("layout.distribution.padding.start", n(10.0)),
            ("layout.distribution.gap", n(8.0)),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(120.0)),
            ("geometry.size.height", n(40.0)),
            ("appearance.fill.color", hex(0x0D99FF)),
            ("interaction.cursor", sym("pointer")),
        ],
    );
    fake.add(
        3,
        Some(1),
        &[
            ("content.text.value", text("Hello")),
            ("content.text.size", n(20.0)),
            ("content.text.fill", hex(0x1E1E1E)),
        ],
    );
    Rc::new(RefCell::new(fake))
}

fn started(fake: &Rc<RefCell<Fake>>, width: f64, height: f64) -> (Engine, TickOutput) {
    let mut engine = Engine::with_scene(Box::new(Shared(fake.clone())));
    assert_eq!(engine.send(launch(1.0, width, height)), Reply::None);
    let out = tick(&mut engine, 2.0);
    (engine, out)
}

/// Every part of a layer tree, depth first.
fn parts(layer: &Layer, out: &mut Vec<PartKind>) {
    for part in &layer.parts {
        if let PartKind::Layer(inner) = &part.kind {
            parts(inner, out);
        } else {
            out.push(part.kind.clone());
        }
    }
}

fn frame_parts(out: &TickOutput) -> Vec<PartKind> {
    let mut all = Vec::new();
    if let Some(frame) = &out.frame {
        parts(&frame.root, &mut all);
    }
    all
}

fn rect_fills(all: &[PartKind]) -> Vec<Rgba8> {
    all.iter()
        .filter_map(|p| match p {
            PartKind::Rect(r) => match r.fill {
                Some(FramePaint::Solid(c)) => Some(c),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn bounds(engine: &Engine, thing: ThingId) -> crate::layout::Rect {
    engine.pipeline().geometry().bounds(thing, Space::Viewport).unwrap()
}

#[test]
fn launch_and_tick_paint_the_scene() {
    let fake = small_scene();
    let (engine, out) = started(&fake, 400.0, 300.0);
    let frame = out.frame.as_ref().expect("the first frame");
    assert_eq!(frame.size, Size { width: 400, height: 300 });
    assert_eq!(frame.damage.len(), 1, "the first frame damages the window");
    let all = frame_parts(&out);
    assert_eq!(rect_fills(&all), [rgba(0xFFFFFF), rgba(0x0D99FF)]);
    let glyphs: usize = all
        .iter()
        .map(|p| match p {
            PartKind::Text(t) => t.glyphs.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(glyphs, 5, "one glyph per letter of Hello");
    assert!(!frame.resources.add.is_empty(), "glyph outlines travel with the first use");
    // Layout: padding 10, the panel first, the label 8 px under it.
    let panel = bounds(&engine, 2);
    assert_eq!((panel.x, panel.y, panel.width, panel.height), (10.0, 10.0, 120.0, 40.0));
    let label = bounds(&engine, 3);
    assert_eq!((label.x, label.y), (10.0, 58.0));
    assert!(label.width > 40.0 && label.height > 20.0, "{label:?}");
    // The label's text metrics went back to the scene.
    let metrics = fake.borrow().readout(3, "content.text.metrics").expect("metrics");
    let Value::Record(record) = metrics else { panic!("a record") };
    assert_eq!(record.get("lines"), Some(&Value::Number(1.0)));
    assert!(fake.borrow().layout_changes >= 1);
}

#[test]
fn a_quiet_tick_produces_no_frame() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    let out = tick(&mut engine, 20.0);
    assert!(out.frame.is_none());
    assert!(out.requests.is_empty() && out.diagnostics.is_empty());
}

#[test]
fn a_changed_leaf_repaints_only_its_damage() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    fake.borrow_mut().set(2, "appearance.fill.color", hex(0xF24822));
    // A message makes the frame look at the scene again.
    engine.send(pointer(10.0, 1, PointerPhase::Move, 390.0, 290.0));
    let out = tick(&mut engine, 11.0);
    let frame = out.frame.as_ref().expect("a changed frame");
    assert_eq!(rect_fills(&frame_parts(&out)), [rgba(0xFFFFFF), rgba(0xF24822)]);
    assert_eq!(frame.damage, [desen_frame::Rect::new(10.0, 10.0, 120.0, 40.0)]);
}

#[test]
fn environment_changes_resize_the_frame() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    let update = EnvironmentUpdate {
        viewport: Some(Viewport { width: 200.0, height: 100.0, ..engine.environment().viewport }),
        density: Some(2.0),
        ..EnvironmentUpdate::default()
    };
    engine.send(Message { t: 5.0, body: MessageBody::Environment(update) });
    let out = tick(&mut engine, 6.0);
    let frame = out.frame.expect("a resized frame");
    assert_eq!(frame.size, Size { width: 400, height: 200 });
    assert_eq!(frame.damage, [desen_frame::Rect::new(0.0, 0.0, 400.0, 200.0)]);
    assert_eq!(bounds(&engine, 1).width, 200.0);
}

#[test]
fn messages_before_launch_are_dropped() {
    let fake = small_scene();
    let mut engine = Engine::with_scene(Box::new(Shared(fake)));
    engine.send(pointer(1.0, 41, PointerPhase::Move, 5.0, 5.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.frame.is_none());
    assert_eq!(out.inputs, [InputResult { id: 41, consumed: false }]);
    // Without a load, a plain engine does not launch.
    let mut empty = Engine::new();
    empty.send(launch(1.0, 100.0, 100.0));
    assert!(tick(&mut empty, 2.0).frame.is_none());
}

#[test]
fn loads_answer_with_a_load_result() {
    let mut engine = Engine::new();
    let bad = Load { archive: b"not an archive".to_vec(), hash: None, bindings: None };
    let Reply::Load(result) = engine.send(Message { t: 1.0, body: MessageBody::Load(bad) }) else {
        panic!("a load result")
    };
    assert!(!result.ok);
    assert_eq!(result.reason, Some(LoadFailure::Archive));
    assert_eq!(result.diagnostics.first().map(|d| d.code.as_str()), Some("R7401"));
    // A failed load leaves the engine open to another one.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let archive = crate::base::archive::archive_folder(&dir).unwrap().to_bytes();
    let good = Load { archive, hash: None, bindings: None };
    let Reply::Load(result) = engine.send(Message { t: 2.0, body: MessageBody::Load(good.clone()) }) else {
        panic!("a load result")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    assert!(engine.document().is_some());
    // A successful load is final.
    assert_eq!(engine.send(Message { t: 3.0, body: MessageBody::Load(good) }), Reply::None);
}

#[test]
fn the_cursor_follows_the_pointer() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    engine.send(pointer(3.0, 1, PointerPhase::Move, 20.0, 20.0));
    let out = tick(&mut engine, 4.0);
    assert_eq!(out.requests, [Request::Cursor { kind: Cursor::Pointer, image: None }]);
    assert_eq!(out.inputs, [InputResult { id: 1, consumed: false }]);
    // Moving within the panel asks nothing new; leaving it goes back.
    engine.send(pointer(5.0, 2, PointerPhase::Move, 30.0, 30.0));
    assert!(tick(&mut engine, 6.0).requests.is_empty());
    engine.send(pointer(7.0, 3, PointerPhase::Move, 300.0, 250.0));
    assert_eq!(tick(&mut engine, 8.0).requests, [Request::Cursor { kind: Cursor::Default, image: None }]);
}

#[test]
fn layout_feedback_settles_within_the_passes() {
    let fake = small_scene();
    // A mark sits right of the label: its x reads the label's bounds.
    fake.borrow_mut().add(
        4,
        Some(1),
        &[
            ("geometry.position", sym("absolute")),
            ("geometry.size.width", n(4.0)),
            ("geometry.size.height", n(4.0)),
        ],
    );
    fake.borrow_mut().rule(
        4,
        "geometry.position.x",
        Box::new(|g| g.bounds(3, Space::Viewport).map_or(n(0.0), |b| n(b.x + b.width))),
    );
    let (engine, out) = started(&fake, 400.0, 300.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let label = bounds(&engine, 3);
    assert_eq!(bounds(&engine, 4).x, label.x + label.width);
}

#[test]
fn feedback_that_never_settles_waits_for_the_next_frame() {
    let fake = small_scene();
    fake.borrow_mut().add(
        4,
        Some(1),
        &[
            ("geometry.position", sym("absolute")),
            ("geometry.size.width", n(4.0)),
            ("geometry.size.height", n(4.0)),
            ("appearance.fill.color", hex(0x000000)),
        ],
    );
    // Every pass moves the thing further: it reads its own position.
    fake.borrow_mut().rule(
        4,
        "geometry.position.x",
        Box::new(|g| g.bounds(4, Space::Viewport).map_or(n(0.0), |b| n(b.x + 10.0))),
    );
    let (mut engine, out) = started(&fake, 400.0, 300.0);
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["R7205"]);
    assert!(out.schedule.vsync);
    let x = bounds(&engine, 4).x;
    let next = tick(&mut engine, 3.0);
    assert!(bounds(&engine, 4).x > x, "the next frame carries on");
    assert!(next.frame.is_some());
}

#[test]
fn unmounted_things_leave_the_tree_and_the_frame() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    let label_node = engine.pipeline().node_of(3);
    fake.borrow_mut().things.retain(|t| t.id != 2);
    engine.send(pointer(3.0, 1, PointerPhase::Move, 390.0, 290.0));
    let out = tick(&mut engine, 4.0);
    assert_eq!(rect_fills(&frame_parts(&out)), [rgba(0xFFFFFF)]);
    assert_eq!(engine.pipeline().node_of(2), None);
    assert_eq!(engine.pipeline().node_of(3), label_node, "a thing keeps its node");
    assert_eq!(bounds(&engine, 3).y, 10.0, "the label moves up");
    assert_eq!(engine.pipeline().things().collect::<Vec<_>>(), [1, 3]);
}

#[test]
fn hidden_things_are_not_painted_or_hit() {
    let fake = small_scene();
    fake.borrow_mut().set(2, "existence.visible", Value::Boolean(false));
    let (mut engine, out) = started(&fake, 400.0, 300.0);
    assert_eq!(rect_fills(&frame_parts(&out)), [rgba(0xFFFFFF)]);
    engine.send(pointer(3.0, 1, PointerPhase::Move, 20.0, 20.0));
    assert_eq!(tick(&mut engine, 4.0).requests, [Request::Cursor { kind: Cursor::Default, image: None }]);
}

#[test]
fn a_focused_input_shows_its_editing_state() {
    let fake = small_scene();
    fake.borrow_mut().add(
        5,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("input.type", sym("line")),
            ("input.value", text("abc")),
            ("content.text.font", sym("mono")),
            ("content.text.size", n(12.0)),
        ],
    );
    let mut engine = Engine::with_scene(Box::new(Shared(fake.clone())));
    engine.editing = Some(Editing {
        thing: 5,
        display: "abcd".into(),
        selection: (1, 3),
        caret: 3,
        caret_lit: true,
        preedit: Some((3, 4)),
        scroll: Point64::default(),
    });
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    let all = frame_parts(&out);
    let texts: Vec<usize> = all
        .iter()
        .filter_map(|p| match p {
            PartKind::Text(t) => Some(t.glyphs.len()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, [5, 4], "Hello, then the display text with its preedit");
    let fills = rect_fills(&all);
    assert!(fills.contains(&Rgba8::new(13, 153, 255, 64)), "the selection: {fills:?}");
    assert!(fills.contains(&rgba(0x000000)), "the caret in the text fill: {fills:?}");
    assert!(all.iter().any(|p| matches!(p, PartKind::Path(_))), "the preedit underline");
}

#[test]
fn diagnostics_are_capped_per_frame() {
    let mut engine = Engine::new();
    for _ in 0..150 {
        engine.diagnostics.push(Diagnostic::new("R7004", "A test failure."));
    }
    let all = engine.take_diagnostics();
    assert_eq!(all.len(), DIAGNOSTICS_PER_FRAME);
    assert_eq!(all.last().map(|d| d.code.as_str()), Some("R7211"));
    assert_eq!(all[0].code, "R7004");
}

#[test]
fn z_orders_siblings_and_fixed_things_paint_last() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    let square = |x: f64, rgb: u32| {
        vec![
            ("geometry.position", sym("absolute")),
            ("geometry.position.x", n(x)),
            ("geometry.size.width", n(50.0)),
            ("geometry.size.height", n(50.0)),
            ("appearance.fill.color", hex(rgb)),
        ]
    };
    // A clipping box whose fixed child escapes it.
    fake.add(
        2,
        Some(1),
        &[("appearance.clipping", Value::Boolean(true)), ("interaction.cursor", sym("move"))],
    );
    let mut fixed = square(0.0, 0x00FF00);
    fixed[0] = ("geometry.position", sym("fixed"));
    fixed.push(("interaction.cursor", sym("crosshair")));
    fake.add(3, Some(2), &fixed);
    let mut high = square(10.0, 0xFF0000);
    high.push(("geometry.position.z", n(1.0)));
    high.push(("interaction.cursor", sym("pointer")));
    fake.add(4, Some(1), &high);
    fake.add(5, Some(1), &square(20.0, 0x0000FF));
    let fake = Rc::new(RefCell::new(fake));
    let (mut engine, out) = started(&fake, 200.0, 100.0);
    assert_eq!(
        rect_fills(&frame_parts(&out)),
        [rgba(0x0000FF), rgba(0xFF0000), rgba(0x00FF00)],
        "z 0 under z 1, the fixed thing on top of everything"
    );
    engine.send(pointer(3.0, 1, PointerPhase::Move, 30.0, 10.0));
    assert_eq!(tick(&mut engine, 4.0).requests, [Request::Cursor { kind: Cursor::Crosshair, image: None }]);
    engine.send(pointer(5.0, 2, PointerPhase::Move, 55.0, 10.0));
    assert_eq!(tick(&mut engine, 6.0).requests, [Request::Cursor { kind: Cursor::Pointer, image: None }]);
}

#[test]
fn overflow_and_container_readouts() {
    let fake = small_scene();
    fake.borrow_mut().add(
        4,
        Some(1),
        &[("geometry.size.width", n(500.0)), ("geometry.size.height", n(10.0))],
    );
    let (_engine, _) = started(&fake, 400.0, 300.0);
    let fake = fake.borrow();
    let overflow = fake.readout(1, "appearance.overflow").expect("the root overflows");
    let Value::Record(overflow) = overflow else { panic!("a record") };
    assert_eq!(
        (overflow.get("x"), overflow.get("y")),
        (Some(&Value::Boolean(true)), Some(&Value::Boolean(false)))
    );
    assert_eq!(fake.readout(2, "appearance.overflow"), None, "the panel keeps its default");
    // The root's content box: 400 minus 10 start padding, 300 minus 10 top padding.
    assert_eq!(fake.readout(3, "responsive.container.width"), Some(n(390.0)));
    assert_eq!(fake.readout(3, "responsive.container.height"), Some(n(290.0)));
    assert_eq!(
        fake.readout(1, "responsive.container.width"),
        Some(n(400.0)),
        "a root's container is the viewport"
    );
}
