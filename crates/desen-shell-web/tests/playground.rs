//! The MVP playground (docs/mvp.md) end to end and headless: its archive
//! loads into the engine behind the web shell, launches, and scripted
//! inputs drive it; every frame is rendered by the CPU renderer. The
//! frames are written to `target/engine-tests/` for looking at.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use desen_core::engine::Engine;
use desen_frame::{
    EnvironmentValues, Input, InputKind, KeyInput, KeyPhase, Launch, Message, MessageBody, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, SemanticsDiff, SemanticsNode, TextEvent,
    Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, ShellRequest, TickReport, decode_output, encode_message};

const W: u32 = 1280;
const H: u32 = 800;

fn archive() -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    desen_core::base::archive::archive_folder(&dir).unwrap().to_bytes()
}

fn environment() -> EnvironmentValues {
    let mut env = desen_core::engine::default_environment();
    env.viewport = Viewport { width: f64::from(W), height: f64::from(H), safe_area: env.viewport.safe_area };
    env
}

/// A playground driven through the web shell, with its clock.
struct Session {
    shell: Shell,
    t: f64,
    next_id: u64,
}

impl Session {
    fn start() -> Session {
        let engine = Engine::new();
        let mut shell = Shell::new(Box::new(engine), Box::new(Renderer::new()), Box::new(Renderer::new()));
        let Output::Load(result) = decode_output(shell.load(1.0, archive())).unwrap() else {
            panic!("a load result")
        };
        assert!(result.ok, "the playground loads: {:#?}", result.diagnostics);
        let launch = Launch {
            seed: 0x5eed,
            environment: environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        };
        shell.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
        let mut session = Session { shell, t: 3.0, next_id: 1 };
        let report = session.tick();
        assert!(report.frame.is_some(), "the first frame");
        session
    }

    fn tick(&mut self) -> TickReport {
        self.t += 16.0;
        match decode_output(self.shell.tick(self.t)).unwrap() {
            Output::Tick(report) => {
                assert!(
                    report.diagnostics.iter().all(|d| d.severity != desen_frame::Severity::Error),
                    "runtime errors: {:#?}",
                    report.diagnostics
                );
                report
            }
            other => panic!("a tick report, got {other:?}"),
        }
    }

    fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        let id = self.next_id;
        self.next_id += 1;
        // Inputs take the page's path: the wire format, decoded by the shell.
        let message = Message { t: self.t, body: MessageBody::Input(Input { id, kind }) };
        let output = decode_output(self.shell.send_encoded(&encode_message(&message))).unwrap();
        assert_eq!(output, Output::None);
    }

    fn pointer(&mut self, phase: PointerPhase, x: f32, y: f32) {
        let button = matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(PointerButton::Primary);
        let buttons = if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() };
        self.input(InputKind::Pointer(PointerInput {
            kind: phase,
            pointer: 1,
            pointer_type: PointerType::Mouse,
            button,
            buttons,
            position: Point { x, y },
            pressure: 0.0,
            modifiers: Modifiers::default(),
        }));
    }

    /// A click at a point, then a frame.
    fn click(&mut self, x: f32, y: f32) -> TickReport {
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.tick()
    }

    fn pixels(&self) -> &[u8] {
        self.shell.pixels()
    }

    fn save(&self, name: &str) {
        support::png::write(name, W, H, self.pixels());
    }
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

/// Pixels in a box darker than `threshold` on every channel.
fn ink(pixels: &[u8], x0: u32, y0: u32, x1: u32, y1: u32, threshold: u8) -> usize {
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, _] = pixel(pixels, x, y);
            if r < threshold && g < threshold && b < threshold {
                count += 1;
            }
        }
    }
    count
}

/// The semantics tree as a shell keeps it from the diffs (09 §5.9): adds,
/// then updates, then removals, each taking the nodes under it along.
#[derive(Default)]
struct Tree {
    nodes: std::collections::BTreeMap<String, SemanticsNode>,
    focus: Option<String>,
}

impl Tree {
    fn apply(&mut self, diff: &SemanticsDiff) {
        for node in &diff.add {
            assert!(self.nodes.insert(node.id.clone(), node.clone()).is_none(), "{} is new", node.id);
        }
        for node in &diff.update {
            assert!(self.nodes.insert(node.id.clone(), node.clone()).is_some(), "{} was there", node.id);
        }
        let mut gone = diff.remove.clone();
        while let Some(id) = gone.pop() {
            assert!(self.nodes.remove(&id).is_some(), "{id} is removed once");
            gone.extend(
                self.nodes.values().filter(|n| n.parent.as_deref() == Some(&id)).map(|n| n.id.clone()),
            );
        }
        self.focus = diff.focus.clone();
        // Every parent is a node, and siblings are numbered from 0.
        let mut indices: std::collections::BTreeMap<Option<&str>, Vec<u32>> = Default::default();
        for node in self.nodes.values() {
            if let Some(parent) = &node.parent {
                assert!(self.nodes.contains_key(parent), "{} hangs under {parent}", node.id);
            }
            indices.entry(node.parent.as_deref()).or_default().push(node.index);
        }
        for (parent, mut list) in indices {
            list.sort_unstable();
            assert!(list.iter().copied().eq(0..list.len() as u32), "children of {parent:?}: {list:?}");
        }
    }

    fn node(&self, id: &str) -> &SemanticsNode {
        self.nodes.get(id).unwrap_or_else(|| panic!("no semantics node {id}"))
    }

    /// A node's children in order.
    fn children(&self, id: &str) -> Vec<&SemanticsNode> {
        let mut list: Vec<&SemanticsNode> =
            self.nodes.values().filter(|n| n.parent.as_deref() == Some(id)).collect();
        list.sort_by_key(|n| n.index);
        list
    }
}

fn state<'n>(node: &'n SemanticsNode, name: &str) -> Option<&'n str> {
    node.states.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// The playground driven on the engine directly, to find things by their
/// runtime identity; frames go through the same CPU renderer.
struct Direct {
    engine: Engine,
    renderer: Renderer,
    pixels: Vec<u8>,
    t: f64,
    next_id: u64,
    /// What the engine asked the shell to store, as a shell keeps it.
    stored: std::collections::BTreeMap<[u8; 32], Vec<u8>>,
    /// The semantics tree the diffs built; `None` where a test leaves the
    /// shell's side out.
    tree: Option<Tree>,
}

const ROOT: &str = "screens/playground.dsn#playground";

impl Direct {
    fn start() -> Direct {
        Direct::start_with(Vec::new())
    }

    /// A launch with a storage snapshot (09 §4.3 item 3).
    fn start_with(storage: Vec<([u8; 32], Vec<u8>)>) -> Direct {
        let mut engine = Engine::new();
        let load = desen_frame::Load { archive: archive(), hash: None, bindings: None };
        let reply = engine.send(Message { t: 1.0, body: MessageBody::Load(load) });
        assert!(matches!(reply, desen_core::engine::Reply::Load(ref r) if r.ok), "{reply:?}");
        let launch = Launch {
            seed: 0x5eed,
            environment: environment(),
            storage,
            deep_link: None,
            cursors: Vec::new(),
        };
        engine.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
        let mut direct = Direct {
            engine,
            renderer: Renderer::new(),
            pixels: vec![0; (W * H * 4) as usize],
            t: 3.0,
            next_id: 1,
            stored: std::collections::BTreeMap::new(),
            tree: Some(Tree::default()),
        };
        direct.tick();
        direct
    }

    fn tick(&mut self) -> desen_frame::TickOutput {
        self.t += 16.0;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Tick });
        let desen_core::engine::Reply::Tick(out) = reply else { panic!("a tick answers with a tick") };
        let errors: Vec<_> =
            out.diagnostics.iter().filter(|d| d.severity == desen_frame::Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        if let Some(frame) = &out.frame {
            self.renderer.render(frame, &mut self.pixels).unwrap();
        }
        for request in &out.requests {
            if let desen_frame::Request::StorageWrite { key, value } = request {
                self.stored.insert(*key, value.clone());
            }
        }
        if let (Some(tree), Some(diff)) = (&mut self.tree, &out.semantics) {
            tree.apply(diff);
        }
        *out
    }

    fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        let id = self.next_id;
        self.next_id += 1;
        self.engine.send(Message { t: self.t, body: MessageBody::Input(Input { id, kind }) });
    }

    fn pointer(&mut self, phase: PointerPhase, x: f32, y: f32) {
        let button = matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(PointerButton::Primary);
        let buttons = if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() };
        self.input(InputKind::Pointer(PointerInput {
            kind: phase,
            pointer: 1,
            pointer_type: PointerType::Mouse,
            button,
            buttons,
            position: Point { x, y },
            pressure: 0.0,
            modifiers: Modifiers::default(),
        }));
    }

    fn click(&mut self, x: f32, y: f32) -> desen_frame::TickOutput {
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.tick()
    }

    fn wheel(&mut self, x: f32, y: f32, dy: f32) -> desen_frame::TickOutput {
        self.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.tick()
    }

    fn key(&mut self, name: &str) {
        self.key_with(name, Modifiers::default());
    }

    fn key_with(&mut self, name: &str, modifiers: Modifiers) {
        for kind in [KeyPhase::Down, KeyPhase::Up] {
            self.input(InputKind::Key(KeyInput {
                kind,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers,
                clipboard: None,
            }));
        }
    }

    /// A ctrl chord: the text-editing shortcuts of the default environment,
    /// a Linux one (schema/03 I3).
    fn ctrl(&mut self, name: &str) {
        self.key_with(name, Modifiers { ctrl: true, ..Modifiers::default() });
    }

    /// The first listed thing whose identity passes `test`.
    fn find(&self, test: impl Fn(&str) -> bool) -> Option<u64> {
        let things: Vec<u64> = self.engine.pipeline().things().collect();
        things.into_iter().find(|&t| self.engine.identity(t).is_some_and(|i| test(&i)))
    }

    fn center(&self, thing: u64) -> (f32, f32) {
        let b = self.engine.bounds(thing).expect("laid out");
        ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
    }

    fn save(&self, name: &str) {
        support::png::write(name, W, H, &self.pixels);
    }

    fn tree(&self) -> &Tree {
        self.tree.as_ref().expect("the semantics tree is kept")
    }

    /// The Add tool, then a click on the canvas at a viewport point: a
    /// newborn there, selected.
    fn add_thing(&mut self, x: f32, y: f32) {
        let add = self.engine.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
        let (ax, ay) = self.center(add);
        self.click(ax, ay);
        self.click(x, y);
        self.tick();
    }

    /// The field of the Properties row whose path is `path`, scrolled into
    /// the window.
    fn row_field(&mut self, path: &str) -> u64 {
        let suffix = format!("{path}\"]/.field");
        let field_of = |p: &Direct| p.find(|i| i.contains("/properties-panel/row[") && i.ends_with(&suffix));
        let mut field = field_of(self).unwrap_or_else(|| panic!("the {path} row"));
        for _ in 0..40 {
            let b = self.engine.bounds(field).unwrap();
            if b.y > 100.0 && b.y + b.height < 700.0 {
                break;
            }
            let step = (b.y - 300.0).clamp(-600.0, 600.0) as f32;
            self.wheel(1100.0, 400.0, step);
            field = field_of(self).expect("the row stays mounted");
        }
        field
    }

    /// Clicks the field of the `path` row and types `text` into it,
    /// without committing.
    fn type_into(&mut self, path: &str, text: &str) -> u64 {
        let field = self.row_field(path);
        let (x, y) = self.center(field);
        self.click(x, y);
        assert_eq!(self.engine.focused(), Some(field), "the {path} field has focus");
        self.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
        self.tick();
        field
    }

    /// Types `text` into the `path` row and commits it with Enter.
    fn assign(&mut self, path: &str, text: &str) {
        self.type_into(path, text);
        self.key("Enter");
        self.tick();
        self.tick();
    }

    /// The Layers rows, in tree order.
    fn layer_rows(&self) -> Vec<u64> {
        let things: Vec<u64> = self.engine.pipeline().things().collect();
        things
            .into_iter()
            .filter(|&t| {
                self.engine
                    .identity(t)
                    .is_some_and(|i| i.contains("/layers-panel/layer[") && i.ends_with(']'))
            })
            .collect()
    }

    /// Every thing of the Properties rows with its identity.
    fn row_things(&self) -> Vec<(u64, String)> {
        let things: Vec<u64> = self.engine.pipeline().things().collect();
        things
            .into_iter()
            .filter_map(|t| {
                let identity = self.engine.identity(t)?;
                identity.contains("/properties-panel/row[").then(|| (t, identity.to_string()))
            })
            .collect()
    }

    /// The value the field of the `path` row shows, as the semantics tree
    /// reads it.
    fn field_value(&self, path: &str) -> Option<String> {
        self.tree().node(&format!("{ROOT}/properties-panel/row[\"{path}\"]/.field")).value.clone()
    }

    /// Ticks until the frame no longer changes: scrollbars have faded and
    /// nothing is due.
    fn settle(&mut self) {
        for _ in 0..200 {
            let out = self.tick();
            if out.frame.is_none() && out.schedule.due.is_none() && !out.schedule.vsync {
                return;
            }
        }
        panic!("the frame never settled");
    }
}

/// Two newborns labelled through their Properties rows, the second one
/// selected; the centers of their Layers rows.
fn two_labelled_things(p: &mut Direct) -> [(f32, f32); 2] {
    p.add_thing(500.0, 300.0);
    p.assign("identity.metadata", "{ label: \"First\" }");
    p.add_thing(700.0, 500.0);
    p.assign("identity.metadata", "{ label: \"Second\" }");
    let rows = p.layer_rows();
    assert_eq!(rows.len(), 2, "two Layers rows");
    [p.center(rows[0]), p.center(rows[1])]
}

/// The Properties rows are keyed by their path: a new selection keeps them
/// mounted, and the panel then draws, and reads in the semantics tree,
/// exactly as it does when it opens on that thing.
#[test]
fn a_new_selection_keeps_the_rows_and_draws_like_a_fresh_panel() {
    let mut p = Direct::start();
    let [first, _] = two_labelled_things(&mut p);
    let rows = p.row_things();
    assert!(rows.len() > 300, "{}", rows.len());
    assert_eq!(p.field_value("identity.metadata").as_deref(), Some("{ label: \"Second\" }"));
    // A pointer move after the click is a task of its own: it lets the
    // inputs catch up with values written from outside (schema/03 I6).
    p.click(first.0, first.1);
    p.pointer(PointerPhase::Move, first.0, first.1);
    p.settle();
    assert_eq!(p.row_things(), rows, "no row remounted");
    assert_eq!(p.field_value("identity.metadata").as_deref(), Some("{ label: \"First\" }"));
    p.save("playground-switched");
    // The same document at a new launch, where the click opens the panel.
    let mut opened = Direct::start_with(p.stored.clone().into_iter().collect());
    opened.click(first.0, first.1);
    opened.pointer(PointerPhase::Move, first.0, first.1);
    opened.settle();
    opened.save("playground-opened");
    assert!(p.pixels == opened.pixels, "the switched panel draws as an opened one");
    assert_eq!(p.tree().nodes, opened.tree().nodes);
    assert_eq!(p.tree().focus, opened.tree().focus);
}

/// Text typed on one thing and not committed goes to that thing when a
/// click selects another, because the commit comes before the press
/// (06 §9.3 item 4). The row keeps nothing of it on the other thing: undo
/// there cannot bring it back.
#[test]
fn typed_text_goes_to_its_own_thing_when_another_is_selected() {
    let mut p = Direct::start();
    let [first, second] = two_labelled_things(&mut p);
    p.click(first.0, first.1);
    p.type_into("content.text.value", "\"Typed\"");
    p.click(second.0, second.1);
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""), "the second thing has no text");
    let field = p.row_field("content.text.value");
    let (x, y) = p.center(field);
    p.click(x, y);
    assert_eq!(p.engine.focused(), Some(field));
    p.ctrl("z");
    p.ctrl("z");
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""), "no history of the first thing");
    p.key("Enter");
    p.tick();
    p.click(first.0, first.1);
    p.tick();
    p.save("playground-typed-first");
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Typed\""));
    assert!(ink(&p.pixels, 490, 290, 570, 330, 0x60) > 30, "Typed on the canvas");
    p.click(second.0, second.1);
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""), "the second thing still has none");
}

/// An error belongs to the thing whose value was rejected: another
/// selection shows none, and nothing was assigned to bring it back.
#[test]
fn an_error_stays_with_the_thing_it_was_made_on() {
    let mut p = Direct::start();
    let [first, second] = two_labelled_things(&mut p);
    // Unquoted `Hello` is an error (docs/mvp.md).
    p.assign("content.text.value", "Hello");
    let error = |p: &Direct| p.find(|i| i.ends_with("/properties-panel/row[\"content.text.value\"]/.error"));
    assert!(error(&p).is_some(), "the row shows an error");
    p.click(first.0, first.1);
    p.tick();
    assert!(error(&p).is_none(), "none on the first thing");
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""));
    p.click(second.0, second.1);
    p.tick();
    assert!(error(&p).is_none(), "none back on the second thing");
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""));
}

/// A row's field keeps its own undo only while the value stays: a
/// selection that shows another value in between clears it (schema/03 I6),
/// so undo cannot bring back one thing's text on another thing that shows
/// the same value.
#[test]
fn undo_in_a_row_never_reaches_another_things_text() {
    let mut p = Direct::start();
    p.add_thing(500.0, 300.0);
    p.assign("content.text.value", "\"Same\"");
    p.add_thing(600.0, 400.0);
    p.assign("identity.metadata", "{ label: \"Between\" }");
    // The edited thing's text goes from "Old" to "Same" in the field.
    p.add_thing(700.0, 500.0);
    p.assign("content.text.value", "\"Old\"");
    p.ctrl("a");
    p.input(InputKind::Text(TextEvent::Insert { text: "\"Same\"".into() }));
    p.key("Enter");
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Same\""));
    // The field's own undo works while the value stays.
    p.ctrl("z");
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Old\""));
    p.ctrl("y");
    p.key("Enter");
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Same\""));
    let rows = p.layer_rows();
    assert_eq!(rows.len(), 3, "three Layers rows");
    let [same, between] = [p.center(rows[0]), p.center(rows[1])];
    p.click(between.0, between.1);
    p.click(same.0, same.1);
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Same\""));
    let field = p.row_field("content.text.value");
    let (x, y) = p.center(field);
    p.click(x, y);
    assert_eq!(p.engine.focused(), Some(field));
    p.ctrl("z");
    p.tick();
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Same\""), "no history to undo");
}

#[test]
fn add_a_thing_and_give_it_text_from_the_properties_panel() {
    let mut p = Direct::start();
    // The Add tool, then a click on the canvas drops a newborn there.
    let add = p.engine.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
    let (x, y) = p.center(add);
    p.click(x, y);
    p.save("playground-add-tool");
    assert_eq!(pixel(&p.pixels, x as u32 - 12, y as u32), [0x0D, 0x99, 0xFF, 255], "Add is active");
    // A point between pixels: the birth point is written in whole px.
    p.click(500.4, 300.6);
    p.tick();
    p.save("playground-newborn");
    let panel = p.engine.find(&format!("{ROOT}/properties-panel")).expect("the Properties panel opened");
    let panel_box = p.engine.bounds(panel).unwrap();
    assert_eq!((panel_box.x, panel_box.width), (960.0, 320.0));
    // The rows are copies of one `each` under a virtualizing panel: the
    // ones far below the window are culled (S7).
    let rows: Vec<u64> = p.engine.pipeline().things().collect();
    let culled = rows
        .iter()
        .filter(|&&t| {
            p.engine.identity(t).is_some_and(|i| i.contains("/properties-panel/row[") && !i.contains("/."))
        })
        .filter(|&&t| {
            let pipeline = p.engine.pipeline();
            pipeline.node_of(t).and_then(|n| pipeline.layout().node(n)).is_some_and(|n| n.culled)
        })
        .count();
    assert!(culled > 100, "most rows are culled: {culled}");
    // Scroll the panel to the `content.text.value` row, then click its field.
    let field = p.row_field("content.text.value");
    p.save("playground-panel-scrolled");
    let (fx, fy) = p.center(field);
    p.click(fx, fy);
    assert_eq!(p.engine.focused(), Some(field), "the field has focus");
    p.input(InputKind::Text(TextEvent::Insert { text: "\"Hello\"".into() }));
    p.tick();
    p.save("playground-typed");
    p.key("Enter");
    p.tick();
    p.tick();
    p.save("playground-committed");
    // The canvas shows the text where the newborn was dropped.
    assert!(ink(&p.pixels, 490, 290, 560, 330, 0x60) > 30, "Hello on the canvas");
    // The document went to storage; the next launch starts from it
    // (04 §3, 09 §5.5).
    assert!(!p.stored.is_empty(), "the document is stored");
    let blob: String = p.stored.values().map(|v| String::from_utf8_lossy(v).into_owned()).collect();
    for key in ["geometry.position.x", "geometry.position.y"] {
        let pair = format!("[\"{key}\",");
        let at = blob.find(&pair).unwrap_or_else(|| panic!("{key} is stored: {blob}")) + pair.len();
        let number: f64 = blob[at..].split(']').next().and_then(|n| n.parse().ok()).expect("a number");
        assert_eq!(number.fract(), 0.0, "{key} is a whole px: {number}");
    }
    let again = Direct::start_with(p.stored.clone().into_iter().collect());
    again.save("playground-relaunched");
    assert!(ink(&again.pixels, 490, 290, 560, 330, 0x60) > 30, "Hello after a relaunch");
    assert!(again.engine.find(&format!("{ROOT}/properties-panel")).is_none(), "nothing is selected");
}

/// The semantics tree of the playground (09 §5.9; schema/05 A1–A4): the
/// toolbar and its tool buttons from the first frame, and the Properties
/// panel's heading and fields once a thing is selected.
#[test]
fn the_semantics_tree_names_the_toolbar_and_the_properties_panel() {
    let mut p = Direct::start();
    let toolbar_id = format!("{ROOT}/stage/toolbar");
    let toolbar = p.tree().node(&toolbar_id);
    assert_eq!(
        (toolbar.role.as_str(), toolbar.name.as_str(), toolbar.parent.as_deref()),
        ("toolbar", "", None)
    );
    let tools: Vec<(&str, &str, &str, Option<&str>)> = p
        .tree()
        .children(&toolbar_id)
        .into_iter()
        .map(|n| (n.id.as_str(), n.role.as_str(), n.name.as_str(), state(n, "pressed")))
        .collect();
    let add_id = format!("{toolbar_id}/tool[add]");
    let select_id = format!("{toolbar_id}/tool[select]");
    assert_eq!(
        tools,
        [
            (add_id.as_str(), "button", "Add", Some("false")),
            (select_id.as_str(), "button", "Select", Some("true")),
        ]
    );
    let add = p.tree().node(&add_id);
    assert_eq!(add.actions, ["activate"]);
    let thing = p.engine.find(&add_id).expect("the Add tool");
    let b = p.engine.bounds(thing).unwrap();
    assert_eq!(add.bounds, desen_frame::Rect::new(b.x as f32, b.y as f32, b.width as f32, b.height as f32));
    let pages = p.tree().node(&format!("{ROOT}/sidebar/pages-panel/title"));
    assert_eq!((pages.role.as_str(), pages.name.as_str()), ("heading", "Pages"));
    // A frame without changes sends no diff.
    assert_eq!(p.tick().semantics, None);
    // The Add tool: one diff presses it and releases Select.
    let (x, y) = p.center(thing);
    let out = p.click(x, y);
    let diff = out.semantics.expect("the tools changed");
    let updated: Vec<&str> = diff.update.iter().map(|n| n.id.as_str()).collect();
    assert!(updated.contains(&add_id.as_str()) && updated.contains(&select_id.as_str()), "{updated:?}");
    assert_eq!(state(p.tree().node(&add_id), "pressed"), Some("true"));
    assert_eq!(state(p.tree().node(&select_id), "pressed"), Some("false"));
    // A newborn on the canvas opens the Properties panel.
    p.click(500.0, 300.0);
    p.tick();
    let heading = p.tree().node(&format!("{ROOT}/properties-panel/title"));
    assert_eq!(
        (heading.role.as_str(), heading.name.as_str(), heading.parent.as_deref()),
        ("heading", "Properties", None)
    );
    let fields: Vec<&SemanticsNode> =
        p.tree().nodes.values().filter(|n| n.id.ends_with("content.text.value\"]/.field")).collect();
    assert_eq!(fields.len(), 1, "one content.text.value field");
    let field = fields[0];
    assert_eq!(
        (field.role.as_str(), field.name.as_str(), field.value.as_deref()),
        ("textbox", "content.text.value", Some(""))
    );
    assert_eq!(state(field, "readonly"), Some("false"));
    let names =
        p.tree().nodes.values().filter(|n| n.role == "static-text" && n.name == "content.text.value").count();
    assert_eq!(names, 1, "the row's path is a static text");
    // Adding went back to the Select tool.
    assert_eq!(state(p.tree().node(&select_id), "pressed"), Some("true"));
    // Typing into a field shown in the window changes its node's value, and
    // the focus is on it. At density 1 its bounds are in logical px.
    let field = p
        .tree()
        .nodes
        .values()
        .find(|n| n.role == "textbox" && n.bounds.y > 100.0 && n.bounds.y + n.bounds.height < 700.0)
        .expect("a field in the window")
        .clone();
    let (fx, fy) = (field.bounds.x + field.bounds.width / 2.0, field.bounds.y + field.bounds.height / 2.0);
    p.click(fx, fy);
    assert_eq!(p.tree().focus.as_deref(), Some(field.id.as_str()));
    p.input(InputKind::Text(TextEvent::Insert { text: "12".into() }));
    p.tick();
    assert_eq!(p.tree().node(&field.id).value.as_deref(), Some("12"), "{}", field.id);
}

/// Frame times of the real playground with a thing selected (every
/// assignable row mounted under the virtualizing panel), and of switching
/// the selection between two things. Run in release mode with
/// `--release -p desen-shell-web --test playground playground_times --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn playground_times() {
    let started = std::time::Instant::now();
    let mut p = Direct::start();
    println!("load, launch and first frame {:8.2} ms", started.elapsed().as_secs_f64() * 1000.0);
    // The core's frames only: keeping the semantics tree is the shell's.
    p.tree = None;
    let time = |p: &mut Direct, label: &str| {
        let start = std::time::Instant::now();
        let out = p.tick();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let things = p.engine.pipeline().things().count();
        println!("{label:<32} {ms:8.2} ms  {things} things  frame: {}", out.frame.is_some());
    };
    time(&mut p, "quiet frame");
    let add = p.engine.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
    let (x, y) = p.center(add);
    p.pointer(PointerPhase::Move, x, y);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Up, x, y);
    time(&mut p, "click Add");
    p.pointer(PointerPhase::Move, 500.0, 300.0);
    p.pointer(PointerPhase::Down, 500.0, 300.0);
    p.pointer(PointerPhase::Up, 500.0, 300.0);
    time(&mut p, "click the canvas (panel opens)");
    time(&mut p, "next frame");
    time(&mut p, "quiet frame");
    p.pointer(PointerPhase::Move, 700.0, 400.0);
    time(&mut p, "pointer move over the canvas");
    p.pointer(PointerPhase::Move, 710.0, 410.0);
    time(&mut p, "pointer move over the canvas");
    p.pointer(PointerPhase::Move, 720.0, 420.0);
    time(&mut p, "pointer move over the canvas");
    p.pointer(PointerPhase::Move, 1100.0, 200.0);
    time(&mut p, "pointer move into the panel");
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 1100.0, y: 400.0 },
        delta: Point { x: 0.0, y: 300.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers::default(),
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    time(&mut p, "wheel 300 px in the panel");
    let fields: Vec<u64> = p.engine.pipeline().things().collect();
    let field = fields
        .into_iter()
        .filter(|&t| {
            p.engine
                .identity(t)
                .is_some_and(|i| i.contains("/properties-panel/row[") && i.ends_with("/.field"))
        })
        .find(|&t| p.engine.bounds(t).is_some_and(|b| b.y > 200.0 && b.y < 600.0))
        .expect("a visible field");
    let (fx, fy) = p.center(field);
    p.pointer(PointerPhase::Down, fx, fy);
    p.pointer(PointerPhase::Up, fx, fy);
    time(&mut p, "click a field");
    p.input(InputKind::Text(TextEvent::Insert { text: "1".into() }));
    time(&mut p, "type a character");
    p.input(InputKind::Text(TextEvent::Insert { text: "2".into() }));
    time(&mut p, "type a character");
    p.key("Enter");
    time(&mut p, "Enter (commit)");
    // Two things with text, then the selection switches between them
    // through their Layers rows; the first frame after each click is timed.
    p.assign("content.text.value", "\"Hello\"");
    p.add_thing(700.0, 500.0);
    p.assign("content.text.value", "\"World\"");
    let mut switches = Vec::new();
    for i in 0..10 {
        let rows = p.layer_rows();
        assert_eq!(rows.len(), 2, "two Layers rows");
        let (x, y) = p.center(rows[i % 2]);
        p.pointer(PointerPhase::Move, x, y);
        p.pointer(PointerPhase::Down, x, y);
        p.pointer(PointerPhase::Up, x, y);
        let start = std::time::Instant::now();
        p.tick();
        switches.push(start.elapsed().as_secs_f64() * 1000.0);
        p.tick();
    }
    switches.sort_by(f64::total_cmp);
    let things = p.engine.pipeline().things().count();
    println!(
        "{:<32} {:8.2} ms  {things} things  (min {:.2}, max {:.2} of {})",
        "switch the selection (median)",
        switches[switches.len() / 2],
        switches[0],
        switches[switches.len() - 1],
        switches.len()
    );
}

/// Frame times of selection switches between two things through their
/// Layers rows: each switch re-keys every Properties row, so the panel's
/// ~1,200 row things unmount and mount again. Run in release mode with
/// `--release -p desen-shell-web --test playground playground_switch_times
/// -- --ignored --nocapture`.
#[test]
#[ignore]
fn playground_switch_times() {
    let mut p = Direct::start();
    p.tree = None;
    let add = p.engine.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
    // Two things, each with a property: a thing without one lives only
    // while it is selected.
    for (x, y) in [(500.0, 300.0), (620.0, 450.0)] {
        let (ax, ay) = p.center(add);
        p.click(ax, ay);
        p.click(x, y);
        p.tick();
        p.wheel(1100.0, 400.0, 300.0);
        let field = p
            .engine
            .pipeline()
            .things()
            .filter(|&t| {
                p.engine
                    .identity(t)
                    .is_some_and(|i| i.contains("/properties-panel/row[") && i.ends_with("/.field"))
            })
            .find(|&t| p.engine.bounds(t).is_some_and(|b| b.y > 200.0 && b.y < 600.0))
            .expect("a visible field");
        let (fx, fy) = p.center(field);
        p.click(fx, fy);
        p.input(InputKind::Text(TextEvent::Insert { text: "1".into() }));
        p.tick();
        p.key("Enter");
        p.tick();
    }
    let rows: Vec<u64> = p
        .engine
        .pipeline()
        .things()
        .filter(|&t| {
            p.engine.identity(t).is_some_and(|i| i.contains("/layers-panel/layer[") && i.ends_with(']'))
        })
        .collect();
    assert_eq!(rows.len(), 2, "a Layers row per thing");
    let points: Vec<(f32, f32)> = rows.iter().map(|&row| p.center(row)).collect();
    let mut times = Vec::new();
    for switch in 0..20 {
        let (x, y) = points[switch % 2];
        p.pointer(PointerPhase::Move, x, y);
        p.pointer(PointerPhase::Down, x, y);
        p.pointer(PointerPhase::Up, x, y);
        let start = std::time::Instant::now();
        p.tick();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        p.tick();
    }
    let things = p.engine.pipeline().things().count();
    times.sort_by(f64::total_cmp);
    println!(
        "selection switch: median {:8.2} ms  min {:8.2} ms  max {:8.2} ms  {things} things",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1],
    );
}

#[test]
fn the_playground_launches_and_draws_its_panels() {
    let session = Session::start();
    session.save("playground-launch");
    let pixels = session.pixels();
    assert_eq!(pixel(pixels, 200, 600), [0xF7, 0xF7, 0xF7, 255], "the sidebar");
    assert_eq!(pixel(pixels, 239, 600), [0xE3, 0xE3, 0xE3, 255], "the sidebar's end border");
    assert_eq!(pixel(pixels, 700, 300), [0xED, 0xED, 0xED, 255], "the canvas");
    assert!(ink(pixels, 16, 8, 80, 30, 0xB0) > 20, "the Pages title");
    assert!(ink(pixels, 16, 30, 80, 55, 0x60) > 20, "the Page 1 row");
}

/// Through the web shell's wire format: the Add tool (bottom center of the
/// canvas), then a click on the canvas opens the Properties panel.
#[test]
fn clicks_through_the_web_shell_open_the_properties_panel() {
    let mut session = Session::start();
    assert_eq!(pixel(session.pixels(), 964, 400), [0xED, 0xED, 0xED, 255], "no panel yet");
    let report = session.click(727.0, 763.0);
    assert!(report.inputs.iter().any(|i| i.consumed), "the press reached the tool: {:?}", report.inputs);
    assert!(
        report
            .requests
            .iter()
            .any(|r| matches!(r, ShellRequest::Cursor { kind: desen_frame::Cursor::Pointer, .. })),
        "the tool shows the pointer cursor: {:?}",
        report.requests
    );
    let report = session.click(500.0, 300.0);
    assert!(report.frame.is_some());
    session.tick();
    session.save("playground-shell-panel");
    assert_eq!(pixel(session.pixels(), 964, 400), [0xF7, 0xF7, 0xF7, 255], "the Properties panel");
    assert!(ink(session.pixels(), 16, 120, 80, 142, 0x60) > 20, "the Layers row of the newborn");
}
