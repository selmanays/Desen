//! The engine against a small fake scene: messages, frames, the layout
//! phase, readouts, paint, hit-testing and the cursor.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use desen_frame::{
    Cursor, EnvironmentUpdate, Input, InputKind, Launch, Layer, Load, LoadFailure, Message, MessageBody,
    Modifiers, Paint as FramePaint, PartKind, Point, PointerInput, PointerPhase, PointerType, Request, Rgba8,
    Size, TickOutput, Viewport,
};

use super::scene::{Geometry, Scene, SceneThing, Space, ThingId};
use super::*;
use desen_frame::{TextEvent, TextInputPhase, TextRange};

use crate::runtime::BindSource;
use crate::schema::Leaf;
use crate::value::{Color, Value};

use crate::compile::tests::app_account;
mod clocks;
mod depth;
mod editing;
mod fixed_consumer;
mod focus;
mod geometry;
mod history;
mod layout_completion;
mod listing;
mod metrics;
mod movable;
mod movable_camera;
mod navigation;
mod package;
mod presentation;
mod requests;
mod resizable;
mod rich_text;
mod secure_text;
mod semantics;
mod touch;
mod touch_selection;
mod touched_reads;

type Rule = Box<dyn Fn(&Geometry<'_>) -> Value>;

struct FakeThing {
    id: ThingId,
    parent: Option<ThingId>,
    /// The `structure.each` it is a copy of.
    each: Option<u32>,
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
    /// Bind leaves set by an expression that is not an lvalue; the others
    /// are uncontrolled.
    one_way: Vec<(ThingId, &'static str)>,
}

impl Fake {
    fn add(&mut self, id: ThingId, parent: Option<ThingId>, leaves: &[(&'static str, Value)]) {
        self.things.push(FakeThing {
            id,
            parent,
            each: None,
            leaves: leaves.iter().cloned().collect(),
            rules: BTreeMap::new(),
        });
    }

    /// Adds a thing listed right before `before`: an earlier sibling.
    fn insert_before(
        &mut self,
        before: ThingId,
        id: ThingId,
        parent: Option<ThingId>,
        leaves: &[(&'static str, Value)],
    ) {
        let index = self.things.iter().position(|t| t.id == before).unwrap_or(self.things.len());
        self.add(id, parent, leaves);
        if let Some(thing) = self.things.pop() {
            self.things.insert(index, thing);
        }
    }

    fn remove(&mut self, id: ThingId) {
        self.things.retain(|t| t.id != id);
    }

    fn each(&mut self, id: ThingId, group: u32) {
        if let Some(thing) = self.things.iter_mut().find(|t| t.id == id) {
            thing.each = Some(group);
        }
    }

    fn leaf(&self, id: ThingId, path: &str) -> Option<Value> {
        self.things.iter().find(|t| t.id == id).and_then(|t| t.leaves.get(path).cloned())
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
            each: t.each,
        }));
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        let path = leaf.path();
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

    fn layout_changed(&mut self, _geometry: &Geometry<'_>) -> bool {
        self.0.borrow_mut().layout_changes += 1;
        false
    }

    fn bind_source(&mut self, _geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> BindSource {
        if self.0.borrow().one_way.iter().any(|&(t, l)| t == thing && l == leaf.path()) {
            BindSource::OneWay
        } else {
            BindSource::Uncontrolled
        }
    }
}

type Handler = Box<dyn FnMut(&mut Fake, &program::Payload) -> bool>;
type Handlers = Rc<RefCell<Vec<(ThingId, &'static str, Handler)>>>;
type EventQueue = Rc<RefCell<VecDeque<(ThingId, program::Event, program::Payload)>>>;
type Watcher = Box<dyn FnMut(&mut Fake, &Value)>;
type Watchers = Rc<RefCell<Vec<(ThingId, &'static str, Watcher)>>>;

/// The fake scene with behavior: bind writes land in the leaves (two-way),
/// dispatches are recorded, and handlers registered per thing and event
/// run along the bubble path; a handler returns whether it ran `prevent`.
/// Queued events are dispatched first in first out. Watchers registered
/// per thing and bind leaf run on each write that lands in that leaf, in
/// the writing task, as a design's `logic.when` on the lvalue would.
#[derive(Clone)]
struct Live {
    scene: Shared,
    log: Rc<RefCell<Vec<(ThingId, String)>>>,
    handlers: Handlers,
    queue: EventQueue,
    watchers: Watchers,
}

impl Live {
    fn new(fake: &Rc<RefCell<Fake>>) -> Self {
        Live {
            scene: Shared(fake.clone()),
            log: Rc::default(),
            handlers: Rc::default(),
            queue: Rc::default(),
            watchers: Rc::default(),
        }
    }

    fn on(&self, thing: ThingId, event: &'static str, handler: Handler) {
        self.handlers.borrow_mut().push((thing, event, handler));
    }

    fn watch(&self, thing: ThingId, leaf: &'static str, watcher: Watcher) {
        self.watchers.borrow_mut().push((thing, leaf, watcher));
    }

    /// The dispatched events as `(target, path)`, then cleared.
    fn take(&self) -> Vec<(ThingId, String)> {
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

impl Scene for Live {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.scene.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.scene.leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.scene.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.scene.layout_changed(geometry)
    }

    fn bind_source(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> BindSource {
        self.scene.bind_source(geometry, thing, leaf)
    }
}

impl Program for Live {
    fn launch(&mut self, _: &Geometry<'_>, _: &Launch, _: f64) -> program::Effects {
        program::Effects::default()
    }

    /// `lifecycle.suspend` runs at each thing that has it, in tree order,
    /// when the message carries suspension (07 §12 item 2).
    fn environment(&mut self, _: &Geometry<'_>, update: &EnvironmentUpdate) {
        if update.suspended.is_none() {
            return;
        }
        let fake = self.scene.0.clone();
        let things: Vec<ThingId> = fake.borrow().things.iter().map(|t| t.id).collect();
        for thing in things {
            for (on, name, handler) in self.handlers.borrow_mut().iter_mut() {
                if *on == thing && *name == "lifecycle.suspend" {
                    handler(&mut fake.borrow_mut(), &program::Payload::none());
                }
            }
        }
    }

    fn begin_task(&mut self, _: &Geometry<'_>, _: program::TaskKind, _: f64) {}

    fn dispatch(
        &mut self,
        _: &Geometry<'_>,
        target: ThingId,
        event: &program::Event,
        payload: &program::Payload,
    ) -> program::Outcome {
        self.log.borrow_mut().push((target, event.path.to_string()));
        let fake = self.scene.0.clone();
        let mut path = vec![target];
        while let Some(parent) =
            path.last().and_then(|&t| fake.borrow().things.iter().find(|x| x.id == t).and_then(|x| x.parent))
        {
            path.push(parent);
        }
        let mut outcome = program::Outcome::default();
        for thing in path {
            for (on, name, handler) in self.handlers.borrow_mut().iter_mut() {
                if *on == thing && *name == event.path {
                    outcome.consumed = true;
                    outcome.prevented |= handler(&mut fake.borrow_mut(), payload);
                }
            }
        }
        outcome
    }

    fn enqueue(
        &mut self,
        _: &Geometry<'_>,
        target: ThingId,
        event: &program::Event,
        payload: &program::Payload,
        _: bool,
    ) {
        self.queue.borrow_mut().push_back((target, event.clone(), payload.clone()));
    }

    fn drain_emits(&mut self, geometry: &Geometry<'_>) -> Option<program::QueuedEvent> {
        let (target, event, payload) = self.queue.borrow_mut().pop_front()?;
        let outcome = self.dispatch(geometry, target, &event, &payload);
        Some(program::QueuedEvent { target, event, payload, outcome })
    }

    fn end_task(&mut self, _: &Geometry<'_>) -> program::Effects {
        program::Effects::default()
    }

    fn set_modality(&mut self, _: &Geometry<'_>, _: desen_frame::Modality, _: f64) -> program::Effects {
        program::Effects::default()
    }

    fn write_bind(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf, value: Value) -> bool {
        if self.scene.bind_source(geometry, thing, leaf) == BindSource::OneWay {
            return false;
        }
        self.scene.0.borrow_mut().set(thing, leaf.path(), value.clone());
        for (on, path, watcher) in self.watchers.borrow_mut().iter_mut() {
            if *on == thing && *path == leaf.path() {
                watcher(&mut self.scene.0.borrow_mut(), &value);
            }
        }
        true
    }

    fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        Vec::new()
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
    let mut engine = Engine::with_scene(Shared(fake.clone()));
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
    let mut engine = Engine::with_scene(Shared(fake));
    engine.send(pointer(1.0, 41, PointerPhase::Move, 5.0, 5.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.frame.is_none());
    assert_eq!(out.inputs, [InputResult { id: 41, consumed: false, text_input: false }]);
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/project/desen.package");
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

/// Loads a package of `files` into a new engine.
fn load_files(files: &[(&str, &str)]) -> desen_frame::LoadResult {
    use crate::base::archive::{Archive, Entry};
    let entries =
        files.iter().map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() });
    let archive = Archive::from_entries(entries.collect()).unwrap().to_bytes();
    let load = Load { archive, hash: None, bindings: None };
    match Engine::new().send(Message { t: 1.0, body: MessageBody::Load(load) }) {
        Reply::Load(result) => result,
        other => panic!("not a load result: {other:?}"),
    }
}

const MANIFEST: &str =
    "desen 1\n\npackage acme/app\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

#[test]
fn a_failed_load_reports_r7401_once_then_its_causes() {
    let parse = load_files(&[("package.dsn", MANIFEST), ("screens/home.dsn", "thing home\n  a: (((\n")]);
    let check = load_files(&[("package.dsn", MANIFEST), ("screens/home.dsn", "thing home\n  a: 1\n")]);
    for (result, source) in [(parse, "screens/home.dsn:2:"), (check, "pages/home.dsn:4:")] {
        assert_eq!(result.reason, Some(LoadFailure::Check));
        let codes: Vec<&str> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(codes.first(), Some(&"R7401"), "{codes:?}");
        assert_eq!(codes.iter().filter(|c| **c == "R7401").count(), 1, "{codes:?}");
        // The cause is located in its file.
        assert!(result.diagnostics.iter().any(|d| d.message.starts_with(source)), "{result:?}");
    }
}

#[test]
fn a_package_that_uses_what_this_build_lacks_does_not_load() {
    let home = "thing home\n  content.text.value: upper($a)\n  interaction.pointer.click: navigate home\n  \
                state.local: { $a = \"a\" }\n";
    let result = load_files(&[("package.dsn", MANIFEST), ("screens/home.dsn", home)]);
    assert!(!result.ok);
    assert_eq!(result.reason, Some(LoadFailure::Engine));
    // Check warnings (D5006 here) come along. The load reports its one
    // unlocated R7401, and an R7403 at each use (09 §7.3 item 5).
    let found: Vec<(&str, &str)> = result
        .diagnostics
        .iter()
        .filter(|d| d.code.starts_with('R'))
        .map(|d| (d.code.as_str(), d.message.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("R7401", "The package failed to load: it uses constructs this engine build does not implement."),
            ("R7403", "pages/home.dsn:4:23: The function `upper` is not implemented by this engine build."),
            (
                "R7403",
                "pages/home.dsn:5:30: Navigation with a transition other than literal `instant` is not implemented by this engine build."
            ),
        ]
    );
}

#[test]
fn the_cursor_follows_the_pointer() {
    let fake = small_scene();
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    engine.send(pointer(3.0, 1, PointerPhase::Move, 20.0, 20.0));
    let out = tick(&mut engine, 4.0);
    assert_eq!(out.requests, [Request::Cursor { kind: Cursor::Pointer, image: None }]);
    assert_eq!(out.inputs, [InputResult { id: 1, consumed: false, text_input: false }]);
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

/// A thing placed by its own size reads the same size wherever it is
/// placed, so the placement settles: its bottom sits at 139.162, and
/// its height, 29.14, is not rounded differently at each y it moves to
/// (G13: the settled border box in the space).
#[test]
fn a_thing_placed_by_its_own_height_settles() {
    let fake = small_scene();
    fake.borrow_mut().add(
        4,
        Some(1),
        &[
            ("geometry.position", sym("absolute")),
            ("geometry.size.width", n(4.0)),
            ("geometry.size.height", n(29.14)),
        ],
    );
    fake.borrow_mut().rule(
        4,
        "geometry.position.y",
        Box::new(|g| g.bounds(4, Space::Viewport).map_or(n(0.0), |b| n(139.162 - b.height))),
    );
    let (mut engine, out) = started(&fake, 400.0, 300.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(!out.schedule.vsync, "nothing is carried over");
    let b = bounds(&engine, 4);
    assert_eq!((b.y, b.height), (139.162 - 29.14, 29.14));
    let next = tick(&mut engine, 3.0);
    assert!(next.frame.is_none() && next.diagnostics.is_empty(), "{:?}", next.diagnostics);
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
    let live = Live::new(&fake);
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    let first = tick(&mut engine, 2.0);
    assert!(first.requests.is_empty(), "nothing is focused: {:?}", first.requests);
    // A click at the input's end focuses it and puts the caret there.
    let b = bounds(&engine, 5);
    let (x, y) = ((b.x + b.width - 4.0) as f32, (b.y + b.height / 2.0) as f32);
    engine.send(press(3.0, 1, PointerPhase::Down, x, y));
    engine.send(press(3.5, 2, PointerPhase::Up, x, y));
    let focused = tick(&mut engine, 4.0);
    assert_eq!(engine.focused(), Some(5));
    assert_eq!(
        focused.inputs,
        [
            InputResult { id: 1, consumed: true, text_input: true },
            InputResult { id: 2, consumed: false, text_input: false }
        ]
    );
    let open = focused.requests.iter().find_map(|r| match r {
        Request::TextInput(session) => Some(session.clone()),
        _ => None,
    });
    let open = open.expect("a text-input session opens");
    assert_eq!((open.phase, open.value.as_str()), (TextInputPhase::Open, "abc"));
    assert_eq!(open.selection, TextRange { start: 3, end: 3 });
    assert!(
        rect_fills(&frame_parts(&focused)).contains(&rgba(0x000000)),
        "the collapsed caret uses the text fill"
    );
    // Typing, then shift+ArrowLeft twice selects the last two graphemes.
    engine.send(text_event(5.0, 3, TextEvent::Insert { text: "d".into() }));
    engine.send(key(5.1, 4, "ArrowLeft", true));
    engine.send(key(5.2, 5, "ArrowLeft", true));
    let edited = tick(&mut engine, 5.3);
    let update = edited.requests.iter().find_map(|r| match r {
        Request::TextInput(session) => Some(session.clone()),
        _ => None,
    });
    let update = update.expect("the session follows the edits");
    assert_eq!((update.phase, update.value.as_str()), (TextInputPhase::Update, "abcd"));
    assert_eq!(update.selection, TextRange { start: 2, end: 4 });
    let all = frame_parts(&edited);
    let texts: Vec<usize> = all
        .iter()
        .filter_map(|p| match p {
            PartKind::Text(t) => Some(t.glyphs.len()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, [5, 4], "Hello, then the edited value");
    let fills = rect_fills(&all);
    assert!(fills.contains(&Rgba8::new(13, 153, 255, 64)), "the selection: {fills:?}");
    assert!(!fills.contains(&rgba(0x000000)), "a selected range paints no caret: {fills:?}");
    // A composition replaces the selection and shows underlined.
    engine.send(text_event(6.0, 6, TextEvent::Compose { text: "xy".into(), cursor: 2 }));
    let composing = tick(&mut engine, 6.1);
    let all = frame_parts(&composing);
    assert!(all.iter().any(|p| matches!(p, PartKind::Path(_))), "the preedit underline");
    assert!(rect_fills(&all).contains(&rgba(0x000000)), "the preedit keeps its caret");
    // Enter ends the composition only (06 §6.8); a second Enter commits.
    engine.send(key(7.0, 7, "Enter", false));
    let confirmed = tick(&mut engine, 7.1);
    assert_eq!(confirmed.inputs, [InputResult { id: 7, consumed: true, text_input: false }]);
    assert!(!frame_parts(&confirmed).iter().any(|p| matches!(p, PartKind::Path(_))));
    // The caret blinks: the schedule asks for its next toggle.
    assert!(confirmed.schedule.due.is_some_and(|due| due > 7.1));
    assert_eq!(fake.borrow().things[3].leaves.get("input.value"), Some(&text("abxy")), "two-way writes");
    live.take();
    engine.send(key(8.0, 8, "Enter", false));
    let committed = tick(&mut engine, 8.1);
    assert_eq!(committed.inputs, [InputResult { id: 8, consumed: true, text_input: false }]);
    let log = live.take();
    assert!(log.contains(&(5, "input.commit".to_string())), "{log:?}");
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

fn key(t: f64, id: u64, name: &str, shift: bool) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Key(desen_frame::KeyInput {
                kind: desen_frame::KeyPhase::Down,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers { shift, ..Modifiers::default() },
                clipboard: None,
            }),
        }),
    }
}

fn text_event(t: f64, id: u64, event: TextEvent) -> Message {
    Message { t, body: MessageBody::Input(Input { id, kind: InputKind::Text(event) }) }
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

/// The small scene with a line input (5) under the label.
fn input_scene() -> (Rc<RefCell<Fake>>, Live) {
    let fake = small_scene();
    fake.borrow_mut().add(
        5,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("input.type", sym("line")),
            ("input.value", text("abc")),
            ("content.text.size", n(12.0)),
        ],
    );
    let live = Live::new(&fake);
    (fake, live)
}

fn click(engine: &mut Engine, t: f64, id: u64, x: f32, y: f32) {
    engine.send(press(t, id, PointerPhase::Down, x, y));
    engine.send(press(t + 0.1, id + 1, PointerPhase::Up, x, y));
}

#[test]
fn a_press_elsewhere_commits_the_input_before_its_own_dispatch() {
    let (fake, live) = input_scene();
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let input = bounds(&engine, 5);
    click(&mut engine, 3.0, 1, (input.x + 5.0) as f32, (input.y + 5.0) as f32);
    tick(&mut engine, 4.0);
    assert_eq!(engine.focused(), Some(5));
    engine.send(text_event(5.0, 3, TextEvent::Insert { text: "x".into() }));
    tick(&mut engine, 5.5);
    live.take();
    // The panel has a press handler; pressing it takes focus away.
    let committed_first = Rc::new(RefCell::new(None));
    let seen = committed_first.clone();
    let log = live.log.clone();
    live.on(
        2,
        "interaction.pointer.press",
        Box::new(move |_, _| {
            *seen.borrow_mut() = Some(log.borrow().iter().any(|(t, e)| *t == 5 && e == "input.commit"));
            false
        }),
    );
    click(&mut engine, 6.0, 4, 20.0, 20.0);
    let out = tick(&mut engine, 7.0);
    assert_eq!(*committed_first.borrow(), Some(true), "the commit came before the press's handlers");
    let events: Vec<String> = live
        .take()
        .into_iter()
        .filter(|(_, e)| e != "interaction.pointer.hover")
        .map(|(t, e)| format!("{t} {e}"))
        .collect();
    assert_eq!(
        events,
        [
            "5 input.commit",
            "2 interaction.pointer.press",
            "2 interaction.pointer.release",
            "2 interaction.pointer.click"
        ]
    );
    assert_eq!(engine.focused(), None, "the panel is not focusable");
    let closed =
        out.requests.iter().any(|r| matches!(r, Request::TextInput(s) if s.phase == TextInputPhase::Close));
    assert!(closed, "the session closes: {:?}", out.requests);
    assert_eq!(fake.borrow().readout(2, "interaction.pointer.hovered"), Some(Value::Boolean(true)));
}

/// I6: a value written from outside while the input has no focus clears
/// the input's own undo, even when a later write brings back the value the
/// input had when it lost focus.
#[test]
fn an_outside_write_clears_the_undo_of_an_input_without_focus() {
    let (fake, live) = input_scene();
    // Each click on the panel writes the input's value: away, then back.
    let writes = Rc::new(RefCell::new(VecDeque::from([text("xyz"), text("abcd")])));
    let next = writes.clone();
    live.on(
        2,
        "interaction.pointer.click",
        Box::new(move |fake, _| {
            if let Some(value) = next.borrow_mut().pop_front() {
                fake.set(5, "input.value", value);
            }
            false
        }),
    );
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let input = bounds(&engine, 5);
    let (x, y) = ((input.x + input.width - 4.0) as f32, (input.y + input.height / 2.0) as f32);
    click(&mut engine, 3.0, 1, x, y);
    engine.send(text_event(3.5, 3, TextEvent::Insert { text: "d".into() }));
    tick(&mut engine, 4.0);
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcd")));
    click(&mut engine, 5.0, 4, 20.0, 20.0);
    tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), None);
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("xyz")), "written from outside");
    click(&mut engine, 6.0, 6, 20.0, 20.0);
    tick(&mut engine, 6.5);
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcd")), "and back");
    assert!(writes.borrow().is_empty());
    // Focus returns to a value equal to the one the input left, but its
    // typing is not history any more: undo keeps the value.
    click(&mut engine, 7.0, 8, x, y);
    tick(&mut engine, 7.5);
    assert_eq!(engine.focused(), Some(5));
    let mut undo = key(8.0, 10, "z", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut undo.body {
        k.modifiers.ctrl = true;
    }
    engine.send(undo);
    tick(&mut engine, 8.5);
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcd")));
}

#[test]
fn tab_moves_focus_and_enter_activates() {
    let (fake, live) = input_scene();
    fake.borrow_mut().set(2, "interaction.focus.focusable", Value::Boolean(true));
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(2), "the focusable panel is the first stop");
    assert_eq!(fake.borrow().readout(2, "interaction.focus.focus-visible"), Some(Value::Boolean(true)));
    live.take();
    engine.send(key(4.0, 2, "Enter", false));
    tick(&mut engine, 4.5);
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert_eq!(events, ["2 interaction.keyboard.key", "2 interaction.pointer.click"]);
    engine.send(key(5.0, 3, "Tab", false));
    tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), Some(5), "then the input");
    engine.send(key(6.0, 4, "Tab", true));
    tick(&mut engine, 6.5);
    assert_eq!(engine.focused(), Some(2), "shift+Tab goes back");
}

#[test]
fn in_a_native_shell_enter_does_not_activate_and_space_does() {
    // 06 §6.7 item 7: macOS's rule, where Return is not an activation key.
    let (fake, live) = input_scene();
    fake.borrow_mut().set(2, "interaction.focus.focusable", Value::Boolean(true));
    let mut engine = Engine::with_program(Box::new(live.clone()));
    let mut environment = environment(400.0, 300.0, 1.0);
    environment.os = desen_frame::Os::Macos;
    environment.shell = desen_frame::ShellKind::Native;
    let launch = Launch { seed: 7, environment, storage: Vec::new(), deep_link: None, cursors: Vec::new() };
    engine.send(Message { t: 1.0, body: MessageBody::Launch(launch) });
    tick(&mut engine, 2.0);
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(2));
    live.take();
    engine.send(key(4.0, 2, "Enter", false));
    let out = tick(&mut engine, 4.5);
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert_eq!(events, ["2 interaction.keyboard.key"], "no click");
    assert_eq!(out.inputs, [InputResult { id: 2, consumed: false, text_input: false }]);
    engine.send(key(5.0, 3, "Space", false));
    let out = tick(&mut engine, 5.5);
    assert_eq!(out.inputs, [InputResult { id: 3, consumed: true, text_input: false }], "Space arms");
    let mut release = key(6.0, 4, "Space", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut release.body {
        k.kind = desen_frame::KeyPhase::Up;
    }
    engine.send(release);
    tick(&mut engine, 6.5);
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert_eq!(
        events,
        ["2 interaction.keyboard.key", "2 interaction.keyboard.key", "2 interaction.pointer.click"],
        "and clicks on release"
    );
}

/// A 200 × 100 scroller with visible scrollbars over 500 px of content.
fn scroller_scene() -> (Rc<RefCell<Fake>>, Live) {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.scrollbar.visibility", sym("visible")),
        ],
    );
    fake.add(3, Some(2), &[("geometry.size.width", n(50.0)), ("geometry.size.height", n(500.0))]);
    let fake = Rc::new(RefCell::new(fake));
    let live = Live::new(&fake);
    (fake, live)
}

fn drag(engine: &mut Engine, t: f64, id: u64, from: (f32, f32), to: (f32, f32)) {
    engine.send(press(t, id, PointerPhase::Down, from.0, from.1));
    engine.send(press(t + 0.1, id + 1, PointerPhase::Move, to.0, to.1));
    engine.send(press(t + 0.2, id + 2, PointerPhase::Up, to.0, to.1));
}

#[test]
fn the_scrollbar_thumb_drags_and_the_track_pages() {
    let (fake, live) = scroller_scene();
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    // The thumb: x 192..198 (inset 2, thickness 6), y 2..22 (track 96,
    // content 500 over 100 gives the 20 px minimum).
    drag(&mut engine, 3.0, 1, (195.0, 10.0), (195.0, 30.0));
    let out = tick(&mut engine, 4.0);
    assert!(out.inputs.iter().all(|i| i.consumed), "{:?}", out.inputs);
    // 20 px of 76 px of travel over an extent of 400.
    let offset = -bounds(&engine, 3).y;
    assert!((offset - 20.0 * 400.0 / 76.0).abs() < 1e-3, "{offset}");
    let written = fake.borrow().things[1].leaves.get("scroll.offset").cloned();
    assert_eq!(written, Some(pipeline::point_value(0.0, offset)), "the bind leaf follows");
    // A press on the track below the thumb pages down by 90 px.
    engine.send(press(5.0, 10, PointerPhase::Down, 195.0, 90.0));
    engine.send(press(5.1, 11, PointerPhase::Up, 195.0, 90.0));
    tick(&mut engine, 6.0);
    assert!((-bounds(&engine, 3).y - (offset + 90.0)).abs() < 1e-3);
    assert_eq!(engine.focused(), None, "scrollbar presses never focus");
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert!(events.contains(&"2 interaction.pointer.press".to_string()), "{events:?}");
    assert!(!events.iter().any(|e| e.ends_with("interaction.pointer.click")), "a claimed press never clicks");
}

#[test]
fn wheel_scrolls_the_scroller_under_the_pointer() {
    let (fake, live) = scroller_scene();
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let wheel = |t: f64, id: u64, dy: f32| Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 50.0, y: 50.0 },
                delta: Point { x: 0.0, y: dy },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }),
        }),
    };
    engine.send(wheel(3.0, 1, 120.0));
    let out = tick(&mut engine, 3.5);
    assert_eq!(out.inputs, [InputResult { id: 1, consumed: true, text_input: false }]);
    assert_eq!(bounds(&engine, 3).y, -120.0);
    // The offset clamps at the extent, 400.
    engine.send(wheel(4.0, 2, 1000.0));
    tick(&mut engine, 4.5);
    assert_eq!(bounds(&engine, 3).y, -400.0);
    assert_eq!(fake.borrow().things[1].leaves.get("scroll.offset"), Some(&pipeline::point_value(0.0, 400.0)));
    // Outside every scroller, after the sequence ended (WHEEL_SEQUENCE_GAP),
    // the wheel does nothing and is not consumed.
    engine.send(Message {
        t: 500.0,
        body: MessageBody::Input(Input {
            id: 3,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 300.0, y: 250.0 },
                delta: Point { x: 0.0, y: 50.0 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }),
        }),
    });
    assert_eq!(tick(&mut engine, 500.5).inputs, [InputResult { id: 3, consumed: false, text_input: false }]);
}

#[test]
fn scroll_activity_spans_wheel_packets_and_expires_without_pointer_motion() {
    let (fake, live) = scroller_scene();
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(Message {
        t: 3.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 50.0, y: 50.0 },
                delta: Point { x: 0.0, y: 30.0 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }),
        }),
    });
    let out = tick(&mut engine, 4.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    assert_eq!(out.schedule.due, Some(153.0));
    engine.send(press(30.0, 2, PointerPhase::Move, 55.0, 50.0));
    tick(&mut engine, 31.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    tick(&mut engine, 153.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
    assert_eq!(bounds(&engine, 3).y, -30.0, "ending activity does not change the camera");
}

#[test]
fn scroll_activity_covers_trackpad_momentum_after_its_end_phase() {
    let (fake, live) = scroller_scene();
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let wheel = |t, id, phase, momentum| Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 50.0, y: 50.0 },
                delta: Point { x: 0.0, y: 10.0 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Trackpad,
                phase,
                momentum,
            }),
        }),
    };
    engine.send(wheel(3.0, 1, Some(desen_frame::GesturePhase::Begin), false));
    tick(&mut engine, 4.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    tick(&mut engine, 500.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    engine.send(wheel(510.0, 2, Some(desen_frame::GesturePhase::End), false));
    tick(&mut engine, 511.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
    engine.send(wheel(512.0, 3, None, true));
    let out = tick(&mut engine, 513.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    assert_eq!(out.schedule.due, Some(662.0));
    tick(&mut engine, 662.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
    engine.send(wheel(700.0, 4, None, true));
    tick(&mut engine, 701.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    engine.send(wheel(710.0, 5, Some(desen_frame::GesturePhase::End), true));
    tick(&mut engine, 711.0);
    assert_eq!(
        fake.borrow().readout(2, "scroll.active"),
        Some(Value::Boolean(false)),
        "an explicit momentum end takes effect immediately"
    );
}

#[test]
fn scroll_activity_is_current_in_pointer_handlers_and_ends_with_capture() {
    let (fake, live) = scroller_scene();
    fake.borrow_mut().set(2, "scroll.pan.drag", Value::list(vec![sym("primary")]));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let observed = seen.clone();
    live.on(
        2,
        "interaction.pointer.move",
        Box::new(move |fake, _| {
            observed.borrow_mut().push(fake.readout(2, "scroll.active"));
            false
        }),
    );
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(press(3.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(4.0, 2, PointerPhase::Move, 50.0, 30.0));
    tick(&mut engine, 5.0);
    assert_eq!(*seen.borrow(), [Some(Value::Boolean(true))], "pan owns the scroller before its move handler");
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    engine.send(press(6.0, 3, PointerPhase::Up, 50.0, 30.0));
    tick(&mut engine, 7.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
    engine.send(press(8.0, 4, PointerPhase::Down, 195.0, 10.0));
    tick(&mut engine, 9.0);
    assert_eq!(
        fake.borrow().readout(2, "scroll.active"),
        Some(Value::Boolean(true)),
        "a thumb press starts its drag"
    );
    engine.send(press(10.0, 5, PointerPhase::Cancel, 195.0, 10.0));
    tick(&mut engine, 11.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
}

#[test]
fn scroll_activity_covers_pinch_and_window_blur() {
    let (fake, live) = scroller_scene();
    fake.borrow_mut().set(2, "scroll.zoom.max", n(4.0));
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let pinch = |t, id, phase| Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Gesture(desen_frame::GestureInput {
                kind: desen_frame::GestureKind::Pinch,
                phase,
                position: Point { x: 50.0, y: 50.0 },
                scale: 1.2,
                angle: 0.0,
            }),
        }),
    };
    engine.send(pinch(3.0, 1, desen_frame::GesturePhase::Begin));
    tick(&mut engine, 4.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    engine.send(pinch(5.0, 2, desen_frame::GesturePhase::End));
    tick(&mut engine, 6.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
    engine.send(pinch(7.0, 3, desen_frame::GesturePhase::Begin));
    tick(&mut engine, 8.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
    engine.send(Message {
        t: 9.0,
        body: MessageBody::Environment(EnvironmentUpdate {
            window_focused: Some(false),
            ..EnvironmentUpdate::default()
        }),
    });
    tick(&mut engine, 10.0);
    assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(false)));
}

#[test]
fn scroll_activity_ends_when_layout_removes_the_scroller_capability() {
    for path in ["scroll.scrollable", "existence.enabled"] {
        let (fake, live) = scroller_scene();
        fake.borrow_mut().set(2, "scroll.zoom.max", n(4.0));
        let mut engine = Engine::with_program(Box::new(live));
        engine.send(launch(1.0, 400.0, 300.0));
        tick(&mut engine, 2.0);
        engine.send(Message {
            t: 3.0,
            body: MessageBody::Input(Input {
                id: 1,
                kind: InputKind::Gesture(desen_frame::GestureInput {
                    kind: desen_frame::GestureKind::Pinch,
                    phase: desen_frame::GesturePhase::Begin,
                    position: Point { x: 50.0, y: 50.0 },
                    scale: 1.0,
                    angle: 0.0,
                }),
            }),
        });
        tick(&mut engine, 4.0);
        assert_eq!(fake.borrow().readout(2, "scroll.active"), Some(Value::Boolean(true)));
        fake.borrow_mut().set(2, path, Value::Boolean(false));
        engine.pipeline.invalidate();
        tick(&mut engine, 5.0);
        assert_eq!(
            fake.borrow().readout(2, "scroll.active"),
            Some(Value::Boolean(false)),
            "{path} takes effect in the same frame without pointer motion"
        );
    }
}

#[test]
fn losing_window_focus_cancels_the_press() {
    let (fake, live) = input_scene();
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(press(3.0, 1, PointerPhase::Down, 20.0, 20.0));
    tick(&mut engine, 3.5);
    assert_eq!(fake.borrow().readout(2, "interaction.pointer.captured"), Some(Value::Boolean(true)));
    live.take();
    let blur = EnvironmentUpdate { window_focused: Some(false), ..EnvironmentUpdate::default() };
    engine.send(Message { t: 4.0, body: MessageBody::Environment(blur) });
    engine.send(press(4.5, 2, PointerPhase::Up, 20.0, 20.0));
    tick(&mut engine, 5.0);
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert_eq!(events, ["2 interaction.pointer.release"], "a cancelled release, no click");
    assert_eq!(fake.borrow().readout(2, "interaction.pointer.captured"), Some(Value::Boolean(false)));
}

#[test]
fn tab_reveals_the_focused_thing_in_its_scroller() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
        ],
    );
    for id in 3..8 {
        fake.add(
            id,
            Some(2),
            &[("geometry.size.height", n(50.0)), ("interaction.focus.focusable", Value::Boolean(true))],
        );
    }
    let fake = Rc::new(RefCell::new(fake));
    let mut engine = Engine::with_program(Box::new(Live::new(&fake)));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let mut t = 3.0;
    for expected in 3..8 {
        engine.send(key(t, expected, "Tab", false));
        tick(&mut engine, t + 0.5);
        t += 1.0;
        assert_eq!(engine.focused(), Some(expected));
        let b = bounds(&engine, expected);
        assert!(b.y >= 0.0 && b.y + b.height <= 100.0, "thing {expected} shows: {b:?}");
    }
    // The last of five 50 px things shows at the bottom: offset 150.
    assert_eq!(bounds(&engine, 7).y, 50.0);
}

#[test]
fn a_secondary_press_on_an_input_asks_for_the_edit_menu() {
    let (_fake, live) = input_scene();
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let b = bounds(&engine, 5);
    let (x, y) = ((b.x + 5.0) as f32, (b.y + 5.0) as f32);
    click(&mut engine, 3.0, 1, x, y);
    // ctrl+a (Linux) selects the whole value.
    let mut select_all = key(4.0, 3, "a", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut select_all.body {
        k.modifiers.ctrl = true;
    }
    engine.send(select_all);
    tick(&mut engine, 4.5);
    let mut secondary = press(5.0, 4, PointerPhase::Down, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut secondary.body {
        p.button = Some(desen_frame::PointerButton::Secondary);
        p.buttons = vec![desen_frame::PointerButton::Secondary];
    }
    engine.send(secondary);
    let mut up = press(5.1, 5, PointerPhase::Up, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut up.body {
        p.button = Some(desen_frame::PointerButton::Secondary);
    }
    engine.send(up);
    let out = tick(&mut engine, 5.5);
    let menu = out.requests.iter().find_map(|r| match r {
        Request::EditMenu { commands, .. } => Some(commands.clone()),
        _ => None,
    });
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    assert_eq!(menu, Some(vec![Cut, Copy, Paste, SelectAll]), "{:?}", out.requests);
    assert_eq!(engine.focused(), Some(5), "a secondary press keeps focus");
    // Focus leaves the input: the menu closes.
    click(&mut engine, 6.0, 6, 20.0, 20.0);
    let out = tick(&mut engine, 6.5);
    assert!(out.requests.contains(&Request::EditMenuClose), "{:?}", out.requests);
}

/// The selection a tick's text-input session request carries.
fn session_selection(out: &TickOutput) -> Option<TextRange> {
    out.requests.iter().rev().find_map(|r| match r {
        Request::TextInput(session) => Some(session.selection),
        _ => None,
    })
}

#[test]
fn a_text_drag_past_the_edge_autoscrolls() {
    let fake = small_scene();
    let value: String = "abcdefghij".repeat(8);
    fake.borrow_mut().add(
        5,
        Some(1),
        &[
            ("geometry.size.width", n(100.0)),
            ("input.type", sym("line")),
            ("input.value", text(&value)),
            ("content.text.font", sym("mono")),
            ("content.text.size", n(12.0)),
        ],
    );
    let live = Live::new(&fake);
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let b = bounds(&engine, 5);
    let y = (b.y + b.height / 2.0) as f32;
    engine.send(press(10.0, 1, PointerPhase::Down, (b.x + 2.0) as f32, y));
    let pressed = tick(&mut engine, 11.0);
    assert_eq!(engine.focused(), Some(5));
    assert_eq!(session_selection(&pressed), Some(TextRange { start: 0, end: 0 }));
    // The pointer leaves the input on the right and stays there.
    let mut moved = press(20.0, 2, PointerPhase::Move, (b.x + b.width + 40.0) as f32, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut moved.body {
        p.buttons = vec![desen_frame::PointerButton::Primary];
    }
    engine.send(moved);
    let first = tick(&mut engine, 21.0);
    let start = session_selection(&first).map_or(0, |s| s.end);
    assert!(start > 0, "the selection follows the pointer to the edge");
    assert!(first.schedule.vsync, "the autoscroll asks for the next frame");
    let mut end = start;
    for i in 1..=5 {
        let out = tick(&mut engine, 21.0 + 10.0 * f64::from(i));
        assert!(out.schedule.vsync, "the autoscroll keeps running");
        let now = session_selection(&out).map_or(end, |s| s.end);
        assert!(now >= end, "the selection only grows: {now} after {end}");
        end = now;
    }
    // 50 ms at the full 1.2 px/ms is 60 px, about eight mono glyphs.
    assert!(end > start + 4, "the text scrolled: {start} to {end}");
    // Back inside, the autoscroll stops.
    let mut back = press(80.0, 3, PointerPhase::Move, (b.x + b.width / 2.0) as f32, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut back.body {
        p.buttons = vec![desen_frame::PointerButton::Primary];
    }
    engine.send(back);
    tick(&mut engine, 81.0);
    let still = tick(&mut engine, 91.0);
    assert!(!still.schedule.vsync, "no autoscroll inside the input");
}

fn wheel_at(t: f64, id: u64, position: (f32, f32), delta: (f32, f32), modifiers: Modifiers) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: position.0, y: position.1 },
                delta: Point { x: delta.0, y: delta.1 },
                unit: desen_frame::WheelUnit::Px,
                modifiers,
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }),
        }),
    }
}

#[test]
fn a_far_canvas_takes_every_wheel_pixel_and_exact_zoom_steps() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("both")),
            ("scroll.pan.bounds", sym("unbounded")),
            ("scroll.zoom.min", n(0.1)),
            ("scroll.zoom.max", n(8.0)),
            // 2e7 px from the origin, where f32 steps by 2 px.
            ("scroll.offset", pipeline::point_value(20_000_000.0, 0.0)),
        ],
    );
    fake.add(3, Some(2), &[("geometry.size.width", n(50.0)), ("geometry.size.height", n(50.0))]);
    let fake = Rc::new(RefCell::new(fake));
    let mut engine = Engine::with_program(Box::new(Live::new(&fake)));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (1.0, 0.0), Modifiers::default()));
    let out = tick(&mut engine, 3.5);
    assert_eq!(out.inputs, [InputResult { id: 1, consumed: true, text_input: false }]);
    let offset = fake.borrow().things[1].leaves.get("scroll.offset").cloned();
    assert_eq!(offset, Some(pipeline::point_value(20_000_001.0, 0.0)));
    // ctrl+wheel by −50 px zooms by 2^0.5 about the viewport's top-left.
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    engine.send(wheel_at(500.0, 2, (0.0, 0.0), (0.0, -50.0), ctrl));
    tick(&mut engine, 500.5);
    let zoom = fake.borrow().things[1].leaves.get("scroll.zoom.value").cloned();
    let Some(Value::Number(zoom)) = zoom else { panic!("the zoom is written: {zoom:?}") };
    assert!((zoom - std::f64::consts::SQRT_2).abs() < 1e-12, "{zoom}");
}

/// A 200 × 200 canvas (2) zoomable 0.25..8 over 1000 × 1000 px of
/// content, at `offset` on both axes.
fn zoom_canvas(offset: f64) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(200.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("both")),
            ("scroll.zoom.min", n(0.25)),
            ("scroll.zoom.max", n(8.0)),
            ("scroll.offset", pipeline::point_value(offset, offset)),
        ],
    );
    fake.add(3, Some(2), &[("geometry.size.width", n(1000.0)), ("geometry.size.height", n(1000.0))]);
    Rc::new(RefCell::new(fake))
}

/// The effective zoom and offset of the canvas (2) in the last layout.
fn canvas_view(engine: &Engine) -> (f64, crate::layout::Point) {
    let p = engine.pipeline();
    let state = p.layout().node(p.node_of(2).unwrap()).unwrap().scroll.unwrap();
    (state.zoom, state.offset)
}

#[test]
fn a_zoom_no_gesture_made_keeps_the_viewport_centre_in_place() {
    // Scrolled to (100, 100), the canvas's centre shows world (200, 200).
    let fake = zoom_canvas(100.0);
    let mut engine = running(&fake);
    let at = |x: f64| crate::layout::Point::new(x, x);
    let point = |x: f64| pipeline::point_value(x, x);
    // S6: the design writes the zoom; the world point under the viewport
    // centre stays, and the corrected offset is written back with it.
    fake.borrow_mut().set(2, "scroll.zoom.value", n(2.0));
    nudge(&mut engine, 3.0, 1);
    assert_eq!(canvas_view(&engine), (2.0, at(150.0)));
    assert_eq!(offset_leaf(&fake), Some(point(150.0)));
    // A lower max clamps the zoom to 1.6 about the centre too.
    fake.borrow_mut().set(2, "scroll.zoom.max", n(1.6));
    nudge(&mut engine, 4.0, 2);
    assert_eq!(canvas_view(&engine), (1.6, at(137.5)));
    assert_eq!(fake.borrow().leaf(2, "scroll.zoom.value"), Some(n(1.6)));
    assert_eq!(offset_leaf(&fake), Some(point(137.5)));
    // So does a new value of a one-way zoom expression.
    fake.borrow_mut().one_way.push((2, "scroll.zoom.value"));
    fake.borrow_mut().set(2, "scroll.zoom.value", n(1.0));
    nudge(&mut engine, 5.0, 3);
    assert_eq!(canvas_view(&engine), (1.0, at(100.0)));
    assert_eq!(offset_leaf(&fake), Some(point(100.0)));
}

#[test]
fn a_zoom_corrects_a_one_way_offset_from_the_offset_it_shows() {
    // The one-way offset (2000, 2000) is clamped to (800, 800): the
    // canvas's centre shows world (900, 900).
    let fake = zoom_canvas(2000.0);
    fake.borrow_mut().one_way.push((2, "scroll.offset"));
    let mut engine = running(&fake);
    let at = |x: f64| crate::layout::Point::new(x, x);
    assert_eq!(canvas_view(&engine), (1.0, at(800.0)));
    // S6: a zoom to 2 keeps world (900, 900) under the centre, which the
    // offset shown before the change gives, not the expression's value.
    fake.borrow_mut().set(2, "scroll.zoom.value", n(2.0));
    nudge(&mut engine, 3.0, 1);
    assert_eq!(canvas_view(&engine), (2.0, at(850.0)));
    // The one-way leaf keeps its expression's value (schema/00 §9.3 item 4).
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(2000.0, 2000.0)));
}

/// A package whose 200 × 200 canvas zooms 0.25..8 over 1000 × 1000 px of
/// content, its offset and zoom two-way on `$offset` and `$zoom`, at
/// (100, 100) and 1. F2 sets the zoom, then the offset; F3 the other way
/// round; F4 only the zoom.
fn canvas_app() -> (Engine, ThingId) {
    let engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  \
         state.local: { $offset: desen::Point = { x: 100, y: 100 }, $zoom = 1 }\n  \
         interaction.keyboard.key(\"F2\"): [\n    set $zoom = 2,\n    set $offset = { x: 300, y: 300 },\n  ]\n  \
         interaction.keyboard.key(\"F3\"): [\n    set $offset = { x: 100, y: 100 },\n    set $zoom = 1,\n  ]\n  \
         interaction.keyboard.key(\"F4\"): set $zoom = 2\n\n  \
         thing canvas\n    geometry.size.width: 200\n    geometry.size.height: 200\n    \
         scroll.scrollable: true\n    scroll.axis: both\n    scroll.zoom.min: 0.25\n    scroll.zoom.max: 8\n    \
         scroll.offset: $offset\n    scroll.zoom.value: $zoom\n\n    \
         thing content\n      geometry.size.width: 1000\n      geometry.size.height: 1000\n",
    );
    let canvas = engine.find("screens/app.dsn#app/canvas").unwrap();
    (engine, canvas)
}

/// The effective zoom and offset of `scroller` in the last layout, and
/// the offset its `scroll.offset` reads.
fn view_of_scroller(engine: &mut Engine, scroller: ThingId) -> (f64, crate::layout::Point, Value) {
    let p = engine.pipeline();
    let state = p.layout().node(p.node_of(scroller).unwrap()).unwrap().scroll.unwrap();
    let geometry = engine.pipeline.geometry();
    let leaf = engine.program.leaf(&geometry, scroller, crate::leaf!("scroll.offset"));
    (state.zoom, state.offset, leaf)
}

#[test]
fn a_design_that_writes_the_offset_and_the_zoom_sets_the_view_as_written() {
    let (mut engine, canvas) = canvas_app();
    let at = |x: f64| crate::layout::Point::new(x, x);
    let point = |x: f64| pipeline::point_value(x, x);
    assert_eq!(view_of_scroller(&mut engine, canvas), (1.0, at(100.0), point(100.0)));
    // One handler writes both: the offset applies as written, with no
    // correction about the centre (S6), whichever it writes first.
    engine.send(key(3.0, 1, "F2", false));
    tick(&mut engine, 3.5);
    assert_eq!(view_of_scroller(&mut engine, canvas), (2.0, at(300.0), point(300.0)));
    engine.send(key(4.0, 2, "F3", false));
    tick(&mut engine, 4.5);
    assert_eq!(view_of_scroller(&mut engine, canvas), (1.0, at(100.0), point(100.0)));
    // The zoom alone keeps the centre's world point (200, 200) in place.
    engine.send(key(5.0, 3, "F4", false));
    tick(&mut engine, 5.5);
    assert_eq!(view_of_scroller(&mut engine, canvas), (2.0, at(150.0), point(150.0)));
}

#[test]
fn a_zoom_written_after_a_wheel_scroll_is_corrected_from_it() {
    let (mut engine, canvas) = canvas_app();
    // A wheel scroll by 60 px writes the offset (100, 160); a handler in
    // the next task of the same frame writes only the zoom. The wheel's
    // write is the engine's own: the zoom keeps the centre's world point
    // (200, 260) in place (S6).
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, 60.0), Modifiers::default()));
    engine.send(key(3.1, 2, "F4", false));
    tick(&mut engine, 3.5);
    let (zoom, offset, leaf) = view_of_scroller(&mut engine, canvas);
    assert_eq!((zoom, offset), (2.0, crate::layout::Point::new(150.0, 210.0)));
    assert_eq!(leaf, pipeline::point_value(150.0, 210.0));
}

#[test]
fn a_hidden_canvas_shows_the_view_the_design_wrote_while_it_was_hidden() {
    // The canvas at (100, 100) is hidden, so no layout gives its effective
    // view; the design writes both its offset and its zoom meanwhile.
    let fake = zoom_canvas(100.0);
    let mut engine = running(&fake);
    fake.borrow_mut().set(2, "existence.visible", Value::Boolean(false));
    nudge(&mut engine, 3.0, 1);
    {
        let mut f = fake.borrow_mut();
        f.set(2, "scroll.zoom.value", n(2.0));
        f.set(2, "scroll.offset", pipeline::point_value(300.0, 300.0));
    }
    nudge(&mut engine, 4.0, 2);
    // Shown again, it shows that view as written: the written zoom is
    // not taken for a change the offset has yet to follow (S6).
    fake.borrow_mut().set(2, "existence.visible", Value::Boolean(true));
    nudge(&mut engine, 5.0, 3);
    assert_eq!(canvas_view(&engine), (2.0, crate::layout::Point::new(300.0, 300.0)));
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

#[test]
fn a_pinch_zooms_the_playground_canvas_about_its_centre() {
    use crate::interaction::scroll::ScrollTree;
    use desen_frame::GesturePhase::{Begin, Change, End};
    use desen_frame::{DataPart, DataReply, StoreOperation};

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/project/desen.package");
    let archive = crate::base::archive::archive_folder(&dir).unwrap();
    let files = archive.clone().into_entries().into_iter().map(|e| (e.path, e.bytes)).collect();
    let package = crate::compile::tests::playground_package();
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
    let canvas = |engine: &Engine| super::tree::Tree::new(engine.pipeline()).scroller(workspace).unwrap();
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
    let world = |s: &crate::interaction::scroll::Scroller| {
        (s.offset.x + p.0 / s.effective_zoom(), s.offset.y + p.1 / s.effective_zoom())
    };
    let (a, b) = (world(&before), world(&after));
    assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9, "{a:?} {b:?}");
    assert_ne!(after.offset, before.offset);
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

// --- S13 anchoring --------------------------------------------------------------------------

/// A 200 × 100 scroller (2) in a fill root (1) over `rows` rows of 50 px,
/// ids 3 onward.
fn rows_scene(rows: u64) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
        ],
    );
    for id in 3..3 + rows {
        fake.add(id, Some(2), &row(50.0));
    }
    Rc::new(RefCell::new(fake))
}

fn row(height: f64) -> [(&'static str, Value); 1] {
    [("geometry.size.height", n(height))]
}

/// Starts `fake` with the two-way program at 400 × 300.
fn running(fake: &Rc<RefCell<Fake>>) -> Engine {
    let mut engine = Engine::with_program(Box::new(Live::new(fake)));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine
}

/// A pointer move away from the scroller, so the next frame reads the
/// scene again.
fn nudge(engine: &mut Engine, t: f64, id: u64) {
    engine.send(pointer(t, id, PointerPhase::Move, 390.0, 290.0));
    tick(engine, t + 0.5);
}

fn offset_leaf(fake: &Rc<RefCell<Fake>>) -> Option<Value> {
    fake.borrow().leaf(2, "scroll.offset")
}

#[test]
fn content_changing_above_the_viewport_keeps_the_visible_rows_in_place() {
    let fake = rows_scene(10);
    let mut engine = running(&fake);
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, 70.0), Modifiers::default()));
    tick(&mut engine, 3.5);
    // Row 4 (world 50..100) is the anchor: the first thing in the viewport.
    assert_eq!(bounds(&engine, 4).y, -20.0);
    // The row above it grows by 30 px: the offset follows (S13 item 2) and
    // the two-way leaf takes the effective offset (item 4).
    fake.borrow_mut().set(3, "geometry.size.height", n(80.0));
    nudge(&mut engine, 4.0, 2);
    assert_eq!(bounds(&engine, 4).y, -20.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 100.0)));
    // A row inserted above it: the same.
    fake.borrow_mut().insert_before(3, 20, Some(2), &row(40.0));
    nudge(&mut engine, 5.0, 3);
    assert_eq!(bounds(&engine, 4).y, -20.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 140.0)));
    // Rows removed below leave 220 px of content, an extent of 120: the
    // shifted offset is clamped (S4) and the clamped one written back.
    for id in 6..13 {
        fake.borrow_mut().remove(id);
    }
    nudge(&mut engine, 6.0, 4);
    assert_eq!(bounds(&engine, 4).y, 0.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 120.0)));
}

#[test]
fn an_unscrolled_scroller_keeps_its_anchored_offset_in_later_layouts() {
    let fake = rows_scene(10);
    let mut engine = running(&fake);
    fake.borrow_mut().insert_before(3, 20, Some(2), &row(50.0));
    nudge(&mut engine, 3.0, 1);
    assert_eq!(bounds(&engine, 3).y, 0.0);
    assert_eq!(bounds(&engine, 20).y, -50.0);
    // The next layout starts from the anchored offset, not from the start.
    fake.borrow_mut().set(12, "geometry.size.height", n(60.0));
    nudge(&mut engine, 4.0, 2);
    assert_eq!(bounds(&engine, 3).y, 0.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 50.0)));
}

#[test]
fn an_uncontrolled_rtl_scroller_starts_at_its_end_and_a_one_way_one_where_it_says() {
    for one_way in [false, true] {
        let fake = rows_scene(0);
        {
            let mut f = fake.borrow_mut();
            f.set(2, "scroll.axis", sym("horizontal"));
            f.set(2, "layout.flow", sym("horizontal"));
            f.set(2, "layout.direction", sym("rtl"));
            for id in 3..13 {
                f.add(id, Some(2), &[("geometry.size.width", n(50.0))]);
            }
            if one_way {
                f.set(2, "scroll.offset", pipeline::point_value(0.0, 0.0));
                f.one_way.push((2, "scroll.offset"));
            }
        }
        let engine = running(&fake);
        // 500 px of columns in a 200 px box: the extent is 300.
        let expected = if one_way { 0.0 } else { 300.0 };
        let offset = engine.pipeline().layout().node(engine.pipeline().node_of(2).unwrap()).unwrap().scroll;
        assert_eq!(offset.map(|s| s.offset.x), Some(expected), "one-way: {one_way}");
        let written = if one_way { 0.0 } else { 300.0 };
        assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(written, 0.0)));
    }
}

#[test]
fn a_one_way_offset_is_neither_anchored_nor_scrolled() {
    let fake = rows_scene(10);
    fake.borrow_mut().set(2, "scroll.offset", pipeline::point_value(0.0, 70.0));
    fake.borrow_mut().one_way.push((2, "scroll.offset"));
    let mut engine = running(&fake);
    assert_eq!(bounds(&engine, 4).y, -20.0);
    // No anchoring (S13 item 3): the rows move down with the growth.
    fake.borrow_mut().set(3, "geometry.size.height", n(80.0));
    nudge(&mut engine, 3.0, 1);
    assert_eq!(bounds(&engine, 4).y, 10.0);
    // The user's scroll is dropped and the wheel finds no scroller that
    // can move (S4, S8).
    engine.send(wheel_at(4.0, 2, (50.0, 50.0), (0.0, 40.0), Modifiers::default()));
    assert_eq!(tick(&mut engine, 4.5).inputs, [InputResult { id: 2, consumed: false, text_input: false }]);
    assert_eq!(bounds(&engine, 4).y, 10.0);
    // So is a page from the scrollbar's track, below its thumb.
    engine.send(press(5.0, 3, PointerPhase::Down, 195.0, 90.0));
    engine.send(press(5.1, 4, PointerPhase::Up, 195.0, 90.0));
    tick(&mut engine, 5.5);
    assert_eq!(bounds(&engine, 4).y, 10.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 70.0)));
    // A new value of the expression applies as it is.
    fake.borrow_mut().set(2, "scroll.offset", pipeline::point_value(0.0, 130.0));
    nudge(&mut engine, 6.0, 5);
    assert_eq!(bounds(&engine, 4).y, -50.0);
}

#[test]
fn anchoring_a_virtual_list_holds_through_the_passes_that_measure_it() {
    // 100 copies of one `each`, 50 px each, in a virtualizing scroller
    // scrolled to 1000: row 23 is the first one in the viewport.
    let fake = rows_scene(100);
    {
        let mut f = fake.borrow_mut();
        f.set(2, "scroll.virtualization", Value::Boolean(true));
        f.set(2, "scroll.offset", pipeline::point_value(0.0, 1000.0));
        for id in 3..103 {
            f.each(id, 1);
        }
    }
    let mut engine = running(&fake);
    assert_eq!(bounds(&engine, 23).y, 0.0);
    // A copy added at the top is placed with the estimate, outside the
    // window: the anchor moves 50 px and the window follows in the next
    // pass (S7 step 4), which keeps the anchored offset.
    fake.borrow_mut().insert_before(3, 200, Some(2), &row(50.0));
    fake.borrow_mut().each(200, 1);
    nudge(&mut engine, 3.0, 1);
    assert_eq!(bounds(&engine, 23).y, 0.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 1050.0)));
}

#[test]
fn culled_virtual_items_shape_their_text_when_they_enter_the_window() {
    // 100 labelled 50 px copies of one `each` in a 100 px virtualizing
    // scroller: only the rows in the window are laid out (S7 step 4).
    let fake = rows_scene(100);
    {
        let mut f = fake.borrow_mut();
        f.set(2, "scroll.virtualization", Value::Boolean(true));
        for id in 3..103 {
            f.each(id, 1);
            f.set(id, "content.text.value", text(&format!("Row {id}")));
        }
    }
    let mut engine = running(&fake);
    let rows = |engine: &Engine, test: &dyn Fn(crate::layout::NodeId) -> bool| -> Vec<ThingId> {
        (3..103).filter(|&id| engine.pipeline.node_of(id).is_some_and(test)).collect()
    };
    let shaped = |engine: &Engine| {
        let measurer = engine.pipeline.measurer.as_ref().expect("the bundled fonts");
        rows(engine, &|node| measurer.is_shaped(node))
    };
    let laid_out = |engine: &Engine| {
        rows(engine, &|node| engine.pipeline.layout().node(node).is_some_and(|n| n.seen && !n.culled))
    };
    let first = laid_out(&engine);
    assert!(!first.is_empty() && first.len() < 10, "{first:?}");
    assert_eq!(shaped(&engine), first, "only the rows in the window are shaped");
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, 2500.0), Modifiers::default()));
    let out = tick(&mut engine, 3.5);
    let now = laid_out(&engine);
    assert!(now.iter().all(|id| !first.contains(id)), "{now:?}");
    let mut expected = [first, now].concat();
    expected.sort_unstable();
    assert_eq!(shaped(&engine), expected, "the rows scrolled to are shaped, the others kept");
    let glyphs: usize = frame_parts(&out)
        .iter()
        .map(|p| match p {
            PartKind::Text(t) => t.glyphs.len(),
            _ => 0,
        })
        .sum();
    assert!(glyphs >= 6, "the rows scrolled to draw their text: {glyphs}");
}

/// Whether `b` lies within viewport y `0..height`, up to the rounding of
/// world positions far from the origin that anchoring shifts.
fn shows_whole(b: crate::layout::Rect, height: f64) -> bool {
    b.y >= -1e-9 && b.y + b.height <= height + 1e-9
}

/// A 200 × 100 virtualizing scroller (2) over `rows` copies of one `each`
/// (ids 3 onward), each as tall as its 30 px inner block (its id + 1000).
fn virtual_rows_scene(rows: u64) -> Rc<RefCell<Fake>> {
    let fake = rows_scene(0);
    {
        let mut f = fake.borrow_mut();
        f.set(2, "scroll.virtualization", Value::Boolean(true));
        for id in 3..3 + rows {
            f.add(id, Some(2), &[]);
            f.each(id, 1);
            f.add(
                id + 1000,
                Some(id),
                &[("geometry.size.width", n(10.0)), ("geometry.size.height", n(30.0))],
            );
        }
    }
    fake
}

#[test]
fn tab_into_a_culled_row_reveals_it_with_its_measured_size() {
    // Only rows 3 and 60 take focus; row 60's block is 80 px tall. Row 60
    // sits far outside the window, culled with the 30 px estimate.
    let fake = virtual_rows_scene(100);
    {
        let mut f = fake.borrow_mut();
        f.set(1060, "geometry.size.height", n(80.0));
        for id in [3, 60] {
            f.set(id, "interaction.focus.focusable", Value::Boolean(true));
        }
    }
    let mut engine = running(&fake);
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(3));
    let node = engine.pipeline().node_of(60).unwrap();
    assert!(engine.pipeline().layout().node(node).unwrap().culled);
    assert_eq!(bounds(&engine, 60).height, 30.0);
    // S7 item 7: the row is laid out before the reveal is computed, so the
    // reveal shows its measured 80 px, not the estimate.
    engine.send(key(4.0, 2, "Tab", false));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), Some(60));
    let b = bounds(&engine, 60);
    assert_eq!(b.height, 80.0);
    assert!(shows_whole(b, 100.0), "row 60 shows whole: {b:?}");
}

#[test]
fn a_revealed_row_stays_shown_when_its_scroll_loads_rows_above() {
    // Ten 50 px rows in a 100 px scroller; row 8 (world 250..300) takes
    // focus. The first scroll of the list loads a row above the others, as
    // `data.pagination`'s start edge does (S13 item 5).
    let fake = rows_scene(10);
    fake.borrow_mut().set(8, "interaction.focus.focusable", Value::Boolean(true));
    let live = Live::new(&fake);
    live.watch(
        2,
        "scroll.offset",
        Box::new(|f: &mut Fake, offset: &Value| {
            let scrolled = pipeline::point_of(offset).is_some_and(|p| p.y > 0.0);
            if scrolled && !f.things.iter().any(|t| t.id == 20) {
                f.insert_before(3, 20, Some(2), &row(50.0));
            }
        }),
    );
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(8));
    assert!(fake.borrow().things.iter().any(|t| t.id == 20), "the row above loaded");
    // The reveal is computed against the layout that applies it; the row
    // loaded after it is absorbed by anchoring (S13).
    let b = bounds(&engine, 8);
    assert!(b.y >= 0.0 && b.y + b.height <= 100.0, "row 8 shows whole: {b:?}");
    assert_eq!(bounds(&engine, 20).y, -250.0);
}

#[test]
fn a_focus_move_to_a_shown_row_keeps_the_view_when_rows_land_above() {
    // Ten 50 px rows in a 100 px scroller, scrolled to 70: row 4 (world
    // 50..100) is the anchor and row 5 (world 100..150) shows whole at
    // 30..80. Tab's own handler adds a 20 px row above them; its default
    // moves focus to row 5 in the same task.
    let fake = rows_scene(10);
    fake.borrow_mut().set(5, "interaction.focus.focusable", Value::Boolean(true));
    let live = Live::new(&fake);
    live.on(
        1,
        "interaction.keyboard.key",
        Box::new(|f: &mut Fake, _| {
            f.insert_before(3, 20, Some(2), &row(20.0));
            false
        }),
    );
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, 70.0), Modifiers::default()));
    tick(&mut engine, 3.5);
    assert_eq!(bounds(&engine, 5).y, 30.0);
    engine.send(key(4.0, 2, "Tab", false));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), Some(5));
    // The layout that applies the reveal anchors first (S13 items 2-3):
    // the offset follows the 20 px, row 5 still shows whole, and the
    // reveal computed from that layout's positions leaves it in place.
    assert_eq!(bounds(&engine, 20).y, -90.0);
    assert_eq!(bounds(&engine, 5).y, 30.0);
    assert_eq!(offset_leaf(&fake), Some(pipeline::point_value(0.0, 90.0)));
}

#[test]
fn a_reveal_is_computed_against_the_layout_that_applies_it() {
    let view = View {
        viewport: crate::layout::Size::new(400.0, 300.0),
        density: 1.0,
        direction: crate::layout::Direction::Ltr,
    };
    for reveal in [true, false] {
        let fake = rows_scene(10);
        let mut scene = Shared(fake.clone());
        let mut pipeline = Pipeline::new();
        let mut layout_task = |_: &mut Shared, _: &Pipeline| {};
        pipeline.layout_phase(&mut scene, &view, None, &mut layout_task);
        // A reveal of row 11 (world 400..450), or a user scroll to 350 that
        // would show it, and a row inserted above the anchor (row 3) reach
        // the same layout.
        if reveal {
            pipeline.reveal(11, 3.0);
        } else {
            let offset = crate::layout::Point::new(0.0, 350.0);
            pipeline
                .scrolled(pipeline::Scrolled { thing: 2, offset, zoom: None, offset_one_way: false }, 3.0);
        }
        fake.borrow_mut().insert_before(3, 20, Some(2), &row(50.0));
        pipeline.layout_phase(&mut scene, &view, None, &mut layout_task);
        let state = pipeline.layout().node(pipeline.node_of(2).unwrap()).unwrap().scroll.unwrap();
        // The reveal shows row 11 where that layout puts it, 450..500; the
        // user scroll is anchored instead (S13 item 2).
        assert_eq!(state.offset.y, 400.0, "reveal: {reveal}");
        // Either one shows the scrollbar (S12).
        assert_eq!(pipeline.scroll[&2].fade.opacity(3.0), 1.0, "reveal: {reveal}");
    }
}

#[test]
fn a_running_package_reads_the_anchored_offset() {
    // An uncontrolled scroller over nine 50 px rows; a click on the root
    // grows the first row to 80 px.
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let mut app = String::from(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $top = 50 }\n  \
         interaction.pointer.click: set $top = 80\n\n  thing list\n    geometry.size.width: 200\n    \
         geometry.size.height: 100\n    scroll.scrollable: true\n\n    thing first\n      \
         geometry.size.width: 100\n      geometry.size.height: $top\n",
    );
    for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        app.push_str(&format!(
            "\n    thing {name}\n      geometry.size.width: 100\n      geometry.size.height: 50\n"
        ));
    }
    let files = [("package.dsn", manifest), ("screens/app.dsn", app.as_str())];
    let package = crate::compile::tests::package_of(&files);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let list = engine.find("screens/app.dsn#app/list").unwrap();
    let a = engine.find("screens/app.dsn#app/list/a").unwrap();
    engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, 70.0), Modifiers::default()));
    tick(&mut engine, 3.5);
    assert_eq!(bounds(&engine, a).y, -20.0);
    click(&mut engine, 4.0, 2, 300.0, 250.0);
    tick(&mut engine, 4.5);
    assert_eq!(bounds(&engine, a).y, -20.0);
    // `self.scroll.offset` reads the effective, anchored offset.
    let geometry = engine.pipeline.geometry();
    let offset = engine.program.leaf(&geometry, list, crate::leaf!("scroll.offset"));
    assert_eq!(offset, pipeline::point_value(0.0, 100.0));
}

/// A launched engine running a checked package whose entry screen is
/// `app`, written in `screens/app.dsn`.
fn running_app(app: &str) -> Engine {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let package = crate::compile::tests::package_of(&[("package.dsn", manifest), ("screens/app.dsn", app)]);
    let errors: Vec<Diagnostic> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine
}

#[test]
fn pointer_readout_calls_recompute_without_a_hover_or_layout_change() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  \
         state.local: { $seen: desen::Point? }\n  \
         state.derived: { $point = self.interaction.pointer.position(local), $delta = self.interaction.pointer.delta(local) }\n  \
         interaction.pointer.move: set $seen = self.interaction.pointer.position(local)\n\n  \
         thing position\n    content.text.value: $point == none ? \"outside\" : \"{$point.x}\"\n\n  \
         thing delta\n    content.text.value: \"{$delta.x}\"\n",
    );
    for (id, x, movement) in [(1, 250.0, "0"), (2, 260.0, "10"), (3, 280.0, "20")] {
        engine.send(pointer(id as f64 + 2.0, id, PointerPhase::Move, x, 200.0));
        tick(&mut engine, id as f64 + 2.5);
        assert_eq!(shown(&mut engine, "position"), Value::text(&format!("{x}")));
        assert_eq!(shown(&mut engine, "delta"), Value::text(movement));
        assert_eq!(
            engine.state("screens/app.dsn#app", "seen"),
            Some(pipeline::point_value(f64::from(x), 200.0))
        );
    }
    engine.send(pointer(6.0, 4, PointerPhase::Leave, 280.0, 200.0));
    tick(&mut engine, 6.5);
    assert_eq!(shown(&mut engine, "position"), Value::text("outside"));
}

/// The text a thing of `screens/app.dsn` shows.
fn shown(engine: &mut Engine, path: &str) -> Value {
    let thing = engine.find(&format!("screens/app.dsn#app/{path}")).unwrap();
    let geometry = engine.pipeline.geometry();
    engine.program.leaf(&geometry, thing, crate::leaf!("content.text.value"))
}

/// A key press with modifiers and, for a paste chord, the clipboard text.
fn chord(t: f64, id: u64, name: &str, modifiers: Modifiers, pasted: Option<&str>) -> Message {
    let mut message = key(t, id, name, false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut message.body {
        k.modifiers = modifiers;
        k.clipboard =
            pasted.map(|text| desen_frame::PastedContent { text: Some(text.into()), files: Vec::new() });
    }
    message
}

fn codes(out: &TickOutput) -> Vec<&str> {
    out.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

/// 06 §9.3 item 2, §4.8 items 2 and 5: Enter's commit joins the emit queue
/// behind what the key's own dispatch emitted, one level deeper than that
/// dispatch, so what it emits is at depth 2 and EMIT_DEPTH leaves 31 runs
/// of a self-emitting event.
#[test]
fn an_enter_commit_is_queued_behind_the_keys_emits() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  events.custom: [note, ping]\n  \
         events.on.note: add \"note\" to $log\n  events.on.ping: [\n    increment $n,\n    emit ping,\n  ]\n  \
         state.local: { $log: list<text> = [], $n = 0 }\n\n  thing field\n    geometry.size.width: 200\n    \
         input.type: line\n    interaction.keyboard.key(\"Enter\"): emit note\n    input.commit: [\n      \
         add \"commit\" to $log,\n      emit ping,\n    ]\n\n  thing log\n    \
         content.text.value: join($log, \" \")\n\n  thing count\n    content.text.value: \"{$n}\"\n",
    );
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/field"));
    engine.send(key(4.0, 2, "Enter", false));
    let out = tick(&mut engine, 4.5);
    assert_eq!(out.inputs, [InputResult { id: 2, consumed: true, text_input: false }]);
    assert_eq!(shown(&mut engine, "log"), text("note commit"));
    assert_eq!(shown(&mut engine, "count"), text("31"), "the commit is at depth 1");
    assert_eq!(codes(&out), ["R7203"]);
}

/// 06 §9.3 item 3: a leave commit joins the queue of the transaction that
/// ended the session, here the Tab press's, behind the press's emits.
#[test]
fn a_leave_commit_is_queued_behind_the_keys_emits() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  events.custom: [note]\n  events.on.note: add \"note\" to $log\n  \
         state.local: { $log: list<text> = [] }\n\n  thing field\n    geometry.size.width: 200\n    \
         input.type: line\n    interaction.keyboard.key(\"Tab\"): emit note\n    \
         input.commit: add \"commit {event.cause}\" to $log\n\n  thing other\n    \
         geometry.size.width: 200\n    input.type: line\n\n  thing log\n    \
         content.text.value: join($log, \" \")\n",
    );
    engine.send(key(3.0, 1, "Tab", false));
    engine.send(key(3.1, 2, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/other"));
    assert_eq!(shown(&mut engine, "log"), text("note commit leave"));
}

/// 06 §9.3 item 4: a press that takes focus from an editing input
/// dispatches its commit and drains the commit's emits before the press.
#[test]
fn a_press_that_takes_focus_drains_the_commits_emits_first() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  events.custom: [note]\n  events.on.note: add \"note\" to $log\n  \
         state.local: { $log: list<text> = [] }\n\n  thing field\n    geometry.size.width: 200\n    \
         input.type: line\n    input.commit: [\n      add \"commit\" to $log,\n      emit note,\n    ]\n\n  \
         thing panel\n    geometry.size.width: 100\n    geometry.size.height: 40\n    \
         interaction.pointer.press: add \"press\" to $log\n\n  thing log\n    \
         content.text.value: join($log, \" \")\n",
    );
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 3.5);
    let panel = bounds(&engine, engine.find("screens/app.dsn#app/panel").unwrap());
    click(&mut engine, 4.0, 2, (panel.x + 5.0) as f32, (panel.y + 5.0) as f32);
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), None);
    assert_eq!(shown(&mut engine, "log"), text("commit note press"));
}

/// 06 §6.6 step 10, §4.8 item 2, M4: a clipboard chord queues its command
/// behind the key's emits; the command's default runs after its own
/// dispatch unless that prevented it.
#[test]
fn a_clipboard_chord_is_queued_and_its_default_follows_its_dispatch() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  events.custom: [note]\n  events.on.note: add \"note\" to $log\n  \
         state.local: { $log: list<text> = [], $value = \"abc\", $locked = \"abc\" }\n\n  thing field\n    \
         geometry.size.width: 200\n    input.type: line\n    input.value: $value\n    \
         interaction.keyboard.key(\"v\"): emit note\n    \
         manipulation.clipboard.paste: add \"paste {$value}\" to $log\n\n  thing locked\n    \
         geometry.size.width: 200\n    input.type: line\n    input.value: $locked\n    \
         manipulation.clipboard.paste: prevent\n\n  thing log\n    content.text.value: join($log, \" \")\n\n  \
         thing values\n    content.text.value: \"{$value} {$locked}\"\n",
    );
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    engine.send(key(3.0, 1, "Tab", false));
    engine.send(chord(3.1, 2, "v", ctrl, Some("zz")));
    let out = tick(&mut engine, 3.5);
    assert_eq!(out.inputs[1], InputResult { id: 2, consumed: true, text_input: false });
    assert_eq!(shown(&mut engine, "log"), text("note paste abc"), "the paste's keys run before its default");
    engine.send(key(4.0, 3, "Tab", false));
    engine.send(chord(4.1, 4, "v", ctrl, Some("zz")));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/locked"));
    assert_eq!(shown(&mut engine, "values"), text("abczz abc"));
}

/// schema/00 §9.3 item 5: an input whose value line stops assigning it
/// keeps the value it had as the engine's own, and edits go on from it.
#[test]
fn an_input_released_by_its_line_keeps_its_last_value() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $held = true }\n\n  thing field\n    \
         geometry.size.width: 200\n    input.type: line\n    input.value: $held ? \"abc\" : none\n\n  \
         thing release\n    geometry.size.width: 100\n    geometry.size.height: 40\n    \
         interaction.pointer.click: set $held = false\n\n  thing shown\n    \
         content.text.value: @field.input.value\n",
    );
    assert_eq!(shown(&mut engine, "shown"), text("abc"));
    let release = bounds(&engine, engine.find("screens/app.dsn#app/release").unwrap());
    click(&mut engine, 3.0, 1, (release.x + 5.0) as f32, (release.y + 5.0) as f32);
    tick(&mut engine, 3.5);
    assert_eq!(shown(&mut engine, "shown"), text("abc"), "released, the input keeps its value");
    let field = bounds(&engine, engine.find("screens/app.dsn#app/field").unwrap());
    let (x, y) = ((field.x + field.width - 4.0) as f32, (field.y + field.height / 2.0) as f32);
    click(&mut engine, 4.0, 3, x, y);
    tick(&mut engine, 4.5);
    engine.send(text_event(5.0, 5, TextEvent::Insert { text: "x".into() }));
    tick(&mut engine, 5.5);
    assert_eq!(shown(&mut engine, "shown"), text("abcx"), "and edits go on from it");
}

/// schema/00 §9.2 item 3: a press that focuses a text input and the keys
/// that move its caret change its one-way `edge` leaves, and the design
/// reads where they moved to; a change of an expression's value applies
/// it again.
#[test]
fn focus_and_the_caret_move_one_way_edge_leaves() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $at = 1 }\n\n  thing field\n    \
         geometry.size.width: 200\n    input.type: line\n    input.value: \"abcd\"\n    \
         interaction.focus.focused: $at < 0\n    input.selection: { start: $at, end: $at }\n    \
         interaction.keyboard.key(\"Enter\"): set $at = 2\n\n  \
         thing focused\n    content.text.value: @field.interaction.focus.focused ? \"yes\" : \"no\"\n\n  \
         thing caret\n    content.text.value: \"{@field.input.selection.start}\"\n",
    );
    assert_eq!(shown(&mut engine, "focused"), text("no"));
    assert_eq!(shown(&mut engine, "caret"), text("1"));
    let field = bounds(&engine, engine.find("screens/app.dsn#app/field").unwrap());
    let (x, y) = ((field.x + field.width - 4.0) as f32, (field.y + field.height / 2.0) as f32);
    click(&mut engine, 3.0, 1, x, y);
    tick(&mut engine, 3.5);
    assert_eq!(shown(&mut engine, "focused"), text("yes"), "the press focused it");
    assert_eq!(shown(&mut engine, "caret"), text("4"), "at the pointer");
    engine.send(key(4.0, 3, "ArrowLeft", false));
    tick(&mut engine, 4.5);
    assert_eq!(shown(&mut engine, "caret"), text("3"), "the key moved the caret");
    engine.send(key(5.0, 4, "Enter", false));
    tick(&mut engine, 5.5);
    assert_eq!(shown(&mut engine, "caret"), text("2"), "the new value applies");
    assert_eq!(shown(&mut engine, "focused"), text("yes"), "`$at < 0` kept its value");
}

/// schema/00 §9.3 item 5: a scroller whose offset line stops assigning it
/// stays at its last effective offset, the one after the clamp, and the
/// engine holds and scrolls on from there.
#[test]
fn a_scroller_released_by_its_line_keeps_its_last_offset() {
    let mut app = String::from(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $pinned = true }\n\n  thing release\n    \
         geometry.size.width: 100\n    geometry.size.height: 40\n    \
         interaction.pointer.click: set $pinned = false\n\n  thing list\n    geometry.size.width: 200\n    \
         geometry.size.height: 100\n    scroll.scrollable: true\n    \
         scroll.offset: $pinned ? { x: 0, y: 5000 } : none\n",
    );
    for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        app.push_str(&format!(
            "\n    thing {name}\n      geometry.size.width: 100\n      geometry.size.height: 50\n"
        ));
    }
    let mut engine = running_app(&app);
    let list = engine.find("screens/app.dsn#app/list").unwrap();
    let a = engine.find("screens/app.dsn#app/list/a").unwrap();
    let top = bounds(&engine, list).y;
    // Eight 50 px rows in 100 px: the offset clamps to 300.
    assert_eq!(bounds(&engine, a).y, top - 300.0);
    click(&mut engine, 3.0, 1, 5.0, 5.0);
    tick(&mut engine, 3.5);
    assert_eq!(bounds(&engine, a).y, top - 300.0, "released, the scroller stays");
    let geometry = engine.pipeline.geometry();
    let offset = engine.program.leaf(&geometry, list, crate::leaf!("scroll.offset"));
    assert_eq!(offset, pipeline::point_value(0.0, 300.0), "the engine holds the effective offset");
    engine.send(wheel_at(4.0, 3, (50.0, top as f32 + 50.0), (0.0, -70.0), Modifiers::default()));
    tick(&mut engine, 4.5);
    assert_eq!(bounds(&engine, a).y, top - 230.0, "and scrolls on from it");
}

/// schema/00 §9.3 item 5: a zoom whose line stops assigning it stays at its
/// last effective value, the one after the clamp to its range.
#[test]
fn a_zoom_released_by_its_line_keeps_its_last_value() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $pinned = true }\n\n  thing release\n    \
         geometry.size.width: 100\n    geometry.size.height: 40\n    \
         interaction.pointer.click: set $pinned = false\n\n  thing canvas\n    geometry.size.width: 200\n    \
         geometry.size.height: 100\n    scroll.scrollable: true\n    scroll.zoom.min: 1\n    \
         scroll.zoom.max: 2\n    scroll.zoom.value: $pinned ? 5 : none\n\n    thing board\n      \
         geometry.size.width: 400\n      geometry.size.height: 400\n",
    );
    let canvas = engine.find("screens/app.dsn#app/canvas").unwrap();
    let zoom = |engine: &Engine| {
        let node = engine.pipeline.node_of(canvas).unwrap();
        engine.pipeline.layout().node(node).unwrap().scroll.unwrap().zoom
    };
    assert_eq!(zoom(&engine), 2.0, "the zoom clamps to its range");
    click(&mut engine, 3.0, 1, 5.0, 5.0);
    tick(&mut engine, 3.5);
    assert_eq!(zoom(&engine), 2.0, "released, the scroller keeps it");
    let geometry = engine.pipeline.geometry();
    let value = engine.program.leaf(&geometry, canvas, crate::leaf!("scroll.zoom.value"));
    assert_eq!(value, n(2.0), "the engine holds the effective zoom");
}

/// 07 §4.1 item 4, schema/00 §9.3 item 5: a press whose handler releases
/// an input's focus and caret leaves them where its built-ins moved them;
/// the last values the lines gave do not overwrite those writes.
#[test]
fn a_press_that_releases_focus_and_the_caret_keeps_its_own_moves() {
    let mut engine = running_app(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $pin = true }\n\n  thing field\n    \
         geometry.size.width: 200\n    input.type: line\n    input.value: \"abcd\"\n    \
         interaction.focus.focused: $pin ? false : none\n    \
         input.selection: $pin ? { start: 1, end: 1 } : none\n    \
         interaction.pointer.press: set $pin = false\n\n  \
         thing focused\n    content.text.value: @field.interaction.focus.focused ? \"yes\" : \"no\"\n\n  \
         thing caret\n    content.text.value: \"{@field.input.selection.start}\"\n",
    );
    assert_eq!(shown(&mut engine, "focused"), text("no"));
    assert_eq!(shown(&mut engine, "caret"), text("1"));
    let field = engine.find("screens/app.dsn#app/field").unwrap();
    let bounds = bounds(&engine, field);
    let (x, y) = ((bounds.x + bounds.width - 4.0) as f32, (bounds.y + bounds.height / 2.0) as f32);
    click(&mut engine, 3.0, 1, x, y);
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(field));
    assert_eq!(shown(&mut engine, "focused"), text("yes"), "released, it keeps the press's focus");
    assert_eq!(shown(&mut engine, "caret"), text("4"), "and its caret at the pointer");
}

/// 07 §4.1 item 4, schema/00 §9.3 item 5: a wheel whose handler releases a
/// scroller's offset scrolls it from where it was, and the offset line's
/// last value does not overwrite that scroll.
#[test]
fn a_wheel_that_releases_the_offset_keeps_its_own_scroll() {
    let mut app = String::from(
        "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $pinned = true }\n\n  thing list\n    \
         geometry.size.width: 200\n    geometry.size.height: 100\n    scroll.scrollable: true\n    \
         scroll.offset: $pinned ? { x: 0, y: 100 } : none\n    \
         interaction.pointer.wheel: set $pinned = false\n",
    );
    for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        app.push_str(&format!(
            "\n    thing {name}\n      geometry.size.width: 100\n      geometry.size.height: 50\n"
        ));
    }
    let mut engine = running_app(&app);
    let list = engine.find("screens/app.dsn#app/list").unwrap();
    let a = engine.find("screens/app.dsn#app/list/a").unwrap();
    let top = bounds(&engine, list).y;
    assert_eq!(bounds(&engine, a).y, top - 100.0);
    engine.send(wheel_at(3.0, 1, (50.0, top as f32 + 50.0), (0.0, -70.0), Modifiers::default()));
    tick(&mut engine, 3.5);
    assert_eq!(bounds(&engine, a).y, top - 30.0, "released, the scroller took the wheel");
    assert_eq!(engine.pipeline.scroll[&list].fade.opacity(3.5), 1.0, "and shows its scrollbar");
    let geometry = engine.pipeline.geometry();
    let offset = engine.program.leaf(&geometry, list, crate::leaf!("scroll.offset"));
    assert_eq!(offset, pipeline::point_value(0.0, 30.0), "the engine holds the scrolled offset");
}
