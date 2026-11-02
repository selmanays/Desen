//! Desen App (apps/desen-app/docs/version-1.md) end to end and headless: its archive
//! loads into the engine behind the web shell, launches, and scripted
//! inputs drive it; every frame is rendered by the CPU renderer. The
//! playground is an editor of its own package: it edits the open project
//! through the editor's commands (08 §8, §9). The frames are written to
//! `target/engine-tests/` for looking at.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "app_web/account.rs"]
mod account;
#[path = "app_web/ai.rs"]
mod ai;
#[path = "app_web/demo.rs"]
mod demo;
#[path = "app_web/file_store.rs"]
mod file_store;
#[path = "app_web/inline_names.rs"]
mod inline_names;
#[path = "support/instance_layers.rs"]
mod instance_layers;
#[path = "support/marks.rs"]
mod marks;
#[path = "app_web/new_project.rs"]
mod new_project;
mod playground_scenario;
#[path = "app_web/publication.rs"]
mod publication;
#[path = "app_web/publish.rs"]
mod publish;
#[path = "app_web/sidebar_names.rs"]
mod sidebar_names;
mod support;
#[path = "app_web/tokens.rs"]
mod tokens;

use playground_scenario::{EMPTY, SOURCE, drawn_identity, key, node, thing};

use desen_core::engine::Engine;
use desen_frame::{
    EnvironmentValues, Input, InputKind, KeyInput, KeyPhase, Launch, Message, MessageBody, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, SemanticsDiff, SemanticsNode, TextEvent,
    Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, TickReport, decode_output, encode_message};

const W: u32 = 1280;
const H: u32 = 800;

fn archive() -> Vec<u8> {
    archive_with(&[])
}

/// The playground's archive with more files. The editor opens the package
/// it runs as through the picker, so a fixture extending the playground shows its
/// extra pages too.
fn archive_with(extra: &[(&str, &str)]) -> Vec<u8> {
    use desen_core::base::archive::{Archive, Entry};
    let dir = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package"));
    let mut entries = desen_core::base::archive::archive_folder(&dir).unwrap().into_entries();
    entries.extend(
        extra.iter().map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() }),
    );
    Archive::from_entries(entries).unwrap().to_bytes()
}

/// A screen of a test package: smaller than its window, it shows the
/// viewport it reads and holds two instances of the playground's
/// `page-item`, a template with a thing inside.
const PROBE: (&str, &str) = (
    "pages/probe.dsn",
    "page probe\n  placements: { probe: { x: 40, y: 40 } }\n\nthing probe\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 200\n  layout.distribution.gap: 8\n  \
     layout.distribution.padding: 8\n  appearance.fill.color: #FFFFFF\n\n  thing size\n    \
     content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n\n  \
     thing first\n    current: true\n    label: \"first\"\n    structure.instance: page-item\n\n  \
     thing second\n    label: \"second\"\n    structure.instance: page-item\n",
);

const PROBE_ROOT: &str = "pages/probe.dsn#probe";

/// A screen of a test package that lays out freely: 600 × 400 px, white,
/// with a free gray `frame` at (300, 100), 200 × 200 px with 10 px of
/// padding.
const SKETCH: (&str, &str) = (
    "pages/sketch.dsn",
    "page sketch\n  placements: { sketch: { x: 40, y: 40 } }\n\nthing sketch\n  structure.screen: true\n  geometry.size.width: 600\n  geometry.size.height: 400\n  layout.flow: free\n  \
     appearance.fill.color: #FFFFFF\n\n  thing frame\n    geometry.position.x: 300\n    geometry.position.y: 100\n    \
     geometry.size.width: 200\n    geometry.size.height: 200\n    layout.flow: free\n    \
     layout.distribution.padding: 10\n    appearance.fill.color: #DDDDDD\n",
);

const SKETCH_ROOT: &str = "pages/sketch.dsn#sketch";

fn environment() -> EnvironmentValues {
    let mut env = desen_core::engine::default_environment();
    env.viewport = Viewport { width: f64::from(W), height: f64::from(H), safe_area: env.viewport.safe_area };
    env
}

/// A local box is unchanged by its ancestor's zoom. Reading that box back
/// into a size must settle, rather than shrinking by a rounding error on
/// every layout pass.
#[test]
fn local_size_feedback_settles_under_fractional_zoom() {
    use desen_core::base::archive::{Archive, Entry};
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage desen/space-test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: view\n",
        ),
        (
            "pages/home.dsn",
            "page home\n\nthing view\n  structure.screen: true\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  scroll.scrollable: true\n  scroll.axis: both\n  scroll.zoom.value: 0.1\n  scroll.zoom.min: 0.1\n  scroll.zoom.max: 8\n\n  thing box\n    geometry.size.width: self.geometry.space.bounds(local).width == 0 ? 320 : self.geometry.space.bounds(local).width\n    geometry.size.height: 58\n",
        ),
    ];
    let archive = Archive::from_entries(
        files
            .into_iter()
            .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut p = Direct::launch_in(archive, Vec::new(), environment());
    let settled = (0..5).any(|_| {
        let out = p.tick();
        out.frame.is_none() && !out.schedule.vsync && out.schedule.due.is_none()
    });
    assert!(settled, "local size feedback must settle");
    assert!(!p.reported.iter().any(|code| code == "R7205"), "{:?}", p.reported);
    let things: Vec<_> = p.engine.pipeline().things().collect();
    assert_eq!(things.len(), 2);
    let bounds = p.engine.bounds(things[1]).unwrap();
    assert_eq!(bounds.width, 32.0);
}

/// A playground driven through the web shell, with its clock.
struct Session {
    shell: Shell,
    t: f64,
    next_id: u64,
    cloud: Option<support::cloud::Cloud>,
}

struct ObservedCore {
    engine: Engine,
    tree: std::rc::Rc<std::cell::RefCell<Tree>>,
}

impl desen_shell_web::shell::Core for ObservedCore {
    fn send(&mut self, message: Message) -> desen_core::engine::Reply {
        let reply = self.engine.send(message);
        if let desen_core::engine::Reply::Tick(out) = &reply
            && let Some(diff) = &out.semantics
        {
            self.tree.borrow_mut().apply(diff);
        }
        reply
    }
}

impl Session {
    fn start() -> Session {
        let tree = std::rc::Rc::new(std::cell::RefCell::new(Tree::default()));
        let core = ObservedCore { engine: Engine::new(), tree: tree.clone() };
        let mut shell = Shell::new(Box::new(core), Box::new(Renderer::new()), Box::new(Renderer::new()));
        let chosen = archive();
        let bindings = support::cloud::bindings(&chosen);
        let mut cloud = bindings.as_ref().map(|_| support::cloud::Cloud::new());
        if let Some(cloud) = &mut cloud {
            cloud.seed(&chosen, "Fixture project");
        }
        let load = Message {
            t: 1.0,
            body: MessageBody::Load(desen_frame::Load { archive: chosen.clone(), hash: None, bindings }),
        };
        let Output::Load(result) = decode_output(shell.send(load)).unwrap() else { panic!("a load result") };
        assert!(result.ok, "the playground loads: {:#?}", result.diagnostics);
        let launch = Launch {
            seed: 0x5eed,
            environment: environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        };
        shell.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
        let mut session = Session { shell, t: 3.0, next_id: 1, cloud };
        let report = session.tick();
        assert!(report.frame.is_some(), "the first frame");
        if session.cloud.is_some() {
            let row = tree
                .borrow()
                .nodes
                .values()
                .find(|node| node.role == "button" && node.name == "Fixture project")
                .expect("the authenticated project's row")
                .clone();
            session.click(row.bounds.x + row.bounds.width / 2.0, row.bounds.y + row.bounds.height / 2.0);
            let panel = tree.borrow().node(&format!("{EDITOR_ROOT}/.sidebar/templates-panel")).bounds;
            for _ in 0..12 {
                let row = tree
                    .borrow()
                    .nodes
                    .values()
                    .find(|node| {
                        node.role == "button"
                            && node.name == "editor-workspace"
                            && node.id.starts_with(EDITOR_ROOT)
                    })
                    .expect("the authored editor template row")
                    .clone();
                if row.bounds.y >= panel.y && row.bounds.y + row.bounds.height <= panel.y + panel.height {
                    session
                        .click(row.bounds.x + row.bounds.width / 2.0, row.bounds.y + row.bounds.height / 2.0);
                    break;
                }
                session.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
                let middle = panel.y + panel.height / 2.0;
                session.input(InputKind::Wheel(desen_frame::WheelInput {
                    position: Point { x: panel.x + panel.width / 2.0, y: middle },
                    delta: Point { x: 0.0, y: row.bounds.y + row.bounds.height / 2.0 - middle },
                    unit: desen_frame::WheelUnit::Px,
                    modifiers: Modifiers::default(),
                    source: desen_frame::WheelSource::Mouse,
                    phase: None,
                    momentum: false,
                }));
                session.tick();
            }
            return session;
        }
        let picked = session.click(120.0, 60.0);
        let request = picked
            .requests
            .iter()
            .find_map(|request| match request {
                desen_shell::host::ShellRequest::Store {
                    id,
                    operation: desen_frame::StoreOperation::Open,
                    ..
                } => Some(*id),
                _ => None,
            })
            .expect("the Open project button requests a folder");
        session.t += 1.0;
        let reply =
            Message { t: session.t, body: MessageBody::Data(support::project::open_reply(request, &chosen)) };
        session.shell.send_encoded(&encode_message(&reply));
        session.tick();
        session
    }

    fn tick(&mut self) -> TickReport {
        let mut requests = Vec::new();
        for _ in 0..16 {
            let mut report = self.tick_once();
            let replies = self.cloud.as_mut().map_or_else(Vec::new, |cloud| {
                report
                    .requests
                    .iter()
                    .flat_map(|request| match request {
                        desen_shell::host::ShellRequest::Http(request) => {
                            cloud.respond_request(&desen_frame::Request::Http(request.clone()))
                        }
                        _ => Vec::new(),
                    })
                    .collect::<Vec<_>>()
            });
            requests.extend(report.requests.iter().cloned());
            if replies.is_empty() {
                report.requests = requests;
                return report;
            }
            for body in replies {
                self.t += 1.0;
                self.shell.send(Message { t: self.t, body });
            }
        }
        panic!("the fixture API did not settle");
    }

    fn tick_once(&mut self) -> TickReport {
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

/// A screen-space mark follows a world-space drawing through the camera.
/// The inverse/forward floating-point roundtrip may differ below one
/// billionth of a logical pixel; every rendered outline check stays exact.
fn assert_selection_box(
    actual: Option<desen_core::layout::Rect>,
    expected: Option<desen_core::layout::Rect>,
) {
    match (actual, expected) {
        (Some(a), Some(b)) => assert!(
            (a.x - b.x).abs() < 1e-9
                && (a.y - b.y).abs() < 1e-9
                && (a.width - b.width).abs() < 1e-9
                && (a.height - b.height).abs() < 1e-9,
            "selection outline {a:?} differs from selected Thing {b:?}"
        ),
        pair => assert_eq!(pair.0, pair.1),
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
    /// The codes of every runtime diagnostic the ticks reported, in order.
    reported: Vec<String>,
    /// Opt-in failure diagnostics from the existing public layout API.
    cloud: Option<support::cloud::Cloud>,
}

const ROOT: &str = "screens/playground.dsn#playground";
const EDITOR_ROOT: &str = "screens/playground.dsn#playground/editor";

/// The playground's root in its `in-use` example, which draws the editor
/// with a sample project open.
const IN_USE: &str = "templates/editor-workspace.dsn#editor-workspace[in-use]";

fn in_use_node(path: &str) -> String {
    format!("{IN_USE}/{path}")
}

fn in_use_node_of(identity: &str) -> String {
    format!("{IN_USE}{}", identity.strip_prefix(SOURCE).expect("a thing of the shared editor template"))
}

/// The root of the Properties panel's template page, by its document
/// identity.
const PANEL: &str = "templates/properties-panel.dsn#properties-panel";

/// The field of the Properties panel's Name row.
const NAME_FIELD: &str = "screens/playground.dsn#playground/editor/.properties-panel/.name/.field/text";

impl Direct {
    fn start() -> Direct {
        Direct::start_with(archive())
    }

    /// A launch of a package's archive with an empty storage.
    fn start_with(archive: Vec<u8>) -> Direct {
        Direct::launch(archive, Vec::new())
    }

    /// A new launch of the same package: a new engine, whose storage
    /// snapshot is what this one asked the shell to store (09 §4.3 item 3).
    fn relaunch(&self, archive: Vec<u8>) -> Direct {
        Direct::launch(archive, self.stored.clone().into_iter().collect())
    }

    fn launch(archive: Vec<u8>, storage: Vec<([u8; 32], Vec<u8>)>) -> Direct {
        Direct::launch_in(archive, storage, environment())
    }

    /// A launch in a window of the environment's size.
    fn launch_in(
        archive: Vec<u8>,
        storage: Vec<([u8; 32], Vec<u8>)>,
        environment: EnvironmentValues,
    ) -> Direct {
        let mut direct = Direct::launch_blank_in(archive.clone(), storage, environment);
        // Editing fixtures explicitly choose their source through the public picker flow.
        if direct.cloud.is_some() || direct.engine.find(OPEN_PROJECT).is_some() {
            direct.open_project(&archive);
        }
        direct
    }

    fn launch_blank_in(
        archive: Vec<u8>,
        storage: Vec<([u8; 32], Vec<u8>)>,
        environment: EnvironmentValues,
    ) -> Direct {
        Direct::launch_blank_with_bindings(archive, storage, environment, None)
    }

    fn launch_blank_with_bindings(
        archive: Vec<u8>,
        storage: Vec<([u8; 32], Vec<u8>)>,
        environment: EnvironmentValues,
        bindings: Option<Vec<u8>>,
    ) -> Direct {
        let cloud_bindings = support::cloud::bindings(&archive);
        let cloud = cloud_bindings.as_ref().map(|_| support::cloud::Cloud::new());
        Self::launch_blank_with_cloud(archive, storage, environment, bindings.or(cloud_bindings), cloud)
    }

    fn launch_blank_with_cloud(
        archive: Vec<u8>,
        storage: Vec<([u8; 32], Vec<u8>)>,
        environment: EnvironmentValues,
        bindings: Option<Vec<u8>>,
        cloud: Option<support::cloud::Cloud>,
    ) -> Direct {
        Self::launch_blank_at(archive, storage, environment, bindings, cloud, None)
    }

    fn launch_blank_at(
        archive: Vec<u8>,
        storage: Vec<([u8; 32], Vec<u8>)>,
        environment: EnvironmentValues,
        bindings: Option<Vec<u8>>,
        cloud: Option<support::cloud::Cloud>,
        deep_link: Option<String>,
    ) -> Direct {
        let mut engine = Engine::new();
        let load = desen_frame::Load { archive, hash: None, bindings };
        let reply = engine.send(Message { t: 1.0, body: MessageBody::Load(load) });
        assert!(matches!(reply, desen_core::engine::Reply::Load(ref r) if r.ok), "{reply:?}");
        let launch = Launch { seed: 0x5eed, environment, storage, deep_link, cursors: Vec::new() };
        engine.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
        let mut direct = Direct {
            engine,
            renderer: Renderer::new(),
            pixels: vec![0; (W * H * 4) as usize],
            t: 3.0,
            next_id: 1,
            stored: std::collections::BTreeMap::new(),
            tree: Some(Tree::default()),
            reported: Vec::new(),
            cloud,
        };
        direct.tick();
        direct
    }

    fn tick(&mut self) -> desen_frame::TickOutput {
        let mut requests = Vec::new();
        for _ in 0..16 {
            let mut out = self.tick_once();
            let replies = self.cloud.as_mut().map_or_else(Vec::new, |cloud| {
                out.requests.iter().flat_map(|request| cloud.respond_request(request)).collect::<Vec<_>>()
            });
            requests.extend(out.requests.iter().cloned());
            if replies.is_empty() {
                out.requests = requests;
                return out;
            }
            for body in replies {
                self.t += 1.0;
                self.engine.send(Message { t: self.t, body });
            }
        }
        panic!("the fixture API did not settle");
    }

    fn tick_once(&mut self) -> desen_frame::TickOutput {
        self.t += 16.0;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Tick });
        let desen_core::engine::Reply::Tick(out) = reply else { panic!("a tick answers with a tick") };
        let errors: Vec<_> =
            out.diagnostics.iter().filter(|d| d.severity == desen_frame::Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        self.reported.extend(out.diagnostics.iter().map(|d| d.code.clone()));
        if let Some(frame) = &out.frame {
            self.pixels.resize((frame.size.width * frame.size.height * 4) as usize, 0);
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

    /// A mouse wheel of `dy` px over a viewport point, then frames until
    /// the scroll has settled.
    fn wheel(&mut self, x: f32, y: f32, dy: f32) {
        self.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }

    /// A mouse wheel of `dy` px over a viewport point, then two frames: a
    /// focused field's caret keeps frames coming, so the scroll does not
    /// wait for them to settle.
    fn scroll(&mut self, x: f32, y: f32, dy: f32) {
        self.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.tick();
        self.tick();
    }

    /// The window resized to `width` × `height` px (07 §12), then one frame.
    fn resize(&mut self, width: u32, height: u32) {
        let mut viewport = environment().viewport;
        viewport.width = f64::from(width);
        viewport.height = f64::from(height);
        self.t += 1.0;
        let update = desen_frame::EnvironmentUpdate { viewport: Some(viewport), ..Default::default() };
        self.engine.send(Message { t: self.t, body: MessageBody::Environment(update) });
        self.pixels = vec![0; (width * height * 4) as usize];
        self.tick();
    }

    /// A viewport point `dx`, `dy` px into the canvas's space: the page is
    /// drawn in the canvas's own coordinates, the canvas unpanned.
    fn on_canvas(&self, dx: f64, dy: f64) -> (f32, f32) {
        let canvas = self
            .engine
            .bounds(self.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap())
            .unwrap();
        ((canvas.x + dx) as f32, (canvas.y + dy) as f32)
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

    /// The Layers rows, in tree order.
    fn layer_rows(&self) -> Vec<u64> {
        let things: Vec<u64> = self.engine.pipeline().things().collect();
        things
            .into_iter()
            .filter(|&t| {
                self.engine.identity(t).is_some_and(|i| {
                    i.contains("/layers-panel/layer[") && i.ends_with(']') && !i.contains("%40example%3A")
                })
            })
            .collect()
    }

    /// The Layers row of a document thing of the open page, with the
    /// Layers panel scrolled to show it, as a person scrolls to a row.
    fn layer_row(&mut self, identity: &str) -> u64 {
        let row = format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(identity));
        let file = identity.split_once('#').expect("a document Thing").0;
        if self.engine.find(&row).is_none() {
            let name = file.rsplit('/').next().unwrap().trim_end_matches(".dsn");
            self.press(self.page_row(name));
        }
        let row = self.engine.find(&row).unwrap_or_else(|| panic!("no Layers row for {identity}"));
        let panel = self.engine.bounds(part(self, "sidebar/layers-panel")).expect("laid out");
        // The editor's root fills the window.
        let window = self.engine.bounds(self.engine.find(ROOT).expect("the root")).expect("laid out");
        let (top, bottom) = (panel.y, (panel.y + panel.height).min(window.height));
        for i in 0..60 {
            let b = self.engine.bounds(row).expect("laid out");
            if b.y >= top && b.y + b.height <= bottom {
                break;
            }
            if i == 0 {
                // A pause before the first wheel, so it begins a new wheel
                // sequence rather than joining one latched to another
                // scroller (schema/03 S8).
                self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
            }
            let middle = (top + bottom) / 2.0;
            self.scroll(120.0, middle as f32, (b.y - middle).clamp(-600.0, 600.0) as f32);
        }
        let b = self.engine.bounds(row).expect("laid out");
        assert!(b.y >= top && b.y + b.height <= bottom, "the Layers row of {identity} is in view");
        row
    }

    /// The Pages row of a page, by its name.
    fn page_row(&self, name: &str) -> u64 {
        let row = format!("{EDITOR_ROOT}/.sidebar/pages-panel/page{}", key(name));
        self.engine
            .find(&row)
            .or_else(|| {
                self.engine.find(&format!("{EDITOR_ROOT}/.sidebar/templates-panel/template{}", key(name)))
            })
            .unwrap_or_else(|| panic!("no workspace row for {name}"))
    }

    /// Clicks the center of a thing, then a frame.
    fn reveal_sidebar_control(&mut self, thing: u64) {
        for name in ["pages-panel", "templates-panel", "project-panel", "layers-panel"] {
            let identity = format!("{EDITOR_ROOT}/.sidebar/{name}");
            if !self.engine.identity(thing).is_some_and(|i| {
                i.starts_with(&format!("{identity}/"))
                    || name == "project-panel" && i.starts_with(&format!("{EDITOR_ROOT}/project-controls/"))
            }) {
                continue;
            }
            let panel = self.engine.bounds(self.engine.find(&identity).unwrap()).unwrap();
            for i in 0..30 {
                let b = self.engine.bounds(thing).unwrap();
                if b.y >= panel.y + 2.0 && b.y + b.height <= panel.y + panel.height - 2.0 {
                    break;
                }
                if i == 0 {
                    self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
                }
                let x = (panel.x + panel.width / 2.0) as f32;
                let middle = (panel.y + panel.height / 2.0) as f32;
                self.scroll(x, middle, (b.y + b.height / 2.0) as f32 - middle);
            }
            let b = self.engine.bounds(thing).unwrap();
            assert!(
                b.y >= panel.y && b.y + b.height <= panel.y + panel.height,
                "the sidebar control is in view: {b:?}"
            );
        }
    }

    /// A standalone activation does not join a previous click sequence.
    fn press(&mut self, thing: u64) {
        self.begin_click_sequence();
        self.press_in_sequence(thing);
    }

    fn begin_click_sequence(&mut self) {
        self.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
        self.tick();
    }

    /// Clicks the center of a thing within the current click sequence.
    fn press_in_sequence(&mut self, thing: u64) {
        self.reveal_sidebar_control(thing);
        let (x, y) = self.center(thing);
        self.click(x, y);
        self.tick();
    }

    fn double_press(&mut self, thing: u64) {
        self.begin_click_sequence();
        self.press_in_sequence(thing);
        self.press_in_sequence(thing);
    }

    /// Activates an independent root through the App's caption, not its body.
    fn select_root_caption(&mut self, root: &str) {
        let (_, b) = example_name(self, root);
        self.click((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32);
        self.tick();
    }

    /// What the canvas draws for the canvas node `id` of the page whose
    /// root is `root`.
    fn drawn(&self, root: &str, id: &str) -> u64 {
        let identity = drawn_identity(root, id);
        self.engine
            .find(&identity)
            .or_else(|| {
                let board = format!("{}/", drawn_identity(root, root));
                let child = format!("/.child{}", key(id));
                self.engine.pipeline().things().find(|thing| {
                    self.engine
                        .identity(*thing)
                        .is_some_and(|identity| identity.starts_with(&board) && identity.ends_with(&child))
                })
            })
            .unwrap_or_else(|| panic!("nothing drawn at {identity}"))
    }

    /// Pan an authored example into the workspace through ordinary wheel input.
    fn show_example(&mut self, root: &str) {
        self.show_drawn(root, root);
    }

    fn show_drawn(&mut self, root: &str, node: &str) {
        let canvas = self.engine.bounds(part(self, "stage/workspace")).unwrap();
        let bounds = self.engine.bounds(self.drawn(root, node)).unwrap();
        self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        self.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point {
                x: (canvas.x + canvas.width / 2.0) as f32,
                y: (canvas.y + canvas.height / 2.0) as f32,
            },
            delta: Point { x: (bounds.x - canvas.x - 40.0) as f32, y: (bounds.y - canvas.y - 40.0) as f32 },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }

    /// The value the field of the `path` row shows, as the semantics tree
    /// reads it.
    fn field_value(&self, path: &str) -> Option<String> {
        self.row_value(path)
    }

    /// The text under the `path` row, when it shows one: why its value was
    /// not written.
    fn row_error(&self, path: &str) -> Option<String> {
        let error = format!("{}/.error", properties_row(path));
        self.tree().nodes.get(&error).map(|n| n.name.clone())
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

    /// The Add tool, then a click on the canvas at a viewport point.
    fn add_at(&mut self, x: f32, y: f32) {
        let add = self.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).expect("the Add tool");
        self.press(add);
        self.click(x, y);
        self.tick();
    }

    /// The field of the Properties row whose path is `path`, scrolled into
    /// the window.
    fn row_field(&mut self, path: &str) -> u64 {
        self.open_group(property_group(path));
        self.field(&format!("{}/.field/text", properties_row(path)))
    }

    /// Opens a Properties accordion through its real header, without
    /// changing the document or the group's state directly.
    fn open_group(&mut self, name: &str) {
        let header = self.group_header(name);
        if state(self.tree().node(&self.engine.identity(header).unwrap()), "expanded") != Some("true") {
            self.press(header);
        }
    }

    fn group_header(&mut self, name: &str) -> u64 {
        let identity = format!("{EDITOR_ROOT}/.properties-panel/.group{}/.header", key(name));
        let header = self.engine.find(&identity).unwrap_or_else(|| panic!("the {name} accordion"));
        let panel = self.engine.bounds(part(self, "properties-panel")).unwrap();
        let window = self.engine.bounds(self.engine.find(ROOT).unwrap()).unwrap();
        for i in 0..60 {
            let b = self.engine.bounds(header).expect("the header is laid out");
            if b.y >= 0.0 && b.y + b.height <= window.height {
                return header;
            }
            if i == 0 {
                self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
            }
            self.scroll(
                (panel.x + panel.width / 2.0) as f32,
                (window.height / 2.0) as f32,
                (b.y - 300.0).clamp(-600.0, 600.0) as f32,
            );
        }
        panic!("the {name} accordion header is not in view");
    }

    /// A Properties field by its identity, scrolled into the window. A
    /// focused field's caret keeps frames coming, so the scroll takes two
    /// frames rather than waiting to settle. A field laid out inside the
    /// window, the Name field at the panel's top among them, takes no
    /// wheel.
    fn field(&mut self, identity: &str) -> u64 {
        let mut field = self.engine.find(identity).unwrap_or_else(|| panic!("the field {identity}"));
        let panel = self.engine.bounds(part(self, "properties-panel")).unwrap();
        let window = self.engine.bounds(self.engine.find(ROOT).unwrap()).unwrap();
        for i in 0..60 {
            let b = self.engine.bounds(field).unwrap();
            if b.height > 0.0 && b.y >= 0.0 && b.y + b.height <= window.height - 100.0 {
                break;
            }
            if i == 0 {
                // A pause before the first wheel, so it begins a new wheel
                // sequence (schema/03 S8).
                self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
            }
            self.input(InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: (panel.x + panel.width / 2.0) as f32, y: (window.height / 2.0) as f32 },
                delta: Point { x: 0.0, y: (b.y - 300.0).clamp(-600.0, 600.0) as f32 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }));
            self.tick();
            self.tick();
            field = self.engine.find(identity).expect("the row stays mounted");
        }
        field
    }

    /// Replaces the text of the `path` row with `text` and commits it with
    /// Enter; an empty text clears the row.
    fn assign(&mut self, path: &str, text: &str) {
        let field = self.row_field(path);
        self.commit(field, text);
    }

    /// Replaces the text of the Name row with `text` and commits it with
    /// Enter.
    fn rename(&mut self, text: &str) {
        let field = self.field(NAME_FIELD);
        self.commit(field, text);
    }

    /// Replaces the text of a field with `text` and commits it with Enter.
    fn commit(&mut self, field: u64, text: &str) {
        self.reveal_sidebar_control(field);
        let (x, y) = self.center(field);
        self.click(x, y);
        assert_eq!(self.engine.focused(), Some(field), "the field has focus");
        // Select all: a ctrl chord in the default environment, a Linux one
        // (schema/03 I3).
        self.key_with("a", Modifiers { ctrl: true, ..Modifiers::default() });
        if text.is_empty() {
            self.key_with("Backspace", Modifiers::default());
        } else {
            self.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
        }
        self.key_with("Enter", Modifiers::default());
        self.tick();
        self.tick();
    }

    /// Whether the Layers row of a document thing is highlighted.
    fn highlighted(&self, identity: &str) -> Option<String> {
        let prefix = format!(
            "{EDITOR_ROOT}/.sidebar/layers-panel/layer[\"{}",
            desen_core::syntax::identity::escape(identity)
        );
        let states: Vec<_> = self
            .tree()
            .nodes
            .values()
            .filter(|n| {
                n.id.starts_with(&prefix)
                    && (n.id[prefix.len()..].starts_with("\"]")
                        || n.id[prefix.len()..].starts_with("%40example%3A"))
                    && n.id.ends_with(']')
            })
            .filter_map(|n| state(n, "selected"))
            .collect();
        if states.contains(&"true") { Some("true".into()) } else { states.first().map(|s| (*s).into()) }
    }

    /// The selection mark's box in the viewport, when it shows.
    fn mark(&self) -> Option<desen_core::layout::Rect> {
        let mark = self.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection"))?;
        let b = self.engine.bounds(mark).filter(|b| b.width > 2.0 && b.height > 2.0)?;
        // Handles can cover the outline of a very small selection.
        let corner = self.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]"));
        let handles_drawn = corner.and_then(|id| self.engine.bounds(id)).is_some_and(|b| self.outlined(b));
        (self.outlined(b) || handles_drawn).then_some(b)
    }

    /// Whether a 1 px blue or purple outline is drawn at the top and left edges of a
    /// viewport box. They are looked at near the top-left corner, which
    /// stays in sight when the box reaches past the canvas; a box whose
    /// corner is past the window's right or bottom edge shows none.
    fn outlined(&self, b: desen_core::layout::Rect) -> bool {
        let env = self.engine.environment();
        let width = (env.viewport.width * env.density).round() as u32;
        let height = (env.viewport.height * env.density).round() as u32;
        // An edge between pixels is spread over the two it touches.
        let blue = |x: u32, y: u32| {
            let at = ((y * width + x) * 4) as usize;
            let [r, g, b, _] = self.pixels[at..at + 4].try_into().unwrap();
            (b > 0xC0 && r < 0xA0 && g < 0xD0) || (r > g.saturating_add(12) && b > r.saturating_add(12))
        };
        let px = |value: f64| (value.max(0.0) * env.density) as u32;
        let (x, y) = (px(b.x), px(b.y));
        let along = (px(b.x + (b.width / 2.0).min(20.0)), px(b.y + (b.height / 2.0).min(20.0)));
        if along.0 + 1 >= width || along.1 + 1 >= height {
            return false;
        }
        // A patterned outline has gaps; inspect a short stretch of both edges.
        let top = (1..=px(b.width.min(40.0)))
            .any(|dx| x + dx < width && (blue(x + dx, y.saturating_sub(1)) || blue(x + dx, y)));
        let left = (1..=px(b.height.min(40.0)))
            .any(|dy| y + dy < height && (blue(x.saturating_sub(1), y + dy) || blue(x, y + dy)));
        top && left
    }

    /// Ticks until the frame no longer changes: scrollbars have faded and
    /// nothing is due.
    fn settle(&mut self) {
        let mut last_schedule = String::new();
        for index in 0..200 {
            let out = self.tick();
            if out.frame.is_none() && out.schedule.due.is_none() && !out.schedule.vsync {
                return;
            }
            if index == 199 {
                last_schedule = format!("{:?}", out.schedule);
            }
        }
        panic!(
            "the frame never settled: {last_schedule}; dirty {:?}; saveAfter {:?}; busy {:?}; focused {:?}; editing {:?}; page {}",
            self.engine.state(ROOT, "dirty"),
            self.engine.state(ROOT, "saveAfter"),
            self.engine.state(ROOT, "projectBusy"),
            self.engine.focused().and_then(|thing| self.engine.identity(thing)),
            self.engine
                .focused()
                .and_then(|thing| self.engine.identity(thing))
                .and_then(|id| self.engine.state(&id, "editing")),
            open_page(self)
        );
    }
}

/// Glyph pixels of a drawn text in the part of its box inside the window:
/// dark ones on the panels, light ones on the active Select tool's blue,
/// whose red channel is 0x0D, inside its rounded corners.
fn glyphs(p: &Direct, drawn: u64, text: &str) -> usize {
    let b = p.engine.bounds(drawn).expect("laid out");
    let (x0, y0) = (b.x as u32, b.y as u32);
    let (x1, y1) = (((b.x + b.width) as u32).min(W), ((b.y + b.height) as u32).min(H));
    if text == "Select" {
        (y0 + 6..y1.saturating_sub(6))
            .flat_map(|y| (x0 + 6..x1.saturating_sub(6)).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(&p.pixels, x, y)[0] > 0xC0)
            .count()
    } else {
        ink(&p.pixels, x0, y0, x1, y1, 0xB0)
    }
}

/// 08 §8.2 items 1–2: after choosing the package and its editor page, pages and templates are
/// listed by name with their files, and the canvas draws the editor's own
/// design from `expand`: its titles, and its toolbar once the canvas is
/// panned to it, show in the drawn things' own boxes. Nothing is selected
/// or stored.
#[test]
fn opening_the_app_package_draws_its_actual_design() {
    let mut p = Direct::start();
    p.settle();
    p.save("playground-launch");
    let names = [
        "login",
        "projects",
        "demo",
        "ai-panel",
        "ai-usage",
        "declaration-editor",
        "editor-workspace",
        "example-editor",
        "example-name",
        "layer-row",
        "node-view",
        "page-item",
        "playground",
        "project-history",
        "project-new",
        "project-publish",
        "properties-panel",
        "property-group",
        "property-row",
        "selection-handle",
        "selection-mark",
        "tool-button",
        "toolbar",
    ];
    let rows: Vec<(String, Option<String>)> = names
        .iter()
        .map(|name| {
            let row = p.engine.identity(p.page_row(name)).unwrap();
            let n = p.tree().node(&format!("{row}/.body/name"));
            (n.name.clone(), state(n, "current").map(str::to_string))
        })
        .collect();
    let expected: Vec<(String, Option<String>)> = [
        ("login", "false"),
        ("projects", "false"),
        ("demo", "false"),
        ("ai-panel", "false"),
        ("ai-usage", "false"),
        ("declaration-editor", "false"),
        ("editor-workspace", "true"),
        ("example-editor", "false"),
        ("example-name", "false"),
        ("layer-row", "false"),
        ("node-view", "false"),
        ("page-item", "false"),
        ("playground", "false"),
        ("project-history", "false"),
        ("project-new", "false"),
        ("project-publish", "false"),
        ("properties-panel", "false"),
        ("property-group", "false"),
        ("property-row", "false"),
        ("selection-handle", "false"),
        ("selection-mark", "false"),
        ("tool-button", "false"),
        ("toolbar", "false"),
    ]
    .iter()
    .map(|(name, current)| (name.to_string(), Some(current.to_string())))
    .collect();
    assert_eq!(rows, expected);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "nothing is selected");
    assert_eq!(p.mark(), None);
    assert_drawn_editor_opens_no_project(&p);
    p.show_example(IN_USE);
    for (id, text) in
        [("sidebar/pages-panel/header/title", "Pages"), ("sidebar/layers-panel/title", "Layers")]
    {
        let drawn = p.drawn(IN_USE, &in_use_node(id));
        assert!(p.engine.bounds(drawn).unwrap().x >= 240.0, "{id} is on the canvas");
        assert!(glyphs(&p, drawn, text) > 20, "{text} is drawn in its box");
    }
    let select = p.drawn(IN_USE, &in_use_node("stage/toolbar/.select"));
    p.wheel(700.0, 400.0, 250.0);
    assert!(p.engine.bounds(select).unwrap().y + 32.0 < f64::from(H), "the canvas panned");
    assert!(glyphs(&p, select, "Select") > 20, "Select is drawn in its box");
    assert!(p.stored.is_empty(), "nothing is stored");
}

/// Opening a project is an act of the running editor (08 §8.11). The main
/// authored example stays at login because canvas previews run no acts.
#[test]
fn the_drawn_editor_opens_no_project() {
    let mut p = Direct::start();
    let layers_before = layer_names(&p);
    p.settle();
    p.save("playground-drawn-editor");
    // The running editor opened its package: four pages, all authored templates and the editor
    // page's source things and the instance descendants in its examples are listed.
    assert_eq!(sidebar_rows(&p, "pages-panel/page"), 4);
    assert_eq!(sidebar_rows(&p, "templates-panel/template"), authored_template_names().len());
    assert_eq!(layer_names(&p), layers_before, "preview settling keeps the authored source rows");
    assert_drawn_editor_opens_no_project(&p);
    // No tick reported a runtime error, R7213 among them (`Direct::tick`).
    assert!(p.stored.is_empty());
}

fn authored_template_names() -> Vec<String> {
    let mut names = desen_core::base::archive::Archive::read(&archive())
        .unwrap()
        .into_entries()
        .into_iter()
        .filter_map(|entry| {
            entry
                .path
                .strip_prefix("templates/")
                .and_then(|path| path.strip_suffix(".dsn"))
                .filter(|name| !name.contains('/'))
                .map(str::to_owned)
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

/// The rows of a sidebar list: `pages-panel/page` or `layers-panel/layer`.
fn sidebar_rows(p: &Direct, of: &str) -> usize {
    let things: Vec<u64> = p.engine.pipeline().things().collect();
    let prefix = format!("{EDITOR_ROOT}/.sidebar/{of}[");
    let row = |i: &str| i.strip_prefix(&prefix).is_some_and(|rest| !rest.contains("]/"));
    things.into_iter().filter(|&t| p.engine.identity(t).is_some_and(|i| row(&i))).count()
}

/// The empty authored editor example has no project. Its lifecycle actions
/// never run on the canvas, so account requests and project loading stay inert.
fn assert_drawn_editor_opens_no_project(p: &Direct) {
    for path in ["sidebar", "stage"] {
        assert!(p.engine.find(&drawn_identity(EMPTY, &node(path))).is_some(), "the drawn {path} is authored");
    }
    assert!(p.engine.find(&drawn_identity(EMPTY, &node("properties-panel"))).is_none());
    let prefix = drawn_identity(EMPTY, &node("stage/workspace/board"));
    assert!(
        !p.engine
            .pipeline()
            .things()
            .any(|thing| p.engine.identity(thing).is_some_and(|id| id.starts_with(&prefix)))
    );
}

/// 08 §9.4, §8.2 item 4, §8.9: a click on the canvas selects the drawn
/// node; the overlay frames it, Layers highlights its source and Properties
/// shows the source's lines in writable rows. A click on an instance
/// selects its root and the next one enters it; a click outside the entered
/// scope goes back to level 0. The drawn editor has no instance with a
/// thing inside, so the probe page of a test package holds two.
#[test]
fn clicks_on_the_canvas_select_by_levels_and_show_the_lines() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    p.show_example(IN_USE);
    let title = thing("sidebar/pages-panel/header/title");
    let drawn = p.drawn(IN_USE, &in_use_node_of(&title));
    p.press(drawn);
    p.save("playground-select-title");
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    assert_eq!(p.highlighted(&title).as_deref(), Some("true"));
    assert_eq!(p.highlighted(&thing("sidebar")).as_deref(), Some("false"));
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Pages\""));
    assert_eq!(p.field_value("content.text.size").as_deref(), Some("var(ui-font-size.caption)"));
    let Some(desen_core::value::Value::List(nodes)) = p.engine.state(EDITOR_ROOT, "nodes") else {
        panic!("the editor exposes its actual canvas nodes")
    };
    let rendered = nodes
        .iter()
        .find(|node| {
            matches!(node, desen_core::value::Value::Record(fields)
                if fields.get("id") == Some(&desen_core::value::Value::text(&in_use_node_of(&title))))
        })
        .unwrap();
    let desen_core::value::Value::Record(fields) = rendered else { panic!("a real canvas node") };
    let Some(desen_core::value::Value::Record(properties)) = fields.get("properties") else {
        panic!("the real rendered properties")
    };
    assert_eq!(
        properties.get("content.text.size"),
        Some(&desen_core::value::Value::Number(11.0)),
        "the caption token keeps the actual rendered text at 11 px"
    );
    let field = p.tree().node(&format!("{}/.field/text", properties_row("content.text.value")));
    assert_eq!(state(field, "readonly"), Some("false"));

    // The probe's `first` is an instance of page-item: the first click
    // selects its root; double-clicks enter one runtime child at a time.
    let row = p.page_row("probe");
    p.press(row);
    p.show_example(PROBE_ROOT);
    let first = format!("{PROBE_ROOT}/first");
    let root = p.drawn(PROBE_ROOT, &first);
    let name = p.drawn(PROBE_ROOT, &format!("{first}/.body/name/label"));
    p.press(name);
    assert_selection_box(p.mark(), p.engine.bounds(root));
    assert_eq!(p.highlighted(&first).as_deref(), Some("true"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("page-item"));
    p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
    p.press(name);
    assert_selection_box(p.mark(), p.engine.bounds(root));
    p.double_press(name);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &format!("{first}/.body"))));
    p.double_press(name);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &format!("{first}/.body/name"))));
    p.double_press(name);
    assert_selection_box(p.mark(), p.engine.bounds(name));
    // The edited node is the template's `name`, in another page's file.
    assert_eq!(p.field_value("input.value").as_deref(), Some("$text"));
    assert_eq!(
        p.field_value("interaction.pointer.click").as_deref(),
        Some("if $editing then stop"),
        "editing captures its own clicks"
    );
    assert_eq!(p.highlighted(&first).as_deref(), Some("false"));
    // Another instance's `name` is outside the entered scope: the click is
    // back at level 0 and selects that instance's root.
    let second = format!("{PROBE_ROOT}/second");
    p.press(p.drawn(PROBE_ROOT, &format!("{second}/.body/name/label")));
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &second)));
    // A plain thing outside the instance: level 0 too.
    let size = p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/size"));
    p.press(size);
    assert_selection_box(p.mark(), p.engine.bounds(size));
    assert!(p.field_value("content.text.value").is_some_and(|v| v.starts_with("\"{self.responsive")));
    assert!(p.stored.is_empty(), "selecting stores nothing");
}

/// 08 §9.3 item 6: the page's root is drawn on the canvas directly, 40 px
/// into the canvas's space, with no editor thing around it; it is a thing
/// whose caption selects it. Its authored size defines the
/// drawn screen's viewport. A click beside the root clears the selection.
#[test]
fn the_page_root_is_drawn_on_the_canvas_directly() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let canvas = p.engine.bounds(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap()).unwrap();
    let in_canvas = |b: desen_core::layout::Rect| (b.x - canvas.x, b.y - canvas.y, b.width, b.height);
    // The entry screen's example has its own authored dimensions.
    let board = format!("{EDITOR_ROOT}/.stage/workspace/board{}", key(EMPTY));
    let root = p.drawn(EMPTY, EMPTY);
    assert_eq!(p.engine.identity(root).as_deref(), Some(board.as_str()));
    assert_eq!(in_canvas(p.engine.bounds(root).unwrap()), (40.0, 40.0, 1440.0, 900.0));
    // Nothing of the editor's lies between the canvas and the drawn root.
    let under: Vec<String> = p
        .engine
        .pipeline()
        .things()
        .filter_map(|t| p.engine.identity(t).map(|i| i.to_string()))
        .filter(|i| {
            i.strip_prefix(&format!("{EDITOR_ROOT}/.stage/workspace/"))
                .is_some_and(|rest| !rest.contains('/'))
        })
        .collect();
    let in_use = format!("{EDITOR_ROOT}/.stage/workspace/board{}", key(IN_USE));
    assert_eq!(
        under,
        [board, in_use, format!("{EDITOR_ROOT}/.stage/workspace/overlay")],
        "each board and the App's label overlay are direct canvas children"
    );
    let (x, y) = p.on_canvas(20.0, 20.0);
    assert_eq!(pixel(&p.pixels, x as u32, y as u32), [0xED, 0xED, 0xED, 255], "the canvas around the root");

    // The probe reads its own 320 × 200 dimensions as its viewport.
    let row = p.page_row("probe");
    p.press(row);
    p.save("playground-probe-page");
    let root = p.drawn(PROBE_ROOT, PROBE_ROOT);
    assert_eq!(in_canvas(p.engine.bounds(root).unwrap()), (40.0, 40.0, 320.0, 200.0));
    let size = drawn_identity(PROBE_ROOT, &format!("{PROBE_ROOT}/size"));
    assert_eq!(p.tree().node(&size).name, "320x200");
    // Its empty body cannot select the independent root.
    let (x, y) = p.on_canvas(40.0 + 160.0, 40.0 + 190.0);
    p.click(x, y);
    p.tick();
    assert_eq!(p.mark(), None);
    p.select_root_caption(PROBE_ROOT);
    assert_selection_box(p.mark(), p.engine.bounds(root));
    assert_eq!(p.highlighted(PROBE_ROOT).as_deref(), Some("true"));
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("320"));
    // Beside it the click hits no drawn node.
    let (x, y) = p.on_canvas(40.0 + 400.0, 40.0 + 100.0);
    p.click(x, y);
    p.tick();
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "the selection is cleared");
    assert_eq!(p.mark(), None);

    // A template's root keeps its own size.
    let row = p.page_row("tool-button");
    p.press(row);
    let root = "templates/tool-button.dsn#tool-button[inactive]";
    let b = in_canvas(p.engine.bounds(p.drawn(root, root)).unwrap());
    assert_eq!((b.0, b.1, b.3), (40.0, 40.0, 32.0));
    assert!(b.2 > 40.0 && b.2 < 120.0, "as wide as its label: {b:?}");
}

/// The drawing's dimensions and responsive readouts follow the authored
/// Screen size, including a UI edit, while the camera follows the window.
#[test]
fn a_screen_uses_its_authored_size_and_environment_after_resize() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let row = p.page_row("probe");
    p.press(row);
    let drawn = |p: &Direct| {
        let workspace = p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap();
        let canvas = p.engine.bounds(workspace).unwrap();
        let b = p.engine.bounds(p.drawn(PROBE_ROOT, PROBE_ROOT)).unwrap();
        let size = drawn_identity(PROBE_ROOT, &format!("{PROBE_ROOT}/size"));
        ((b.width, b.height), (canvas.width, canvas.height), p.tree().node(&size).name.clone())
    };
    let (size, camera, text) = drawn(&p);
    assert_eq!(size, (320.0, 200.0));
    assert_eq!(text, "320x200");
    p.resize(1000, 700);
    let (size, smaller_camera, text) = drawn(&p);
    assert!(smaller_camera.0 < camera.0 && smaller_camera.1 < camera.1);
    assert_eq!(size, (320.0, 200.0));
    assert_eq!(text, "320x200");
    p.select(PROBE_ROOT);
    let field = p.row_field("geometry.size.width");
    let field_id = p.engine.identity(field).unwrap();
    let row_id = field_id.strip_suffix("/.field/text").unwrap();
    assert_eq!(p.tree().node(&format!("{row_id}/.hint")).name, "length");
    p.assign("geometry.size.width", "480");
    p.assign("geometry.size.height", "260");
    let (size, _, text) = drawn(&p);
    assert_eq!(size, (480.0, 260.0));
    assert_eq!(text, "480x260");
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("480"));
}

/// The identities of the things the canvas holds directly: the boards that
/// draw the open page's roots, one for each example.
fn boards(p: &Direct) -> Vec<String> {
    let under = format!("{EDITOR_ROOT}/.stage/workspace/board[");
    p.engine
        .pipeline()
        .things()
        .filter_map(|t| p.engine.identity(t).map(|i| i.to_string()))
        .filter(|i| i.strip_prefix(&under).is_some_and(|rest| !rest.contains('/')))
        .collect()
}

const SELECTION_MARK: &str = "templates/selection-mark.dsn#selection-mark";

#[test]
fn canvas_selection_ignores_the_designs_pointer_passthrough() {
    let mut p = Direct::start();
    p.press(p.page_row("selection-mark"));
    let example = format!("{SELECTION_MARK}[frame]");
    let root = p.drawn(&example, &example);
    let b = p.engine.bounds(root).unwrap();
    for (x, y) in [(b.x + b.width / 2.0, b.y + b.height / 2.0), (b.x + b.width / 2.0, b.y)] {
        let empty = p.on_canvas(350.0, 250.0);
        p.click(empty.0, empty.1);
        assert_eq!(p.mark(), None);
        p.click(x as f32, y as f32);
        assert_selection_box(p.mark(), Some(b));
        assert_eq!(p.highlighted(&format!("{SELECTION_MARK}/outline")).as_deref(), Some("true"));
    }
}

#[test]
fn selection_handle_hover_covers_the_whole_square_on_a_template_page() {
    for density in [1.0, 2.0] {
        let mut env = environment();
        env.density = density;
        let mut p = Direct::launch_in(archive(), Vec::new(), env);
        p.press(p.page_row("selection-mark"));
        p.select(SELECTION_MARK);
        let mark = format!("{EDITOR_ROOT}/.stage/workspace/selection");
        for corner in ["top-left", "top-right", "bottom-left", "bottom-right"] {
            let handle = p.engine.find(&format!("{mark}/.corner[{corner}]")).unwrap();
            let b = p.engine.bounds(handle).unwrap();
            let center = (b.x + b.width / 2.0, b.y + b.height / 2.0);
            for (dx, dy) in [(0.0, 0.0), (-3.0, -3.0), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)] {
                p.pointer(PointerPhase::Move, (center.0 + dx) as f32, (center.1 + dy) as f32);
                p.settle();
                let x = (center.0 * density) as u32;
                let y = (center.1 * density) as u32;
                // The renderer produces physical pixels; the hover must persist over subsequent frames.
                let width = (f64::from(W) * density) as u32;
                let at = ((y * width + x) * 4) as usize;
                assert_eq!(
                    &p.pixels[at..at + 4],
                    &[0x97, 0x47, 0xFF, 0xFF],
                    "{corner}, ({dx}, {dy}), density {density}"
                );
            }
            // Moving off the square within the same gesture surface clears hover too.
            p.pointer(PointerPhase::Move, (center.0 + 6.0) as f32, center.1 as f32);
            p.settle();
            let width = (f64::from(W) * density) as u32;
            let at = (((center.1 * density) as u32 * width + (center.0 * density) as u32) * 4) as usize;
            assert_eq!(&p.pixels[at..at + 4], &[0xFF; 4], "{corner} clears hover, density {density}");
        }
    }
}

#[test]
fn selection_handles_are_template_instances_with_normal_and_hover_examples() {
    let mut p = Direct::start();
    p.press(p.page_row("selection-mark"));
    p.select(&format!("{SELECTION_MARK}/corner"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("selection-handle"));
    p.press(p.page_row("selection-handle"));
    let root = "templates/selection-handle.dsn#selection-handle";
    for (name, expected) in [("normal", [0xFF; 4]), ("hover", [0x0D, 0x99, 0xFF, 0xFF])] {
        let example = format!("{root}[{name}]");
        let handle = p.drawn(&example, &example);
        let (x, y) = p.center(handle);
        assert_eq!(pixel(&p.pixels, x as u32, y as u32), expected, "{name} is authored in the template");
    }
    p.select(root);
    p.assign("geometry.size", "12 * $pixelScale");
    for name in ["normal", "hover"] {
        let example = format!("{root}[{name}]");
        let b = p.engine.bounds(p.drawn(&example, &example)).unwrap();
        assert_eq!((b.width, b.height), (12.0, 12.0), "the designer edits both examples through Properties");
    }
}

/// 08 §9.5 items 1–2, §6.2 item 2: a page draws its root once for each
/// example, in example order, left to right, 80 px apart and their tops
/// aligned, with nothing of the editor's between or around them. Each
/// root's identity carries its example's name. The selection frame's own
/// page shows its `frame`, a 160 × 96 blue outline, and its `point`, an
/// 8 × 8 square; Layers lists the page's tree once.
#[test]
fn a_page_draws_each_example_side_by_side() {
    let mut p = Direct::start();
    let row = p.page_row("selection-mark");
    p.press(row);
    p.settle();
    p.save("playground-selection-mark-page");
    let (frame, hover, point) = (
        format!("{SELECTION_MARK}[frame]"),
        format!("{SELECTION_MARK}[hover]"),
        format!("{SELECTION_MARK}[point]"),
    );
    let board = |root: &str| format!("{EDITOR_ROOT}/.stage/workspace/board{}", key(root));
    assert_eq!(
        boards(&p),
        [
            board(&frame),
            board(&hover),
            board(&point),
            board(&format!("{SELECTION_MARK}[template]")),
            board(&format!("{SELECTION_MARK}[instance]")),
            board(&format!("{SELECTION_MARK}[instance-child]")),
            board(&format!("{SELECTION_MARK}[instance-child-hover]")),
        ]
    );
    let canvas = p.engine.bounds(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap()).unwrap();
    let in_canvas = |b: desen_core::layout::Rect| (b.x - canvas.x, b.y - canvas.y, b.width, b.height);
    let f = p.engine.bounds(p.drawn(&frame, &frame)).unwrap();
    let h = p.engine.bounds(p.drawn(&hover, &hover)).unwrap();
    let q = p.engine.bounds(p.drawn(&point, &point)).unwrap();
    assert_eq!(in_canvas(f), (40.0, 40.0, 160.0, 96.0));
    assert_eq!(in_canvas(h), (40.0 + 160.0 + 80.0, 40.0, 160.0, 96.0));
    assert_eq!(in_canvas(q), (40.0 + 2.0 * (160.0 + 80.0), 40.0, 8.0, 8.0));
    assert!(p.outlined(f) && p.outlined(h) && p.outlined(q), "all examples are drawn");
    // Between the roots and inside the frame, the plain canvas.
    for (x, y) in [(f.x + 80.0, f.y + 48.0), (f.x + f.width + 40.0, f.y + 4.0)] {
        assert_eq!(pixel(&p.pixels, x as u32, y as u32), [0xED, 0xED, 0xED, 255], "the canvas at ({x}, {y})");
    }
    assert_eq!(layer_names(&p), ["selection-mark", "outline", "corner"]);
    assert_eq!(p.mark(), None, "nothing is selected");
}

/// A template of a test package with two examples: `off`, white, and `on`,
/// yellow; each holds a `label`.
const CHIP: (&str, &str) = (
    "templates/chip.dsn",
    "thing chip\n  layout.distribution.padding: 8\n  appearance.fill.color: $on ? #FFD600 : #FFFFFF\n  \
     structure.template: true\n  structure.parameters: { $on: boolean = false }\n  \
     structure.example: [{ name: off }, { name: on, arguments: { on: true } }]\n\n  \
     thing label\n    content.text.value: \"chip\"\n",
);

const CHIP_ROOT: &str = "templates/chip.dsn#chip";

/// 08 §9.5 item 4, §9.4: a click selects the node in the example it hits,
/// and the frame is around that node alone. Both examples are drawn from
/// the same document things, so the edited node is the same (08 §8.2 item
/// 4); a click beside the roots selects nothing.
#[test]
fn a_click_selects_the_node_in_the_example_clicked() {
    let mut p = Direct::start_with(archive_with(&[CHIP]));
    let row = p.page_row("chip");
    p.press(row);
    let (off, on) = (format!("{CHIP_ROOT}[off]"), format!("{CHIP_ROOT}[on]"));
    let label_on = p.drawn(&on, &format!("{on}/label"));
    let label_off = p.drawn(&off, &format!("{off}/label"));
    let root_on = p.engine.bounds(p.drawn(&on, &on)).unwrap();
    assert_eq!(
        pixel(&p.pixels, root_on.x as u32 + 2, root_on.y as u32 + 2),
        [0xFF, 0xD6, 0x00, 255],
        "`on` is yellow"
    );
    p.press(label_on);
    p.save("playground-chip-on-label");
    assert_selection_box(p.mark(), p.engine.bounds(label_on));
    assert!(!p.outlined(p.engine.bounds(label_off).unwrap()), "and not around the label of `off`");
    assert_eq!(p.highlighted(&format!("{CHIP_ROOT}/label")).as_deref(), Some("true"));
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"chip\""));
    // The caption of `off` selects its root.
    let root_off = p.drawn(&off, &off);
    p.select_root_caption(&off);
    assert_selection_box(p.mark(), p.engine.bounds(root_off));
    assert_eq!(p.highlighted(CHIP_ROOT).as_deref(), Some("true"));
    // Beside both roots: nothing.
    p.click((root_on.x + root_on.width + 40.0) as f32, (root_on.y + 3.0) as f32);
    p.tick();
    assert_eq!(p.mark(), None);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "the selection is cleared");
}

/// 08 §9.5 item 4, §8.2 item 5: Layers shows the page's tree once, and its
/// row selects the thing's canvas node in the first example; the frame
/// follows the node, in that example alone.
#[test]
fn a_layers_row_selects_the_thing_in_the_first_example() {
    let mut p = Direct::start_with(archive_with(&[CHIP]));
    let row = p.page_row("chip");
    p.press(row);
    assert_eq!(layer_names(&p), ["chip", "label"]);
    let (off, on) = (format!("{CHIP_ROOT}[off]"), format!("{CHIP_ROOT}[on]"));
    p.select(&format!("{CHIP_ROOT}/label"));
    let first = p.drawn(&off, &format!("{off}/label"));
    let second = p.drawn(&on, &format!("{on}/label"));
    assert_selection_box(p.mark(), p.engine.bounds(first));
    assert!(!p.outlined(p.engine.bounds(second).unwrap()), "and not the second's");
    p.select(CHIP_ROOT);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(&off, &off)));
}

/// 08 §8.2 item 5, §9.5 item 4: a command keeps the selection in the
/// example it was made in. A row's command keeps the selected node; a
/// rename follows it under its new identity there, not in the first
/// example.
#[test]
fn a_command_keeps_the_selection_in_its_example() {
    let mut p = Direct::start_with(archive_with(&[CHIP]));
    let row = p.page_row("chip");
    p.press(row);
    let on = format!("{CHIP_ROOT}[on]");
    let label = p.drawn(&on, &format!("{on}/label"));
    p.press(label);
    p.assign("content.text.size", "20");
    let label = p.drawn(&on, &format!("{on}/label"));
    assert_selection_box(p.mark(), p.engine.bounds(label));
    p.rename("caption");
    let caption = p.drawn(&on, &format!("{on}/caption"));
    assert_selection_box(p.mark(), p.engine.bounds(caption));
    assert_eq!(p.highlighted(&format!("{CHIP_ROOT}/caption")).as_deref(), Some("true"));
    // The root of `on`, renamed with its page.
    let root = p.drawn(&on, &on);
    // The child's authored handle region covers this small root's padding.
    // Its example name selects the same root in the same example.
    let (_, b) = example_name(&p, &on);
    p.click((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(root));
    p.rename("badge");
    let badge = "templates/badge.dsn#badge[on]";
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(badge, badge)));
}

/// The example names the overlay shows, by the runtime identity of the
/// root each titles, with their boxes in the viewport.
fn example_names(p: &Direct) -> Vec<(String, desen_core::layout::Rect)> {
    let prefix = format!("{EDITOR_ROOT}/.stage/workspace/overlay/name");
    let things: Vec<u64> = p.engine.pipeline().things().collect();
    let mut names = Vec::new();
    for t in things {
        let Some(identity) = p.engine.identity(t).map(|i| i.to_string()) else { continue };
        if identity.strip_prefix(&prefix).is_some_and(|rest| rest.starts_with('[') && !rest.contains("]/")) {
            names.push((identity, p.engine.bounds(t).expect("laid out")));
        }
    }
    names
}

/// The overlay's name for the root `root`, and its box in the viewport.
fn example_name(p: &Direct, root: &str) -> (String, desen_core::layout::Rect) {
    let identity = format!("{EDITOR_ROOT}/.stage/workspace/overlay/name{}", key(root));
    let name = p.engine.find(&identity).unwrap_or_else(|| panic!("no name above {root}"));
    (p.tree().node(&identity).name.clone(), p.engine.bounds(name).expect("laid out"))
}

/// The label's text pixels; its box contains no bottom padding.
fn example_name_is_highlighted(p: &Direct, root: &str) -> bool {
    let (_, b) = example_name(p, root);
    (b.y as u32..(b.y + b.height) as u32)
        .flat_map(|y| (b.x as u32..(b.x + b.width) as u32).map(move |x| (x, y)))
        .any(|(x, y)| {
            let [r, g, b, _] = pixel(&p.pixels, x, y);
            b > 0xC0 && b > r.saturating_add(12) && b > g.saturating_add(12)
        })
}

/// Whether a name's box sits just above the top-left corner of a root's
/// box: its left edge on the root's, with its text ending 4 px above it.
fn above(name: desen_core::layout::Rect, root: desen_core::layout::Rect) -> bool {
    (name.x - root.x).abs() < 0.01 && (name.y + name.height + 4.0 - root.y).abs() < 0.01 && name.height > 0.0
}

const HOVER_SCENE: (&str, &str) = (
    "templates/hover-scene.dsn",
    "thing hover-scene\n  geometry.size.width: 160\n  geometry.size.height: 96\n  \
     appearance.fill.color: #FFFFFF\n  structure.template: true\n  \
     structure.example: [{ name: normal }]\n",
);

/// A root caption triggers its hover outline. Both marks paint outside,
/// and a passive hover instance leaves selection gestures and cursors intact.
#[test]
fn canvas_hover_and_selection_share_an_outside_outline_without_a_hand_cursor() {
    let mut p = Direct::start_with(archive_with(&[HOVER_SCENE]));
    p.press(p.page_row("hover-scene"));
    let root = "templates/hover-scene.dsn#hover-scene[normal]";
    let drawn = p.drawn(root, root);
    let outline = format!("{EDITOR_ROOT}/.stage/workspace/hover/.outline");
    assert!(p.engine.find(&outline).is_none());
    let (x, y) = p.center(part(&p, "stage/toolbar/.select"));
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    let (_, name) = example_name(&p, root);
    p.pointer(PointerPhase::Move, (name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    let out = p.tick();
    assert!(
        out.requests
            .iter()
            .any(|r| matches!(r, desen_frame::Request::Cursor { kind: desen_frame::Cursor::Default, .. })),
        "name cursor: {:?}",
        out.requests
    );
    assert!(example_name_is_highlighted(&p, root));
    assert!(p.mark().is_none(), "hover does not select");
    let b = p.engine.bounds(drawn).unwrap();
    assert_selection_box(p.engine.bounds(p.engine.find(&outline).unwrap()), Some(b));
    let purple = [0x97, 0x47, 0xFF, 255];
    let band = |p: &Direct, b: desen_core::layout::Rect, width: u32| {
        let (x, y) = ((b.x + b.width / 2.0) as u32, b.y as u32);
        for offset in 1..=width {
            assert_eq!(pixel(&p.pixels, x, y - offset), purple, "outside band {offset}");
        }
        assert_ne!(pixel(&p.pixels, x, y - width - 1), purple, "the band ends");
        assert_eq!(pixel(&p.pixels, x, y), [255; 4], "the Thing's interior is untouched");
    };
    band(&p, b, 2);
    p.click((name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    assert!(p.engine.find(&outline).is_some(), "hover stays beside selection");
    p.pointer(PointerPhase::Move, 700.0, 600.0);
    p.tick();
    assert!(p.engine.find(&outline).is_none());
    assert!(example_name_is_highlighted(&p, root), "selection keeps the name highlighted");
    band(&p, p.engine.bounds(drawn).unwrap(), 1);
    let (x, y) = p.center(drawn);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_none(), "the root body does not hover its caption");
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    band(&p, p.engine.bounds(drawn).unwrap(), 1);
    let (_, name) = example_name(&p, root);
    p.pointer(PointerPhase::Move, (name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    p.tick();
    assert!(p.engine.find(&outline).is_some());
    band(&p, p.engine.bounds(drawn).unwrap(), 2);
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover/.corner[top-left]")).is_none(),
        "hover has no handles"
    );
    p.save("canvas-hover-and-selection");
}

/// Scrolling hides hover, including moves between wheel packets and the
/// momentum tail. Only a fresh pointer movement after it ends restores hover.
#[test]
fn canvas_scroll_suppresses_hover_until_a_new_pointer_move() {
    let mut p = Direct::start_with(archive_with(&[HOVER_SCENE]));
    p.press(p.page_row("hover-scene"));
    let root = "templates/hover-scene.dsn#hover-scene[normal]";
    let drawn = p.drawn(root, root);
    let outline = format!("{EDITOR_ROOT}/.stage/workspace/hover/.outline");
    let caption = |p: &Direct| {
        let (_, name) = example_name(p, root);
        ((name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32)
    };
    let wheel = |p: &mut Direct, phase, momentum| {
        let (x, y) = caption(p);
        p.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: 4.0 },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Trackpad,
            phase,
            momentum,
        }));
        p.tick();
    };
    let (x, y) = caption(&p);
    p.click(x, y);
    assert!(p.engine.find(&outline).is_some());
    assert_selection_box(p.mark(), p.engine.bounds(drawn));

    wheel(&mut p, Some(desen_frame::GesturePhase::Begin), false);
    assert!(p.engine.find(&outline).is_none(), "scroll clears hover immediately");
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    let (x, y) = caption(&p);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_none(), "a move during scrolling cannot restore hover");
    wheel(&mut p, Some(desen_frame::GesturePhase::End), false);
    wheel(&mut p, None, true);
    let (x, y) = caption(&p);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_none(), "momentum keeps hover suppressed");

    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
    p.tick();
    assert!(p.engine.find(&outline).is_none(), "ending scroll alone does not restore hover");
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_none(), "an unchanged pointer position is not a new move");
    p.pointer(PointerPhase::Move, x + 1.0, y);
    p.tick();
    assert!(p.engine.find(&outline).is_some(), "a new move after scrolling restores hover");
    assert_selection_box(p.mark(), p.engine.bounds(drawn));

    p.scroll(x + 1.0, y, 4.0);
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
    p.tick();
    let (x, y) = caption(&p);
    p.pointer(PointerPhase::Move, 120.0, 400.0);
    p.tick();
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_some(), "returning from a panel is a new pointer move");

    p.scroll(x, y, 4.0);
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
    p.pointer(PointerPhase::Leave, x, y);
    p.tick();
    let (x, y) = caption(&p);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert!(p.engine.find(&outline).is_some(), "returning to the window restores hover on its first move");
}

/// A hover outline follows the actual transformed Thing, including after
/// camera movement; an axis-aligned enclosing box would fail this check.
#[test]
fn a_canvas_hover_outline_follows_rotation_scale_skew_and_camera_zoom() {
    let transformed = HOVER_SCENE.1.replace("  structure.template", "  geometry.transform.rotate: 30deg\n  geometry.transform.scale.x: 1.25\n  geometry.transform.scale.y: 0.8\n  geometry.transform.skew.x: 12deg\n  structure.template");
    let mut p = Direct::start_with(archive_with(&[(HOVER_SCENE.0, &transformed)]));
    p.press(p.page_row("hover-scene"));
    let root = "templates/hover-scene.dsn#hover-scene[normal]";
    let drawn = p.drawn(root, root);
    // Use the transformed drawing's settled bounds to reveal its caption.
    p.show_example(root);
    let check = |p: &Direct, phase: &str| {
        let outline =
            p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover/.outline")).unwrap_or_else(|| {
                panic!(
                    "missing hover {phase}, caption {:?}, drawing {:?}",
                    example_name(p, root),
                    p.engine.bounds(drawn)
                )
            });
        for point in [desen_core::layout::Point::new(0.0, 0.0), desen_core::layout::Point::new(160.0, 96.0)] {
            let convert = |t| {
                p.engine
                    .pipeline()
                    .geometry()
                    .convert_point(
                        t,
                        point,
                        desen_core::engine::scene::Space::Local,
                        desen_core::engine::scene::Space::Viewport,
                    )
                    .unwrap()
            };
            let (a, b) = (convert(outline), convert(drawn));
            assert!((a.x - b.x).abs() < 1e-8 && (a.y - b.y).abs() < 1e-8, "{a:?} follows {b:?}");
        }
    };
    let (_, name) = example_name(&p, root);
    let (x, y) = ((name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    check(&p, "before zoom");
    let before_zoom = p.engine.bounds(drawn).unwrap();
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x, y },
        delta: Point { x: 0.0, y: -50.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.tick();
    assert!(p.engine.bounds(drawn).unwrap().width > before_zoom.width);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover/.outline")).is_none());
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
    p.tick();
    let (_, name) = example_name(&p, root);
    p.pointer(PointerPhase::Move, (name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    p.tick();
    check(&p, "after zoom");
    p.pointer(PointerPhase::Move, 120.0, 400.0);
    p.tick();
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover")).is_none(),
        "leaving the canvas removes hover"
    );
}

/// A template of a test package whose one example is not named: the record
/// form (03 §6).
const PLAIN: (&str, &str) = (
    "templates/plain.dsn",
    "thing plain\n  layout.distribution.padding: 8\n  appearance.fill.color: #FFFFFF\n  \
     structure.template: true\n  structure.parameters: { $on: boolean = false }\n  \
     structure.example: { on: true }\n\n  thing label\n    content.text.value: \"plain\"\n",
);

/// 08 §9.5 item 3: each named example's name shows
/// just above its root's top-left corner, as a frame's title does, in the
/// muted gray of the unselected `example-name` template. It is the editor's mark in
/// the overlay, not a thing of the page: Layers lists the page's things
/// alone and nothing is selected. It follows its root when the canvas pans
/// and zooms, in the same frame, at its own size, and a rename of the
/// page's root. An example without a name uses the authored root name.
#[test]
fn each_named_example_shows_its_name_above_its_root() {
    let mut p = Direct::start_with(archive_with(&[CHIP, PLAIN]));
    let row = p.page_row("chip");
    p.press(row);
    p.settle();
    p.save("playground-chip-names");
    let (off, on) = (format!("{CHIP_ROOT}[off]"), format!("{CHIP_ROOT}[on]"));
    let name = |root: &str| format!("{EDITOR_ROOT}/.stage/workspace/overlay/name{}", key(root));
    let names: Vec<String> = example_names(&p).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, [name(&off), name(&on)]);
    for (root, text) in [(&off, "off"), (&on, "on")] {
        let (shown, b) = example_name(&p, root);
        assert_eq!(shown, text);
        assert!(above(b, p.engine.bounds(p.drawn(root, root)).unwrap()), "{text} above its root: {b:?}");
        let gray = (b.y as u32..(b.y + b.height) as u32)
            .flat_map(|y| (b.x as u32..(b.x + b.width) as u32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let [r, g, b, _] = pixel(&p.pixels, x, y);
                r < 0xB0 && r == g && g == b
            })
            .count();
        assert!(gray > 5, "{text} is unselected and gray: {gray}");
    }
    assert_eq!(layer_names(&p), ["chip", "label"], "the names are not things of the page");
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "nothing is selected");
    // The canvas pans down and zooms in: each name follows its root, at its
    // own size.
    let height = example_name(&p, &on).1.height;
    let follows = |p: &Direct, roots: [&String; 2], when: &str| {
        for root in roots {
            let (_, b) = example_name(p, root);
            assert!(above(b, p.engine.bounds(p.drawn(root, root)).unwrap()), "{root} {when}: {b:?}");
            assert!((b.height - height).abs() < 0.01, "the name keeps its size {when}");
        }
    };

    let wheel = |p: &mut Direct, x: f32, y: f32, dy: f32, ctrl: bool| {
        p.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers { ctrl, ..Modifiers::default() },
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        p.tick();
    };
    let before = p.engine.bounds(p.drawn(&on, &on)).unwrap();
    let label = example_name(&p, &on).1;
    wheel(&mut p, (label.x + label.width / 2.0) as f32, (label.y + label.height / 2.0) as f32, -60.0, false);
    let panned = p.engine.bounds(p.drawn(&on, &on)).unwrap();
    assert_eq!(panned.y, before.y + 60.0, "the canvas panned down");
    follows(&p, [&off, &on], "in the pan's frame");
    p.settle();
    follows(&p, [&off, &on], "after the pan");
    // A pause, so the zoom begins a new wheel sequence (schema/03 S8).
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    let label = example_name(&p, &on).1;
    wheel(&mut p, (label.x + label.width / 2.0) as f32, (label.y + label.height / 2.0) as f32, -50.0, true);
    let zoomed = p.engine.bounds(p.drawn(&on, &on)).unwrap();
    assert!(zoomed.width > panned.width * 1.2, "the canvas zoomed in: {panned:?} → {zoomed:?}");
    follows(&p, [&off, &on], "in the zoom's frame");
    p.settle();
    p.save("playground-chip-names-zoomed");
    follows(&p, [&off, &on], "after the zoom");
    // The template definition renamed: its examples' names title the renamed roots.
    p.select_root_caption(&on);
    p.rename("badge");
    let (off, on) =
        ("templates/badge.dsn#badge[off]".to_string(), "templates/badge.dsn#badge[on]".to_string());
    let names: Vec<String> = example_names(&p).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, [name(&off), name(&on)]);
    follows(&p, [&off, &on], "after the rename");
    // A record-form example uses its authored root name as its caption.
    let row = p.page_row("plain");
    p.press(row);
    assert_eq!(boards(&p).len(), 1);
    let names = example_names(&p);
    assert_eq!(names.len(), 1);
    assert_eq!(p.tree().node(&names[0].0).name, "plain");
    // The launch page's root has two named examples, `empty` and
    // `in-use`: both are titled.
    let row = p.page_row("editor-workspace");
    p.press(row);
    let names: Vec<String> = example_names(&p).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, [name(EMPTY), name(IN_USE)]);
    // Nor does the editor drawn on the canvas, which opens no project.
    let drawn_overlay = format!("{}/", drawn_identity(EMPTY, &node("stage/workspace/overlay")));
    let drawn_names = p
        .engine
        .pipeline()
        .things()
        .filter_map(|t| p.engine.identity(t))
        .filter(|i| i.starts_with(&drawn_overlay))
        .count();
    assert_eq!(drawn_names, 0, "the drawn overlay holds nothing");
}

/// A template of a test package whose `pole` stands 30 px above its
/// root's top, where the name of its `raised` example shows.
const FLAG: (&str, &str) = (
    "templates/flag.dsn",
    "thing flag\n  structure.template: true\n  structure.example: [{ name: raised }]\n\n  \
     thing pole\n    geometry.size.width: 120\n    geometry.size.height: 40\n    \
     geometry.position.y: -30\n    appearance.fill.color: #FFD600\n",
);

/// The App's name label selects its own example's root, even above a
/// protruding child. Repeated activation keeps the root selected.
#[test]
fn an_example_name_selects_its_root() {
    let mut p = Direct::start_with(archive_with(&[CHIP, FLAG, SIZED_TWICE]));
    p.press(p.page_row("flag"));
    let raised = "templates/flag.dsn#flag[raised]";
    let pole = p.drawn(raised, &format!("{raised}/pole"));
    let (shown, b) = example_name(&p, raised);
    assert_eq!(shown, "raised");
    assert!(p.engine.bounds(pole).unwrap().y < b.y, "the pole is under the name");
    p.click((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(raised, raised)));
    assert_eq!(p.highlighted("templates/flag.dsn#flag").as_deref(), Some("true"));
    assert_eq!(p.highlighted("templates/flag.dsn#flag/pole").as_deref(), Some("false"));
    // Both independent templates and Screens select the exact example
    // named by the label, rather than the first drawing of the source.
    for (page, source, names, examples) in [
        ("chip", CHIP_ROOT, ["off", "on"], ["on", "off", "on"]),
        (
            "sized-twice",
            "pages/sized-twice.dsn#sized-twice",
            ["first", "second"],
            ["second", "first", "second"],
        ),
    ] {
        p.press(p.page_row(page));
        for example in examples {
            let root = format!("{source}[{example}]");
            for _ in 0..2 {
                let (_, b) = example_name(&p, &root);
                p.click((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32);
                p.tick();
                assert_selection_box(p.mark(), p.engine.bounds(p.drawn(&root, &root)));
                assert_eq!(p.highlighted(source).as_deref(), Some("true"));
                assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some(page));
                for name in names {
                    assert_eq!(
                        example_name_is_highlighted(&p, &format!("{source}[{name}]")),
                        name == example
                    );
                }
            }
        }
    }
    // Labels select their root even with Add active; they never add a Thing.
    let before = p.engine.state(ROOT, "document").unwrap();
    p.press(p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).unwrap());
    let root = "pages/sized-twice.dsn#sized-twice[first]";
    let (_, b) = example_name(&p, root);
    p.click((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(root, root)));
    assert_eq!(p.engine.state(ROOT, "document").unwrap(), before);
    p.save("playground-click-on-a-name");
}

/// 08 §9.4, criterion (d) of the MVP 1 plan: the selection frame is an
/// ordinary instance of the `selection-mark` template, whose own page shows
/// its examples. It is there only while a canvas node is selected, and its
/// pixels follow that node's box.
#[test]
fn the_selection_frame_is_an_instance_of_selection_mark() {
    let mut p = Direct::start();
    p.show_example(IN_USE);
    let frame = format!("{EDITOR_ROOT}/.stage/workspace/selection");
    assert!(p.engine.find(&frame).is_none(), "no frame while nothing is selected");
    let title = thing("sidebar/pages-panel/header/title");
    let drawn = p.drawn(IN_USE, &in_use_node_of(&title));
    p.press(drawn);
    let b = p.engine.bounds(drawn).unwrap();
    assert_selection_box(p.mark(), Some(b));
    assert_selection_box(p.engine.bounds(p.engine.find(&frame).unwrap()), Some(b));
    // Another node: the frame follows it.
    let layers = p.drawn(IN_USE, &in_use_node("sidebar/layers-panel/title"));
    p.press(layers);
    assert_selection_box(p.mark(), p.engine.bounds(layers));
    assert!(!p.outlined(b), "the old box is no longer framed");
    // The document's `workspace/selection` is the template's instance, and
    // its box is its argument.
    p.select(&thing("stage/workspace/selection"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("selection-mark"));
    assert_eq!(p.row_value("box").as_deref(), Some("$markBox"));
    assert_eq!(p.highlighted(&thing("stage/workspace/selection")).as_deref(), Some("true"));
    assert!(p.engine.find(&frame).is_none(), "the drawn editor's `selection` is not mounted: no frame");
    assert_eq!(p.mark(), None);
}

/// One Screen's examples use their authored size arguments.
const SIZED_TWICE: (&str, &str) = (
    "pages/sized-twice.dsn",
    "page sized-twice\n  placements: { sized-twice: { x: 40, y: 40 } }\n\nthing sized-twice\n  structure.screen: true\n  geometry.size.width: $width\n  geometry.size.height: $height\n  appearance.fill.color: #FFFFFF\n  \
     structure.parameters: { $width: number, $height: number }\n  structure.example: [{ name: first, arguments: { width: 320, height: 200 } }, { name: second, arguments: { width: 480, height: 260 } }]\n\n  thing size\n    \
     content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n",
);

/// Ordinary repeated roots can have different authored dimensions too.
const SIZED_COPIES: (&str, &str) = (
    "pages/sized-copies.dsn",
    "page sized-copies\n\nthing sized-copies\n  geometry.size.width: $item.width\n  geometry.size.height: $item.height\n  \
     structure.each: [{ name: first, width: 320, height: 200 }, { name: second, width: 480, height: 260 }] as $item key $item.name\n\n  thing size\n    \
     content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n",
);

/// Resize changes the camera; each example keeps its own dimensions and
/// viewport, and their spacing follows the first example's width.
#[test]
fn each_screen_example_keeps_its_authored_size_and_environment() {
    let mut p = Direct::start_with(archive_with(&[SIZED_TWICE]));
    let row = p.page_row("sized-twice");
    p.press(row);
    let root = "pages/sized-twice.dsn#sized-twice";
    for resized in [false, true] {
        if resized {
            p.resize(1000, 700);
        }
        let canvas =
            p.engine.bounds(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap()).unwrap();
        for (name, x, width, height) in [("first", 40.0, 320.0, 200.0), ("second", 440.0, 480.0, 260.0)] {
            let example = format!("{root}[{name}]");
            let b = p.engine.bounds(p.drawn(&example, &example)).unwrap();
            assert_eq!(
                (b.x - canvas.x, b.y - canvas.y, b.width, b.height),
                (x, 40.0, width, height),
                "{name}"
            );
            let size = drawn_identity(&example, &format!("{example}/size"));
            assert_eq!(p.tree().node(&size).name, format!("{width}x{height}"), "{name}");
        }
    }
    let mut copies = Direct::start_with(archive_with(&[SIZED_COPIES]));
    let row = copies.page_row("sized-copies");
    copies.press(row);
    for resized in [false, true] {
        if resized {
            copies.resize(1000, 700);
        }
        for (name, width, height) in [("first", 320.0, 200.0), ("second", 480.0, 260.0)] {
            let root = format!("pages/sized-copies.dsn#sized-copies[{name}]");
            let b = copies.engine.bounds(copies.drawn(&root, &root)).unwrap();
            assert_eq!((b.width, b.height), (width, height), "{name}");
            let size = drawn_identity(&root, &format!("{root}/size"));
            assert_eq!(copies.tree().node(&size).name, format!("{width}x{height}"), "{name}");
        }
    }
}

/// 08 §9.4 item 1: source pointer behavior is inert while editing. The drawn
/// toolbar remains selectable; the overlay above the drawn workspace is
/// selectable too, regardless of its authored passthrough value.
#[test]
fn a_canvas_click_selects_the_overlay_even_if_the_design_passes_through() {
    let mut p = Direct::start();
    p.show_example(IN_USE);
    p.wheel(700.0, 400.0, 200.0);
    // The drawn toolbar's top padding, above the canvas's own bottom edge.
    let toolbar = p.drawn(IN_USE, &in_use_node("stage/toolbar"));
    let t = p.engine.bounds(toolbar).unwrap();
    assert!(t.y + 3.0 < f64::from(H), "the drawn toolbar's top is in sight: {t:?}");
    p.click((t.x + t.width / 2.0) as f32, (t.y + 2.0) as f32);
    p.tick();
    assert_eq!(p.highlighted(&thing("stage/toolbar")).as_deref(), Some("true"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("toolbar"));
    p.wheel(700.0, 400.0, -200.0);
    let overlay = p.drawn(IN_USE, &in_use_node("stage/workspace/overlay"));
    let b = p.engine.bounds(overlay).unwrap();
    p.click((b.x.max(240.0) + 100.0) as f32, (b.y.max(0.0) + 100.0) as f32);
    p.tick();
    assert_eq!(p.highlighted(&thing("stage/workspace")).as_deref(), Some("false"));
    assert_eq!(p.highlighted(&thing("stage/workspace/overlay")).as_deref(), Some("true"));
    assert_selection_box(p.mark(), Some(b));
    assert_eq!(p.field_value("interaction.pointer.passthrough").as_deref(), Some("true"));
}

/// 08 §8.2 items 3 and 5, §9.4 item 4: Layers lists the page file's tree as
/// it is, the design's own canvas included, and selects from it: a thing's
/// first canvas node, in the first example that draws it; a thing no
/// example draws is dimmed, has no canvas node, and is selected as a
/// document thing with no frame.
#[test]
fn layers_select_every_thing_of_the_page() {
    let mut p = Direct::start();
    p.show_example(IN_USE);
    let names: Vec<String> = p
        .layer_rows()
        .into_iter()
        .map(|r| {
            let identity = p.engine.identity(r).unwrap().to_string();
            p.tree().node(&identity).name.clone()
        })
        .collect();
    assert_eq!(names.first().map(String::as_str), Some("editor-workspace"), "the template definition first");
    for name in ["stage", "workspace", "board", "overlay", "selection", "toolbar"] {
        assert!(names.iter().any(|n| n == name), "{name} is listed: {names:?}");
    }
    let in_use = variant_row(&mut p, "editor-workspace", 1);
    p.press(in_use);
    let row_source = |source: &str| format!("{source}@example:1");
    let workspace = thing("stage/workspace");
    let row = p.layer_row(&row_source(&workspace));
    p.press(row);
    assert_eq!(p.highlighted(&row_source(&workspace)).as_deref(), Some("true"));
    assert_eq!(p.field_value("scroll.pan.bounds").as_deref(), Some("unbounded"));
    let drawn = p.drawn(IN_USE, &in_use_node_of(&workspace));
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    // The in-use branch draws the sample project's Pages row and frames it.
    let pages = thing("sidebar/pages-panel/page");
    let row = p.layer_row(&row_source(&pages));
    p.press(row);
    assert_eq!(p.highlighted(&row_source(&pages)).as_deref(), Some("true"));
    let first = p.drawn(IN_USE, &format!("{IN_USE}/sidebar/pages-panel/page[\"home\"]"));
    let frame = p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection")).expect("the frame");
    assert_eq!(p.engine.bounds(frame), p.engine.bounds(first), "the frame is around it");
    // The selected in-use branch also draws its Properties panel.
    let panel = thing("properties-panel");
    p.wheel(120.0, 600.0, 200.0);
    let row = p.layer_row(&row_source(&panel));
    let row_name = p.engine.find(&format!("{}/.name", p.engine.identity(row).unwrap())).unwrap();
    assert!(!MUTED.contains(&darkest(&p, row_name)), "the selected in-use example draws Properties");
    p.press(row);
    assert_eq!(p.highlighted(&row_source(&panel)).as_deref(), Some("true"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("properties-panel"));
    p.show_drawn(IN_USE, &in_use_node_of(&panel));
    let drawn = p.drawn(IN_USE, &in_use_node_of(&panel));
    assert_selection_box(p.mark(), p.engine.bounds(drawn));
    // A thing inside a closed panel has no canvas node.
    let mut p = Direct::start_with(archive_with(&[CLOSED]));
    let row = p.page_row("closed");
    p.press(row);
    let title = "pages/closed.dsn#closed/panel/title";
    p.select(title);
    assert_eq!(p.highlighted(title).as_deref(), Some("true"));
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("\"Hidden\""));
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection")).is_none(),
        "a document thing has no frame"
    );
}

/// 08 §8.3 add, §8.2 items 3 and 5: with Add, a Layers row of a closed
/// thing bears the new thing inside it, where nothing is drawn: the new
/// thing is selected as a document thing, with no frame, and Select comes
/// back (pin).
#[test]
fn add_inside_a_closed_thing_selects_the_new_document_thing() {
    let mut p = Direct::start_with(archive_with(&[CLOSED]));
    let row = p.page_row("closed");
    p.press(row);
    let add = p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).expect("the Add tool");
    p.press(add);
    let panel = p.layer_row("pages/closed.dsn#closed/panel");
    p.press(panel);
    let born = "pages/closed.dsn#closed/panel/thing-1";
    assert_eq!(layer_names(&p), ["closed", "panel", "title", "thing-1"]);
    assert_eq!(p.highlighted(born).as_deref(), Some("true"));
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection")).is_none(), "no frame");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("thing-1"));
    let select = p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select"));
    assert_eq!(state(select, "pressed"), Some("true"), "Select comes back");
}

/// A template's source row keeps its example context when Add selects a
/// child with or without a runtime copy (08 §8.2 items 3–5, §9.5 item 4).
#[test]
fn adding_on_an_unselected_template_layer_selects_the_child_in_its_example() {
    for (items, index) in [("[]", 0), ("[1, 2]", 1)] {
        let fixture = format!(
            "thing list-probe\n  geometry.size.width: 240\n  geometry.size.height: 120\n  \
             structure.template: true\n  structure.parameters: {{ $items: list<number> = [] }}\n  \
             structure.example: [{{ name: first, arguments: {{ items: {items} }} }}, {{ name: second, arguments: {{ items: {items} }} }}]\n\n  \
             thing repeated\n    geometry.size.width: 100\n    geometry.size.height: 24\n    \
             structure.each: $items as $item\n\n    thing label\n      content.text.value: \"Item {{$item}}\"\n"
        );
        let mut p = Direct::start_with(archive_with(&[("templates/list-probe.dsn", &fixture)]));
        p.press(p.page_row("list-probe"));
        assert_eq!(p.mark(), None, "opening a template has no selection");
        let parent = "templates/list-probe.dsn#list-probe/repeated";
        let born = format!("{parent}/thing-1");
        let (parent_row, born_row) = if index == 0 {
            (parent.to_string(), born.clone())
        } else {
            let branch = variant_row(&mut p, "list-probe", index);
            let id = p.engine.identity(branch).unwrap();
            p.press(p.engine.find(&format!("{id}/.expand")).unwrap());
            assert_eq!(p.mark(), None, "expanding an example does not select its parent");
            (format!("{parent}@example:{index}"), format!("{born}@example:{index}"))
        };
        let original = layer_names(&p);
        p.press(part(&p, "stage/toolbar/.add"));
        p.begin_click_sequence();
        let layer = p.layer_row(&parent_row);
        p.reveal_sidebar_control(layer);
        let b = p.engine.bounds(layer).unwrap();
        // The row's padding invokes Add, without selecting its name first.
        p.click((b.x + 2.0) as f32, (b.y + b.height / 2.0) as f32);
        p.tick();
        let mut expected = original;
        expected.push("thing-1".into());
        assert_eq!(layer_names(&p), expected, "only one source child is added for {items}");
        assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("thing-1"));
        let select = p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select"));
        assert_eq!(state(select, "pressed"), Some("true"), "Select comes back");
        assert_eq!(
            p.highlighted(&born_row).as_deref(),
            Some("true"),
            "the new source row is selected in the clicked example for {items}"
        );
        assert_eq!(p.highlighted(&parent_row).as_deref(), Some("false"));
        assert_eq!(variant_value(&p, "name").as_deref(), Some(if index == 0 { "first" } else { "second" }));
        assert_eq!(
            p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection")).is_some(),
            items != "[]",
            "only a runtime copy has a canvas frame"
        );
    }
}

/// 08 §8.3 open: a page row opens its page and clears the selection; a
/// template page draws the template alone from its example.
#[test]
fn opening_a_page_clears_the_selection_and_draws_its_example() {
    let mut p = Direct::start();
    let row = p.layer_row(&thing("sidebar"));
    p.press(row);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_some());
    let row = p.page_row("tool-button");
    p.press(row);
    p.save("playground-tool-button-page");
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(),
        "open clears the selection"
    );
    assert_eq!(p.mark(), None);
    let root = "templates/tool-button.dsn#tool-button[inactive]";
    let b = p.engine.bounds(p.drawn(root, root)).unwrap();
    assert_eq!(b.height, 32.0, "the tool button's own height");
    let (x0, y0) = (b.x as u32, b.y as u32);
    let glyphs = ink(&p.pixels, x0, y0, x0 + b.width as u32, y0 + b.height as u32, 0x60);
    assert!(glyphs > 20, "the main example's \"Add\", not active: dark on the canvas");
    let names: Vec<String> = p
        .layer_rows()
        .into_iter()
        .map(|r| p.tree().node(&p.engine.identity(r).unwrap()).name.clone())
        .collect();
    assert_eq!(names, ["tool-button", "label"]);
    let row = p.page_row("editor-workspace");
    p.press(row);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none());
    assert!(p.stored.is_empty());
}

/// The names of the Layers rows, in tree order.
fn layer_names(p: &Direct) -> Vec<String> {
    p.layer_rows().into_iter().map(|r| p.tree().node(&p.engine.identity(r).unwrap()).name.clone()).collect()
}

/// 08 §8.3 add: Add is one command, and it writes no lines. A click on the
/// drawn root bears `thing thing-1` as the root's last child; the root lays
/// out freely, yet the thing gets no position, so it stands at the root's
/// origin and is marked there as a thing without a size. It is selected
/// and listed in Layers, and Select comes back. A click beside the root,
/// on no drawn node, bears an independent thing at the pointer position. Properties
/// then draw it; clearing a row removes its line (08 §8.9 item 3).
#[test]
fn add_bears_one_thing_without_lines_and_selects_it() {
    let mut p = Direct::start_with(archive_with(&[SKETCH]));
    let row = p.page_row("sketch");
    p.press(row);
    let root = p.engine.bounds(p.drawn(SKETCH_ROOT, SKETCH_ROOT)).unwrap();
    // On the root, away from its frame.
    p.add_at((root.x + 120.4) as f32, (root.y + 260.6) as f32);
    p.save("playground-add-on-the-root");
    let born = format!("{SKETCH_ROOT}/thing-1");
    assert_eq!(layer_names(&p), ["sketch", "frame", "thing-1"], "the root's last child");
    assert_eq!(p.highlighted(&born).as_deref(), Some("true"), "selected");
    for path in ["geometry.position.x", "geometry.position.y", "geometry.size.width", "appearance.fill.color"]
    {
        p.row_field(path);
        assert_eq!(p.field_value(path).as_deref(), Some(""), "no {path} line");
    }
    let mark = p.mark().map(|b| (b.x, b.y, b.width, b.height));
    assert_eq!(
        mark,
        Some((root.x - 4.0, root.y - 4.0, 8.0, 8.0)),
        "a thing without lines, at the root's origin"
    );
    let select = p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select"));
    assert_eq!(state(select, "pressed"), Some("true"), "Select comes back");

    // Below the root, where no drawn node is: add an independent root.
    p.add_at((root.x + 120.0) as f32, (root.y + 460.0) as f32);
    assert_eq!(layer_names(&p), ["sketch", "frame", "thing-1", "thing-1"]);
    assert_eq!(p.highlighted("pages/sketch.dsn#thing-1").as_deref(), Some("true"));
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some(""));

    let layer = p.layer_row(&born);
    p.press(layer);
    p.assign("geometry.size.width", "80");
    p.assign("geometry.size.height", "60");
    p.assign("appearance.fill.color", "#FF0000");
    p.save("playground-add-drawn");
    let drawn = p.drawn(SKETCH_ROOT, &born);
    assert_eq!(
        p.engine.bounds(drawn).map(|b| (b.x, b.y, b.width, b.height)),
        Some((root.x, root.y, 80.0, 60.0))
    );
    let inside = ((root.x + 40.0) as u32, (root.y + 30.0) as u32);
    assert_eq!(pixel(&p.pixels, inside.0, inside.1), [0xFF, 0x00, 0x00, 255], "drawn in its fill");
    assert_selection_box(p.mark(), p.engine.bounds(drawn));

    // Clearing the row runs remove: the line is gone and the root's white
    // shows through.
    p.assign("appearance.fill.color", "");
    assert_eq!(p.field_value("appearance.fill.color").as_deref(), Some(""));
    assert_eq!(pixel(&p.pixels, inside.0, inside.1), [0xFF, 0xFF, 0xFF, 255]);
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("80"), "the other lines stay");
    assert!(p.stored.is_empty(), "nothing is stored");
}

/// 08 §8.3 add, placement `inside`: with Add, pressing a Layers row bears
/// the thing inside that row's thing. The drawn editor's Properties panel
/// is unmounted in both examples, as neither selects a thing, so it has no
/// drawn node to click and Layers reaches it; the new thing has no canvas
/// node either and is selected as a document thing (08 §8.2 items 3 and
/// 5), with no frame.
#[test]
fn add_on_a_layers_row_bears_the_thing_inside_that_thing() {
    let mut p = Direct::start();
    // The fixture closes the instance through its ordinary authored property.
    p.select(&thing("properties-panel"));
    p.assign("existence.mounted", "false");
    p.press(part(&p, "stage/toolbar/.select"));
    let original_names = layer_names(&p);
    let add = p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).expect("the Add tool");
    p.press(add);
    let panel = thing("properties-panel");
    let layer = p.layer_row(&panel);
    // The row's padding keeps the Add action; its name is a selection and rename control.
    p.reveal_sidebar_control(layer);
    let b = p.engine.bounds(layer).unwrap();
    p.click((b.x + 2.0) as f32, (b.y + b.height / 2.0) as f32);
    p.tick();
    p.save("playground-add-on-a-layers-row");
    let born = thing("properties-panel/thing-1");
    let names = layer_names(&p);
    let at = names.iter().position(|n| n == "properties-panel").unwrap();
    let mut expected = original_names;
    expected.insert(at + 1, "thing-1".into());
    assert_eq!(names, expected, "only the panel's last child is added");
    assert_eq!(p.highlighted(&born).as_deref(), Some("true"), "selected");
    assert_eq!(p.highlighted(&panel).as_deref(), Some("false"));
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection")).is_none(),
        "a document thing has no frame"
    );
    p.row_field("geometry.size.width");
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some(""), "a thing without lines");
    let select = p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select"));
    assert_eq!(state(select, "pressed"), Some("true"), "Select comes back");
    // Select is back: a press on a row selects again.
    p.press(layer);
    assert_eq!(p.highlighted(&panel).as_deref(), Some("true"));
    assert_eq!(layer_names(&p).iter().filter(|n| *n == "thing-1").count(), 1, "nothing more is added");
    assert!(p.stored.is_empty());
}

/// Clicking an inner node from another template adds an independent root
/// to the open page, with canvas placement and no runtime geometry.
#[test]
fn add_on_a_template_node_bears_the_thing_at_the_page_root() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let row = p.page_row("probe");
    p.press(row);
    let name = p.engine.bounds(p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/first/.body/name"))).unwrap();
    p.add_at((name.x + name.width / 2.0) as f32, (name.y + name.height / 2.0) as f32);
    assert_eq!(
        layer_names(&p),
        [
            "probe", "size", "first", "body", "name", "label", "remove", "error", "second", "body", "name",
            "label", "remove", "error", "thing-1"
        ]
    );
    assert_eq!(p.highlighted("pages/probe.dsn#thing-1").as_deref(), Some("true"));
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some(""));
}

/// 08 §8.4 item 1, §8.9 item 3: a value the command model refuses changes
/// nothing, and the reason shows under its row while the refused text
/// stays in the field; the reason belongs to the thing it was made on. The
/// value checks alone, but a thing that is not the root of a template file
/// cannot be a template (D3013).
#[test]
fn a_refused_command_shows_its_reason_under_the_row() {
    let mut p = Direct::start_with(archive_with(&[SKETCH]));
    let row = p.page_row("sketch");
    p.press(row);
    let frame_id = format!("{SKETCH_ROOT}/frame");
    let layer = p.layer_row(&frame_id);
    p.press(layer);
    p.assign("structure.template", "true");
    p.save("playground-refused");
    let reason = "Only the root of a `templates/` file is a template.";
    assert_eq!(p.row_error("structure.template").as_deref(), Some(reason));
    assert_eq!(p.field_value("structure.template").as_deref(), Some("true"), "the refused text stays");
    // Nothing was written: the root, then the frame again, show no line.
    let layer = p.layer_row(SKETCH_ROOT);
    p.press(layer);
    assert_eq!(p.row_error("structure.template"), None, "the reason belongs to the frame");
    let layer = p.layer_row(&frame_id);
    p.press(layer);
    p.row_field("structure.template");
    assert_eq!(p.field_value("structure.template").as_deref(), Some(""));
    assert_eq!(p.row_error("structure.template"), None);
    // An accepted command is written.
    p.assign("geometry.size.width", "250");
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("250"));
    let frame = p.engine.bounds(p.drawn(SKETCH_ROOT, &frame_id)).unwrap();
    assert_eq!(frame.width, 250.0);
}

/// 08 §8.2 item 4: a thing inside an instance is edited in its template's
/// file, so every instance of the template changes. The probe page holds
/// two instances of page-item; a fill set on the entered first one's
/// `name` draws in both. The running editor's own Pages rows are
/// page-items too, but they run the program the editor loaded
/// (decisions #9): the document's template is data to them.
#[test]
fn a_thing_inside_an_instance_is_edited_in_its_template() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let row = p.page_row("probe");
    p.press(row);
    let name = p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/first/.body/name/label"));
    p.press(name);
    p.double_press(name);
    p.double_press(name);
    p.double_press(name);
    assert_eq!(p.field_value("input.value").as_deref(), Some("$text"), "the template's text line");
    p.assign("appearance.fill.color", "#00FF00");
    p.save("playground-template-edited");
    assert_eq!(p.field_value("appearance.fill.color").as_deref(), Some("#00FF00"));
    p.press(p.page_row("probe"));
    for instance in ["first", "second"] {
        let b = p
            .engine
            .bounds(p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/{instance}/.body/name/label")))
            .unwrap();
        let at = ((b.x + b.width / 2.0) as u32, (b.y + b.height / 2.0) as u32);
        assert_eq!(pixel(&p.pixels, at.0, at.1), [0x00, 0xFF, 0x00, 255], "{instance}");
    }
    let own = p.engine.bounds(p.page_row("layer-row")).unwrap();
    let at = ((own.x + 2.0) as u32, (own.y + own.height / 2.0) as u32);
    assert_ne!(pixel(&p.pixels, at.0, at.1), [0x00, 0xFF, 0x00, 255], "the editor's own row is as it was");
}

/// The Pages rows in order: each page's file, and whether it is open.
fn page_rows(p: &Direct) -> Vec<(String, bool)> {
    let prefix = format!("{EDITOR_ROOT}/.sidebar/pages-panel/page[");
    let templates = format!("{EDITOR_ROOT}/.sidebar/templates-panel/template[");
    let rows: Vec<String> = p
        .engine
        .pipeline()
        .things()
        .filter_map(|t| p.engine.identity(t).map(|i| i.to_string()))
        .filter(|i| {
            i.strip_prefix(&prefix)
                .or_else(|| i.strip_prefix(&templates))
                .is_some_and(|rest| !rest.contains("]/"))
        })
        .collect();
    rows.iter()
        .map(|row| {
            let name = p.tree().node(&format!("{row}/.body/name"));
            let (folder, stem) = if let Some(stem) = row.strip_prefix(&prefix) {
                ("pages", stem)
            } else {
                ("templates", row.strip_prefix(&templates).unwrap())
            };
            let stem = stem.strip_prefix('"').unwrap().strip_suffix("\"]").unwrap();
            let stem = desen_core::syntax::identity::unescape(stem).unwrap();
            (format!("{folder}/{stem}.dsn"), state(name, "current") == Some("true"))
        })
        .collect()
}

/// The file of the open page, as Pages shows it.
fn open_page(p: &Direct) -> String {
    let open: Vec<String> =
        page_rows(p).into_iter().filter(|(_, open)| *open).map(|(file, _)| file).collect();
    assert_eq!(open.len(), 1, "one page is open: {open:?}");
    open[0].clone()
}

/// A thing of the running editor, by its path under the root.
const TOOLBAR_EXAMPLE: &str = "templates/toolbar.dsn#toolbar[select]";

fn toolbar_thing(name: &str) -> String {
    format!("templates/toolbar.dsn#toolbar/{name}")
}

fn control_identity(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("sidebar/project-panel/entry") {
        return format!("{EDITOR_ROOT}/.sidebar/project-panel/entry{rest}");
    }
    if let Some(rest) = path.strip_prefix("sidebar/project-panel/") {
        return format!("{EDITOR_ROOT}/project-controls/{rest}");
    }
    if ["sidebar", "stage", "properties-panel"].iter().any(|part| path.starts_with(part)) {
        format!("{EDITOR_ROOT}/.{path}")
    } else {
        format!("{ROOT}/{path}")
    }
}

fn part(p: &Direct, path: &str) -> u64 {
    p.engine.find(&control_identity(path)).unwrap_or_else(|| panic!("no {path}"))
}

/// The + Page control creates an empty workspace; + Thing adds independent plain roots.
/// Giving a root a screen role does not rename its page or choose entry.
#[test]
fn plus_page_creates_an_empty_workspace_then_plain_independent_things() {
    let mut p = Direct::start();
    let initial_pages = page_rows(&p).len();
    p.select(&thing("sidebar"));
    p.press(part(&p, "sidebar/pages-panel/header/create-page"));
    assert_eq!(open_page(&p), "pages/page-1.dsn");
    assert_eq!(page_rows(&p).len(), initial_pages + 1);
    assert!(layer_names(&p).is_empty());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none());
    assert_eq!(p.mark(), None);
    p.add_root("draft");
    assert_eq!(layer_names(&p), ["draft"]);
    p.row_field("structure.screen");
    assert_eq!(p.field_value("structure.screen").as_deref(), Some(""));
    p.row_field("structure.template");
    assert_eq!(p.field_value("structure.template").as_deref(), Some(""));
    p.add_root("second");
    assert_eq!(layer_names(&p), ["draft", "second"]);
    p.assign("structure.screen", "true");
    assert_eq!(p.field_value("structure.screen").as_deref(), Some("true"));
    assert_eq!(open_page(&p), "pages/page-1.dsn");
    p.press(part(&p, "sidebar/pages-panel/header/create-page"));
    assert_eq!(open_page(&p), "pages/page-2.dsn");
    assert!(layer_names(&p).is_empty());
    assert!(p.stored.is_empty());
}

/// 08 §8.3 rename, §8.2 item 5: the Name row heads Properties and shows the
/// edited thing's name; a commit renames it, and the selection follows the
/// thing to its new identity, on the canvas and in Layers. A thing inside
/// an instance stays selected in the instance it was selected in.
#[test]
fn the_name_row_renames_the_selected_thing_and_the_selection_follows() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let select = toolbar_thing("select");
    let row = p.layer_row(&select);
    p.press(row);
    let name = p.tree().node(&format!("{EDITOR_ROOT}/.properties-panel/.name/.name"));
    assert_eq!(name.name, "Name");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("select"));
    p.rename("pick");
    let pick = toolbar_thing("pick");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("pick"));
    assert_eq!(p.highlighted(&pick).as_deref(), Some("true"), "the Layers row pick is selected");
    let names = layer_names(&p);
    assert!(names.iter().any(|n| n == "pick") && !names.iter().any(|n| n == "select"), "{names:?}");
    assert_eq!(p.engine.find(&drawn_identity(TOOLBAR_EXAMPLE, &format!("{TOOLBAR_EXAMPLE}/select"))), None);
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("tool-button"));

    // A thing selected on the canvas, where its frame shows: the frame
    // follows the renamed node.
    p.press(p.page_row("editor-workspace"));
    p.show_example(IN_USE);
    let title = thing("sidebar/pages-panel/header/title");
    p.press(p.drawn(IN_USE, &in_use_node_of(&title)));
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(IN_USE, &in_use_node_of(&title))));
    p.rename("heading");
    p.save("playground-renamed");
    let heading = thing("sidebar/pages-panel/header/heading");
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(IN_USE, &in_use_node_of(&heading))));
    assert_eq!(p.highlighted(&heading).as_deref(), Some("true"));

    // The probe's second instance of page-item, entered: its `name` is the
    // template's thing, and after the rename the second instance's node is
    // still the selected one, not the first's.
    let row = p.page_row("probe");
    p.press(row);
    p.show_example(PROBE_ROOT);
    let second = p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/second/.body/name/label"));
    p.press(second);
    p.double_press(second);
    p.double_press(second);
    p.double_press(second);
    assert_selection_box(p.mark(), p.engine.bounds(second));
    p.rename("title");
    let second = p.drawn(PROBE_ROOT, &format!("{PROBE_ROOT}/second/.body/name/title"));
    assert_selection_box(p.mark(), p.engine.bounds(second));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("title"));
    assert!(p.stored.is_empty());
}

/// 08 §8.4 item 1, F4: a rename the command model refuses changes nothing,
/// and its reason shows under the Name row while the refused text stays;
/// an empty text runs nothing and shows the name again.
#[test]
fn a_refused_rename_shows_its_reason_under_the_name_row() {
    let mut p = Direct::start();
    let select = toolbar_thing("select");
    let row = p.layer_row(&select);
    p.press(row);
    let error = format!("{EDITOR_ROOT}/.properties-panel/.name/.error");
    p.rename("Not a name");
    p.save("playground-rename-refused");
    assert_eq!(p.tree().node(&error).name, "`Not a name` is not a name.");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("Not a name"), "the refused text stays");
    assert_eq!(p.highlighted(&select).as_deref(), Some("true"), "nothing was renamed");
    p.rename("");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("select"));
    assert_eq!(p.engine.find(&error), None, "the reason goes with the refused text");
    assert!(layer_names(&p).iter().any(|n| n == "select"));
    // A sibling's name is refused too; the name as it was runs nothing.
    p.rename("add");
    assert_eq!(p.tree().node(&error).name, "There is already a sibling named `add`.");
    p.rename("select");
    assert_eq!(p.engine.find(&error), None);
    assert_eq!(p.highlighted(&select).as_deref(), Some("true"));
    // The reason belongs to the thing it was made on.
    let row = p.layer_row(&toolbar_thing("add"));
    p.press(row);
    assert_eq!(p.engine.find(&error), None);
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("add"));
}

/// A template rename changes its standalone definition and instance
/// references. Renaming a page still leaves its independent thing names alone.
#[test]
fn page_and_template_names_follow_their_own_document_kinds() {
    let mut p = Direct::start();
    p.press(p.page_row("tool-button"));
    p.select("templates/tool-button.dsn#tool-button");
    p.rename("tool-key");
    assert_eq!(open_page(&p), "templates/tool-key.dsn");
    assert_eq!(layer_names(&p), ["tool-key", "label"]);
    assert_eq!(p.highlighted("templates/tool-key.dsn#tool-key").as_deref(), Some("true"));
    let root = "templates/tool-key.dsn#tool-key[inactive]";
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(root, root)));
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.sidebar/pages-panel/page-name")).is_none());
    assert!(!page_rows(&p).iter().any(|(file, _)| file == "templates/tool-button.dsn"));
    p.press(p.page_row("editor-workspace"));
    for tool in ["add", "select", "delete"] {
        p.select(&toolbar_thing(tool));
        assert_eq!(p.field_value("structure.instance").as_deref(), Some("tool-key"));
    }
    p.press(p.page_row("editor-workspace"));
    p.press(p.page_row("playground"));
    p.page_name("controls");
    assert_eq!(open_page(&p), "pages/controls.dsn");
    assert_eq!(layer_names(&p).first().map(String::as_str), Some("playground"));
}

/// 08 §8.10 item 5: renaming the entry screen rewrites the manifest's
/// `entry`. After another workspace is deleted, the actual Login entry
/// page reopens with its renamed root (08 §8.2 item 2).
#[test]
fn renaming_the_entry_screen_rewrites_the_entry() {
    let mut p = Direct::start();
    p.press(p.page_row("login"));
    let row = p.layer_row("pages/login.dsn#login");
    p.press(row);
    p.rename("workbench");
    assert_eq!(open_page(&p), "pages/login.dsn");
    assert_eq!(p.highlighted("pages/login.dsn#workbench").as_deref(), Some("true"));
    let row = p.page_row("tool-button");
    p.press(row);
    let remove = format!("{}/.body/remove", p.engine.identity(p.page_row("tool-button")).unwrap());
    p.press(p.engine.find(&remove).unwrap());
    p.press(p.engine.find(&remove).unwrap());
    assert_eq!(open_page(&p), "pages/login.dsn", "the entry names the renamed screen");
}

/// 08 §8.3 delete: the toolbar's Delete deletes the edited thing, and the
/// selection with it (08 §8.2 item 5).
#[test]
fn delete_removes_the_selected_thing_and_clears_the_selection() {
    let mut p = Direct::start_with(archive_with(&[SKETCH]));
    let row = p.page_row("sketch");
    p.press(row);
    let root = p.engine.bounds(p.drawn(SKETCH_ROOT, SKETCH_ROOT)).unwrap();
    let inside = ((root.x + 400.0) as u32, (root.y + 200.0) as u32);
    assert_eq!(pixel(&p.pixels, inside.0, inside.1), [0xDD, 0xDD, 0xDD, 255], "the frame");
    let row = p.layer_row(&format!("{SKETCH_ROOT}/frame"));
    p.press(row);
    let delete = part(&p, "stage/toolbar/.delete");
    assert_eq!(
        state(p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.delete")), "disabled"),
        Some("false")
    );
    p.press(delete);
    p.save("playground-deleted");
    assert_eq!(layer_names(&p), ["sketch"]);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "nothing is selected");
    assert_eq!(p.mark(), None);
    assert_eq!(pixel(&p.pixels, inside.0, inside.1), [0xFF, 0xFF, 0xFF, 255], "the root's own white");
    assert_eq!(open_page(&p), "pages/sketch.dsn");
    assert!(p.stored.is_empty());
}

/// Delete requires a selection and can remove an independent plain root
/// while leaving its containing page open and empty.
#[test]
fn delete_is_disabled_without_selection_and_removes_a_plain_root() {
    let mut p = Direct::start();
    p.new_project("desen/demo");
    let id = format!("{EDITOR_ROOT}/.stage/toolbar/.delete");
    assert_eq!(state(p.tree().node(&id), "disabled"), Some("true"));
    p.add_root("sketch");
    assert_eq!(state(p.tree().node(&id), "disabled"), Some("false"));
    p.press(part(&p, "stage/toolbar/.delete"));
    assert!(layer_names(&p).is_empty());
    assert_eq!(open_page(&p), "pages/page-1.dsn");
    assert_eq!(state(p.tree().node(&id), "disabled"), Some("true"));
}

/// 08 §8.3 delete of a page: the open page's row shows "×"; the first press
/// asks once more with a red "Delete", since there is no undo, and the
/// second deletes the page. The page `run-command` leaves open opens, the
/// launch page when the open one was deleted (05 §15.9, 08 §8.2 item 2),
/// and nothing is selected. Opening another page drops the question, and
/// the last page has no "×".
#[test]
fn deleting_a_page_asks_once_more_and_opens_another() {
    let mut p = Direct::start();
    let initial_rows = page_rows(&p).len();
    let remove =
        |p: &Direct, name: &str| format!("{}/.body/remove", p.engine.identity(p.page_row(name)).unwrap());
    // Remove the other authored Pages through their normal row confirmations.
    // The following assertions exercise the last ordinary page's guard.
    for name in ["login", "projects", "demo"] {
        let row = p.page_row(name);
        p.press(row);
        let x = remove(&p, name);
        p.press(p.engine.find(&x).unwrap());
        p.press(p.engine.find(&x).unwrap());
    }
    let row = p.page_row("playground");
    p.press(row);
    // Only the open page's row can delete it.
    assert!(p.engine.find(&remove(&p, "playground")).is_none(), "the last ordinary page remains");
    assert_eq!(p.engine.find(&remove(&p, "tool-button")), None);
    let row = p.page_row("tool-button");
    p.press(row);
    assert_eq!(p.engine.find(&remove(&p, "playground")), None);
    let x = remove(&p, "tool-button");
    assert_eq!(p.tree().node(&x).name, "Delete tool-button");
    p.press(p.engine.find(&x).unwrap());
    p.save("playground-page-delete-asks");
    assert_eq!(p.tree().node(&x).name, "Confirm deleting tool-button");
    assert_eq!(open_page(&p), "templates/tool-button.dsn", "nothing is deleted yet");
    // Another page drops the question.
    let row = p.page_row("layer-row");
    p.press(row);
    let row = p.page_row("tool-button");
    p.press(row);
    assert_eq!(p.tree().node(&x).name, "Delete tool-button");
    // Select a thing of the page, then delete it with two presses.
    let row = p.layer_row("templates/tool-button.dsn#tool-button");
    p.press(row);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_some());
    p.press(p.engine.find(&x).unwrap());
    p.press(p.engine.find(&x).unwrap());
    p.save("playground-page-deleted");
    assert_eq!(page_rows(&p).len(), initial_rows - 4);
    assert!(!page_rows(&p).iter().any(|(file, _)| file == "templates/tool-button.dsn"));
    assert_eq!(open_page(&p), "pages/playground.dsn", "the launch page");
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(), "nothing is selected");
    // The last page has no "×".
    for name in authored_template_names().into_iter().filter(|name| name != "tool-button") {
        let row = p.page_row(&name);
        p.press(row);
        let x = remove(&p, &name);
        p.press(p.engine.find(&x).unwrap());
        p.press(p.engine.find(&x).unwrap());
    }
    assert_eq!(page_rows(&p), [("pages/playground.dsn".to_string(), true)]);
    assert_eq!(p.engine.find(&remove(&p, "playground")), None, "the last page stays");
    assert!(p.stored.is_empty());
}

/// Editing the open project changes the document the editor holds, never
/// the running editor, which runs the program it loaded (decisions #9); the
/// editor drawn on the canvas still has no project open (08 §9.1 item 3).
/// A thing added beside the editor's roots gets a page placement and no
/// runtime geometry lines. The document is ordinary state that nothing stores:
/// a new launch shows the package as it was.
#[test]
fn edits_live_in_the_running_editor_and_a_relaunch_shows_the_package_as_it_was() {
    let mut p = Direct::start_with(archive_with(&[SKETCH]));
    p.press(p.page_row("playground"));
    let baseline_layers = sidebar_rows(&p, "layers-panel/layer");
    // Beside the drawn root of the editor's own page.
    p.add_at(260.0, 20.0);
    let born = "pages/playground.dsn#thing-1".to_string();
    assert_eq!(p.highlighted(&born).as_deref(), Some("true"));
    assert_eq!(sidebar_rows(&p, "layers-panel/layer"), baseline_layers + 1);
    assert!(p.engine.find(&drawn_identity(&born, &born)).is_some(), "the canvas draws the edited page");
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some(""), "its row places it, not the click");
    let row = p.page_row("sketch");
    p.press(row);
    let root = p.engine.bounds(p.drawn(SKETCH_ROOT, SKETCH_ROOT)).unwrap();
    p.add_at((root.x + 20.0) as f32, (root.y + 20.0) as f32);
    p.assign("geometry.size.width", "50");
    p.assign("geometry.size.height", "50");
    p.assign("appearance.fill.color", "#FF0000");
    // Sample the fill inside the Thing, clear of its selection handles.
    let spot = ((root.x + 35.0) as u32, (root.y + 35.0) as u32);
    assert_eq!(pixel(&p.pixels, spot.0, spot.1), [0xFF, 0x00, 0x00, 255]);
    assert!(p.stored.is_empty(), "nothing is stored");

    let mut again = p.relaunch(archive_with(&[SKETCH]));
    again.press(again.page_row("playground"));
    again.settle();
    again.save("playground-relaunched");
    assert_eq!(
        sidebar_rows(&again, "layers-panel/layer"),
        baseline_layers,
        "the editor's own page as it was"
    );
    let row = again.page_row("sketch");
    again.press(row);
    assert_eq!(layer_names(&again), ["sketch", "frame"]);
    assert_eq!(pixel(&again.pixels, spot.0, spot.1), [0xFF, 0xFF, 0xFF, 255], "the root's own white");
}

/// The semantics tree of the editor (09 §5.9; schema/05 A1–A4): the
/// toolbar's Add and Select tools, the Pages heading, and the Properties
/// heading and its writable fields once something is selected.
#[test]
fn the_semantics_tree_names_the_toolbar_and_the_properties_panel() {
    let mut p = Direct::start();
    let toolbar_id = format!("{EDITOR_ROOT}/.stage/toolbar");
    let toolbar = p.tree().node(&toolbar_id);
    assert_eq!((toolbar.role.as_str(), toolbar.parent.as_deref()), ("toolbar", Some(EDITOR_ROOT)));
    assert_eq!(p.tree().node(EDITOR_ROOT).name, "Design editor");
    let tools = |p: &Direct| -> Vec<(String, String, Option<String>)> {
        p.tree()
            .children(&toolbar_id)
            .into_iter()
            .map(|n| (n.role.clone(), n.name.clone(), state(n, "pressed").map(str::to_string)))
            .collect()
    };
    let tool =
        |name: &str, pressed: &str| ("button".to_string(), name.to_string(), Some(pressed.to_string()));
    assert_eq!(
        tools(&p),
        [tool("Add", "false"), tool("Select", "true"), tool("Delete", "false"), tool("Tokens", "false")]
    );
    let add = p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).unwrap();
    p.press(add);
    assert!(p.engine.find(&toolbar_id).is_none());
    let prompt = p.named_control("textbox", "AI design request");
    p.press(prompt);
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert_eq!(
        tools(&p),
        [tool("Add", "false"), tool("Select", "true"), tool("Delete", "false"), tool("Tokens", "false")]
    );
    let pages = p.tree().node(&format!("{EDITOR_ROOT}/.sidebar/pages-panel/header/title"));
    assert_eq!((pages.role.as_str(), pages.name.as_str()), ("heading", "Pages"));
    // A frame without changes sends no diff.
    assert_eq!(p.tick().semantics, None);
    let row = p.layer_row(&thing("sidebar/pages-panel/header/title"));
    p.press(row);
    let heading = p.tree().node(&format!("{EDITOR_ROOT}/.properties-panel/.title"));
    assert_eq!((heading.role.as_str(), heading.name.as_str()), ("heading", "Properties"));
    let field = p.tree().node(&format!("{}/.field/text", properties_row("content.text.value")));
    assert_eq!(
        (field.role.as_str(), field.name.as_str(), field.value.as_deref()),
        ("textbox", "content.text.value", Some("\"Pages\""))
    );
    assert_eq!(state(field, "readonly"), Some("false"));
}

/// Through the web shell's wire format: a click on a Layers row opens the
/// Properties panel.
#[test]
fn clicks_through_the_web_shell_open_the_properties_panel() {
    let mut session = Session::start();
    session.save("playground-shell-launch");
    // The drawn editor's empty canvas shows at the right edge until the
    // panel takes that place.
    assert_eq!(
        pixel(session.pixels(), 1270, 400),
        [0xED, 0xED, 0xED, 255],
        "the drawn workspace without a panel"
    );
    assert!(ink(session.pixels(), 16, 8, 80, 30, 0xB0) > 20, "the Project title");
    // The Layers row of the root thing, first under the Layers title.
    let mut layout = Direct::start();
    let row = layout.layer_row(SOURCE);
    let (x, y) = layout.center(row);
    let report = session.click(x, y);
    assert!(report.inputs.iter().any(|i| i.consumed), "the press reached the row: {:?}", report.inputs);
    session.tick();
    session.save("playground-shell-panel");
    assert_eq!(pixel(session.pixels(), 964, 400), [0xF7, 0xF7, 0xF7, 255], "the Properties panel");
    assert_eq!(pixel(session.pixels(), 960, 400), [0xE3, 0xE3, 0xE3, 255], "its start border");
    assert!(ink(session.pixels(), 968, 8, 1100, 30, 0xB0) > 20, "the Properties title");
}

/// A Properties row by its id: a row's key text, a key row's path and key
/// form (schema/00 §17), escaped as a copy key (08 §6.2 item 1).
fn property_group(id: &str) -> &str {
    id.split_once('.').map_or("arguments", |(parent, _)| parent)
}

fn properties_row(id: &str) -> String {
    format!("{EDITOR_ROOT}/.properties-panel/.group{}/.row{}", key(property_group(id)), key(id))
}

impl Direct {
    /// The value the field of the row `id` shows, as the semantics tree
    /// reads it; `None` when there is no such row.
    fn row_value(&self, id: &str) -> Option<String> {
        let field = format!("{}/.field/text", properties_row(id));
        self.tree().nodes.get(&field)?.value.clone()
    }

    /// The text under the row `id`, when it shows one.
    fn error_under(&self, id: &str) -> Option<String> {
        let error = format!("{}/.error", properties_row(id));
        self.tree().nodes.get(&error).map(|n| n.name.clone())
    }

    /// Replaces the text of the row `id` and commits it with Enter.
    fn enter(&mut self, id: &str, text: &str) {
        let field = self.row_field(id);
        self.commit(field, text);
    }

    /// Selects a document thing of the open page through its Layers row.
    fn select(&mut self, identity: &str) {
        let row = self.layer_row(identity);
        self.press(row);
    }
}

/// The labels of the Properties rows in the panel's order, the Name row
/// first.
fn row_ids(p: &Direct) -> Vec<String> {
    let prefix = format!("{EDITOR_ROOT}/.properties-panel/");
    p.engine
        .pipeline()
        .things()
        .filter_map(|t| p.engine.identity(t).map(|i| i.to_string()))
        .filter(|i| {
            i.strip_prefix(&prefix).is_some_and(|rest| {
                rest == ".name"
                    || !rest.starts_with(".example/")
                        && rest.rsplit('/').next().is_some_and(|part| part.starts_with(".row["))
            })
        })
        .filter_map(|row| p.tree().nodes.get(&format!("{row}/.name")).map(|n| n.name.clone()))
        .collect()
}

/// schema/00 §17 item 2: an instance shows an argument row for each
/// parameter of its template, in parameter order, right after the Name
/// row; each shows the written argument as canonical text
/// (`format-value`), and an argument not written shows an empty field.
#[test]
fn an_instance_shows_an_argument_row_for_each_parameter() {
    let mut p = Direct::start();
    p.select(&toolbar_thing("select"));
    assert_eq!(p.row_value("active").as_deref(), Some("$tool == select"));
    assert_eq!(p.row_value("label").as_deref(), Some("\"Select\""));
    p.open_group("identity");
    let ids = row_ids(&p);
    assert_eq!(&ids[..5], ["Name", "active", "enabled", "label", "identity.id"], "{ids:?}");
    assert_eq!(p.row_value("enabled").as_deref(), Some(""));
    // The delete button gives no `active`: its row is empty.
    p.select(&toolbar_thing("delete"));
    assert_eq!(p.row_value("active").as_deref(), Some(""));
    assert_eq!(p.row_value("enabled").as_deref(), Some("$canDelete"));
    assert_eq!(p.row_value("label").as_deref(), Some("\"Delete\""));
    // A Properties row exposes the reusable input and choice parameters.
    let row = p.page_row("property-group");
    p.press(row);
    p.select("templates/property-group.dsn#property-group/row");
    p.open_group("identity");
    let ids = row_ids(&p);
    assert_eq!(
        &ids[..15],
        [
            "Name",
            "choose",
            "document",
            "form",
            "hint",
            "key",
            "kind",
            "position",
            "readonly",
            "refusal",
            "shown",
            "subject",
            "suggestions",
            "taken",
            "identity.id"
        ]
    );
    assert_eq!(p.row_value("kind").as_deref(), Some("$row.kind"));
    // A written argument that is no parameter of the template (D3009) has
    // its row after the parameters', so it can be removed.
    let row = p.page_row("editor-workspace");
    p.press(row);
    p.select(&toolbar_thing("add"));
    p.enter("structure.instance", "page-item");
    assert_eq!(p.error_under("structure.instance"), None);
    assert_eq!(&row_ids(&p)[..6], ["Name", "current", "label", "refusal", "removable", "active"]);
    assert_eq!(p.row_value("active").as_deref(), Some("$tool == add"));
    p.enter("active", "");
    assert_eq!(p.row_value("active"), None, "removed, and no parameter keeps a row");
    // A thing that is no instance has no argument rows.
    p.select(&thing("sidebar"));
    assert_eq!(p.row_value("label"), None);
    p.open_group("identity");
    assert_eq!(row_ids(&p)[1], "identity.id");
}

/// Choosing a literal is an ordinary .dsn interaction, and opening the
/// selector authors nothing. Clearing removes the line; free text still
/// accepts expressions and composite values.
#[test]
fn property_choices_write_only_the_selected_value_and_preserve_free_input() {
    let mut p = Direct::start();
    p.new_project("desen/controls");
    p.add_root("card");
    let open = |p: &mut Direct, path: &str| {
        p.row_field(path);
        let id = format!("{}/.field/choose", properties_row(path));
        p.press(p.engine.find(&id).unwrap_or_else(|| panic!("no selector for {path}")));
    };
    let pick = |p: &mut Direct, path: &str, value: &str| {
        let prefix = format!("{}/.options/", properties_row(path));
        let id = p
            .tree()
            .nodes
            .values()
            .find(|n| n.id.starts_with(&prefix) && n.role == "option" && n.name == value)
            .unwrap_or_else(|| panic!("no choice {value} for {path}"))
            .id
            .clone();
        p.press(p.engine.find(&id).unwrap());
    };
    // Inspect the painted text area without clicking or focusing it.
    // Semantics alone can report the new value while old glyphs remain.
    let field_ink = |p: &Direct, path: &str| {
        let field = p.engine.find(&format!("{}/.field/text", properties_row(path))).unwrap();
        let b = p.engine.bounds(field).unwrap();
        ink(
            &p.pixels,
            (b.x + 6.0) as u32,
            (b.y + 3.0) as u32,
            (b.x + b.width - 31.0) as u32,
            (b.y + b.height - 3.0) as u32,
            0x80,
        )
    };
    open(&mut p, "existence.visible");
    assert_eq!(p.row_value("existence.visible").as_deref(), Some(""), "opening writes nothing");
    pick(&mut p, "existence.visible", "true");
    assert_eq!(p.row_value("existence.visible").as_deref(), Some("true"));
    assert!(field_ink(&p, "existence.visible") > 20, "the chosen true is painted before a field click");
    open(&mut p, "existence.visible");
    pick(&mut p, "existence.visible", "false");
    assert_eq!(p.row_value("existence.visible").as_deref(), Some("false"));
    assert!(field_ink(&p, "existence.visible") > 20, "the chosen false is painted before a field click");
    open(&mut p, "existence.visible");
    let prefix = format!("{}/.options/", properties_row("existence.visible"));
    let id = p
        .tree()
        .nodes
        .values()
        .find(|n| n.id.starts_with(&prefix) && n.role == "option" && n.name == "true")
        .unwrap()
        .id
        .clone();
    let option = p.engine.find(&id).unwrap();
    let b = p.engine.bounds(option).unwrap();
    let (x, y) = p.center(option);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    assert_eq!(
        pixel(&p.pixels, (b.x + 2.0) as u32, (b.y + b.height / 2.0) as u32),
        [0xF0, 0xF0, 0xF0, 255],
        "a real pointer hover paints the option background"
    );
    let clear = format!("{}/.options/clear", properties_row("existence.visible"));
    p.press(p.engine.find(&clear).unwrap());
    assert_eq!(p.row_value("existence.visible").as_deref(), Some(""));
    assert_eq!(field_ink(&p, "existence.visible"), 0, "clearing also removes the painted value");
    p.enter("existence.visible", "1 < 2");
    assert_eq!(p.row_value("existence.visible").as_deref(), Some("1 < 2"));
    open(&mut p, "layout.flow");
    pick(&mut p, "layout.flow", "horizontal");
    assert_eq!(p.row_value("layout.flow").as_deref(), Some("horizontal"));
    p.enter("content.text.size", "18");
    p.enter("appearance.fill.color", "#0D99FF");
    assert!(p.engine.find(&format!("{}/.field/swatch", properties_row("appearance.fill.color"))).is_some());
    p.enter("appearance.border", "{ width: 1, color: #112233 }");
    assert!(p.error_under("appearance.border").is_some_and(|e| e.contains("composite group")));
    p.enter("appearance.border", "");
    p.enter("state.local", "{ $score: number = 1 }");
    for path in [
        "existence.visible",
        "layout.flow",
        "content.text.size",
        "appearance.fill.color",
        "appearance.border",
        "state.local",
    ] {
        assert_eq!(p.error_under(path), None, "{path}");
    }
    assert!(p.engine.find(&format!("{}/.field/choose", properties_row("appearance.border"))).is_none());
    assert_eq!(p.row_value("appearance.border.width").as_deref(), Some(""), "the shorthand is retained");
    assert!(p.stored.is_empty());
}

/// All primary parents are ordinary accordions. Presence of an authored
/// line opens its parent even when the value is false or zero; toggling
/// authors no line, and changing selection resets the view.
#[test]
fn property_accordions_open_only_for_authored_values_and_reset_on_selection() {
    let none = [(
        "pages/none.dsn",
        "page none\n\nthing explicitly-empty\n  appearance.fill.color: self.interaction.pointer.hovered ? #AABBCC : none\n",
    )];
    let mut p = Direct::start_with(archive_with(&none));
    let row = p.page_row("none");
    p.press(row);
    p.select("pages/none.dsn#explicitly-empty");
    let header = format!("{EDITOR_ROOT}/.properties-panel/.group{}/.header", key("appearance"));
    assert_eq!(
        state(p.tree().node(&header), "expanded"),
        Some("true"),
        "an authored expression opens its parent even when it currently yields none"
    );
    assert_eq!(
        p.row_value("appearance.fill.color").as_deref(),
        Some("self.interaction.pointer.hovered ? #AABBCC : none")
    );
    p.new_project("desen/accordions");
    p.add_root("first");
    let expanded = |p: &Direct, group: &str| {
        let id = format!("{EDITOR_ROOT}/.properties-panel/.group{}/.header", key(group));
        state(p.tree().node(&id), "expanded").map(str::to_string)
    };
    let groups: Vec<_> = p
        .tree()
        .nodes
        .values()
        .filter(|n| {
            n.id.starts_with(&format!("{EDITOR_ROOT}/.properties-panel/.group["))
                && n.id.ends_with("/.header")
        })
        .map(|n| n.name.clone())
        .collect();
    assert!(groups.len() > 10, "every ontology parent is offered");
    for group in &groups {
        assert_eq!(expanded(&p, group).as_deref(), Some("false"), "blank parent {group}");
    }
    assert_eq!(p.row_value("geometry.size.width"), None);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("geometry");
    assert_eq!(p.row_value("geometry.size.width").as_deref(), Some(""));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()), "opening authors nothing");
    p.enter("geometry.size.width", "0");
    p.enter("existence.visible", "false");
    let written = p.engine.state(ROOT, "document").unwrap();
    let header = p.group_header("geometry");
    p.press(header);
    assert_eq!(expanded(&p, "geometry").as_deref(), Some("false"));
    assert_eq!(p.row_value("geometry.size.width"), None, "a closed parent removes its input from semantics");
    assert_eq!(p.engine.state(ROOT, "document"), Some(written.clone()), "closing preserves the line");
    p.open_group("geometry");
    assert_eq!(p.row_value("geometry.size.width").as_deref(), Some("0"));
    assert_eq!(p.engine.state(ROOT, "document"), Some(written.clone()), "reopening preserves the line");
    p.enter("geometry.size.width", "true");
    let error = p.error_under("geometry.size.width").expect("the invalid length is explained");
    let header = p.group_header("geometry");
    p.press(header);
    assert_eq!(p.row_value("geometry.size.width"), None);
    assert_eq!(p.error_under("geometry.size.width"), None, "a closed parent hides its error");
    p.open_group("geometry");
    assert_eq!(p.row_value("geometry.size.width").as_deref(), Some("true"), "the draft survives closing");
    assert_eq!(p.error_under("geometry.size.width"), Some(error), "the draft's error survives closing");
    assert_eq!(p.engine.state(ROOT, "document"), Some(written), "the invalid draft authors nothing");
    p.enter("geometry.size.width", "0");
    p.open_group("appearance");
    p.add_root("second");
    for group in &groups {
        assert_eq!(expanded(&p, group).as_deref(), Some("false"), "new blank selection {group}");
    }
    p.select("pages/page-1.dsn#first");
    assert_eq!(expanded(&p, "geometry").as_deref(), Some("true"), "authored zero opens its parent");
    assert_eq!(expanded(&p, "existence").as_deref(), Some("true"), "authored false opens its parent");
    assert_eq!(expanded(&p, "appearance").as_deref(), Some("false"), "a manual opening does not leak");
    assert_eq!(p.row_value("geometry.size.width").as_deref(), Some("0"));
    assert_eq!(p.row_value("existence.visible").as_deref(), Some("false"));
    assert!(p.stored.is_empty());
}

/// 08 §8.9 item 3 for an argument: a committed argument is checked as an
/// argument value (`check-value` with its one-segment name) and `set` on
/// `S@label`; the canvas draws the instance with it. A value that does
/// not check shows under its row and writes nothing.
#[test]
fn an_argument_row_writes_the_argument_and_the_canvas_follows() {
    let mut p = Direct::start();
    let select = toolbar_thing("select");
    p.select(&select);
    let before = p.engine.bounds(p.drawn(TOOLBAR_EXAMPLE, &format!("{TOOLBAR_EXAMPLE}/select"))).unwrap();
    p.enter("label", "\"Select every thing\"");
    p.save("playground-argument-written");
    assert_eq!(p.row_value("label").as_deref(), Some("\"Select every thing\""));
    assert_eq!(p.error_under("label"), None);
    let after = p.engine.bounds(p.drawn(TOOLBAR_EXAMPLE, &format!("{TOOLBAR_EXAMPLE}/select"))).unwrap();
    assert!(
        after.width > before.width + 40.0,
        "the drawn button holds the longer label: {before:?} {after:?}"
    );
    // Written: it shows again after another selection.
    p.select(&toolbar_thing("add"));
    assert_eq!(p.row_value("label").as_deref(), Some("\"Add\""));
    p.select(&select);
    assert_eq!(p.row_value("label").as_deref(), Some("\"Select every thing\""));
    // An argument that does not parse is not written.
    p.enter("label", "\"open");
    assert!(p.error_under("label").is_some(), "the parse error shows under the row");
    assert_eq!(p.row_value("label").as_deref(), Some("\"open"), "the text stays");
    // Clearing an argument removes it.
    p.enter("active", "");
    assert_eq!(p.row_value("active").as_deref(), Some(""));
    p.select(&toolbar_thing("add"));
    p.select(&select);
    assert_eq!(p.row_value("active").as_deref(), Some(""), "the argument was removed");
    assert!(p.stored.is_empty());
}

/// schema/00 §17 item 3: a key row takes the key part after its path; its
/// commit opens a pending row labelled by the canonical key, and its
/// input clears. Nothing is written until the pending row commits a
/// value, which `set`s the member; the member then stays as an ordinary
/// row.
#[test]
fn a_key_row_opens_a_pending_row_whose_value_writes_the_member() {
    let mut p = Direct::start();
    let key_row = "events.on.<custom-event>";
    // The panel's Name row, a property-row, declares `pend` and handles
    // only `run`.
    let row = p.page_row("properties-panel");
    p.press(row);
    let name = format!("{PANEL}/name");
    p.select(&name);
    p.open_group("events");
    assert_eq!(p.row_value(key_row).as_deref(), Some(""));
    assert_eq!(p.row_value("events.on.pend"), None);
    p.enter(key_row, " .pend ");
    assert_eq!(p.row_value("events.on.pend").as_deref(), Some(""), "a pending row");
    assert_eq!(p.row_value(key_row).as_deref(), Some(""), "the key row's input is cleared");
    assert_eq!(p.error_under(key_row), None);
    // The pending row sits after the written members and before its key row.
    let ids = row_ids(&p);
    let at = ids.iter().position(|i| i == "events.on.run").unwrap();
    assert_eq!(ids[at + 1..at + 3], ["events.on.pend", key_row]);
    // An empty value writes nothing and the row stays pending.
    p.enter("events.on.pend", "");
    assert_eq!(p.row_value("events.on.pend").as_deref(), Some(""));
    p.enter("events.on.pend", "emit pending { key: event.key }");
    p.save("playground-keyed-written");
    assert_eq!(p.error_under("events.on.pend"), None);
    assert_eq!(p.row_value("events.on.pend").as_deref(), Some("emit pending { key: event.key }"));
    // Written: after another selection it is an ordinary row of the member.
    p.select(&format!("{PANEL}/title"));
    assert_eq!(p.row_value("events.on.pend"), None);
    p.select(&name);
    assert_eq!(p.row_value("events.on.pend").as_deref(), Some("emit pending { key: event.key }"));
    assert_eq!(row_ids(&p).iter().filter(|i| *i == "events.on.pend").count(), 1);

    // A member the command model refuses stays pending with its text, and
    // the reason shows under it: the sidebar holds more than one `press`.
    let row = p.page_row("editor-workspace");
    p.press(row);
    p.select(&thing("sidebar"));
    p.enter(key_row, ".press");
    p.enter("events.on.press", "set $page = none");
    assert_eq!(
        p.error_under("events.on.press").as_deref(),
        Some("`press` is declared by more than one descendant; the handler cannot tell which.")
    );
    assert_eq!(p.row_value("events.on.press").as_deref(), Some("set $page = none"));
    assert!(p.stored.is_empty());
}

/// schema/00 §17 item 3.1: a key the thing already has, written or
/// pending, is D0106 under the key row; so is a text that is no key, or
/// not only the key part after the path. The text stays and nothing is
/// created.
#[test]
fn a_key_the_thing_already_has_is_refused_under_the_key_row() {
    let mut p = Direct::start();
    p.select(&thing("sidebar/pages-panel/header/create-page"));
    let key_row = "events.on.<custom-event>";
    assert!(p.row_value("events.on.press").is_some_and(|v| v.starts_with('[')), "a written member");
    p.enter(key_row, ".press");
    assert_eq!(p.error_under(key_row).as_deref(), Some("`events.on.press` is already a row of this thing."));
    assert_eq!(p.row_value(key_row).as_deref(), Some(".press"), "the text stays");
    assert_eq!(row_ids(&p).iter().filter(|i| *i == "events.on.press").count(), 1, "no second row");
    // A pending key is taken too.
    p.enter(key_row, ".remove");
    assert_eq!(p.error_under(key_row), None);
    assert_eq!(p.row_value("events.on.remove").as_deref(), Some(""));
    p.enter(key_row, ".remove");
    assert_eq!(p.error_under(key_row).as_deref(), Some("`events.on.remove` is already a row of this thing."));
    // A parse error, and a key that is not the key part.
    p.enter(key_row, ". press");
    assert_eq!(p.error_under(key_row).as_deref(), Some("Write a path without spaces next to `.`."));
    p.enter(key_row, "press");
    assert_eq!(
        p.error_under(key_row).as_deref(),
        Some("Write only the key after `events.on`: `.<custom-event>`.")
    );
    // A key part of another path's form is not this path's.
    let when = "logic.when(<condition>[, changes])";
    p.enter(when, ".press");
    assert_eq!(
        p.error_under(when).as_deref(),
        Some("Write only the key after `logic.when`: `(<condition>[, changes])`.")
    );
    assert_eq!(p.row_value("logic.when.press"), None);
    // An empty text runs nothing and clears the reason.
    p.enter(key_row, "");
    assert_eq!(p.error_under(key_row), None);
    assert_eq!(p.row_value(key_row).as_deref(), Some(""));
}

/// schema/00 §17 item 3.3: a pending row is dropped when the selection
/// leaves the thing; the rows, keyed by key text, stay mounted across
/// selections.
#[test]
fn a_pending_row_is_dropped_when_the_selection_moves() {
    let mut p = Direct::start();
    let sidebar = thing("sidebar");
    p.select(&sidebar);
    let key_row = "logic.when(<condition>[, changes])";
    p.open_group("logic");
    let mounted = p.engine.find(&properties_row(key_row)).unwrap();
    p.enter(key_row, "($open == none)");
    assert_eq!(p.row_value("logic.when($open == none)").as_deref(), Some(""));
    // A command on another row of the thing keeps it.
    p.enter("layout.distribution.gap", "3");
    assert_eq!(p.row_value("layout.distribution.gap").as_deref(), Some("3"));
    assert_eq!(p.row_value("logic.when($open == none)").as_deref(), Some(""), "still pending");
    assert_eq!(p.engine.find(&properties_row(key_row)), Some(mounted), "the open row stays mounted");
    p.select(&thing("stage"));
    assert_eq!(p.row_value("logic.when($open == none)"), None, "dropped");
    assert_eq!(p.row_value(key_row), None, "the unassigned group closes");
    assert_eq!(p.engine.find(&properties_row(key_row)), Some(mounted), "the row keeps its runtime identity");
    p.open_group("logic");
    assert_eq!(p.row_value(key_row).as_deref(), Some(""), "the key row is available again");
    p.select(&sidebar);
    assert_eq!(p.row_value("logic.when($open == none)"), None, "not back");
    p.open_group("logic");
    assert_eq!(p.row_value(key_row).as_deref(), Some(""));
    assert_eq!(p.engine.find(&properties_row(key_row)), Some(mounted));
    p.open_group("interaction");
    // An event with filter arguments has a key row, and its fixed row where
    // no filter is required.
    assert_eq!(p.row_value("interaction.keyboard.key").as_deref(), Some(""));
    assert_eq!(p.row_value("interaction.keyboard.key(<name>, <phase>)").as_deref(), Some(""));
    assert_eq!(p.row_value("interaction.keyboard.shortcut"), None);
    assert_eq!(p.row_value("interaction.keyboard.shortcut(<chord>)").as_deref(), Some(""));
    // A rename gives the thing another identity, and its pending rows drop.
    p.enter(key_row, "($open == none)");
    assert_eq!(p.row_value("logic.when($open == none)").as_deref(), Some(""));
    p.rename("side");
    assert_eq!(p.row_value("logic.when($open == none)"), None);
}

/// 08 §6.1 item 3: a key's `:` is escaped in the line's identity
/// (`escape-identity`), so a `logic.when` whose condition holds `? :` is
/// written like any member.
#[test]
fn a_keyed_member_whose_key_needs_escaping_is_written() {
    let mut p = Direct::start();
    let sidebar = thing("sidebar");
    p.select(&sidebar);
    let member = "logic.when($open != none ? true : false, changes)";
    p.enter("logic.when(<condition>[, changes])", "($open != none ? true : false, changes)");
    assert_eq!(p.row_value(member).as_deref(), Some(""));
    p.enter(member, "set $selection = none");
    assert_eq!(p.error_under(member), None);
    p.select(&thing("stage"));
    p.select(&sidebar);
    assert_eq!(p.row_value(member).as_deref(), Some("set $selection = none"));
}

/// schema/00 §17 item 3.4: a written member of a keyed path is an ordinary
/// row labelled by its canonical key, before its path's key row.
#[test]
fn written_keyed_members_show_as_rows() {
    let mut p = Direct::start();
    p.select(&thing("sidebar/pages-panel/page"));
    assert_eq!(
        p.row_value("events.on.press").as_deref(),
        Some("[set $page = $item.file, set $selection = none]")
    );
    assert!(p.row_value("events.on.remove").is_some_and(|v| v.starts_with("[let $deleted = run-command(")));
    let ids = row_ids(&p);
    let at = ids.iter().position(|i| i == "events.on.press").unwrap();
    assert_eq!(ids[at + 1..at + 4], ["events.on.remove", "events.on.rename", "events.on.<custom-event>"]);
    p.select(SOURCE);
    assert_eq!(
        p.row_value("logic.when($source, changes)").as_deref(),
        Some("[set $pending = [], set $refusal = none]")
    );
}

/// The designed New project dialog input and the sidebar entry point.
const OPEN_PROJECT: &str = "screens/playground.dsn#playground/editor/project-controls/open";
const PROJECT_ERROR: &str = "screens/playground.dsn#playground/editor/project-controls/error";

#[test]
fn app_launch_starts_with_an_empty_workspace() {
    let p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.save("app-empty-start");
    assert!(page_rows(&p).is_empty(), "launch must not open the App's package");
    assert!(layer_names(&p).is_empty());
    assert_eq!(p.mark(), None);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none());
}

#[test]
fn opening_a_chosen_project_preserves_the_session_on_cancel_or_error() {
    use desen_core::base::archive::{Archive, Entry};
    use desen_frame::{DataPart, DataReply};
    let chosen = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/chosen\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        },
        Entry {
            path: "pages/home.dsn".into(),
            bytes: b"page home\n\nthing card\n  geometry.size: 80\n  appearance.fill.color: #123456\n"
                .to_vec(),
        },
    ])
    .unwrap()
    .to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&chosen);
    assert_eq!(open_page(&p), "pages/home.dsn");
    assert_eq!(layer_names(&p), ["card"]);
    let root = "pages/home.dsn#card";
    p.select(root);
    let baseline = p.engine.state(ROOT, "document").unwrap();
    p.enter("appearance.fill.color", "#654321");
    let edited = p.engine.state(ROOT, "document").unwrap();
    let selection = p.engine.state(EDITOR_ROOT, "selection").unwrap();
    let request = p.pick_project();
    p.project_reply(DataReply { request, part: DataPart::Cancelled });
    assert_eq!(p.engine.state(ROOT, "document"), Some(edited.clone()));
    assert_eq!(p.engine.state(EDITOR_ROOT, "selection"), Some(selection.clone()));
    assert_eq!(open_page(&p), "pages/home.dsn");
    let invalid = Archive::from_entries(vec![Entry {
        path: "package.dsn".into(),
        bytes: b"desen 1\n\npackage BROKEN\n".to_vec(),
    }])
    .unwrap()
    .to_bytes();
    let request = p.pick_project();
    p.project_reply(support::project::open_reply(request, &invalid));
    assert!(p.project_error().is_some());
    assert_eq!(p.engine.state(ROOT, "document"), Some(edited));
    assert_eq!(p.engine.state(EDITOR_ROOT, "selection"), Some(selection));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(baseline));
    p.open_project(&archive());
    assert_eq!(open_page(&p), "templates/editor-workspace.dsn");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(open_page(&p), "templates/editor-workspace.dsn", "undo cannot cross successful opening");
    p.new_project("test/next");
    let next = p.engine.state(ROOT, "document").unwrap();
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(next), "undo cannot cross New project");
}

impl Direct {
    fn pick_project(&mut self) -> u64 {
        let button = self.engine.find(OPEN_PROJECT).expect("the Open project button");
        let (x, y) = self.center(button);
        let out = self.click(x, y);
        out.requests
            .iter()
            .find_map(|request| match request {
                desen_frame::Request::Store { id, operation: desen_frame::StoreOperation::Open, .. } => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("Open project requests a folder")
    }

    fn project_reply(&mut self, reply: desen_frame::DataReply) {
        self.t += 1.0;
        self.engine.send(Message { t: self.t, body: MessageBody::Data(reply) });
        self.tick();
        self.settle();
    }

    fn open_project(&mut self, archive: &[u8]) {
        if let Some(cloud) = &mut self.cloud {
            let project = cloud.seed(archive, "Fixture project");
            let desen_core::base::json::Json::String(id) = project.get("id").unwrap() else {
                panic!("a seeded project's identity")
            };
            let id = id.clone();
            self.open_cloud_project(&id);
        } else {
            let request = self.pick_project();
            self.project_reply(support::project::open_reply(request, archive));
            assert_eq!(self.project_error(), None, "the chosen project opens");
        }
        // Editing fixtures choose the authored editor page through Pages.
        // Account tests use launch_blank_* to observe the actual entry page.
        let row = format!("{EDITOR_ROOT}/.sidebar/templates-panel/template{}", key("editor-workspace"));
        if let Some(row) = self.engine.find(&row) {
            self.press(row);
        }
    }

    fn open_cloud_project(&mut self, id: &str) {
        if !self.tree().nodes.values().any(|node| node.role == "button" && node.name == "Refresh") {
            if matches!(self.engine.state(ROOT, "dirty"), Some(desen_core::value::Value::Boolean(true))) {
                self.press(part(self, "sidebar/project-panel/storage-actions/save"));
                assert_eq!(
                    self.engine.state(ROOT, "savedDocument"),
                    self.engine.state(ROOT, "document"),
                    "the fixture saves through the real API before leaving the current project"
                );
            }
            self.press(self.named_control("button", "Your projects"));
        }
        self.press(self.named_control("button", "Refresh"));
        let suffix = format!("/project{}", key(id));
        let row = self
            .tree()
            .nodes
            .values()
            .find(|node| node.role == "button" && node.id.ends_with(&suffix))
            .expect("the chosen private project's visible row")
            .id
            .clone();
        self.press(self.engine.find(&row).unwrap());
        assert_eq!(self.project_error(), None, "the private project opens");
    }

    fn named_control(&self, role: &str, name: &str) -> u64 {
        let drawn = format!("{EDITOR_ROOT}/.stage/workspace/");
        let nodes = self
            .tree()
            .nodes
            .values()
            .filter(|node| node.role == role && node.name == name && !node.id.starts_with(&drawn))
            .collect::<Vec<_>>();
        let [node] = nodes.as_slice() else {
            panic!("one visible {role} named {name}; found {}", nodes.len())
        };
        self.engine.find(&node.id).expect("the control is mounted")
    }

    fn page_name(&mut self, name: &str) {
        let file = open_page(self);
        let stem = file.strip_prefix("pages/").unwrap().strip_suffix(".dsn").unwrap();
        let row = self.page_row(stem);
        let field =
            self.engine.find(&format!("{}/.body/name/label", self.engine.identity(row).unwrap())).unwrap();
        self.double_press(field);
        self.input(InputKind::Text(TextEvent::Insert { text: name.into() }));
        self.key_with("Enter", Modifiers::default());
        self.tick();
        self.tick();
    }

    fn entry(&mut self, name: &str) {
        let field = part(self, "sidebar/project-panel/entry/.field/text");
        self.commit(field, name);
    }

    fn add_root(&mut self, name: &str) {
        self.press(part(self, "sidebar/layers-panel/add-root"));
        self.rename(name);
    }

    /// Opens New project, enters its Package identity, then presses Create project (08 §8.11).
    fn new_project(&mut self, identity: &str) {
        if !self.tree().nodes.values().any(|node| node.role == "dialog" && node.name == "New project") {
            let new = self.named_control("button", "New project");
            self.press(new);
        }
        let field = self.named_control("textbox", "Package (owner/name)");
        self.press(field);
        self.input(InputKind::SelectAll { token: None });
        self.input(InputKind::Text(TextEvent::Insert { text: identity.into() }));
        self.tick();
        self.press(self.named_control("button", "Create project"));
    }

    /// The text under Package: why the last project was not started.
    fn project_error(&self) -> Option<String> {
        let modal = format!("{ROOT}/new-project/.error");
        self.engine
            .find(&modal)
            .map(|_| self.tree().node(&modal).name.clone())
            .or_else(|| self.engine.find(PROJECT_ERROR).map(|_| self.tree().node(PROJECT_ERROR).name.clone()))
    }
}

/// New project opens one empty page under the typed package identity.
/// It creates neither a screen nor an entry, and drops the old selection.
#[test]
fn new_project_opens_a_blank_page_without_a_screen_or_entry() {
    let mut p = Direct::start();
    let key_row = "events.on.<custom-event>";
    p.select(&thing("sidebar"));
    p.enter(key_row, ".press");
    p.new_project("desen/demo");
    p.save("playground-new-project");
    assert_eq!(page_rows(&p), [("pages/page-1.dsn".to_string(), true)]);
    assert!(layer_names(&p).is_empty());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none());
    assert_eq!(p.mark(), None);
    assert_eq!(p.project_error(), None);
    assert_eq!(
        p.tree().node(&format!("{EDITOR_ROOT}/.sidebar/project-panel/entry/.field/text")).value.as_deref(),
        Some("")
    );
    assert!(!p.engine.pipeline().things().any(|t| {
        p.engine.identity(t).is_some_and(|i| i.starts_with(&format!("{EDITOR_ROOT}/.stage/workspace/board[")))
    }));
    p.add_root("sketch");
    assert_eq!(layer_names(&p), ["sketch"]);
    assert_eq!(p.row_value("events.on.press"), None);
    p.row_field("structure.screen");
    assert_eq!(p.field_value("structure.screen").as_deref(), Some(""));
    assert!(p.stored.is_empty());
}

/// 08 §8.11 item 3: an identity whose `package.dsn` does not parse, here an
/// owner in capitals (D6103, 02 §5.2), starts nothing: the open project,
/// its page and its selection stay, and the reason shows under Package.
/// Text that parses as another identity is refused too. A good identity
/// then starts the project and the reason goes.
#[test]
fn a_malformed_package_name_starts_nothing_and_says_why() {
    let mut p = Direct::start();
    let title = thing("sidebar/pages-panel/header/title");
    p.select(&title);
    let pages_before = page_rows(&p);
    let layers_before = layer_names(&p);
    p.new_project("Desen/Demo");
    p.save("playground-new-project-refused");
    assert_eq!(p.project_error().as_deref(), Some("The `package` line names the package as `owner/name`."));
    assert_eq!(page_rows(&p), pages_before, "all authored pages and templates remain");
    assert_eq!(open_page(&p), "templates/editor-workspace.dsn");
    assert_eq!(layer_names(&p), layers_before);
    assert_eq!(p.highlighted(&title).as_deref(), Some("true"), "the selection stays");
    assert_eq!(p.row_value("content.text.value").as_deref(), Some("\"Pages\""));
    // Text that parses as another identity, here with a comment after it,
    // starts nothing either.
    p.new_project("desen/demo // mine");
    assert_eq!(p.project_error().as_deref(), Some("Write the package as `owner/name` and nothing else."));
    assert_eq!(open_page(&p), "templates/editor-workspace.dsn");
    p.new_project("desen/demo");
    assert_eq!(p.project_error(), None);
    assert_eq!(open_page(&p), "pages/page-1.dsn");
}

/// Start empty, create a template and a screen independently, choose entry,
/// and instance the template. Screen rename updates entry; page stays put.
#[test]
fn a_new_project_is_built_with_the_editors_commands() {
    let mut p = Direct::start();
    p.new_project("desen/demo");
    p.press(part(&p, "sidebar/templates-panel/header/create-template"));
    assert_eq!(open_page(&p), "templates/template-1.dsn");
    assert_eq!(layer_names(&p), ["template-1"]);
    p.select("templates/template-1.dsn#template-1");
    assert_eq!(p.field_value("structure.template").as_deref(), Some("true"));
    p.rename("card");
    assert_eq!(open_page(&p), "templates/card.dsn");
    p.assign("content.text.value", "\"Hello\"");
    assert_eq!(layer_names(&p), ["card"]);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel/.canvas-x")).is_none());
    p.press(p.page_row("page-1"));
    p.page_name("work");
    p.add_root("home");
    p.assign("structure.screen", "true");
    p.entry("home");
    let screen = "pages/work.dsn#home";
    let add = part(&p, "stage/toolbar/.add");
    p.press(add);
    let row = p.layer_row(screen);
    p.press(row);
    p.assign("structure.instance", "card");
    assert_eq!(p.error_under("structure.instance"), None);
    let text = p.drawn(screen, &format!("{screen}/thing-1"));
    assert!(glyphs(&p, text, "Hello") > 20);
    p.select(screen);
    p.rename("zeta");
    assert_eq!(open_page(&p), "pages/work.dsn");
    assert_eq!(
        p.tree().node(&format!("{EDITOR_ROOT}/.sidebar/project-panel/entry/.field/text")).value.as_deref(),
        Some("zeta")
    );
    p.press(part(&p, "sidebar/pages-panel/header/create-page"));
    let row = p.page_row("page-1");
    let remove = p.engine.find(&format!("{}/.body/remove", p.engine.identity(row).unwrap())).unwrap();
    p.press(remove);
    p.press(remove);
    assert_eq!(open_page(&p), "pages/work.dsn", "entry finds its containing page");
    assert!(p.stored.is_empty());
}

/// 08 §8.11 item 4: the authored account retry stays inert on the canvas.
#[test]
fn the_drawn_editor_starts_no_project() {
    let mut p = Direct::start();
    p.press(p.page_row("playground"));
    p.select("pages/playground.dsn#playground");
    p.assign("structure.example", "[{ name: anonymous, arguments: { width: 1440, height: 900 }, states: { \"playground@state.local:$account\": none } }]");
    let root = "pages/playground.dsn#playground[anonymous]";
    p.click(260.0, 20.0);
    p.tick();
    p.show_example(root);
    let before = p.engine.state(ROOT, "document").unwrap();
    let requests = p.cloud.as_ref().unwrap().requests.len();
    let retry = p.drawn(root, &format!("{root}/session-status/retry"));
    p.press(retry);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "the drawn account check performs no act");
    assert_eq!(
        p.cloud.as_ref().unwrap().requests.len(),
        requests,
        "preview handlers send no account request"
    );
}

/// The root of a template page's example, by the example's name (08 §6.2
/// item 2).
fn example(template: &str, name: &str) -> String {
    format!("templates/{template}.dsn#{template}[{name}]")
}

/// What the canvas draws for the thing at `path` of a template page's
/// example; `""` is its root.
fn drawn_in(p: &Direct, template: &str, name: &str, path: &str) -> u64 {
    let root = example(template, name);
    let id = if path.is_empty() { root.clone() } else { format!("{root}/{path}") };
    p.drawn(&root, &id)
}

/// The darkest red channel of the pixels in a drawn thing's box: about
/// 0x1E where its text is drawn in the panels' dark gray, about 0x9A where
/// it is dimmed.
fn darkest(p: &Direct, drawn: u64) -> u8 {
    let b = p.engine.bounds(drawn).expect("laid out");
    let (x0, y0) = (b.x.max(0.0) as u32, b.y.max(0.0) as u32);
    let (x1, y1) = (((b.x + b.width) as u32).min(W), ((b.y + b.height) as u32).min(H));
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| pixel(&p.pixels, x, y)[0])
        .min()
        .unwrap_or_else(|| {
            p.save("app-text-outside-test-viewport");
            panic!("the drawn text has no viewport pixels: {:?}, {b:?}", p.engine.identity(drawn))
        })
}

/// What `darkest` finds in a dimmed or muted text (#9A9A9A on the panels or
/// the canvas): no darker ink, and some ink.
const MUTED: std::ops::Range<u8> = 0x81..0xC0;

/// Pixels of the editor's red (#F24822) in a drawn thing's box, its
/// antialiased edges included.
fn red(p: &Direct, drawn: u64) -> usize {
    let b = p.engine.bounds(drawn).expect("laid out");
    let (x0, y0) = (b.x.max(0.0) as u32, b.y.max(0.0) as u32);
    let (x1, y1) = (((b.x + b.width) as u32).min(W), ((b.y + b.height) as u32).min(H));
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b, _] = pixel(&p.pixels, x, y);
            r > 0xD0 && g < 0xA0 && b < 0x80
        })
        .count()
}

/// 03 §6, 08 §9.5: the tool-button page shows its three examples side by
/// side: `inactive`, "Add" in dark text on the plain canvas, `active`,
/// "Select" in white on blue, and `disabled`, "Delete" in muted text.
#[test]
fn tool_button_page_shows_inactive_active_and_disabled() {
    let mut p = Direct::start();
    let row = p.page_row("tool-button");
    p.press(row);
    p.save("playground-tool-button-examples");
    let (inactive, active, disabled) = (
        drawn_in(&p, "tool-button", "inactive", ""),
        drawn_in(&p, "tool-button", "active", ""),
        drawn_in(&p, "tool-button", "disabled", ""),
    );
    let (a, b) = (p.engine.bounds(inactive).unwrap(), p.engine.bounds(active).unwrap());
    assert_eq!((b.x - (a.x + a.width), b.y), (80.0, a.y), "side by side");
    let c = p.engine.bounds(disabled).unwrap();
    assert!((c.x - (b.x + b.width) - 80.0).abs() < 0.01 && c.y == b.y, "side by side: {b:?} {c:?}");
    assert!(MUTED.contains(&darkest(&p, disabled)), "`disabled` is muted");
    assert!(darkest(&p, inactive) < 0x50, "`inactive` is not");
    let middle = |r: desen_core::layout::Rect| ((r.x + 4.0) as u32, (r.y + r.height / 2.0) as u32);
    let (x, y) = middle(a);
    assert_eq!(pixel(&p.pixels, x, y), [0xED, 0xED, 0xED, 255], "`inactive` has no fill");
    let (x, y) = middle(b);
    assert_eq!(pixel(&p.pixels, x, y), [0x0D, 0x99, 0xFF, 255], "`active` is blue");
    assert!(glyphs(&p, inactive, "Add") > 20, "dark text");
    assert!(glyphs(&p, active, "Select") > 20, "white text");
    let tree = p.tree();
    let label = |id: u64| {
        let node = tree.node(&p.engine.identity(id).unwrap());
        (node.name.clone(), state(node, "pressed").map(str::to_string))
    };
    assert_eq!(label(inactive), ("Button".to_string(), Some("false".to_string())));
    assert_eq!(label(active), ("Button".to_string(), Some("true".to_string())));
    assert_eq!(label(disabled), ("Button".to_string(), Some("false".to_string())));
}

/// The body owns the button interaction; its child owns text. A press
/// on that child bubbles through the instances and edits the bound tool.
#[test]
fn button_text_is_a_child_and_toolbar_selection_is_shared_with_the_host() {
    let mut p = Direct::start();
    let add_label = part(&p, "stage/toolbar/.add/.label");
    p.press(add_label);
    assert_eq!(p.engine.state(EDITOR_ROOT, "tool"), Some(desen_core::value::Value::symbol("add")));
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar")).is_none());
    let input = p.named_control("textbox", "AI design request");
    p.press(input);
    p.key_with("Escape", Modifiers::default());
    p.tick();
    let select_label = part(&p, "stage/toolbar/.select/.label");
    p.press(select_label);
    assert_eq!(p.engine.state(EDITOR_ROOT, "tool"), Some(desen_core::value::Value::symbol("select")));
    for button in ["add", "select", "delete", "tokens"] {
        let id = format!("{EDITOR_ROOT}/.stage/toolbar/.{button}");
        assert_eq!(
            state(p.tree().node(&id), "pressed"),
            Some(if button == "select" { "true" } else { "false" })
        );
    }
    p.press(p.page_row("tool-button"));
    for variant in ["inactive", "active", "disabled"] {
        let text = drawn_in(&p, "tool-button", variant, "label");
        let bounds = p.engine.bounds(text).unwrap();
        assert!(bounds.width > 0.0 && bounds.height > 0.0);
        let body = drawn_in(&p, "tool-button", variant, "");
        assert_eq!(p.tree().node(&p.engine.identity(body).unwrap()).name, "Button");
    }
    p.select("templates/tool-button.dsn#tool-button/label");
    assert_eq!(p.field_value("content.text.value").as_deref(), Some("$label"));
    p.select("templates/tool-button.dsn#tool-button");
    p.row_field("content.text.value");
    assert_eq!(p.field_value("content.text.value").as_deref(), Some(""));
    assert_eq!(p.field_value("interaction.pointer.click").as_deref(), Some("emit press"));
}

/// The Screen composes a reusable toolbar. Its examples are inert canvas
/// drawings; editing their shared source is an ordinary Properties action.
#[test]
fn toolbar_is_an_independent_template_and_its_drawn_buttons_are_inert() {
    let mut p = Direct::start();
    p.select(&thing("stage/toolbar"));
    assert_eq!(p.field_value("structure.instance").as_deref(), Some("toolbar"));
    assert_eq!(p.row_value("tool").as_deref(), Some("$tool"));
    p.press(p.page_row("toolbar"));
    let add = drawn_in(&p, "toolbar", "select", "add/.label");
    let before = p.engine.state(EDITOR_ROOT, "tool");
    p.press(add);
    assert_eq!(p.engine.state(EDITOR_ROOT, "tool"), before, "the drawing runs no toggle handler");
    p.select("templates/toolbar.dsn#toolbar");
    assert!(p.field_value("structure.parameters").unwrap().contains("bind"));
    p.select("templates/toolbar.dsn#toolbar/add");
    assert_eq!(p.field_value("events.on.press").as_deref(), Some("set $tool = add"));
    p.enter("label", "\"Create\"");
    assert_eq!(
        p.tree().node(&p.engine.identity(drawn_in(&p, "toolbar", "select", "add")).unwrap()).name,
        "Create"
    );
}

/// The input owns its padding inside the painted body, so the padding
/// remains a clickable part of the editor rather than a dead strip.
#[test]
fn an_input_inside_its_body_keeps_padding_clicks_editable() {
    let mut p = Direct::start();
    p.new_project("desen/input-body");
    p.add_root("card");
    let input = p.engine.find(NAME_FIELD).unwrap();
    let body = p.engine.find(NAME_FIELD.trim_end_matches("/text")).unwrap();
    let bounds = p.engine.bounds(body).unwrap();
    p.click((bounds.x + 2.0) as f32, (bounds.y + bounds.height / 2.0) as f32);
    p.tick();
    assert_eq!(p.engine.focused(), Some(input));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("card"));
}

/// A screen and a template of a test package: the sample project the
/// playground's `in-use` example holds, whose featured card the
/// properties-panel page shows selected.
const SAMPLE: [(&str, &str); 2] = [
    (
        "pages/home.dsn",
        "page home\n  placements: { home: { x: 40, y: 40 } }\n\nthing home\n  structure.screen: true\n  geometry.size.width: 320\n  layout.distribution.gap: 12\n  layout.distribution.padding: 16\n  \
         appearance.fill.color: #FFFFFF\n\n  thing title\n    content.text.value: \"Home\"\n    content.text.size: 20\n    \
         content.text.weight: 600\n\n  thing featured\n    title: \"Featured\"\n    structure.instance: card\n\n  \
         thing drafts\n    existence.mounted: false\n\n    thing draft\n      title: \"Draft\"\n      \
         structure.instance: card\n",
    ),
    (
        "templates/card.dsn",
        "thing card\n  layout.distribution.gap: 4\n  layout.distribution.padding: 12\n  appearance.fill.color: #F2F2F2\n  \
         appearance.border.radius: 8\n  structure.template: true\n  structure.parameters: { $title: text }\n\n  \
         thing heading\n    content.text.value: $title\n    content.text.size: 14\n    content.text.weight: 600\n\n  \
         thing body\n    content.text.value: \"A card of the sample.\"\n    content.text.size: 12\n    \
         content.text.fill: #6B6B6B\n",
    ),
];

/// A row of the properties-panel page's `selected` example, drawn: its
/// label, its field's text and the text under it, if any.
fn drawn_row(p: &Direct, path: &str) -> (String, Option<String>, Option<String>) {
    let tree = p.tree();
    let root = example("properties-panel", "selected");
    let at = |part: &str| drawn_identity(&root, &format!("{root}/{path}/.{part}"));
    let error = p
        .engine
        .find(&at("error"))
        .filter(|&t| p.engine.bounds(t).is_some_and(|b| b.height > 0.0))
        .map(|t| tree.node(&p.engine.identity(t).unwrap()).name.clone());
    let field = tree.node(&p.engine.identity(p.engine.find(&at("field/text")).unwrap()).unwrap());
    let name = tree.node(&p.engine.identity(p.engine.find(&at("name")).unwrap()).unwrap());
    (name.name.clone(), field.value.clone(), error)
}

/// 03 §6: the properties-panel page draws its one example, `selected`: a
/// small panel in the Properties panel's gray, its title, the Name row and
/// then its rows, one of them with the reason its command was refused in
/// red under a red field, and no other row in red.
#[test]
fn properties_panel_page_draws_the_selected_example_with_its_rows() {
    let mut p = Direct::start();
    let row = p.page_row("properties-panel");
    p.press(row);
    p.save("playground-properties-panel-example");
    assert_eq!(example_names(&p).len(), 1, "one example");
    assert_eq!(example_name(&p, &example("properties-panel", "selected")).0, "selected");
    let panel = drawn_in(&p, "properties-panel", "selected", "");
    let b = p.engine.bounds(panel).unwrap();
    assert_eq!(b.width, 320.0);
    let last = p
        .engine
        .bounds(drawn_in(
            &p,
            "properties-panel",
            "selected",
            "group[\"structure\"]/.row[\"structure.instance\"]",
        ))
        .unwrap();
    assert!(
        (b.y + b.height - last.y - last.height - 8.0).abs() < 0.01,
        "the panel hugs its final row and padding"
    );
    assert_eq!(pixel(&p.pixels, (b.x + 4.0) as u32, (b.y + 4.0) as u32), [0xF7, 0xF7, 0xF7, 255]);
    let title = drawn_in(&p, "properties-panel", "selected", "title");
    assert!(glyphs(&p, title, "Properties") > 20, "its title");
    for (group, expanded) in [
        ("arguments", "true"),
        ("geometry", "false"),
        ("appearance", "false"),
        ("events", "false"),
        ("structure", "true"),
    ] {
        let header = drawn_in(&p, "properties-panel", "selected", &format!("group{}/.header", key(group)));
        let identity = p.engine.identity(header).unwrap();
        assert_eq!(state(p.tree().node(&identity), "expanded"), Some(expanded), "{group}");
    }
    let root = example("properties-panel", "selected");
    for id in ["geometry.size.width", "appearance.fill.color", "events.on.<custom-event>"] {
        let path = format!("{root}/group{}/.row{}/.field/text", key(property_group(id)), key(id));
        assert!(
            !p.tree().nodes.contains_key(&drawn_identity(&root, &path)),
            "the closed field is absent from semantics: {id}"
        );
    }
    let rows: Vec<_> = [
        "name",
        "group[\"arguments\"]/.row[\"title\"]",
        "group[\"structure\"]/.row[\"structure.template\"]",
        "group[\"structure\"]/.row[\"structure.instance\"]",
    ]
    .iter()
    .map(|path| drawn_row(&p, path))
    .collect();
    let refusal = "Only the root of a `templates/` file is a template.";
    let row = |name: &str, value: &str, error: Option<&str>| {
        (name.to_string(), Some(value.to_string()), error.map(str::to_string))
    };
    assert_eq!(
        rows,
        [
            row("Name", "featured", None),
            row("title", "\"Featured\"", None),
            row("structure.template", "true", Some(refusal)),
            row("structure.instance", "card", None),
        ]
    );
    for path in
        ["name", "group[\"arguments\"]/.row[\"title\"]", "group[\"structure\"]/.row[\"structure.instance\"]"]
    {
        assert_eq!(
            red(&p, drawn_in(&p, "properties-panel", "selected", &format!("{path}/.field"))),
            0,
            "{path}"
        );
    }
    let refused = "group[\"structure\"]/.row[\"structure.template\"]";
    assert!(red(&p, drawn_in(&p, "properties-panel", "selected", &format!("{refused}/.field"))) > 20);
    assert!(red(&p, drawn_in(&p, "properties-panel", "selected", &format!("{refused}/.error"))) > 20);
}

/// The properties-panel page's `selected` example is what the running
/// editor shows for the sample's featured card: its name, its rows in the
/// panel's order with their texts, and, once `true` is committed in its
/// `structure.template` row, that text and the reason `run-command` gives
/// under it.
#[test]
fn the_properties_panel_example_is_what_the_editor_shows() {
    let mut p = Direct::start_with(archive_with(&SAMPLE));
    let row = p.page_row("home");
    p.press(row);
    p.select("pages/home.dsn#home/featured");
    p.enter("structure.template", "true");
    let ids = row_ids(&p);
    let mut real = Vec::new();
    real.push(("title".to_string(), p.row_value("title"), p.error_under("title")));
    for id in ["geometry.size.width", "appearance.fill.color", "events.on.<custom-event>"] {
        assert_eq!(p.row_value(id), None, "the unassigned parent is initially closed: {id}");
    }
    for id in ["structure.template", "structure.instance"] {
        real.push((id.to_string(), p.row_value(id), p.error_under(id)));
    }
    let name = p.tree().node(NAME_FIELD).value.clone();
    let order: Vec<&String> = ids.iter().filter(|i| real.iter().any(|(r, ..)| r == *i)).collect();
    let labels: Vec<&String> = real.iter().map(|(r, ..)| r).collect();
    assert_eq!(order, labels, "the example keeps the panel's order");
    assert_eq!(ids[..2], ["Name", "title"], "the argument row first");
    let row = p.page_row("properties-panel");
    p.press(row);
    assert_eq!(drawn_row(&p, "name").1, name);
    for (id, value, error) in real {
        assert_eq!(
            drawn_row(&p, &format!("group{}/.row{}", key(property_group(&id)), key(&id))),
            (id.clone(), value, error),
            "{id}"
        );
    }
    assert!(p.stored.is_empty());
}

/// 03 §6: the page-item page shows a `page`, the `current` one,
/// highlighted with its "×", and `deleting`, the open page asking once
/// more with a red "Delete" (its `$asking` state).
#[test]
fn page_item_page_shows_the_open_page_and_its_delete_question() {
    let mut p = Direct::start();
    let row = p.page_row("page-item");
    p.press(row);
    p.save("playground-page-item-examples");
    let fill = |p: &Direct, name: &str| {
        let b = p.engine.bounds(drawn_in(p, "page-item", name, "")).unwrap();
        pixel(&p.pixels, (b.x + 6.0) as u32, (b.y + b.height / 2.0) as u32)
    };
    assert_eq!(fill(&p, "page"), [0xED, 0xED, 0xED, 255], "a page is not highlighted");
    assert_eq!(fill(&p, "current"), [0xDC, 0xEE, 0xFF, 255], "the open page is");
    let tree = p.tree();
    let node = |name: &str, path: &str| {
        tree.node(&p.engine.identity(drawn_in(&p, "page-item", name, path)).unwrap())
    };
    assert_eq!(state(node("page", "body/name"), "current"), Some("false"));
    assert_eq!(state(node("current", "body/name"), "current"), Some("true"));
    assert!(
        p.engine
            .find(&drawn_identity(
                &example("page-item", "page"),
                &format!("{}/body/remove", example("page-item", "page"))
            ))
            .is_none_or(|t| p.engine.bounds(t).is_none_or(|b| b.width == 0.0)),
        "only the open page's row deletes"
    );
    assert_eq!(node("current", "body/remove").name, "Delete card");
    assert_eq!(node("deleting", "body/remove").name, "Confirm deleting card");
    assert_eq!(red(&p, drawn_in(&p, "page-item", "current", "body/remove")), 0);
    assert!(red(&p, drawn_in(&p, "page-item", "deleting", "body/remove")) > 20, "a red \"Delete\"");
}

/// 03 §6, 08 §9.4 item 4: the layer-row page shows a `thing`, the
/// `selected` one highlighted, a `nested` one indented, an `instance`
/// with its template's name, muted, and an `undrawn` one dimmed.
#[test]
fn layer_row_page_shows_selected_nested_instance_and_undrawn() {
    let mut p = Direct::start();
    let row = p.page_row("layer-row");
    p.press(row);
    p.save("playground-layer-row-examples");
    let root = |name: &str| p.engine.bounds(drawn_in(&p, "layer-row", name, "")).unwrap();
    let name = |name: &str| drawn_in(&p, "layer-row", name, "name");
    let fill = |name: &str| {
        let b = root(name);
        pixel(&p.pixels, (b.x + b.width - 3.0) as u32, (b.y + b.height / 2.0) as u32)
    };
    assert_eq!(fill("thing"), [0xED, 0xED, 0xED, 255]);
    assert_eq!(fill("selected"), [0xDC, 0xEE, 0xFF, 255], "the selected row is highlighted");
    let indent = |row: &str| p.engine.bounds(name(row)).unwrap().x - root(row).x;
    assert_eq!(
        (indent("thing"), indent("nested")),
        (24.0, 24.0 + 2.0 * 12.0),
        "a toggle gutter and one step in per level"
    );
    // A button's texts are its name, not nodes of their own: the template's
    // name is seen in its pixels.
    let template = drawn_in(&p, "layer-row", "instance", "template");
    assert!(MUTED.contains(&darkest(&p, template)), "the template's name is drawn, muted");
    assert!(darkest(&p, name("instance")) < 0x50, "the thing's name is not");
    let untemplated = drawn_identity(
        &example("layer-row", "thing"),
        &format!("{}/template", example("layer-row", "thing")),
    );
    assert!(
        p.engine.find(&untemplated).is_none_or(|t| p.engine.bounds(t).is_none_or(|b| b.width == 0.0)),
        "a thing that is no instance shows none"
    );
    assert!(darkest(&p, name("thing")) < 0x50);
    assert!(MUTED.contains(&darkest(&p, name("undrawn"))), "a thing no example draws is dimmed");
}

/// 03 §6: the property-row page shows a `written` row, an `empty` one, a
/// `read-only` one, an `invalid` one with `check-value`'s message and a
/// `refused` one with `run-command`'s reason, each in red under a red
/// field, the Name row and a key row.
#[test]
fn property_row_page_shows_the_invalid_and_refused_examples() {
    let mut p = Direct::start();
    let row = p.page_row("property-row");
    p.press(row);
    p.save("playground-property-row-examples");
    let tree = p.tree();
    let node = |name: &str, path: &str| {
        tree.node(&p.engine.identity(drawn_in(&p, "property-row", name, path)).unwrap())
    };
    let field = |name: &str| node(name, "field/text");
    assert_eq!(field("written").value.as_deref(), Some("#0D99FF"));
    assert_eq!(field("empty").value.as_deref(), Some(""));
    assert_eq!(state(field("read-only"), "readonly"), Some("true"));
    assert_eq!(state(field("written"), "readonly"), Some("false"));
    let b = p.engine.bounds(drawn_in(&p, "property-row", "read-only", "field")).unwrap();
    assert_eq!(
        pixel(&p.pixels, (b.x + b.width - 3.0) as u32, (b.y + b.height / 2.0) as u32),
        [0xF0, 0xF0, 0xF0, 255],
        "a read-only field is gray"
    );
    for (name, text, message) in [
        ("invalid", "#0D99FZ", "A color is `#` and 3, 4, 6 or 8 hex digits."),
        ("refused", "true", "Only the root of a `templates/` file is a template."),
    ] {
        assert_eq!(field(name).value.as_deref(), Some(text), "{name}");
        assert_eq!(node(name, "error").name, message, "{name}");
    }
    for name in ["written", "empty", "read-only", "name", "key"] {
        assert!(
            p.engine
                .find(&drawn_identity(
                    &example("property-row", name),
                    &format!("{}/error", example("property-row", name))
                ))
                .is_none_or(|t| p.engine.bounds(t).is_none_or(|b| b.height == 0.0)),
            "{name} shows no error"
        );
    }
    assert_eq!(node("name", "name").name, "Name");
    assert_eq!(field("name").value.as_deref(), Some("title"));
    assert_eq!(node("key", "name").name, "events.on.<custom-event>");
    assert_eq!(field("color").value.as_deref(), Some("#6B6B6B"));
    assert_eq!(field("color-empty").value.as_deref(), Some(""));
    // New controls can make an authored example wider. Inspect its actual
    // pixels only after bringing that example into view, as a person does.
    for name in ["invalid", "refused"] {
        p.show_example(&example("property-row", name));
        assert!(red(&p, drawn_in(&p, "property-row", name, "field")) > 20, "{name}: a red border");
        assert!(red(&p, drawn_in(&p, "property-row", name, "error")) > 20, "{name}: a red message");
    }
    for name in ["written", "empty", "read-only", "name", "key"] {
        p.show_example(&example("property-row", name));
        assert_eq!(red(&p, drawn_in(&p, "property-row", name, "field")), 0, "{name}");
    }
    // Bring the authored examples into view through the canvas scroller.
    // Inspect real pixels, including the absence of an invented empty color.
    for (name, expected) in [("color", [0x6B, 0x6B, 0x6B, 255]), ("color-empty", [255; 4])] {
        let swatch = drawn_in(&p, "property-row", name, "field/swatch");
        let b = p.engine.bounds(swatch).unwrap();
        let workspace = p.engine.bounds(part(&p, "stage/workspace")).unwrap();
        let x = (workspace.x + workspace.width / 2.0) as f32;
        let y = (workspace.y + workspace.height / 2.0) as f32;
        p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        p.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: (b.x - f64::from(x)) as f32, y: 0.0 },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        p.settle();
        let b = p.engine.bounds(swatch).unwrap();
        assert_eq!(
            pixel(&p.pixels, (b.x + b.width / 2.0) as u32, (b.y + b.height / 2.0) as u32),
            expected,
            "{name}: the canvas draws the authored swatch"
        );
    }
}

/// 08 §9.4 item 4: a Layers row of an instance shows its template's name
/// beside the thing's, muted, and the row keeps the thing's name as its
/// own; a thing that is no instance shows none. The text itself is read in
/// the core playground tests.
#[test]
fn layers_name_the_template_of_an_instance() {
    let mut p = Direct::start();
    p.save("playground-layers-templates");
    for (path, instance) in [
        ("stage/workspace/selection", true),
        ("sidebar/layers-panel/layer", true),
        ("sidebar", false),
        ("stage/toolbar", true),
    ] {
        let row = p.layer_row(&thing(path));
        let identity = p.engine.identity(row).unwrap();
        assert_eq!(p.tree().node(&identity).name, path.rsplit('/').next().unwrap(), "{path}");
        let template = p.engine.find(&format!("{identity}/.template"));
        assert_eq!(template.is_some(), instance, "{path}");
        if let Some(template) = template {
            let b = p.engine.bounds(template).unwrap();
            let name = p.engine.bounds(p.engine.find(&format!("{identity}/.name")).unwrap()).unwrap();
            assert_eq!(b.x, name.x + name.width + 6.0, "{path}: beside the name");
            assert!(MUTED.contains(&darkest(&p, template)), "{path}: muted");
        }
    }
}

/// 08 §9.4 item 4, §9.5: a template's Layers branch follows that
/// example's mounted nodes. The empty branch has no Properties panel;
/// the selected in-use branch draws it and the sample project's rows.
#[test]
fn layers_dim_a_thing_with_no_drawn_node() {
    let mut p = Direct::start();
    let in_use = variant_row(&mut p, "editor-workspace", 1);
    p.press(in_use);
    let name = |p: &mut Direct, path: &str| {
        let row = p.layer_row(&format!("{}@example:1", thing(path)));
        let identity = p.engine.identity(row).unwrap();
        p.engine.find(&format!("{identity}/.name")).unwrap()
    };
    for (path, dimmed) in [
        ("sidebar/project-panel/entry", false),
        ("sidebar/pages-panel/page", false),
        ("properties-panel", false),
    ] {
        let at = name(&mut p, path);
        assert_eq!(MUTED.contains(&darkest(&p, at)), dimmed, "{path}");
    }
    let empty = p.layer_row(&thing("properties-panel"));
    let empty = p.engine.find(&format!("{}/.name", p.engine.identity(empty).unwrap())).unwrap();
    assert!(MUTED.contains(&darkest(&p, empty)), "the empty branch does not draw Properties");
    p.press(p.page_row("playground"));
    let error = p.layer_row("pages/playground.dsn#playground/editor/project-controls/error");
    let error = p.engine.find(&format!("{}/.name", p.engine.identity(error).unwrap())).unwrap();
    assert!(MUTED.contains(&darkest(&p, error)), "the account error has no mounted example node");
    // A test page with a closed panel: the panel is drawn, not mounted,
    // and what is inside it has no canvas node.
    let mut p = Direct::start_with(archive_with(&[CLOSED]));
    let row = p.page_row("closed");
    p.press(row);
    p.save("playground-layers-dimmed");
    let sources =
        ["pages/closed.dsn#closed", "pages/closed.dsn#closed/panel", "pages/closed.dsn#closed/panel/title"];
    let rows = p.layer_rows();
    assert_eq!(rows.len(), sources.len());
    let rows: Vec<(String, bool)> = rows
        .into_iter()
        .zip(sources)
        .map(|(r, source)| {
            assert_eq!(p.layer_row(source), r);
            let at = p.engine.find(&format!("{}/.name", p.engine.identity(r).unwrap())).unwrap();
            (p.tree().node(&p.engine.identity(r).unwrap()).name.clone(), MUTED.contains(&darkest(&p, at)))
        })
        .collect();
    let expected = [("closed", false), ("panel", true), ("title", true)].map(|(n, d)| (n.to_string(), d));
    assert_eq!(rows, expected);
}

/// A screen of a test package with a closed panel.
const CLOSED: (&str, &str) = (
    "pages/closed.dsn",
    "page closed\n  placements: { closed: { x: 40, y: 40 } }\n\nthing closed\n  structure.screen: true\n  geometry.size.width: 200\n  geometry.size.height: 100\n  appearance.fill.color: #FFFFFF\n\n  \
     thing panel\n    existence.mounted: false\n\n    thing title\n      content.text.value: \"Hidden\"\n",
);

/// The shared editor's authored examples show an empty workspace and a
/// sample project with its screen selected. The nested selection and
/// Properties panel are part of the same ordinary canvas design.
#[test]
fn the_playground_page_draws_the_editor_in_use_with_a_sample_project() {
    let mut p = Direct::start();
    let at = |p: &Direct, id: &str| {
        let id = if id.is_empty() { IN_USE.to_string() } else { format!("{IN_USE}/{id}") };
        p.drawn(IN_USE, &id)
    };
    // Pan the canvas to the second example, as a person scrolls to it.
    let root = p.engine.bounds(at(&p, "")).unwrap();
    let empty = p.engine.bounds(p.drawn(EMPTY, EMPTY)).unwrap();
    assert_eq!((root.x - (empty.x + empty.width), root.y), (80.0, empty.y), "beside `empty`");
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 700.0, y: 400.0 },
        delta: Point { x: (root.x - 280.0) as f32, y: 0.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers::default(),
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.settle();
    p.save("playground-in-use");
    let tree = p.tree();
    let named = |id: &str| tree.node(&p.engine.identity(at(&p, id)).unwrap()).clone();
    let pages: Vec<(String, Option<String>)> = ["home"]
        .iter()
        .map(|page| {
            let n = named(&format!("sidebar/pages-panel/page{}/.body/name", key(page)));
            (n.name.clone(), state(&n, "current").map(str::to_string))
        })
        .collect();
    let page = |file: &str, current: &str| (file.to_string(), Some(current.to_string()));
    assert_eq!(pages, [page("home", "true")]);
    let template = named(&format!("sidebar/templates-panel/template{}/.body/name", key("card")));
    assert_eq!((template.name.as_str(), state(&template, "current")), ("card", Some("false")));
    let home = "pages/home.dsn#home";
    let layer = |thing: &str| format!("sidebar/layers-panel/layer{}", key(&format!("{home}{thing}")));
    let things =
        ["", "/title", "/featured", "/featured/.heading", "/featured/.body", "/drafts", "/drafts/draft"];
    let labels: Vec<String> = things.iter().map(|t| named(&layer(t)).name).collect();
    assert_eq!(labels, ["home", "title", "featured", "heading", "body", "drafts", "draft"]);
    for t in ["/featured", "/drafts/draft"] {
        let template = darkest(&p, at(&p, &format!("{}/.template", layer(t))));
        assert!(MUTED.contains(&template), "{t}: its template, muted");
    }
    let selected: Vec<Option<String>> =
        things.iter().map(|t| state(&named(&layer(t)), "selected").map(str::to_string)).collect();
    assert_eq!(
        selected,
        ["true", "false", "false", "false", "false", "false", "false"].map(|state| Some(state.to_string())),
        "the authored home screen is selected"
    );
    let dimmed: Vec<bool> =
        things.iter().map(|t| MUTED.contains(&darkest(&p, at(&p, &format!("{}/.name", layer(t)))))).collect();
    assert_eq!(dimmed, [false, false, false, false, false, true, true], "what nothing draws is dimmed");
    let frame = drawn_identity(IN_USE, &format!("{IN_USE}/stage/workspace/selection"));
    assert!(p.engine.find(&frame).is_some(), "the nested selection is authored");
    // Its canvas draws the sample's home screen: a canvas nested in the
    // drawn editor.
    let board = format!("stage/workspace/board{}", key(home));
    let title = format!("{board}/.child{}", key(&format!("{home}/title")));
    let heading = format!(
        "{board}/.child{}/.child{}",
        key(&format!("{home}/featured")),
        key(&format!("{home}/featured/.heading"))
    );
    assert_eq!(named(&title).name, "Home");
    assert_eq!(named(&heading).name, "Featured");
    assert!(glyphs(&p, at(&p, &title), "Home") > 20, "drawn in its box");
    let panel = drawn_identity(IN_USE, &format!("{IN_USE}/properties-panel"));
    assert!(p.engine.find(&panel).is_some(), "the selected screen has its nested Properties panel");
    assert_eq!(named("properties-panel/.name/.field/text").value.as_deref(), Some("home"));
    assert_selection_box(p.engine.bounds(p.engine.find(&frame).unwrap()), p.engine.bounds(at(&p, &board)));
    // The running editor still edits its own package.
    assert_eq!(sidebar_rows(&p, "pages-panel/page"), 4);
    assert_eq!(sidebar_rows(&p, "templates-panel/template"), authored_template_names().len());
    assert_eq!(page_rows(&p).iter().filter(|(_, open)| *open).count(), 1);
    assert!(p.stored.is_empty());
}

/// Selecting a nested instance changes the property rows without carrying layout to another frame.
#[test]
fn selecting_an_instance_from_its_template_root_settles_without_layout_diagnostics() {
    for (width, height, density) in [(787.0, 837.0, 1.0), (1280.0, 800.0, 2.0), (1600.0, 900.0, 1.0)] {
        let mut env = environment();
        env.viewport.width = width;
        env.viewport.height = height;
        env.density = density;
        let mut p = Direct::launch_in(archive(), Vec::new(), env);
        p.press(p.page_row("toolbar"));
        p.select("templates/toolbar.dsn#toolbar");
        p.settle();
        p.reported.clear();
        let root = "templates/toolbar.dsn#toolbar[select]";
        p.press(p.drawn(root, &format!("{root}/add")));
        assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("add"));
        assert!(p.reported.is_empty(), "{width}x{height}: {:?}", p.reported);
    }
}

/// Scrolling the template root's Properties panel must not create layout feedback.
#[test]
fn scrolling_template_properties_settles_without_layout_diagnostics() {
    for (width, height, density) in [(787.0, 837.0, 1.0), (1280.0, 800.0, 2.0), (1600.0, 900.0, 1.0)] {
        let mut env = environment();
        env.viewport.width = width;
        env.viewport.height = height;
        env.density = density;
        let mut p = Direct::launch_in(archive(), Vec::new(), env);
        p.press(p.page_row("toolbar"));
        let row = p.layer_row("templates/toolbar.dsn#toolbar");
        p.press(row);
        p.settle();
        p.reported.clear();
        let (x, y) = p.center(part(&p, "properties-panel"));
        p.pointer(PointerPhase::Move, x, y);
        p.tick();
        for (step, dy) in [87.5; 80].into_iter().chain([1600.0, -3200.0, 8000.0, -8000.0]).enumerate() {
            p.scroll(x, y, dy);
            assert!(
                !p.reported.iter().any(|code| code == "R7205"),
                "{width}x{height}, step {step}, delta {dy}: {:?}",
                p.reported
            );
        }
        assert!(!p.reported.iter().any(|code| code == "R7205"), "{width}x{height}: {:?}", p.reported);
    }
}

/// 07 §7.1, §7.5: the editor's own layout settles within LAYOUT_PASSES in
/// every frame of a person's session with the playground page: a launch in
/// a wide window, window resizes (the web shell's logical sizes are device
/// pixels over the density, so fractional), ctrl+wheel zooms in and out at
/// several points of the canvas, wheel and shift+wheel pans, selecting on
/// the canvas and in Layers, and opening every page. No frame carries
/// layout over to the next one (R7205), so none shows a stale layout.
#[test]
fn the_editors_layout_settles_in_every_frame() {
    let mut wide = environment();
    wide.viewport.width = 2400.0;
    wide.viewport.height = 1300.0;
    let mut p = Direct::launch_in(archive(), Vec::new(), wide.clone());
    let mut carried = Vec::new();
    let mut step = |p: &mut Direct, label: String| {
        // The frames of the step, until nothing is due; a layout carried
        // over asks for the next frame, so one that never settles asks for
        // every frame.
        let settled = (0..200).any(|_| {
            let out = p.tick();
            out.frame.is_none() && out.schedule.due.is_none() && !out.schedule.vsync
        });
        let count = p.reported.iter().filter(|code| *code == "R7205").count();
        if count > 0 || !settled {
            let settled = if settled { "" } else { ", and still not settled" };
            carried.push(format!("{label}: {count} frames{settled}"));
        }
        p.reported.clear();
    };
    step(&mut p, "launch".into());
    let row = p.page_row("editor-workspace");
    p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
    p.press(row);
    step(&mut p, "open the playground page".into());
    let wheel = |p: &mut Direct, (x, y): (f64, f64), delta: (f64, f64), modifiers: Modifiers| {
        // A pause first, so each wheel begins a new wheel sequence
        // (schema/03 S8).
        p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
        p.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x: x as f32, y: y as f32 },
            delta: Point { x: delta.0 as f32, y: delta.1 as f32 },
            unit: desen_frame::WheelUnit::Px,
            modifiers,
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
    };
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    // Zooms and pans at points spread over the canvas, as fractions of it.
    let gestures = |p: &mut Direct, step: &mut dyn FnMut(&mut Direct, String), at: &str| {
        let canvas = p.engine.bounds(part(p, "stage/workspace")).expect("laid out");
        let point = |fx: f64, fy: f64| (canvas.x + canvas.width * fx, canvas.y + canvas.height * fy);
        let zooms = [
            ((0.62, 0.15), 23.0),
            ((0.45, 0.4), -3.5),
            ((0.5, 0.6), 7.4),
            ((0.9, 0.1), 23.2),
            ((0.05, 0.6), -33.5),
            ((0.2, 0.2), -4.7),
            ((0.15, 0.95), -16.0),
            ((0.35, 0.22), -5.4),
            ((0.7, 0.8), 120.0),
            ((0.3, 0.5), -120.0),
        ];
        for ((fx, fy), dy) in zooms {
            wheel(p, point(fx, fy), (0.0, dy), ctrl);
            step(p, format!("{at}: ctrl+wheel {dy} at ({fx}, {fy}) of the canvas"));
        }
        for (delta, modifiers) in [
            ((0.0, 240.0), Modifiers::default()),
            ((0.0, -400.0), shift),
            ((-90.0, 60.0), Modifiers::default()),
        ] {
            wheel(p, point(0.5, 0.5), delta, modifiers);
            step(p, format!("{at}: pan {delta:?}"));
        }
    };
    gestures(&mut p, &mut step, "wide window");
    for (width, height) in [(1919.5, 1079.5), (2559.5, 1339.0), (1163.636, 605.909), (2400.0, 1300.0)] {
        p.t += 1.0;
        let mut viewport = wide.viewport;
        (viewport.width, viewport.height) = (width, height);
        let update = desen_frame::EnvironmentUpdate { viewport: Some(viewport), ..Default::default() };
        p.engine.send(Message { t: p.t, body: MessageBody::Environment(update) });
        step(&mut p, format!("window resized to {width} × {height}"));
        gestures(&mut p, &mut step, &format!("{width} × {height}"));
    }
    // Selecting on the canvas and in Layers, then zooming around the frame.
    p.show_example(IN_USE);
    let drawn = p.drawn(IN_USE, &in_use_node("sidebar/layers-panel/title"));
    p.press(drawn);
    step(&mut p, "select on the canvas".into());
    gestures(&mut p, &mut step, "selected on the canvas");
    let row = p.layer_row(&thing("stage/toolbar"));
    p.press(row);
    step(&mut p, "select in Layers".into());
    gestures(&mut p, &mut step, "selected in Layers");
    let pages: Vec<String> = page_rows(&p)
        .into_iter()
        .map(|(file, _)| file.rsplit('/').next().unwrap().trim_end_matches(".dsn").to_string())
        .collect();
    for page in pages {
        let row = p.page_row(&page);
        p.press(row);
        step(&mut p, format!("open {page}"));
        gestures(&mut p, &mut step, &page);
    }
    assert!(
        carried.is_empty(),
        "frames carried layout over (R7205) or never settled:\n{}",
        carried.join("\n")
    );
}

/// Page placement remains in canvas world coordinates after pan and zoom;
/// moving a root in the editor never writes runtime geometry lines.
#[test]
fn a_root_added_after_pan_and_zoom_stays_under_the_pointer() {
    use desen_core::engine::scene::Space;
    let mut p = Direct::start();
    p.new_project("desen/placement-test");
    p.add_root("anchor");
    p.assign("geometry.size.width", "20");
    p.assign("geometry.size.height", "20");
    for (axis, value) in [("x", "300"), ("y", "200")] {
        let field = p.field(&format!("{EDITOR_ROOT}/.properties-panel/.canvas-{axis}/.field/text"));
        p.commit(field, value);
    }
    let anchor = "pages/page-1.dsn#anchor";
    p.click(600.0, 400.0); // Blur the coordinate input before waiting for scroll to settle.
    let before = p.engine.bounds(p.drawn(anchor, anchor)).unwrap();
    p.wheel(600.0, 300.0, -60.0);
    let panned = p.engine.bounds(p.drawn(anchor, anchor)).unwrap();
    assert!((panned.y - before.y - 60.0).abs() < 0.01, "the independent root pans");
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 600.0, y: 300.0 },
        delta: Point { x: 0.0, y: -50.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.tick();
    let zoomed = p.engine.bounds(p.drawn(anchor, anchor)).unwrap();
    assert!(zoomed.width > panned.width * 1.2, "the independent root zooms");
    let canvas = part(&p, "stage/workspace");
    let expected = p
        .engine
        .pipeline()
        .geometry()
        .convert_point(
            canvas,
            desen_core::layout::Point { x: 600.0, y: 500.0 },
            Space::Viewport,
            Space::World,
        )
        .unwrap();
    p.add_at(600.0, 500.0);
    assert_eq!(layer_names(&p), ["anchor", "thing-1"]);
    let mark = p.mark().unwrap();
    assert!((mark.x + mark.width / 2.0 - 600.0).abs() < 0.01);
    assert!((mark.y + mark.height / 2.0 - 500.0).abs() < 0.01);
    for (axis, value) in [("x", expected.x), ("y", expected.y)] {
        let field = format!("{EDITOR_ROOT}/.properties-panel/.canvas-{axis}/.field/text");
        let shown: f64 = p.tree().node(&field).value.as_deref().unwrap().parse().unwrap();
        assert!((shown - value).abs() < 0.0001);
        p.row_field(&format!("geometry.position.{axis}"));
        assert_eq!(p.field_value(&format!("geometry.position.{axis}")).as_deref(), Some(""));
    }
}

const MOVE_SCENE: (&str, &str) = (
    "pages/move-scene.dsn",
    "page move-scene\n  placements: { scene: { x: 40, y: 40 } }\n\nthing scene\n  geometry.size.width: 500\n  geometry.size.height: 320\n  layout.flow: free\n  appearance.fill.color: #FFFFFF\n\n  thing plain\n    geometry.position.x: 25% - 100\n    geometry.position.y: 30\n    geometry.position.alignment: bottom-right\n    geometry.size.width: 60\n    geometry.size.height: 40\n    appearance.fill.color: #DDDDDD\n\n  thing scaled\n    geometry.position.x: 260\n    geometry.position.y: 140\n    geometry.size.width: 100\n    geometry.size.height: 80\n    geometry.transform.scale: 2\n    layout.flow: free\n    scroll.scrollable: true\n    scroll.axis: both\n    scroll.zoom.value: 2\n    scroll.zoom.min: 1\n    scroll.zoom.max: 4\n\n    thing child\n      geometry.position.x: 10\n      geometry.position.y: 10\n      geometry.size.width: 30\n      geometry.size.height: 20\n      appearance.fill.color: #FFD600\n",
);
const MOVE_ROOT: &str = "pages/move-scene.dsn#scene";

/// Caption activation selects a page root. A later body gesture moves it
/// in canvas space while preserving its runtime geometry and selection.
#[test]
fn canvas_drag_moves_a_caption_selected_root() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    p.select_root_caption(MOVE_ROOT);
    let root = p.drawn(MOVE_ROOT, MOVE_ROOT);
    let before = p.engine.bounds(root).unwrap();
    let (x, y) = ((before.x + 460.0) as f32, (before.y + 280.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(before));
    assert_eq!(p.highlighted(MOVE_ROOT).as_deref(), Some("true"));
    p.pointer(PointerPhase::Move, x + 60.0, y + 40.0);
    p.tick();
    let moved = p.engine.bounds(root).unwrap();
    assert!(
        (moved.x - before.x - 60.0).abs() < 0.001,
        "the root follows the held pointer: {before:?} -> {moved:?}"
    );
    assert!((moved.y - before.y - 40.0).abs() < 0.001);
    assert_selection_box(p.mark(), Some(moved));
    p.pointer(PointerPhase::Up, x + 70.0, y + 45.0);
    p.tick();
    let released = p.engine.bounds(root).unwrap();
    assert!((released.x - before.x - 70.0).abs() < 0.001, "release includes the last pointer position");
    assert!((released.y - before.y - 45.0).abs() < 0.001);
    assert_selection_box(p.mark(), Some(released));
    assert_eq!(p.highlighted(MOVE_ROOT).as_deref(), Some("true"));
    for (axis, value) in [("x", "110"), ("y", "85")] {
        let field = format!("{EDITOR_ROOT}/.properties-panel/.canvas-{axis}/.field/text");
        assert_eq!(p.tree().node(&field).value.as_deref(), Some(value), "page placement {axis}");
        p.row_field(&format!("geometry.position.{axis}"));
        assert_eq!(p.field_value(&format!("geometry.position.{axis}")).as_deref(), Some(""));
    }
    p.click(900.0, 500.0);
    p.wheel(700.0, 450.0, -30.0);
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 600.0, y: 300.0 },
        delta: Point { x: 0.0, y: 30.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.tick();
    p.select_root_caption(MOVE_ROOT);
    let before = p.engine.bounds(root).unwrap();
    let zoom = before.width / 500.0;
    let (x, y) = ((before.x + before.width * 0.9) as f32, (before.y + before.height * 0.8) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 30.0, y + 20.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 30.0, y + 20.0);
    p.tick();
    let moved = p.engine.bounds(root).unwrap();
    assert!((moved.x - before.x - 30.0).abs() < 0.002, "the panned, zoomed root follows the pointer");
    assert!((moved.y - before.y - 20.0).abs() < 0.002);
    assert_selection_box(p.mark(), Some(moved));
    for (axis, expected) in [("x", 110.0 + 30.0 / zoom), ("y", 85.0 + 20.0 / zoom)] {
        let field = format!("{EDITOR_ROOT}/.properties-panel/.canvas-{axis}/.field/text");
        let shown: f64 = p.tree().node(&field).value.as_deref().unwrap().parse().unwrap();
        assert!((shown - expected).abs() < 0.001, "world placement {axis}: {shown} != {expected}");
    }
}

/// A nested hit moves that authored Thing, preserving percentage offsets
/// and the containing root's placement. Further moves use the press origin.
#[test]
fn canvas_drag_moves_an_unselected_nested_thing_without_moving_its_root() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    let id = format!("{MOVE_ROOT}/plain");
    let child = p.drawn(MOVE_ROOT, &id);
    let root = p.drawn(MOVE_ROOT, MOVE_ROOT);
    let before = p.engine.bounds(child).unwrap();
    let root_before = p.engine.bounds(root).unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(before));
    p.pointer(PointerPhase::Move, x + 20.0, y + 15.0);
    p.tick();
    p.pointer(PointerPhase::Move, x + 50.0, y + 30.0);
    p.tick();
    let moved = p.engine.bounds(child).unwrap();
    assert!((moved.x - before.x - 50.0).abs() < 0.001, "{before:?} -> {moved:?}");
    assert!((moved.y - before.y - 30.0).abs() < 0.001);
    assert_eq!(p.engine.bounds(root), Some(root_before));
    p.pointer(PointerPhase::Up, x + 50.0, y + 30.0);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(child));
    assert_eq!(p.highlighted(&id).as_deref(), Some("true"));
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some("25% - 50"));
    assert_eq!(p.field_value("geometry.position.y").as_deref(), Some("60"));
    assert_eq!(p.field_value("geometry.position.alignment").as_deref(), Some("bottom-right"));
    for mode in ["fixed", "sticky"] {
        p.assign("geometry.position", mode);
        let before = p.engine.bounds(child).unwrap();
        let (x, y) = p.center(child);
        p.pointer(PointerPhase::Down, x, y);
        p.pointer(PointerPhase::Move, x + 20.0, y + 10.0);
        p.tick();
        p.pointer(PointerPhase::Up, x + 20.0, y + 10.0);
        p.tick();
        let moved = p.engine.bounds(child).unwrap();
        assert!((moved.x - before.x - 20.0).abs() < 0.001, "{mode}: {before:?} -> {moved:?}");
        assert!((moved.y - before.y - 10.0).abs() < 0.001, "{mode}");
        assert_selection_box(p.mark(), Some(moved));
        p.row_field("geometry.position");
        assert_eq!(p.field_value("geometry.position").as_deref(), Some(mode), "the authored mode stays");
    }
}

/// A nested Thing's geometry offsets use its actual runtime parent's
/// coordinates, including parent transforms, camera pan and camera zoom.
#[test]
fn canvas_drag_uses_nested_parent_space_after_pan_and_zoom() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    p.wheel(700.0, 400.0, -30.0);
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 600.0, y: 300.0 },
        delta: Point { x: 0.0, y: 30.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.tick();
    let id = format!("{MOVE_ROOT}/scaled/child");
    let child = p.drawn(MOVE_ROOT, &id);
    let root = p.drawn(MOVE_ROOT, MOVE_ROOT);
    let before = p.engine.bounds(child).unwrap();
    let root_before = p.engine.bounds(root).unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(before));
    let handle =
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[bottom-right]")).unwrap();
    let handle = p.engine.bounds(handle).unwrap();
    assert!(
        (handle.width - 8.0).abs() < 0.001 && (handle.height - 8.0).abs() < 0.001,
        "the handle keeps its screen size through ancestor scale and camera zoom: {handle:?}"
    );
    p.pointer(PointerPhase::Move, x + 40.0, y + 24.0);
    p.tick();
    let moved = p.engine.bounds(child).unwrap();
    assert!((moved.x - before.x - 40.0).abs() < 0.002, "nested scroller: {before:?} -> {moved:?}");
    assert!((moved.y - before.y - 24.0).abs() < 0.002);
    assert_eq!(p.engine.bounds(root), Some(root_before));
    p.pointer(PointerPhase::Up, x + 40.0, y + 24.0);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(child));
    p.row_field("geometry.position.x");
    let zoom = before.width / 30.0;
    let px: f64 = p.field_value("geometry.position.x").unwrap().parse().unwrap();
    let py: f64 = p.field_value("geometry.position.y").unwrap().parse().unwrap();
    assert!((px - 10.0 - 40.0 / zoom).abs() < 0.001);
    assert!((py - 10.0 - 24.0 / zoom).abs() < 0.001);
    p.select(&format!("{MOVE_ROOT}/scaled"));
    p.assign("manipulation.editable", "false");
    let locked = p.engine.bounds(child).unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(locked));
    p.pointer(PointerPhase::Move, x + 30.0, y + 20.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 30.0, y + 20.0);
    p.tick();
    assert_eq!(p.engine.bounds(child), Some(locked), "an ancestor's lock forbids movement");
    assert_selection_box(p.mark(), Some(locked));
}

/// Dragging an already selected instance keeps its root selected; a pure
/// double-click enters its immediate runtime child.
#[test]
fn canvas_drag_keeps_an_instance_selected_until_a_double_click_enters_it() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    p.press(p.page_row("probe"));
    let id = format!("{PROBE_ROOT}/first");
    let root = p.drawn(PROBE_ROOT, &id);
    let child = p.drawn(PROBE_ROOT, &format!("{id}/.body/name/label"));
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(root));
    p.pointer(PointerPhase::Move, x + 35.0, y - 20.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 35.0, y - 20.0);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(root));
    let before = p.engine.bounds(root).unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(before));
    p.pointer(PointerPhase::Move, x + 20.0, y - 10.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 20.0, y - 10.0);
    p.tick();
    assert_selection_box(p.mark(), p.engine.bounds(root));
    p.double_press(child);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &format!("{id}/.body"))));
    p.double_press(child);
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &format!("{id}/.body/name"))));
    p.double_press(child);
    assert_selection_box(p.mark(), p.engine.bounds(child));
}

/// Gesture cancellation restores the authored expression exactly and keeps
/// selection. A cancelled press before SLOP leaves later edits live.
#[test]
fn cancelling_canvas_drag_restores_expressions_and_cancelling_press_keeps_edits_live() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    let id = format!("{MOVE_ROOT}/plain");
    let child = p.drawn(MOVE_ROOT, &id);
    let before = p.engine.bounds(child).unwrap();
    let before_world =
        p.engine.pipeline().geometry().bounds(child, desen_core::engine::scene::Space::World).unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 50.0, y + 30.0);
    p.tick();
    assert!((p.engine.bounds(child).unwrap().x - before.x - 50.0).abs() < 0.001);
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert_eq!(p.engine.bounds(child), Some(before));
    assert_selection_box(p.mark(), Some(before));
    p.pointer(PointerPhase::Up, x + 50.0, y + 30.0);
    p.tick();
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some("25% - 100"));
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 40.0, y + 20.0);
    p.tick();
    assert!((p.engine.bounds(child).unwrap().x - before.x - 40.0).abs() < 0.001);
    p.pointer(PointerPhase::Cancel, x + 40.0, y + 20.0);
    p.tick();
    assert_eq!(p.engine.bounds(child), Some(before), "a shell cancellation drops the preview too");
    assert_selection_box(p.mark(), Some(before));
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Cancel, x, y);
    p.tick();
    p.assign("geometry.position.x", "80");
    let edited =
        p.engine.pipeline().geometry().bounds(child, desen_core::engine::scene::Space::World).unwrap();
    assert!(
        (edited.x - before_world.x - 55.0).abs() < 0.001,
        "an unclaimed cancelled press cannot freeze the drawing"
    );
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some("80"));
}

/// The template's root moves its App workspace presentation. Its examples
/// stay together, and the independent definition gains no placement or
/// runtime geometry lines.
#[test]
fn canvas_drag_moves_template_presentation_without_editing_the_template_root() {
    // Leave body space beyond the selected root's resize zones and its label.
    let chip = CHIP.1.replace("layout.distribution.padding: 8", "layout.distribution.padding: 24");
    let mut p = Direct::start_with(archive_with(&[(CHIP.0, &chip)]));
    p.press(p.page_row("chip"));
    let off = format!("{CHIP_ROOT}[off]");
    let on = format!("{CHIP_ROOT}[on]");
    let first = p.drawn(&off, &off);
    let second = p.drawn(&on, &on);
    p.select_root_caption(&off);
    let before = p.engine.bounds(first).unwrap();
    let other_before = p.engine.bounds(second).unwrap();
    let (x, y) = ((before.x + 18.0) as f32, (before.y + 18.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(before));
    p.pointer(PointerPhase::Move, x + 80.0, y + 50.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 80.0, y + 50.0);
    p.tick();
    let moved = p.engine.bounds(first).unwrap();
    let other_moved = p.engine.bounds(second).unwrap();
    assert!((moved.x - before.x - 80.0).abs() < 0.001, "{before:?} -> {moved:?}");
    assert!((moved.y - before.y - 50.0).abs() < 0.001);
    assert!((other_moved.x - other_before.x - 80.0).abs() < 0.001);
    assert!((other_moved.y - other_before.y - 50.0).abs() < 0.001);
    assert_selection_box(p.mark(), Some(moved));
    for axis in ["x", "y"] {
        p.row_field(&format!("geometry.position.{axis}"));
        assert_eq!(p.field_value(&format!("geometry.position.{axis}")).as_deref(), Some(""));
        assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel/.canvas-{axis}")).is_none());
    }
    p.press(p.page_row("editor-workspace"));
    p.press(p.page_row("chip"));
    assert_eq!(
        p.engine.bounds(p.drawn(&off, &off)),
        Some(moved),
        "the App remembers the presentation position"
    );
    let label_id = format!("{off}/label");
    let label = p.drawn(&off, &label_id);
    let label_before = p.engine.bounds(label).unwrap();
    let (x, y) = ((label_before.x + 2.0).ceil() as f32, (label_before.y + 2.0).ceil() as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_selection_box(p.mark(), Some(label_before));
    p.pointer(PointerPhase::Move, x + 20.0, y + 10.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 20.0, y + 10.0);
    p.tick();
    let label_moved = p.engine.bounds(label).unwrap();
    assert!((label_moved.x - label_before.x - 20.0).abs() < 0.001);
    assert!((label_moved.y - label_before.y - 10.0).abs() < 0.001);
    assert_eq!(p.highlighted(&format!("{CHIP_ROOT}/label")).as_deref(), Some("true"));
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some("20"));
    assert_eq!(p.field_value("geometry.position.y").as_deref(), Some("10"));
}

/// A press or drag on empty canvas has no editable Thing to move. The
/// camera stays still and no root's document placement changes.
#[test]
fn canvas_drag_on_empty_space_clears_selection_without_moving_anything() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    p.select(MOVE_ROOT);
    let root = p.drawn(MOVE_ROOT, MOVE_ROOT);
    let before = p.engine.bounds(root).unwrap();
    // Stay beyond the selected root's authored outer rotation region.
    let (x, y) = p.on_canvas(10.0, 80.0);
    p.pointer(PointerPhase::Down, x, y);
    p.tick();
    assert_eq!(p.mark(), None, "an empty press clears selection immediately");
    p.pointer(PointerPhase::Move, x + 80.0, y + 50.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 80.0, y + 50.0);
    p.tick();
    assert_eq!(p.mark(), None);
    assert_eq!(p.engine.bounds(root), Some(before));
}

const RESIZE_SCENE: (&str, &str) = (
    "pages/resize-scene.dsn",
    "page resize-scene\n  placements: { scene: { x: 40, y: 40 } }\n\nthing scene\n  geometry.size.width: 500\n  geometry.size.height: 340\n  layout.flow: free\n  appearance.fill.color: #FFFFFF\n\n  thing panel\n    geometry.position.x: 30\n    geometry.position.y: 30\n    geometry.size.width: 160\n    geometry.size.height: 100\n    layout.flow: vertical\n    layout.distribution.padding: 10\n    layout.distribution.gap: 5\n    layout.distribution.alignment: start\n    appearance.fill.color: #DDDDDD\n\n    thing fill\n      geometry.size.width: fill\n      geometry.size.height: 20\n      appearance.fill.color: #FFD600\n\n    thing fit\n      geometry.size: fit\n      layout.flow: free\n\n      thing fixed\n        geometry.size.width: 50\n        geometry.size.height: 30\n        appearance.fill.color: #0D99FF\n\n  thing row\n    geometry.position.x: 230\n    geometry.position.y: 200\n    geometry.size: fit\n    layout.flow: horizontal\n    layout.distribution.alignment: start\n    layout.distribution.gap: 10\n\n    thing first\n      geometry.size.width: 60\n      geometry.size.height: 40\n      appearance.fill.color: #DDDDDD\n\n    thing second\n      geometry.size.width: 40\n      geometry.size.height: 30\n      appearance.fill.color: #FFD600\n",
);
const RESIZE_ROOT: &str = "pages/resize-scene.dsn#scene";

fn resize_corner(p: &mut Direct, thing: u64, left: bool, top: bool, dx: f32, dy: f32) {
    let b = p.engine.bounds(thing).unwrap();
    let x = (if left { b.x } else { b.x + b.width }) as f32;
    let y = (if top { b.y } else { b.y + b.height }) as f32;
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + dx, y + dy);
    p.tick();
    p.pointer(PointerPhase::Up, x + dx, y + dy);
    p.tick();
}

/// The App's editable selection instance exposes four authored square
/// Things and free corner resizing writes real size leaves, not a frame.
#[test]
fn canvas_resize_handles_are_authored_and_resize_a_page_root_from_either_corner() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE]));
    p.press(p.page_row("resize-scene"));
    p.select(RESIZE_ROOT);
    let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
    let before = p.engine.bounds(root).unwrap();
    for (corner, x, y) in [
        ("top-left", before.x, before.y),
        ("top-right", before.x + before.width, before.y),
        ("bottom-left", before.x, before.y + before.height),
        ("bottom-right", before.x + before.width, before.y + before.height),
    ] {
        let id = format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[{corner}]");
        let handle = p.engine.find(&id).unwrap_or_else(|| panic!("authored handle {id}"));
        let b = p.engine.bounds(handle).unwrap();
        assert_eq!((b.width, b.height), (8.0, 8.0));
        assert!((b.x + 4.0 - x).abs() < 0.001 && (b.y + 4.0 - y).abs() < 0.001);
        let [r, g, b, _] = pixel(&p.pixels, (x - 4.0) as u32, y as u32);
        assert!(b > 0xC0 && r < 0xA0 && g < 0xD0, "the corner has its authored blue border");
        // The outline must not paint through the handle's opaque white interior.
        let inward_x = if x == before.x { 2.0 } else { -2.0 };
        let inward_y = if y == before.y { 2.0 } else { -2.0 };
        assert_eq!(pixel(&p.pixels, (x + inward_x) as u32, y as u32), [0xFF; 4]);
        assert_eq!(pixel(&p.pixels, x as u32, (y + inward_y) as u32), [0xFF; 4]);
    }
    let (right, bottom) = (before.x + before.width, before.y + before.height);
    p.pointer(PointerPhase::Move, right as f32, bottom as f32);
    p.tick();
    assert_eq!(pixel(&p.pixels, right as u32, bottom as u32), [0x0D, 0x99, 0xFF, 0xFF]);
    assert_eq!(pixel(&p.pixels, before.x as u32, bottom as u32), [0xFF; 4]);
    p.pointer(PointerPhase::Move, (right - 30.0) as f32, (bottom - 30.0) as f32);
    p.tick();
    assert_eq!(pixel(&p.pixels, right as u32, bottom as u32), [0xFF; 4]);
    resize_corner(&mut p, root, false, false, 40.0, 25.0);
    let resized = p.engine.bounds(root).unwrap();
    assert_eq!((resized.x, resized.y), (before.x, before.y));
    assert_eq!((resized.width, resized.height), (540.0, 365.0));
    assert_selection_box(p.mark(), Some(resized));
    assert_eq!(p.highlighted(RESIZE_ROOT).as_deref(), Some("true"));
    resize_corner(&mut p, root, true, true, 30.0, 20.0);
    let resized_again = p.engine.bounds(root).unwrap();
    assert_eq!((resized_again.x, resized_again.y), (before.x + 30.0, before.y + 20.0));
    assert_eq!((resized_again.width, resized_again.height), (510.0, 345.0));
    assert_eq!(
        (resized_again.x + resized_again.width, resized_again.y + resized_again.height),
        (resized.x + resized.width, resized.y + resized.height)
    );
    p.row_field("geometry.size.width");
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("510"));
    assert_eq!(p.field_value("geometry.size.height").as_deref(), Some("345"));
    for axis in ["x", "y"] {
        p.row_field(&format!("geometry.position.{axis}"));
        assert_eq!(p.field_value(&format!("geometry.position.{axis}")).as_deref(), Some(""));
    }
    let mut dense_environment = environment();
    dense_environment.density = 2.0;
    let mut dense = Direct::launch_in(archive_with(&[RESIZE_SCENE]), Vec::new(), dense_environment);
    dense.press(dense.page_row("resize-scene"));
    dense.select(RESIZE_ROOT);
    let root = dense.drawn(RESIZE_ROOT, RESIZE_ROOT);
    let before = dense.engine.bounds(root).unwrap();
    let handle = dense
        .engine
        .find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[bottom-right]"))
        .unwrap();
    let handle_bounds = dense.engine.bounds(handle).unwrap();
    assert_eq!(
        (handle_bounds.width, handle_bounds.height),
        (8.0, 8.0),
        "the handle keeps eight viewport pixels at density two"
    );
    assert!((handle_bounds.x + handle_bounds.width / 2.0 - before.x - before.width).abs() < 0.001);
    assert!((handle_bounds.y + handle_bounds.height / 2.0 - before.y - before.height).abs() < 0.001);
    let (x, y) = ((before.x + before.width + 1.4) as f32, (before.y + before.height + 1.4) as f32);
    dense.pointer(PointerPhase::Down, x, y);
    dense.pointer(PointerPhase::Move, x + 30.0, y + 20.0);
    dense.tick();
    dense.pointer(PointerPhase::Up, x + 30.0, y + 20.0);
    dense.tick();
    let after = dense.engine.bounds(root).unwrap();
    assert!(
        (after.width - before.width - 30.0).abs() < 0.001
            && (after.height - before.height - 20.0).abs() < 0.001,
        "the visible square remains inside the physical resize zone"
    );
}

/// The ordinary Properties rows author the new lock. Its gesture keeps
/// the measured ratio; removing the lock restores free dimensions.
#[test]
fn canvas_resize_aspect_lock_is_authored_through_properties_and_keeps_the_actual_ratio() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE]));
    p.press(p.page_row("resize-scene"));
    let source = format!("{RESIZE_ROOT}/panel");
    p.select(&source);
    p.assign("manipulation.resizable.axis", "both");
    p.assign("manipulation.resizable.lock-aspect-ratio", "true");
    assert_eq!(p.field_value("manipulation.resizable.lock-aspect-ratio").as_deref(), Some("true"));
    let panel = p.drawn(RESIZE_ROOT, &source);
    let before = p.engine.bounds(panel).unwrap();
    resize_corner(&mut p, panel, false, false, 40.0, 10.0);
    let locked = p.engine.bounds(panel).unwrap();
    assert!(locked.width > before.width && locked.height > before.height);
    assert!((locked.width / locked.height - before.width / before.height).abs() < 0.00001);
    assert_eq!((locked.x, locked.y), (before.x, before.y));
    let mark = p.mark().unwrap();
    assert!(
        (mark.x - locked.x).abs() < 0.000001
            && (mark.y - locked.y).abs() < 0.000001
            && (mark.width - locked.width).abs() < 0.000001
            && (mark.height - locked.height).abs() < 0.000001
    );
    p.assign("manipulation.resizable.lock-aspect-ratio", "false");
    resize_corner(&mut p, panel, false, false, 40.0, 10.0);
    let free = p.engine.bounds(panel).unwrap();
    assert!((free.width - locked.width - 40.0).abs() < 0.001);
    assert!((free.height - locked.height - 10.0).abs() < 0.001);
    assert!((free.width / free.height - locked.width / locked.height).abs() > 0.01);
    assert_eq!(p.highlighted(&source).as_deref(), Some("true"));
}

/// Changing a containing Thing's size reuses its ordinary vertical flow,
/// padding, fill and fit rules. Resizing a row child relays out siblings.
#[test]
fn canvas_resize_reuses_fill_fit_and_normal_flow_without_scaling_child_properties() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE]));
    p.press(p.page_row("resize-scene"));
    let source = format!("{RESIZE_ROOT}/panel");
    p.select(&source);
    let panel = p.drawn(RESIZE_ROOT, &source);
    let fill_source = format!("{source}/fill");
    let fit_source = format!("{source}/fit");
    let fill = p.drawn(RESIZE_ROOT, &fill_source);
    let fit = p.drawn(RESIZE_ROOT, &fit_source);
    let fill_before = p.engine.bounds(fill).unwrap();
    let fit_before = p.engine.bounds(fit).unwrap();
    resize_corner(&mut p, panel, false, false, 60.0, 40.0);
    let fill_after = p.engine.bounds(fill).unwrap();
    let fit_after = p.engine.bounds(fit).unwrap();
    assert_eq!(fill_after.width, fill_before.width + 60.0);
    assert_eq!(
        (fill_after.height, fill_after.x, fill_after.y),
        (fill_before.height, fill_before.x, fill_before.y)
    );
    assert_eq!(fit_after, fit_before, "fit still hugs its fixed child");
    p.select(&fill_source);
    p.row_field("geometry.size.width");
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("fill"));
    assert_eq!(p.field_value("geometry.size.height").as_deref(), Some("20"));
    p.select(&fit_source);
    p.row_field("geometry.size");
    assert_eq!(p.field_value("geometry.size").as_deref(), Some("fit"));
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some(""));
    let first_source = format!("{RESIZE_ROOT}/row/first");
    p.select(&first_source);
    let first = p.drawn(RESIZE_ROOT, &first_source);
    let row = p.drawn(RESIZE_ROOT, &format!("{RESIZE_ROOT}/row"));
    let second = p.drawn(RESIZE_ROOT, &format!("{RESIZE_ROOT}/row/second"));
    let before = p.engine.bounds(first).unwrap();
    let row_before = p.engine.bounds(row).unwrap();
    let second_before = p.engine.bounds(second).unwrap();
    resize_corner(&mut p, first, false, false, 30.0, 20.0);
    let after = p.engine.bounds(first).unwrap();
    assert_eq!((after.x, after.y, after.width, after.height), (before.x, before.y, 90.0, 60.0));
    assert_eq!(p.engine.bounds(second).unwrap().x, second_before.x + 30.0);
    assert_eq!(p.engine.bounds(row).unwrap().width, row_before.width + 30.0);
    assert_eq!(p.engine.bounds(row).unwrap().height, 60.0);
    assert_selection_box(p.mark(), Some(after));
}

/// Camera zoom and transformed/scrolled parent spaces do not become the
/// authored design size. Top-left handles keep the opposite corner still.
#[test]
fn canvas_resize_uses_true_local_dimensions_and_preserves_opposite_edges_after_zoom() {
    let mut p = Direct::start_with(archive_with(&[MOVE_SCENE]));
    p.press(p.page_row("move-scene"));
    p.wheel(700.0, 400.0, -30.0);
    p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
    p.input(InputKind::Wheel(desen_frame::WheelInput {
        position: Point { x: 600.0, y: 300.0 },
        delta: Point { x: 0.0, y: 30.0 },
        unit: desen_frame::WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: desen_frame::WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    p.tick();
    let source = format!("{MOVE_ROOT}/scaled/child");
    p.select(&source);
    let child = p.drawn(MOVE_ROOT, &source);
    let before = p.engine.bounds(child).unwrap();
    resize_corner(&mut p, child, true, true, 20.0, 10.0);
    let after = p.engine.bounds(child).unwrap();
    assert!((after.x - before.x - 20.0).abs() < 0.001, "{before:?} -> {after:?}");
    assert!((after.y - before.y - 10.0).abs() < 0.001);
    assert!((after.x + after.width - before.x - before.width).abs() < 0.001);
    assert!((after.y + after.height - before.y - before.height).abs() < 0.001);
    p.row_field("geometry.size.width");
    let width: f64 = p.field_value("geometry.size.width").unwrap().parse().unwrap();
    let height: f64 = p.field_value("geometry.size.height").unwrap().parse().unwrap();
    assert!((width - (30.0 - 20.0 * 30.0 / before.width)).abs() < 0.001);
    assert!((height - (20.0 - 10.0 * 20.0 / before.height)).abs() < 0.001);
    let aligned_source = format!("{MOVE_ROOT}/plain");
    p.select(&aligned_source);
    let aligned = p.drawn(MOVE_ROOT, &aligned_source);
    let before = p.engine.bounds(aligned).unwrap();
    resize_corner(&mut p, aligned, false, false, 20.0, 10.0);
    let after = p.engine.bounds(aligned).unwrap();
    assert!((after.x - before.x).abs() < 0.001 && (after.y - before.y).abs() < 0.001);
    assert!((after.width - before.width - 20.0).abs() < 0.001);
    assert!((after.height - before.height - 10.0).abs() < 0.001);
    p.row_field("geometry.position.alignment");
    assert_eq!(p.field_value("geometry.position.alignment").as_deref(), Some("bottom-right"));
}

/// Cancelling restores an exact authored fit value and selection; resizing
/// a reusable root updates its definition and all examples, not a wrapper.
#[test]
fn canvas_resize_cancel_restores_source_and_template_resizing_edits_its_definition() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE, CHIP]));
    p.press(p.page_row("resize-scene"));
    let source = format!("{RESIZE_ROOT}/row");
    p.select(&source);
    let row = p.drawn(RESIZE_ROOT, &source);
    let before = p.engine.bounds(row).unwrap();
    let (x, y) = ((before.x + before.width) as f32, (before.y + before.height) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 40.0, y + 30.0);
    p.tick();
    assert_eq!(p.engine.bounds(row).unwrap().width, before.width + 40.0);
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert_eq!(p.engine.bounds(row), Some(before));
    assert_selection_box(p.mark(), Some(before));
    p.pointer(PointerPhase::Up, x + 40.0, y + 30.0);
    p.tick();
    p.row_field("geometry.size");
    assert_eq!(p.field_value("geometry.size").as_deref(), Some("fit"));
    assert_eq!(p.field_value("geometry.size.width").as_deref(), Some(""));
    p.press(p.page_row("chip"));
    p.select(CHIP_ROOT);
    let off = format!("{CHIP_ROOT}[off]");
    let on = format!("{CHIP_ROOT}[on]");
    let first = p.drawn(&off, &off);
    let second = p.drawn(&on, &on);
    let before = p.engine.bounds(first).unwrap();
    resize_corner(&mut p, first, true, true, -20.0, -10.0);
    let after = p.engine.bounds(first).unwrap();
    assert_eq!((after.width, after.height), (before.width + 20.0, before.height + 10.0));
    assert_eq!((after.x, after.y), (before.x - 20.0, before.y - 10.0));
    assert_eq!(
        (p.engine.bounds(second).unwrap().width, p.engine.bounds(second).unwrap().height),
        (after.width, after.height)
    );
    p.row_field("geometry.size.width");
    assert_eq!(
        p.field_value("geometry.size.width").as_deref(),
        Some((before.width + 20.0).to_string().as_str())
    );
    p.row_field("geometry.position.x");
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some(""));
    let (x, y) = (after.x as f32, after.y as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 5.0, y + 5.0);
    p.tick();
    p.pointer(PointerPhase::Up, x - 10.0, y - 10.0);
    p.tick();
    let released = p.engine.bounds(first).unwrap();
    assert_eq!((released.x, released.y), (after.x - 10.0, after.y - 10.0));
    assert_eq!((released.width, released.height), (after.width + 10.0, after.height + 10.0));
    assert_eq!(
        (p.engine.bounds(second).unwrap().width, p.engine.bounds(second).unwrap().height),
        (released.width, released.height)
    );
    assert_eq!(p.field_value("geometry.position.x").as_deref(), Some(""));
    p.assign("geometry.size.width", "140");
    assert_eq!(
        p.engine.bounds(first).unwrap().width,
        140.0,
        "a cancelled preview cannot freeze subsequent edits"
    );
}

const RESIZE_RULES: (&str, &str) = (
    "pages/resize-rules.dsn",
    "page resize-rules\n  placements: { rules: { x: 40, y: 40 } }\n\nthing rules\n  geometry.size.width: 500\n  geometry.size.height: 400\n  layout.flow: free\n  appearance.fill.color: #FFFFFF\n\n  thing text\n    geometry.position.x: 20\n    geometry.position.y: 20\n    geometry.size.width: 80\n    geometry.size.height: fit\n    content.text.value: \"The words wrap into the width this Thing is given.\"\n    content.text.size: 16\n    content.text.fill: #1E1E1E\n\n  thing ratio\n    geometry.position.x: 250\n    geometry.position.y: 20\n    geometry.size.width: 100\n    geometry.size.height: fit\n    geometry.size.aspect-ratio: 2\n    appearance.fill.color: #0D99FF\n",
);
const RESIZE_RULES_ROOT: &str = "pages/resize-rules.dsn#rules";

/// A free edge changes its driven axis only. Wrapped text still derives
/// its height, and an existing numeric layout ratio keeps its fit axis.
#[test]
fn canvas_resize_one_edge_preserves_untouched_fit_and_existing_layout_ratio() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_RULES]));
    p.press(p.page_row("resize-rules"));
    let source = format!("{RESIZE_RULES_ROOT}/text");
    p.select(&source);
    let text = p.drawn(RESIZE_RULES_ROOT, &source);
    let before = p.engine.bounds(text).unwrap();
    let (x, y) = ((before.x + before.width) as f32, (before.y + before.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 80.0, y);
    p.tick();
    p.pointer(PointerPhase::Up, x + 80.0, y);
    p.tick();
    let after = p.engine.bounds(text).unwrap();
    assert_eq!(after.width, 160.0);
    assert!(after.height < before.height, "wrapped text still determines its fit height");
    p.row_field("geometry.size.height");
    assert_eq!(p.field_value("geometry.size.height").as_deref(), Some("fit"));
    let source = format!("{RESIZE_RULES_ROOT}/ratio");
    p.select(&source);
    let ratio = p.drawn(RESIZE_RULES_ROOT, &source);
    let before = p.engine.bounds(ratio).unwrap();
    let (x, y) = ((before.x + before.width) as f32, (before.y + before.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 40.0, y);
    p.tick();
    p.pointer(PointerPhase::Up, x + 40.0, y);
    p.tick();
    let after = p.engine.bounds(ratio).unwrap();
    assert_eq!((after.width, after.height), (140.0, 70.0));
    p.row_field("geometry.size.height");
    assert_eq!(p.field_value("geometry.size.height").as_deref(), Some("fit"));
    assert_eq!(p.field_value("geometry.size.aspect-ratio").as_deref(), Some("2"));
    let (x, y) = ((after.x + after.width / 2.0) as f32, (after.y + after.height) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x, y + 20.0);
    p.tick();
    p.pointer(PointerPhase::Up, x, y + 20.0);
    p.tick();
    let after = p.engine.bounds(ratio).unwrap();
    assert_eq!((after.width, after.height), (180.0, 90.0));
    p.row_field("geometry.size.height");
    assert_eq!(p.field_value("geometry.size.height").as_deref(), Some("fit"));
    assert_eq!(p.field_value("geometry.size.aspect-ratio").as_deref(), Some("2"));
    assert_selection_box(p.mark(), Some(after));
}

const RESIZE_BOUNDS: (&str, &str) = (
    "pages/resize-bounds.dsn",
    "page resize-bounds\n  placements: { bounds: { x: 40, y: 40 } }\n\nthing bounds\n  geometry.size.width: 400\n  geometry.size.height: 280\n  layout.flow: free\n\n  thing bounded\n    geometry.position.x: 40\n    geometry.position.y: 40\n    geometry.size.width: 100\n    geometry.size.height: 60\n    geometry.size.min.width: 80\n    geometry.size.max.width: 120\n    appearance.fill.color: #0D99FF\n",
);
const RESIZE_BOUNDS_ROOT: &str = "pages/resize-bounds.dsn#bounds";

/// Min/max resolve in normal layout. Opposite edges use the actual laid
/// out size, including a final release position newer than the last move.
#[test]
fn canvas_resize_bound_clamps_keep_the_opposite_edge_and_latest_release_position() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_BOUNDS]));
    p.press(p.page_row("resize-bounds"));
    let source = format!("{RESIZE_BOUNDS_ROOT}/bounded");
    p.select(&source);
    let bounded = p.drawn(RESIZE_BOUNDS_ROOT, &source);
    let before = p.engine.bounds(bounded).unwrap();
    let (x, y) = (before.x as f32, (before.y + before.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 60.0, y);
    p.tick();
    let minimum = p.engine.bounds(bounded).unwrap();
    assert_eq!((minimum.x, minimum.width), (before.x + 20.0, 80.0));
    assert_eq!(minimum.x + minimum.width, before.x + before.width);
    p.pointer(PointerPhase::Up, x + 60.0, y);
    p.tick();
    assert_eq!(p.engine.bounds(bounded), Some(minimum));
    let (x, y) = (minimum.x as f32, (minimum.y + minimum.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x - 10.0, y);
    p.tick();
    p.pointer(PointerPhase::Up, x - 60.0, y);
    p.tick();
    let maximum = p.engine.bounds(bounded).unwrap();
    assert_eq!((maximum.x, maximum.width), (before.x - 20.0, 120.0));
    assert_eq!(maximum.x + maximum.width, before.x + before.width);
    p.row_field("geometry.size.min.width");
    assert_eq!(p.field_value("geometry.size.min.width").as_deref(), Some("80"));
    assert_eq!(p.field_value("geometry.size.max.width").as_deref(), Some("120"));
    assert_selection_box(p.mark(), Some(maximum));

    // No further measurement is needed when release matches the last
    // laid-out move. A subsequent ordinary property edit supersedes it.
    let (x, y) = ((maximum.x + maximum.width) as f32, (maximum.y + maximum.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x - 20.0, y);
    p.tick();
    p.pointer(PointerPhase::Up, x - 20.0, y);
    p.tick();
    assert_eq!(p.engine.bounds(bounded).unwrap().width, 100.0);
    let before_edit =
        p.engine.pipeline().geometry().bounds(bounded, desen_core::engine::scene::Space::World).unwrap();
    p.assign("geometry.position.x", "200");
    p.assign("geometry.size.width", "90");
    let edited = p.engine.bounds(bounded).unwrap();
    let edited_world =
        p.engine.pipeline().geometry().bounds(bounded, desen_core::engine::scene::Space::World).unwrap();
    assert_eq!((edited_world.x, edited_world.width), (before_edit.x + 180.0, 90.0));
    assert_eq!(p.engine.state(EDITOR_ROOT, "completedResize"), Some(desen_core::value::Value::None));
    assert_selection_box(p.mark(), Some(edited));

    // A complete input batch before layout also preserves the opposite
    // edge using the size that min/max actually produced.
    let (x, y) = (edited.x as f32, (edited.y + edited.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x - 50.0, y);
    p.pointer(PointerPhase::Up, x - 60.0, y);
    p.tick();
    let batched = p.engine.bounds(bounded).unwrap();
    assert_eq!((batched.x, batched.width), (edited.x - 30.0, 120.0));
    assert_eq!(batched.x + batched.width, edited.x + edited.width);
    assert_selection_box(p.mark(), Some(batched));

    // Returning to the original endpoint restores the source position,
    // even if the preceding preview already shifted its opposite edge.
    let (x, y) = (batched.x as f32, (batched.y + batched.height / 2.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 10.0, y);
    p.tick();
    assert_eq!(p.engine.bounds(bounded).unwrap().x, batched.x + 10.0);
    p.pointer(PointerPhase::Up, x, y);
    p.tick();
    assert_eq!(p.engine.bounds(bounded), Some(batched));
    assert_selection_box(p.mark(), Some(batched));
}

/// The App binds the general rotation report to the selected document Thing.
#[test]
fn canvas_corner_rotation_commits_cancels_and_keeps_handles_on_the_rotated_thing() {
    let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE]));
    p.press(p.page_row("resize-scene"));
    p.select(RESIZE_ROOT);
    let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
    let before = p.engine.bounds(root).unwrap();
    let center = (before.x + before.width / 2.0, before.y + before.height / 2.0);
    let start = (before.x + before.width + 11.0, before.y + before.height + 11.0);
    let end = (center.0 - (start.1 - center.1), center.1 + (start.0 - center.0));
    p.pointer(PointerPhase::Move, start.0 as f32, start.1 as f32);
    let hover = p.tick();
    assert!(
        hover
            .requests
            .iter()
            .any(|r| matches!(r, desen_frame::Request::Cursor { kind: desen_frame::Cursor::Rotate, .. })),
        "rotation zone: {:?}",
        hover.requests
    );
    p.pointer(PointerPhase::Down, start.0 as f32, start.1 as f32);
    p.pointer(PointerPhase::Move, end.0 as f32, end.1 as f32);
    p.tick();
    p.pointer(PointerPhase::Up, end.0 as f32, end.1 as f32);
    p.tick();

    p.row_field("geometry.transform.rotate");
    assert_eq!(p.field_value("geometry.transform.rotate").as_deref(), Some("90deg"));
    assert_eq!(p.highlighted(RESIZE_ROOT).as_deref(), Some("true"));
    p.save("canvas-rotation");
    let outline = p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.outline")).unwrap();
    assert_selection_box(p.engine.bounds(outline), p.engine.bounds(root));
    let root_corner = p
        .engine
        .pipeline()
        .geometry()
        .convert_point(
            root,
            desen_core::layout::Point::new(0.0, 0.0),
            desen_core::engine::scene::Space::Local,
            desen_core::engine::scene::Space::Viewport,
        )
        .unwrap();
    let handle =
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]")).unwrap();
    let handle_box = p.engine.bounds(handle).unwrap();
    assert!((handle_box.x + handle_box.width / 2.0 - root_corner.x).abs() < 0.001);
    assert!((handle_box.y + handle_box.height / 2.0 - root_corner.y).abs() < 0.001);
    // Another drag starts at the rotated corner and Escape discards its draft.
    let now = p.engine.bounds(root).unwrap();
    let pivot = (now.x + now.width / 2.0, now.y + now.height / 2.0);
    let outside = p
        .engine
        .pipeline()
        .geometry()
        .convert_point(
            root,
            desen_core::layout::Point::new(before.width + 11.0, before.height + 11.0),
            desen_core::engine::scene::Space::Local,
            desen_core::engine::scene::Space::Viewport,
        )
        .unwrap();
    let start = (outside.x, outside.y);
    p.pointer(PointerPhase::Move, start.0 as f32, start.1 as f32);
    let hover = p.tick();
    assert!(
        hover
            .requests
            .iter()
            .any(|r| matches!(r, desen_frame::Request::Cursor { kind: desen_frame::Cursor::Rotate, .. })),
        "second rotation zone: {:?}",
        hover.requests
    );
    let end = (pivot.0 - (start.1 - pivot.1), pivot.1 + (start.0 - pivot.0));
    p.pointer(PointerPhase::Down, start.0 as f32, start.1 as f32);
    p.pointer(PointerPhase::Move, end.0 as f32, end.1 as f32);
    p.tick();
    let draft = p.engine.state(EDITOR_ROOT, "rotating").unwrap();
    fn field<'a>(v: &'a desen_core::value::Value, key: &str) -> &'a desen_core::value::Value {
        let desen_core::value::Value::Record(r) = v else { panic!("record") };
        r.get(key).unwrap()
    }
    let page = field(field(field(&draft, "document"), "pages"), "resize-scene");
    let desen_core::value::Value::List(things) = field(page, "things") else { panic!("things") };
    let angle = field(field(field(&things[0], "properties"), "geometry.transform.rotate"), "value");
    assert_eq!(*angle, desen_core::value::Value::Angle(180.0));
    let draft_bounds = p.engine.bounds(root).unwrap();
    assert!(
        (draft_bounds.width - before.width).abs() < 0.001
            && (draft_bounds.height - before.height).abs() < 0.001,
        "the draft is painted at 180 degrees: {draft_bounds:?}"
    );
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert_eq!(p.field_value("geometry.transform.rotate").as_deref(), Some("90deg"));
}

/// The browser needs cursor pixels, not just an unsupported symbol name.
#[test]
fn canvas_rotation_cursor_reaches_the_web_shell_as_visible_pixels() {
    for density in [1.0, 2.0] {
        let mut env = environment();
        env.density = density;
        let mut p = Direct::launch_in(archive_with(&[RESIZE_SCENE]), Vec::new(), env);
        p.press(p.page_row("resize-scene"));
        p.select(RESIZE_ROOT);
        let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
        let bounds = p.engine.bounds(root).unwrap();
        let corner = ((bounds.x + bounds.width + 11.0) as f32, (bounds.y + bounds.height + 11.0) as f32);
        let shell = Shell::new(Box::new(p.engine), Box::new(Renderer::new()), Box::new(Renderer::new()));
        let mut session = Session { shell, t: p.t, next_id: p.next_id, cloud: p.cloud };
        session.pointer(PointerPhase::Move, corner.0, corner.1);
        let report = session.tick();
        let image = report
            .requests
            .iter()
            .find_map(|r| match r {
                desen_shell_web::wire::ShellRequest::Cursor { kind: desen_frame::Cursor::Rotate, image } => {
                    image.as_ref()
                }
                _ => None,
            })
            .expect("a rotation cursor bitmap crosses the shell wire");
        support::png::write(
            &format!("rotation-cursor-{density}"),
            image.bitmap.width,
            image.bitmap.height,
            &image.bitmap.pixels,
        );
        assert_eq!(image.bitmap.width, (24.0 * density) as u32);
        assert_eq!(image.hotspot, Point { x: (12.0 * density) as f32, y: (12.0 * density) as f32 });
        assert!(image.bitmap.pixels.chunks_exact(4).any(|p| p[3] > 0 && p[0] < 64), "visible ink");
        assert!(image.bitmap.pixels.chunks_exact(4).any(|p| p[3] > 0 && p[0] > 192), "white outline");
    }
}

/// The App authors overlapping regions, with no dead strip on the way out.
#[test]
fn app_handle_regions_are_editable_and_have_a_continuous_resize_to_rotate_transition() {
    for density in [1.0, 2.0] {
        let mut env = environment();
        env.density = density;
        let mut p = Direct::launch_in(archive_with(&[RESIZE_SCENE]), Vec::new(), env);
        p.press(p.page_row("selection-mark"));
        p.select("templates/selection-mark.dsn#selection-mark");
        p.assign("manipulation.resizable.hit-size", "24");
        assert_eq!(p.field_value("manipulation.resizable.hit-size").as_deref(), Some("24"));
        p.assign("manipulation.rotatable.hit-size", "20");
        assert_eq!(p.field_value("manipulation.rotatable.hit-size").as_deref(), Some("20"));
        p.assign("manipulation.rotatable.hit-offset", "10");
        assert_eq!(p.field_value("manipulation.rotatable.hit-offset").as_deref(), Some("10"));
        // Editing the package's design does not replace the running App.
        // Its live template still has its authored 16 / 16 / 6 viewport-pixel regions.
        p.press(p.page_row("resize-scene"));
        p.select(RESIZE_ROOT);
        let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
        let bounds = p.engine.bounds(root).unwrap();
        let (_, caption) = example_name(&p, RESIZE_ROOT);
        let mut caption_probed = false;
        let mut cursor = None;
        for (cx, cy, sx, sy) in [
            (bounds.x, bounds.y, -1.0, -1.0),
            (bounds.right(), bounds.y, 1.0, -1.0),
            (bounds.x, bounds.bottom(), -1.0, 1.0),
            (bounds.right(), bounds.bottom(), 1.0, 1.0),
        ] {
            for (dx, dy) in [(1.0, 1.0), (1.0, 0.05), (0.05, 1.0), (1.0, -0.25), (-0.25, 1.0)] {
                for i in 8..40 {
                    let distance = f64::from(i) / 2.0;
                    let (x, y) = (cx + sx * dx * distance, cy + sy * dy * distance);
                    p.pointer(PointerPhase::Move, x as f32, y as f32);
                    for request in p.tick().requests {
                        if let desen_frame::Request::Cursor { kind, .. } = request {
                            cursor = Some(kind);
                        }
                    }
                    if x >= caption.x && x < caption.right() && y >= caption.y && y < caption.bottom() {
                        caption_probed = true;
                        assert_eq!(
                            cursor,
                            Some(desen_frame::Cursor::Default),
                            "the authored caption owns its input above the gesture region"
                        );
                        continue;
                    }
                    assert!(
                        matches!(
                            cursor,
                            Some(
                                desen_frame::Cursor::ResizeDiagonalDown
                                    | desen_frame::Cursor::ResizeDiagonalUp
                                    | desen_frame::Cursor::ResizeHorizontal
                                    | desen_frame::Cursor::ResizeVertical
                                    | desen_frame::Cursor::Rotate
                            )
                        ),
                        "no cursor gap at {distance} viewport px, corner ({sx}, {sy}), direction ({dx}, {dy}), density {density}: {cursor:?}"
                    );
                }
                assert_eq!(cursor, Some(desen_frame::Cursor::Rotate));
            }
        }
        assert!(caption_probed, "the sweep checks caption and handle ownership together");
        p.select_root_caption(RESIZE_ROOT);
        assert_selection_box(p.mark(), p.engine.bounds(root));
        assert_eq!(p.highlighted(RESIZE_ROOT).as_deref(), Some("true"));
    }
}

fn variant_row(p: &mut Direct, template: &str, index: usize) -> u64 {
    p.layer_row(&format!("templates/{template}.dsn#{template}@example:{index}"))
}

fn variant_field_id(row: &str) -> String {
    format!("{EDITOR_ROOT}/.properties-panel/.example/.row{}/.field/text", key(row))
}

fn variant_value(p: &Direct, row: &str) -> Option<String> {
    p.tree().nodes.get(&variant_field_id(row))?.value.clone()
}

fn variant_assign(p: &mut Direct, row: &str, value: &str) {
    let field = p.field(&variant_field_id(row));
    p.commit(field, value);
}

#[test]
fn variant_values_edit_only_the_selected_example_and_keep_its_selection() {
    let mut p = Direct::start();
    p.press(p.page_row("tool-button"));
    let active = variant_row(&mut p, "tool-button", 1);
    p.press(active);
    assert_eq!(variant_value(&p, "arguments.active").as_deref(), Some("true"));
    assert_eq!(variant_value(&p, "arguments.label").as_deref(), Some("\"Button\""));
    variant_assign(&mut p, "arguments.label", "\"Choose\"");
    assert_eq!(
        p.tree().node(&p.engine.identity(drawn_in(&p, "tool-button", "active", "")).unwrap()).name,
        "Choose"
    );
    assert_eq!(
        p.tree().node(&p.engine.identity(drawn_in(&p, "tool-button", "inactive", "")).unwrap()).name,
        "Button"
    );
    assert_eq!(
        p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select")).name,
        "Select",
        "an instance keeps its authored arguments"
    );
    let before = p.engine.state(ROOT, "document").unwrap();
    variant_assign(&mut p, "arguments.active", "42");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "a wrong parameter type is refused");
    assert!(
        p.tree().nodes.contains_key(&variant_field_id("arguments.active").replace("/.field/text", "/.error"))
    );
    let before = p.engine.state(ROOT, "document").unwrap();
    variant_assign(&mut p, "arguments.active", "true, false");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "a value field accepts exactly one value");
    variant_assign(&mut p, "arguments.active", "");
    assert_eq!(
        variant_value(&p, "arguments.active").as_deref(),
        Some(""),
        "clearing removes only the example argument"
    );
    variant_assign(&mut p, "name", "inactive");
    assert!(
        p.engine
            .find(&drawn_identity(&example("tool-button", "active"), &example("tool-button", "active")))
            .is_some(),
        "a duplicate name is refused"
    );
    variant_assign(&mut p, "name", "chosen");
    assert_eq!(variant_value(&p, "name").as_deref(), Some("chosen"));
    assert!(
        p.engine
            .find(&drawn_identity(&example("tool-button", "chosen"), &example("tool-button", "chosen")))
            .is_some()
    );
    assert_eq!(p.highlighted("templates/tool-button.dsn#tool-button").as_deref(), Some("true"));
    p.save("app-variant-values");
}

const VARIANT_PROBE: (&str, &str) = (
    "templates/badge.dsn",
    r##"thing badge
  geometry.size.width: $width
  geometry.size.height: 40
  appearance.fill.color: $color
  structure.template: true
  structure.parameters: { $width: number = 80, $color: color = #DDDDDD, $label: text = "Badge" }
  structure.example: [
    { name: calm },
    { name: alert, arguments: { width: 120, color: #FF0000, label: trim(" Badge ") }, states: { "badge/caption@state.local:$counter": 7 }, forced: { "badge/caption": { interaction.pointer.hovered: true } } },
  ]

  thing caption
    state.local: { $counter: number = 0 }
    content.text.value: "{$label}: {$counter}"
    content.text.size: 12
    content.text.fill: self.interaction.pointer.hovered ? #FF0000 : #0000FF
"##,
);

#[test]
fn variant_creation_copies_arguments_states_and_forced_readouts_without_new_things() {
    let mut p = Direct::start_with(archive_with(&[VARIANT_PROBE]));
    p.press(p.page_row("badge"));
    let row = variant_row(&mut p, "badge", 1);
    p.press(row);
    let source_names = layer_names(&p);
    let add = p.engine.find(&format!("{EDITOR_ROOT}/.sidebar/layers-panel/add-example")).unwrap();
    p.press(add);
    assert_eq!(variant_value(&p, "name").as_deref(), Some("example-1"));
    assert_eq!(variant_value(&p, "arguments.width").as_deref(), Some("120"));
    assert_eq!(variant_value(&p, "arguments.label").as_deref(), Some("trim(\" Badge \")"));
    assert_eq!(variant_value(&p, "states.badge/caption@state.local:$counter").as_deref(), Some("7"));
    assert_eq!(
        variant_value(&p, "forced.badge/caption.interaction.pointer.hovered").as_deref(),
        Some("true")
    );
    assert_eq!(layer_names(&p), source_names, "only the example list changes");
    variant_assign(&mut p, "states.badge/caption@state.local:$counter", "8");
    let caption = drawn_in(&p, "badge", "example-1", "caption");
    assert_eq!(p.tree().node(&p.engine.identity(caption).unwrap()).name, "Badge: 8");
    assert_eq!(
        p.tree().node(&p.engine.identity(drawn_in(&p, "badge", "alert", "caption")).unwrap()).name,
        "Badge: 7"
    );
    let before = p.engine.state(ROOT, "document").unwrap();
    variant_assign(&mut p, "forced.badge/caption.interaction.pointer.hovered", "1");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "forced readout values use their real type");
    variant_assign(&mut p, "forced.badge/caption.interaction.pointer.hovered", "false");
    let child = "templates/badge.dsn#badge/caption@example:2";
    let row = p.layer_row(child);
    p.press(row);
    assert_eq!(
        variant_value(&p, "name").as_deref(),
        Some("example-1"),
        "child selection keeps its example context"
    );
    p.save("app-variant-copy");
}

#[test]
fn variant_layers_group_all_named_app_examples_under_their_template() {
    let mut p = Direct::start();
    for (name, labels) in [
        ("tool-button", vec!["inactive", "active", "disabled"]),
        ("page-item", vec!["page", "current", "deleting"]),
        ("selection-handle", vec!["normal", "hover"]),
        (
            "selection-mark",
            vec!["frame", "hover", "point", "template", "instance", "instance-child", "instance-child-hover"],
        ),
        ("property-group", vec!["closed", "open"]),
        ("properties-panel", vec!["selected"]),
        ("example-editor", vec!["parameters", "hover"]),
        ("layer-row", vec!["thing", "selected", "nested", "instance", "undrawn", "collapsed", "expanded"]),
        (
            "property-row",
            vec![
                "written",
                "empty",
                "read-only",
                "invalid",
                "refused",
                "name",
                "key",
                "boolean",
                "options",
                "options-hover",
                "color",
                "color-empty",
            ],
        ),
    ] {
        p.press(p.page_row(name));
        let common = p.layer_row(&format!("templates/{name}.dsn#{name}"));
        let x = p.engine.bounds(common).unwrap().x;
        for (i, label) in labels.iter().enumerate() {
            let branch = variant_row(&mut p, name, i);
            let id = p.engine.identity(branch).unwrap();
            assert_eq!(p.tree().node(&id).name, *label);
            assert!(p.engine.bounds(p.engine.find(&format!("{id}/.name")).unwrap()).unwrap().x > x + 12.0);
            p.press(branch);
            assert_eq!(variant_value(&p, "name").as_deref(), Some(*label));
        }
    }
}

#[test]
fn variant_branch_collapse_hides_only_its_layer_projection() {
    let mut p = Direct::start_with(archive_with(&[VARIANT_PROBE]));
    p.press(p.page_row("badge"));
    let branch = variant_row(&mut p, "badge", 0);
    let id = p.engine.identity(branch).unwrap();
    let child = "templates/badge.dsn#badge/caption";
    let child_row = format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(child));
    assert!(p.engine.find(&child_row).is_some());
    let child_name = p.engine.bounds(p.engine.find(&format!("{child_row}/.name")).unwrap()).unwrap();
    let branch_name = p.engine.bounds(p.engine.find(&format!("{id}/.name")).unwrap()).unwrap();
    assert!(child_name.x > branch_name.x, "a child label is indented inside its variant branch");
    let before = p.engine.state(ROOT, "document").unwrap();
    p.press(p.engine.find(&format!("{id}/.expand")).unwrap());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(child))).is_none());
    assert!(p.engine.bounds(drawn_in(&p, "badge", "calm", "")).is_some(), "the drawing stays");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "folding writes no document node");
    p.press(p.engine.find(&format!("{id}/.expand")).unwrap());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(child))).is_some());
}

#[test]
fn all_parent_layers_can_fold_and_leaf_layers_have_no_toggle() {
    let tree = (
        "pages/layer-tree.dsn",
        "page layer-tree\n  placements: { scene: { x: 40, y: 40 } }\n\nthing scene\n  geometry.size: 300\n  appearance.fill.color: #FFFFFF\n\n  thing group\n    geometry.size: 100\n\n    thing leaf\n      geometry.size: 20\n      appearance.fill.color: #FF0000\n\n  thing sibling\n    geometry.size: 20\n",
    );
    let mut p = Direct::start_with(archive_with(&[tree]));
    p.press(p.page_row("layer-tree"));
    let root = "pages/layer-tree.dsn#scene";
    let parent = format!("{root}/group");
    let child = format!("{parent}/leaf");
    let sibling = format!("{root}/sibling");
    let toggle = |source: &str| format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}/.expand", key(source));
    let row = |source: &str| format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(source));
    for source in [root, &parent] {
        assert!(p.engine.find(&toggle(source)).is_some(), "parent {source} has a toggle");
    }
    for source in [&child, &sibling] {
        assert!(p.engine.find(&toggle(source)).is_none(), "leaf {source} has no toggle");
    }
    let before = p.engine.state(ROOT, "document").unwrap();
    p.press(p.engine.find(&toggle(&parent)).unwrap());
    assert!(p.engine.find(&row(&child)).is_none());
    assert!(p.engine.find(&row(&sibling)).is_some());
    let drawn = p.drawn(root, &child);
    p.press(drawn);
    assert!(p.engine.find(&row(&child)).is_some(), "canvas selection reveals the ancestor path");
    p.press(p.engine.find(&toggle(root)).unwrap());
    assert!(p.engine.find(&row(&parent)).is_none());
    assert!(p.engine.find(&row(&sibling)).is_none());
    assert!(p.engine.bounds(drawn).is_some(), "folding does not unmount the drawing");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    // Select another node before returning to the hidden child.
    p.select_root_caption(root);
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "selection").unwrap(),
        desen_core::value::Value::record(
            vec![
                ("id".into(), desen_core::value::Value::Text(root.into())),
                ("canvas".into(), desen_core::value::Value::Boolean(true)),
            ]
            .into_iter()
            .collect()
        ),
        "the caption selects the root before returning to the hidden child"
    );
    p.press(drawn);
    assert!(
        p.engine.find(&row(&child)).is_some(),
        "selected after the body click: {:?}",
        p.engine.state(EDITOR_ROOT, "selection")
    );
    p.press(p.page_row("selection-handle"));
    assert!(p.engine.find(&toggle("templates/selection-handle.dsn#selection-handle")).is_some());
    for index in 0..2 {
        assert!(
            p.engine
                .find(&toggle(&format!("templates/selection-handle.dsn#selection-handle@example:{index}")))
                .is_none(),
            "an example without source children has no toggle"
        );
    }
    p.press(p.page_row("property-row"));
    let field = "templates/property-row.dsn#property-row/field";
    assert!(p.engine.find(&toggle(field)).is_some(), "a nested template parent has a toggle");
    let choose = format!("{field}/choose");
    assert!(p.engine.find(&row(&choose)).is_some());
    p.press(p.engine.find(&toggle(field)).unwrap());
    assert!(p.engine.find(&row(&choose)).is_none());
    assert!(p.engine.find(&row("templates/property-row.dsn#property-row/name")).is_some());
    p.press(p.engine.find(&toggle(field)).unwrap());
    assert!(p.engine.find(&row(&choose)).is_some());
    p.save("app-all-layer-folding");
}

/// The authored canvas shortcuts and toolbar share one deletion action.
/// Undo restores the document, and a new edit clears the redo branch.
#[test]
fn canvas_shortcuts_share_delete_and_restore_document_edits() {
    let mut p = Direct::start();
    p.new_project("desen/shortcuts");
    let command = Modifiers { ctrl: true, ..Modifiers::default() };
    let redo = Modifiers { ctrl: true, shift: true, ..Modifiers::default() };
    p.add_at(600.0, 400.0);
    assert_eq!(p.engine.focused(), Some(part(&p, "stage/workspace")));
    assert_eq!(layer_names(&p), ["thing-1"]);
    p.key_with("Backspace", Modifiers::default());
    p.tick();
    assert!(layer_names(&p).is_empty());
    p.key_with("z", command);
    p.tick();
    assert_eq!(layer_names(&p), ["thing-1"]);
    p.key_with("z", redo);
    p.tick();
    assert!(layer_names(&p).is_empty());
    p.key_with("z", command);
    p.tick();
    p.select_root_caption("pages/page-1.dsn#thing-1");
    p.key_with("Delete", Modifiers::default());
    p.tick();
    assert!(layer_names(&p).is_empty());
    p.key_with("z", command);
    p.tick();
    p.select_root_caption("pages/page-1.dsn#thing-1");
    p.press(part(&p, "stage/toolbar/.delete"));
    assert!(layer_names(&p).is_empty());
    // The toolbar's keyboard focus follows the general history key chain.
    p.key_with("z", command);
    p.tick();
    assert_eq!(layer_names(&p), ["thing-1"]);
    p.add_at(700.0, 450.0);
    assert_eq!(layer_names(&p), ["thing-1", "thing-2"]);
    p.key_with("z", redo);
    p.tick();
    assert_eq!(layer_names(&p), ["thing-1", "thing-2"]);
    p.key_with("z", command);
    p.tick();
    assert_eq!(layer_names(&p), ["thing-1"]);
    assert!(
        p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_none(),
        "the inspector requires a selected thing still present in the document"
    );
    p.key_with("z", redo);
    p.tick();
    assert_eq!(layer_names(&p), ["thing-1", "thing-2"]);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.properties-panel")).is_some());
}

/// Native text editing keeps its own undo and Delete. The App's chord
/// uses the real platform modifier, and only the focused canvas deletes.
#[test]
fn canvas_shortcuts_preserve_text_editing_and_platform_modifiers() {
    for apple in [false, true] {
        let mut env = environment();
        env.os = if apple { desen_frame::Os::Macos } else { desen_frame::Os::Linux };
        let command = if apple {
            Modifiers { cmd: true, ..Modifiers::default() }
        } else {
            Modifiers { ctrl: true, ..Modifiers::default() }
        };
        let wrong = if apple {
            Modifiers { ctrl: true, ..Modifiers::default() }
        } else {
            Modifiers { cmd: true, ..Modifiers::default() }
        };
        let mut p = Direct::launch_in(archive(), Vec::new(), env);
        p.new_project("desen/shortcuts");
        p.add_at(600.0, 400.0);
        p.key_with("z", wrong);
        p.tick();
        assert_eq!(layer_names(&p), ["thing-1"]);
        let field = p.row_field("geometry.size.width");
        p.press(field);
        assert_eq!(p.engine.focused(), Some(field));
        p.input(InputKind::Text(TextEvent::Insert { text: "120".into() }));
        p.tick();
        p.key_with("Backspace", Modifiers::default());
        p.tick();
        assert_eq!(p.field_value("geometry.size.width").as_deref(), Some("12"));
        p.key_with("z", command);
        p.tick();
        assert_eq!(p.field_value("geometry.size.width").as_deref(), Some(""));
        assert_eq!(layer_names(&p), ["thing-1"], "text undo does not undo the document");
        p.key_with("a", command);
        p.key_with("Delete", Modifiers::default());
        p.tick();
        assert_eq!(p.field_value("geometry.size.width").as_deref(), Some(""));
        assert_eq!(layer_names(&p), ["thing-1"], "text Delete does not delete its Thing");
        p.select_root_caption("pages/page-1.dsn#thing-1");
        p.key_with("z", command);
        p.tick();
        assert!(layer_names(&p).is_empty(), "the same platform chord undoes the canvas edit");
    }
}

/// The release and its settled anchor form one document edit, even if the
/// release includes motion after the latest layout. Scroll anchoring may
/// change viewport coordinates; authored bounds are measured in world space.
#[test]
fn canvas_history_undoes_one_resize_with_its_settled_anchor() {
    use desen_core::engine::scene::Space;
    for (late_release, default_page) in [(false, false), (true, false), (true, true)] {
        let mut p = if default_page {
            let source = archive();
            let mut p = Direct::launch_blank_in(source.clone(), Vec::new(), environment());
            let project = p.cloud.as_mut().unwrap().seed(&source, "Default page fixture");
            let desen_core::base::json::Json::String(id) = project.get("id").unwrap() else {
                panic!("the real private project ID")
            };
            p.open_cloud_project(id);
            p
        } else {
            Direct::start_with(archive_with(&[RESIZE_SCENE]))
        };
        let canvas_root = if default_page { "pages/login.dsn#login[default]" } else { RESIZE_ROOT };
        if !default_page {
            p.press(p.page_row("resize-scene"));
        }
        p.select_root_caption(canvas_root);
        if default_page {
            assert_eq!(p.engine.state(EDITOR_ROOT, "page"), Some(desen_core::value::Value::None));
        }
        let root = p.drawn(canvas_root, canvas_root);
        let before = p.engine.bounds(root).unwrap();
        let before_world = p.engine.pipeline().geometry().bounds(root, Space::World).unwrap();
        let before_document = p.engine.state(ROOT, "document").unwrap();
        if late_release {
            p.pointer(PointerPhase::Down, before.x as f32, before.y as f32);
            p.pointer(PointerPhase::Move, before.x as f32 + 15.0, before.y as f32 + 10.0);
            p.tick();
            p.pointer(PointerPhase::Up, before.x as f32 + 30.0, before.y as f32 + 20.0);
            p.tick();
        } else {
            resize_corner(&mut p, root, true, true, 30.0, 20.0);
        }
        p.tick();
        let root = p.drawn(canvas_root, canvas_root);
        let after = p.engine.pipeline().geometry().bounds(root, Space::World).unwrap();
        assert_eq!((after.x, after.y), (before_world.x + 30.0, before_world.y + 20.0));
        assert_eq!((after.width, after.height), (before_world.width - 30.0, before_world.height - 20.0));
        if default_page {
            assert_eq!(p.engine.state(EDITOR_ROOT, "page"), Some(desen_core::value::Value::None));
        } else {
            p.select(&format!("{RESIZE_ROOT}/panel"));
        }
        p.select_root_caption(canvas_root);
        p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
        p.tick();
        p.tick();
        assert!(
            p.engine.state(ROOT, "document").as_ref() == Some(&before_document),
            "undo restores the document before the gesture, late release: {late_release}, default page: {default_page}"
        );
        let root = p.drawn(canvas_root, canvas_root);
        assert_eq!(p.engine.pipeline().geometry().bounds(root, Space::World).unwrap(), before_world);
        p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
        p.tick();
        p.tick();
        let root = p.drawn(canvas_root, canvas_root);
        assert_eq!(p.engine.pipeline().geometry().bounds(root, Space::World).unwrap(), after);
        assert!(!p.reported.iter().any(|c| c == "R7205"), "{:?}", p.reported);
    }
}

/// Opening the App's source establishes the editing session's baseline.
/// Undo cannot unload it, but subsequent property edits remain undoable.
#[test]
fn canvas_history_starts_at_the_opened_document() {
    let mut p = Direct::start();
    let opened = p.engine.state(ROOT, "document").unwrap();
    p.select_root_caption(EMPTY);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(p.engine.state(ROOT, "document").as_ref() == Some(&opened), "opening is the baseline");
    p.enter("appearance.fill.color", "#123456");
    let edited = p.engine.state(ROOT, "document").unwrap();
    assert!(edited != opened, "the property edit changes the document");
    p.select_root_caption(EMPTY);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(p.engine.state(ROOT, "document").as_ref() == Some(&opened), "undo returns to opening");
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert!(p.engine.state(ROOT, "document").as_ref() == Some(&edited), "redo restores the edit");
}

/// Releasing and navigating can be queued before one frame. A completed
/// resize must survive either a selection change or a page switch.
#[test]
fn canvas_resize_release_survives_navigation_in_the_same_frame() {
    use desen_core::engine::scene::Space;
    for change_page in [false, true] {
        let mut p = Direct::start_with(archive_with(&[RESIZE_SCENE]));
        p.press(p.page_row("resize-scene"));
        p.select_root_caption(RESIZE_ROOT);
        let next = if change_page {
            p.page_row("editor-workspace")
        } else {
            p.layer_row(&format!("{RESIZE_ROOT}/panel"))
        };
        let destination = p.center(next);
        let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
        let before = p.engine.bounds(root).unwrap();
        let before_world = p.engine.pipeline().geometry().bounds(root, Space::World).unwrap();
        let before_document = p.engine.state(ROOT, "document").unwrap();
        p.pointer(PointerPhase::Down, before.x as f32, before.y as f32);
        p.pointer(PointerPhase::Move, before.x as f32 + 15.0, before.y as f32 + 10.0);
        p.tick();
        p.pointer(PointerPhase::Up, before.x as f32 + 30.0, before.y as f32 + 20.0);
        p.pointer(PointerPhase::Down, destination.0, destination.1);
        p.pointer(PointerPhase::Up, destination.0, destination.1);
        p.tick();
        p.press(p.page_row("resize-scene"));
        p.select_root_caption(RESIZE_ROOT);
        let root = p.drawn(RESIZE_ROOT, RESIZE_ROOT);
        let after = p.engine.pipeline().geometry().bounds(root, Space::World).unwrap();
        assert_eq!((after.x, after.y), (before_world.x + 30.0, before_world.y + 20.0));
        assert_eq!((after.width, after.height), (before_world.width - 30.0, before_world.height - 20.0));
        p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
        p.tick();
        assert!(p.engine.state(ROOT, "document").as_ref() == Some(&before_document));
        assert!(!p.reported.iter().any(|c| c == "R7205"), "{:?}", p.reported);
    }
}

fn layer_actions_fixture() -> Direct {
    layer_actions_fixture_with_page(
        "page home\n\nthing main\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n\n  thing first\n    content.text.value: \"First\"\n\n  // Preserve this authored note.\n  thing second\n    content.text.value: @first.content.text.value\n\nthing other\n  geometry.size: 100\n",
    )
}

fn layer_actions_fixture_with_page(page: &str) -> Direct {
    use desen_core::base::archive::{Archive, Entry};
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/layer-actions\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: main\n",
        ),
        ("pages/home.dsn", page),
        ("pages/target.dsn", "page target\n\nthing destination\n  geometry.size: 100\n"),
    ];
    let project_archive = Archive::from_entries(
        files
            .into_iter()
            .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project_archive);
    p
}

fn layer_actions_document(p: &mut Direct) -> desen_core::value::Value {
    p.engine.state(ROOT, "document").unwrap()
}

fn layer_action(p: &mut Direct, label: &str) {
    let control = p.named_control("button", label);
    p.press(control);
}

fn layer_actions_tree<'a>(
    package: &'a desen_core::syntax::document::Package,
    page: &str,
    root: &str,
) -> &'a desen_core::syntax::document::ThingTree {
    package.pages[page].trees.iter().find(|tree| tree.root().unwrap().name == root).unwrap()
}

fn layer_actions_children(
    tree: &desen_core::syntax::document::ThingTree,
) -> Vec<&desen_core::syntax::document::Thing> {
    tree.root().unwrap().children.iter().map(|id| tree.get(*id).unwrap()).collect()
}

#[test]
fn layer_actions_reorder_preserves_authored_subtrees_and_native_undo_redo() {
    let mut p = layer_actions_fixture();
    p.select("pages/home.dsn#main/second");
    let before = layer_actions_document(&mut p);
    layer_action(&mut p, "Move layer earlier");
    let after = layer_actions_document(&mut p);
    let package = desen_core::eval::package_map::written_value(&after).unwrap().package;
    assert_eq!(
        layer_actions_children(layer_actions_tree(&package, "home", "main"))
            .iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        ["second", "first"]
    );
    let original = desen_core::eval::package_map::written_value(&before).unwrap().package;
    assert_eq!(
        layer_actions_children(layer_actions_tree(&package, "home", "main"))[0],
        layer_actions_children(layer_actions_tree(&original, "home", "main"))[1]
    );
    assert_eq!(layer_actions_tree(&package, "home", "other"), layer_actions_tree(&original, "home", "other"));
    layer_action(&mut p, "Select");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(layer_actions_document(&mut p), before);
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(layer_actions_document(&mut p), after);
}

#[test]
fn layer_actions_reparent_uses_native_identity_and_preserves_references() {
    let mut p = layer_actions_fixture_with_page(
        "page home\n\nthing main\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n\n  thing first\n    content.text.value: \"First\"\n\n    thing readback\n      content.text.value: @first.content.text.value\n\n  // Preserve this authored note.\n  thing second\n    content.text.value: \"Second\"\n\nthing other\n  geometry.size: 100\n",
    );
    p.select("pages/home.dsn#main/first");
    layer_action(&mut p, "Move layer");
    layer_action(&mut p, "other (home)");
    layer_action(&mut p, "Move inside destination");
    let written = desen_core::eval::package_map::written_value(&layer_actions_document(&mut p)).unwrap();
    assert_eq!(
        layer_actions_children(layer_actions_tree(&written.package, "home", "main"))
            .iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        ["second"]
    );
    assert_eq!(
        layer_actions_children(layer_actions_tree(&written.package, "home", "other"))[0].name,
        "first"
    );
    let printed = desen_core::syntax::lines::print_package(&written.package).unwrap();
    let text = printed.files.iter().find(|(file, _)| file == "pages/home.dsn").unwrap().1.as_str();
    assert!(text.contains("@first.content.text.value"), "the authored reference is retained: {text}");
    let files =
        printed.files.iter().map(|(path, text)| (path.clone(), text.as_bytes().to_vec())).collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_folder(&files, &[]);
    assert!(
        diagnostics.iter().all(|issue| issue.severity != desen_core::diag::Severity::Error),
        "{diagnostics:?}"
    );
    assert!(text.contains("// Preserve this authored note."));
    assert!(p.engine.state(EDITOR_ROOT, "selection").is_some());

    // A separate root cannot see a static @name. Explicit local editing may
    // leave that diagnostic outside the moved subtree (05 §6.3, 08 §8.4).
    let mut p = layer_actions_fixture();
    p.select("pages/home.dsn#main/first");
    layer_action(&mut p, "Move layer");
    layer_action(&mut p, "other (home)");
    layer_action(&mut p, "Move inside destination");
    let written = desen_core::eval::package_map::written_value(&layer_actions_document(&mut p)).unwrap();
    let printed = desen_core::syntax::lines::print_package(&written.package).unwrap();
    let files =
        printed.files.iter().map(|(path, text)| (path.clone(), text.as_bytes().to_vec())).collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_folder(&files, &[]);
    assert!(diagnostics.iter().any(|issue| {
        issue.code == "D1007"
            && issue.identity.as_deref() == Some("pages/home.dsn#main/second@content.text.value")
    }));
}

#[test]
fn layer_actions_refuse_a_cycle_without_changing_source_and_cancel_discards_destination() {
    let mut p = layer_actions_fixture();
    p.select("pages/home.dsn#main");
    let before = layer_actions_document(&mut p);
    layer_action(&mut p, "Move layer");
    layer_action(&mut p, "first (home)");
    layer_action(&mut p, "Move inside destination");
    assert_eq!(layer_actions_document(&mut p), before);
    assert!(p.tree().nodes.values().any(|node| node.role == "alert"));
    layer_action(&mut p, "Cancel move");
    assert_eq!(layer_actions_document(&mut p), before);
    layer_action(&mut p, "Move layer");
    let before_button = p.named_control("button", "Move before destination");
    let id = p.engine.identity(before_button).unwrap();
    assert!(
        p.tree().nodes[&id.to_string()]
            .states
            .iter()
            .any(|(key, value)| key == "disabled" && value == "true")
    );
}

#[test]
fn layer_actions_move_root_to_another_workspace_retains_authored_size_and_role() {
    let mut p = layer_actions_fixture();
    p.select("pages/home.dsn#other");
    let original =
        desen_core::eval::package_map::written_value(&layer_actions_document(&mut p)).unwrap().package;
    layer_action(&mut p, "Move layer");
    layer_action(&mut p, "Move to target workspace");
    let package =
        desen_core::eval::package_map::written_value(&layer_actions_document(&mut p)).unwrap().package;
    assert_eq!(package.pages["home"].trees.len(), 1);
    assert_eq!(package.pages["target"].trees.len(), 2);
    assert_eq!(
        layer_actions_tree(&package, "target", "other"),
        layer_actions_tree(&original, "home", "other")
    );
    assert_eq!(
        layer_actions_tree(&package, "target", "destination"),
        layer_actions_tree(&original, "target", "destination")
    );
}

fn color_picker_fixture(fill: &str, variables: Option<&str>) -> Direct {
    use desen_core::base::archive::{Archive, Entry};
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/color-picker\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: format!("page home\n\nthing card\n  geometry.size: 200\n{fill}\nthing second\n  geometry.size: 100\n  appearance.fill.color: #010203\n").into_bytes() },
    ];
    if let Some(text) = variables {
        entries.push(Entry { path: "variables/color.dsn".into(), bytes: text.as_bytes().to_vec() });
    }
    let project = Archive::from_entries(entries).unwrap().to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project);
    p.select("pages/home.dsn#card");
    p.open_group("appearance");
    p
}

fn color_picker_control(p: &mut Direct, role: &str, label: &str) -> u64 {
    let id = p.named_control(role, label);
    let identity = p.engine.identity(id).unwrap().to_string();
    p.field(&identity)
}

fn color_picker_press(p: &mut Direct, label: &str) {
    let id = color_picker_control(p, "button", label);
    p.press(id);
}

fn color_picker_fill(p: &mut Direct, label: &str, text: &str) {
    let id = color_picker_control(p, "textbox", label);
    p.commit(id, text);
}

#[test]
fn color_picker_uses_actual_channels_and_commits_a_single_native_color_edit() {
    use desen_core::value::{Color, Value};
    let mut p = color_picker_fixture("  appearance.fill.color: #12345678\n", None);
    let before = p.engine.state(ROOT, "document").unwrap();
    color_picker_press(&mut p, "Pick appearance.fill.color color");
    let red = p.named_control("textbox", "appearance.fill.color Red (0–255)");
    let identity = p.engine.identity(red).unwrap();
    assert_eq!(p.tree().node(&identity).value.as_deref(), Some("18"));
    for (label, text) in
        [("Red (0–255)", "200"), ("Green (0–255)", "20"), ("Blue (0–255)", "10"), ("Alpha (0–1)", "0.5")]
    {
        color_picker_fill(&mut p, &format!("appearance.fill.color {label}"), text);
    }
    assert_eq!(
        p.engine.state(ROOT, "document"),
        Some(before.clone()),
        "channel edits stay in the picker draft"
    );
    color_picker_press(&mut p, "Apply appearance.fill.color color");
    let after = p.engine.state(ROOT, "document").unwrap();
    let package = desen_core::eval::package_map::written_value(&after).unwrap().package;
    assert_eq!(
        package.pages["home"].trees[0].root().unwrap().property("appearance.fill.color").unwrap().value,
        Value::Color(Color { r: 200, g: 20, b: 10, a: 128 })
    );
    p.press(p.named_control("button", "Select"));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(after));
}

#[test]
fn color_picker_empty_and_invalid_channels_have_no_invented_seed_or_document_effect() {
    let mut p = color_picker_fixture("", None);
    let before = p.engine.state(ROOT, "document").unwrap();
    color_picker_press(&mut p, "Pick appearance.fill.color color");
    for label in ["Red (0–255)", "Green (0–255)", "Blue (0–255)", "Alpha (0–1)"] {
        let id = p.named_control("textbox", &format!("appearance.fill.color {label}"));
        let identity = p.engine.identity(id).unwrap();
        assert_eq!(p.tree().node(&identity).value.as_deref(), Some(""));
    }
    for (label, text) in
        [("Red (0–255)", "256"), ("Green (0–255)", "20"), ("Blue (0–255)", "10"), ("Alpha (0–1)", "0.5")]
    {
        color_picker_fill(&mut p, &format!("appearance.fill.color {label}"), text);
    }
    let apply = p.named_control("button", "Apply appearance.fill.color color");
    let identity = p.engine.identity(apply).unwrap();
    assert_eq!(state(p.tree().node(&identity), "disabled"), Some("true"));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    color_picker_press(&mut p, "Cancel appearance.fill.color color");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn color_picker_respects_native_strict_token_controls_without_resolving_aliases() {
    let mut p = color_picker_fixture(
        "  appearance.fill.color: var(color.primary)\n",
        Some("variables color: color\n  scope strict appearance.fill\n  primary: #123456\n"),
    );
    let before = p.engine.state(ROOT, "document").unwrap();
    color_picker_press(&mut p, "Pick appearance.fill.color color");
    assert!(!p.tree().nodes.values().any(|node| node.name == "appearance.fill.color Red (0–255)"));
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name.contains("Choose a token")));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    assert_eq!(p.row_value("appearance.fill.color").as_deref(), Some("var(color.primary)"));
}

#[test]
fn color_picker_subject_change_discards_the_old_draft_and_reads_the_new_authored_color() {
    let mut p = color_picker_fixture("  appearance.fill.color: #123456\n", None);
    let before = p.engine.state(ROOT, "document").unwrap();
    color_picker_press(&mut p, "Pick appearance.fill.color color");
    color_picker_fill(&mut p, "appearance.fill.color Red (0–255)", "222");
    p.select("pages/home.dsn#second");
    assert!(!p.tree().nodes.values().any(|node| node.name == "appearance.fill.color Red (0–255)"));
    color_picker_press(&mut p, "Pick appearance.fill.color color");
    let red = p.named_control("textbox", "appearance.fill.color Red (0–255)");
    let identity = p.engine.identity(red).unwrap();
    assert_eq!(p.tree().node(&identity).value.as_deref(), Some("1"));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

fn shared_builder_fixture(strict: bool) -> Direct {
    use desen_core::base::archive::{Archive, Entry};
    let palette = if strict { "  scope strict appearance.fill\n" } else { "" };
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/shared-builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: b"page home\n\nthing card\n  geometry.size: 200\n  existence.opacity: 1\n  appearance.fill.color: var(color.primary)\n  state.local: { $label: text = \"Actual label\" }\n  content.text.value: \"Old label\"\n\nthing other\n  geometry.size: 100\n".to_vec() },
        Entry { path: "variables/color.dsn".into(), bytes: format!("variables color: color\n{palette}  primary: #123456\n  accent: #ABCDEF\n").into_bytes() },
    ];
    let project = Archive::from_entries(entries).unwrap().to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project);
    p.select("pages/home.dsn#card");
    p.open_group("appearance");
    p
}

fn shared_builder_press(p: &mut Direct, label: &str) {
    let id = p.named_control("button", label);
    let identity = p.engine.identity(id).unwrap().to_string();
    let id = p.field(&identity);
    p.press(id);
}

#[test]
fn properties_shared_builder_constructs_literal_tree_callback_and_undo() {
    let mut p = shared_builder_fixture(false);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("content");
    shared_builder_press(&mut p, "Build content.text.value value");
    for name in ["format-json", "tree-map"] {
        shared_builder_press(&mut p, "Browse references");
        let prefix = format!("call {name}(");
        let labels = p
            .tree()
            .nodes
            .values()
            .filter(|node| node.role == "button" && node.name.starts_with(&prefix))
            .map(|node| node.name.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            labels.len(),
            1,
            "the native {name} operation must be offered without a visible tree root"
        );
        shared_builder_press(&mut p, &labels[0]);
    }
    for (label, input) in [
        ("record", None),
        ("<name>", Some("value")),
        ("<number>", Some("1")),
        ("add field", None),
        ("<name>", Some("children")),
        ("list", None),
        ("record", None),
        ("<name>", Some("value")),
        ("<number>", Some("2")),
        ("add field", None),
        ("<name>", Some("children")),
        ("[]", None),
        ("finish", None),
        ("finish", None),
        ("finish", None),
        ("lambda $x1", None),
        ("$x1", None),
    ] {
        shared_builder_press(&mut p, label);
        if let Some(input) = input {
            let id = p.named_control("textbox", "Value");
            let identity = p.engine.identity(id).unwrap().to_string();
            let field = p.field(&identity);
            p.commit(field, input);
            shared_builder_press(&mut p, "Use value");
        }
    }
    for _ in 0..2 {
        shared_builder_press(&mut p, "Browse references");
        shared_builder_press(&mut p, "Use reference");
    }
    shared_builder_press(&mut p, "Review value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    shared_builder_press(&mut p, "Apply value");
    let after = p.engine.state(ROOT, "document").unwrap();
    let written = desen_core::eval::package_map::written_value(&after).unwrap();
    let actual =
        &written.package.pages["home"].trees[0].root().unwrap().property("content.text.value").unwrap().value;
    let expected = desen_core::syntax::parse_expr(
        "format-json(tree-map({ value: 1, children: [{ value: 2, children: [] }] }, $x1 -> $x1))",
    )
    .unwrap();
    assert_eq!(actual, &expected);
    p.press(p.named_control("button", "Select"));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(after));
}

#[test]
fn properties_shared_builder_uses_native_literal_question_review_and_single_undo() {
    use desen_core::value::Value;
    let mut p = shared_builder_fixture(false);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("existence");
    shared_builder_press(&mut p, "Build existence.opacity value");
    assert!(p.tree().nodes.values().any(|node| node.role == "group" && node.name == "Value choices"));
    shared_builder_press(&mut p, "<number>");
    let id = p.named_control("textbox", "Value");
    let identity = p.engine.identity(id).unwrap().to_string();
    let field = p.field(&identity);
    p.commit(field, "0.4");
    shared_builder_press(&mut p, "Use value");
    shared_builder_press(&mut p, "Review value");
    assert_eq!(
        p.engine.state(ROOT, "document"),
        Some(before.clone()),
        "native builder/review keeps accepted source separate"
    );
    shared_builder_press(&mut p, "Apply value");
    let after = p.engine.state(ROOT, "document").unwrap();
    let package = desen_core::eval::package_map::written_value(&after).unwrap().package;
    assert_eq!(
        package.pages["home"].trees[0].root().unwrap().property("existence.opacity").unwrap().value,
        Value::Number(0.4)
    );
    p.press(p.named_control("button", "Select"));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn properties_shared_builder_strict_token_question_keeps_native_reference_source() {
    let mut p = shared_builder_fixture(true);
    let before = p.engine.state(ROOT, "document").unwrap();
    shared_builder_press(&mut p, "Build appearance.fill.color value");
    assert!(p.tree().nodes.values().any(|node| node.role == "button" && node.name == "var(color.accent)"));
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "<color>"));
    shared_builder_press(&mut p, "var(color.accent)");
    shared_builder_press(&mut p, "Review value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    shared_builder_press(&mut p, "Apply value");
    let written =
        desen_core::eval::package_map::written_value(&p.engine.state(ROOT, "document").unwrap()).unwrap();
    let source = desen_core::syntax::lines::print_package(&written.package).unwrap().files;
    let text = &source.iter().find(|(path, _)| path == "pages/home.dsn").unwrap().1;
    assert!(text.contains("appearance.fill.color: var(color.accent)"), "{text}");
}

#[test]
fn properties_shared_builder_cancel_and_selection_change_never_apply_partial_values() {
    let mut p = shared_builder_fixture(false);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("existence");
    shared_builder_press(&mut p, "Build existence.opacity value");
    shared_builder_press(&mut p, "<number>");
    shared_builder_press(&mut p, "Cancel value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    shared_builder_press(&mut p, "Build existence.opacity value");
    shared_builder_press(&mut p, "<number>");
    p.select("pages/home.dsn#other");
    assert!(!p.tree().nodes.values().any(|node| node.role == "group" && node.name == "Value builder"));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn properties_shared_builder_native_references_are_browsed_and_applied_without_source_text() {
    let mut p = shared_builder_fixture(false);
    p.open_group("content");
    let before = p.engine.state(ROOT, "document").unwrap();
    shared_builder_press(&mut p, "Build content.text.value value");
    shared_builder_press(&mut p, "Browse references");
    let group = p
        .tree()
        .nodes
        .values()
        .find(|node| node.role == "group" && node.name == "Value references")
        .unwrap()
        .id
        .clone();
    let offered = p
        .tree()
        .nodes
        .values()
        .filter(|node| {
            node.role == "button" && node.name == "$label" && node.id.starts_with(&format!("{group}/"))
        })
        .map(|node| node.id.clone())
        .collect::<Vec<_>>();
    assert_eq!(offered.len(), 1, "the native reference browser offers the actual lexical cell");
    let id = p.field(&offered[0]);
    p.press(id);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()), "browsing is read-only");
    shared_builder_press(&mut p, "Use reference");
    shared_builder_press(&mut p, "Review value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    shared_builder_press(&mut p, "Apply value");
    let after = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(after, before);
    let written = desen_core::eval::package_map::written_value(&after).unwrap();
    let source = desen_core::syntax::lines::print_package(&written.package).unwrap().files;
    assert!(
        source
            .iter()
            .find(|(path, _)| path == "pages/home.dsn")
            .unwrap()
            .1
            .contains("content.text.value: $label")
    );
}

#[test]
fn properties_shared_builder_action_discovery_uses_native_operation_facts() {
    let mut p = shared_builder_fixture(false);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("existence");
    shared_builder_press(&mut p, "Build existence.opacity value");
    shared_builder_press(&mut p, "Show value actions");
    let group = p
        .tree()
        .nodes
        .values()
        .find(|node| node.role == "group" && node.name == "Available value actions")
        .unwrap()
        .id
        .clone();
    let labels = p
        .tree()
        .nodes
        .values()
        .filter(|node| node.id.starts_with(&format!("{group}/")))
        .map(|node| node.name.as_str())
        .collect::<Vec<_>>();
    for expected in [
        "Read available actions",
        "Start value",
        "Answer the current question",
        "Browse references",
        "Use a reference",
        "Review a complete value",
        "Close a value draft",
    ] {
        assert!(labels.contains(&expected), "missing native action {expected}: {labels:?}");
    }
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn properties_shared_builder_refuses_expression_source_in_a_literal_slot_and_recovers() {
    let mut p = shared_builder_fixture(false);
    let before = p.engine.state(ROOT, "document").unwrap();
    p.open_group("existence");
    shared_builder_press(&mut p, "Build existence.opacity value");
    shared_builder_press(&mut p, "<number>");
    let value = p.named_control("textbox", "Value");
    let identity = p.engine.identity(value).unwrap().to_string();
    let value = p.field(&identity);
    p.commit(value, "0.2 + 0.3");
    shared_builder_press(&mut p, "Use value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    assert!(p.tree().nodes.values().any(|node| node.role == "alert"));
    let value = p.named_control("textbox", "Value");
    let identity = p.engine.identity(value).unwrap().to_string();
    let value = p.field(&identity);
    p.commit(value, "0.5");
    shared_builder_press(&mut p, "Use value");
    shared_builder_press(&mut p, "Review value");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    shared_builder_press(&mut p, "Apply value");
    assert_ne!(p.engine.state(ROOT, "document"), Some(before));
}

fn working_preview_fixture() -> Direct {
    use desen_core::base::archive::{Archive, Entry};
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/working-preview\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: previewed\n".to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: "page home\n\nthing previewed\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n  state.local: { $count = 0 }\n\n  thing viewport\n    content.text.value: \"Viewport {self.responsive.viewport.width}×{self.responsive.viewport.height}\"\n\n  thing counter\n    geometry.size.width: 160\n    geometry.size.height: 40\n    interaction.pointer.click: increment $count\n    accessibility.role: button\n    accessibility.label: \"Preview count {$count}\"\n    content.text.value: \"{$count}\"\n".as_bytes().to_vec() },
    ];
    let project = Archive::from_entries(entries).unwrap().to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project);
    p.select("pages/home.dsn#previewed");
    p
}

fn working_preview_button_center(p: &Direct, name: &str) -> (f32, f32) {
    let drawn = format!("{EDITOR_ROOT}/.stage/workspace/");
    let nodes = p
        .tree()
        .nodes
        .values()
        .filter(|node| node.role == "button" && node.name == name && !node.id.starts_with(&drawn))
        .collect::<Vec<_>>();
    let [node] = nodes.as_slice() else { panic!("one visible button named {name}; found {}", nodes.len()) };
    let bounds = node.bounds;
    let density = p.engine.environment().density;
    assert!(density.is_finite() && density > 0.0);
    assert!(bounds.width > 0.0 && bounds.height > 0.0);
    let x = ((f64::from(bounds.x) + f64::from(bounds.width) / 2.0) / density) as f32;
    let y = ((f64::from(bounds.y) + f64::from(bounds.height) / 2.0) / density) as f32;
    assert!(x.is_finite() && y.is_finite());
    (x, y)
}

fn working_preview_press(p: &mut Direct, name: &str) {
    p.begin_click_sequence();
    let (x, y) = working_preview_button_center(p, name);
    p.click(x, y);
    p.tick();
}

#[test]
fn working_preview_runs_handlers_without_mutating_accepted_source_or_history() {
    let mut p = working_preview_fixture();
    let before = p.engine.state(ROOT, "document").unwrap();
    let saved = p.engine.state(ROOT, "savedDocument");
    let run = p.named_control("button", "Run selected root");
    p.press(run);
    assert!(p.tree().nodes.values().any(|node| node.role == "group" && node.name == "Working preview"));
    working_preview_press(&mut p, "Preview count 0");
    working_preview_button_center(&p, "Preview count 1");
    working_preview_press(&mut p, "Preview count 1");
    working_preview_button_center(&p, "Preview count 2");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before.clone()));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), saved);
    p.press(p.named_control("button", "Back to editor"));
    assert!(!p.tree().nodes.values().any(|node| node.role == "group" && node.name == "Working preview"));
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn working_preview_viewport_comes_from_the_selected_drawings_actual_settled_bounds() {
    let mut p = working_preview_fixture();
    let run = p.named_control("button", "Run selected root");
    p.press(run);
    assert!(
        p.tree().nodes.values().any(|node| node.name == "Viewport 320×240"),
        "the embedded program uses the authored drawing dimensions, not the App window"
    );
    let program = p.engine.find(&format!("{EDITOR_ROOT}/.stage/program-preview/program")).unwrap();
    let bounds = p.engine.bounds(program).unwrap();
    assert_eq!((bounds.width, bounds.height), (320.0, 240.0));
    assert_ne!((bounds.width, bounds.height), (f64::from(W), f64::from(H)));
}

#[test]
fn working_preview_is_invalidated_by_a_real_source_edit_and_keeps_that_edit_undoable() {
    let mut p = working_preview_fixture();
    let before = p.engine.state(ROOT, "document").unwrap();
    p.press(p.named_control("button", "Run selected root"));
    p.assign("existence.opacity", "0.6");
    let edited = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(edited, before);
    assert!(!p.tree().nodes.values().any(|node| node.role == "group" && node.name == "Working preview"));
    p.press(p.named_control("button", "Select"));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}
