//! A scripted playground session (apps/desen-app/docs/version-1.md), shared by the playground
//! tests and the trial guard (scripts/trial-guard.sh).
//!
//! `browse` walks the editor of the playground's own package: it selects
//! through Layers and on the canvas, enters instances, scrolls the
//! Properties panel, opens template pages and pans and zooms the canvas.
//! The session keeps what the engine asks the shell to store, which must
//! stay nothing. A session can also keep a digest line per tick output, so
//! two engine builds can be compared output for output. Only the engine's
//! message API and the queries the playground tests already use are called
//! here, so the guard can build this file against an older engine.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use desen_core::base::sha256::{Sha256, to_hex};
use desen_core::engine::{Engine, Reply};
use desen_frame::{
    EnvironmentValues, Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers,
    Point, PointerButton, PointerInput, PointerPhase, PointerType, Request, RuntimeDiagnostic, SemanticsNode,
    TickOutput, Viewport, WheelInput, WheelSource, WheelUnit,
};
use desen_render_cpu::Renderer;
#[path = "../support/cloud.rs"]
pub(crate) mod cloud;
#[path = "../support/project.rs"]
pub(crate) mod project;

pub const W: u32 = 1280;
pub const H: u32 = 800;
pub const ROOT: &str = "screens/playground.dsn#playground";
pub const EDITOR_ROOT: &str = "screens/playground.dsn#playground/editor";
pub const SOURCE: &str = "templates/editor-workspace.dsn#editor-workspace";

/// The playground's root as the canvas draws its main example, `empty`: the
/// example's name is a step of its identity (08 §6.2 item 2).
pub const EMPTY: &str = "templates/editor-workspace.dsn#editor-workspace[empty]";
pub const IN_USE: &str = "templates/editor-workspace.dsn#editor-workspace[in-use]";

pub fn archive() -> Vec<u8> {
    let dir = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package"));
    desen_core::base::archive::archive_folder(&dir).unwrap().to_bytes()
}

pub fn environment() -> EnvironmentValues {
    let mut env = desen_core::engine::default_environment();
    env.viewport = Viewport { width: f64::from(W), height: f64::from(H), safe_area: env.viewport.safe_area };
    env
}

/// A copy key in a runtime identity: the key's canonical text with 08
/// §6.1 item 3's escapes, in brackets (08 §6.2 item 1).
pub fn key(text: &str) -> String {
    let quoted = format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"").replace('{', "\\{").replace('}', "\\}")
    );
    let mut out = String::from("[");
    for c in quoted.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '#' => out.push_str("%23"),
            '@' => out.push_str("%40"),
            ':' => out.push_str("%3A"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out.push(']');
    out
}

/// The runtime identity of the thing the canvas draws for the canvas node
/// `id` of the open page, whose root is `root`: the board draws the root,
/// and each node under it is a `child` copy keyed by its id (08 §9.3). The
/// node's ancestors are the prefixes of its id at each `/`.
pub fn drawn_identity(root: &str, id: &str) -> String {
    let mut identity = format!("{EDITOR_ROOT}/.stage/workspace/board{}", key(root));
    let rest = id.strip_prefix(root).expect("a node of the open page");
    let mut at = root.to_string();
    for step in rest.split('/').skip(1) {
        at = format!("{at}/{step}");
        identity = format!("{identity}/.child{}", key(&at));
    }
    identity
}

/// SHA-256 of a value's `Debug` text, streamed.
struct DebugHash(Sha256);

impl std::fmt::Write for DebugHash {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

pub fn debug_hash(value: &dyn std::fmt::Debug) -> String {
    let mut hash = DebugHash(Sha256::new());
    write!(hash, "{value:?}").unwrap();
    to_hex(&hash.0.finish())
}

/// The playground driven on the engine directly, with its clock; frames go
/// through the CPU renderer.
pub struct Session {
    pub engine: Engine,
    renderer: Renderer,
    pub pixels: Vec<u8>,
    t: f64,
    next_id: u64,
    /// What the engine asked the shell to store, as a shell keeps it.
    pub stored: BTreeMap<[u8; 32], Vec<u8>>,
    /// Every storage-write value, in order.
    pub writes: Vec<Vec<u8>>,
    /// Every diagnostic of the load and of each tick, in order.
    pub diagnostics: Vec<RuntimeDiagnostic>,
    /// One line per load reply and tick output, when kept.
    digest: Option<Vec<String>>,
    /// The step of the script the next ticks belong to, for the digest.
    step: String,
    ticks: usize,
    nodes: BTreeMap<String, SemanticsNode>,
    cloud: Option<cloud::Cloud>,
}

impl Session {
    /// A launch with an empty storage.
    pub fn start() -> Session {
        Session::launch(Vec::new(), false)
    }

    /// A launch with a storage snapshot (09 §4.3 item 3); `digest` keeps a
    /// line per output.
    pub fn launch(storage: Vec<([u8; 32], Vec<u8>)>, digest: bool) -> Session {
        Session::launch_archive(archive(), storage, digest)
    }

    /// As [`Session::launch`], with another package's archive: the playground
    /// rebuilt through its own UI, for one.
    pub fn launch_archive(archive: Vec<u8>, storage: Vec<([u8; 32], Vec<u8>)>, digest: bool) -> Session {
        let bindings = cloud::bindings(&archive);
        let mut cloud = bindings.as_ref().map(|_| cloud::Cloud::new());
        let project = cloud.as_mut().map(|cloud| cloud.seed(&archive, "Fixture project"));
        let mut session = Session {
            engine: Engine::new(),
            renderer: Renderer::new(),
            pixels: vec![0; (W * H * 4) as usize],
            t: 1.0,
            next_id: 1,
            stored: storage.iter().cloned().collect(),
            writes: Vec::new(),
            diagnostics: Vec::new(),
            digest: digest.then(Vec::new),
            step: "load".into(),
            ticks: 0,
            nodes: BTreeMap::new(),
            cloud,
        };
        let load = Load { archive: archive.clone(), hash: None, bindings };
        let reply = session.engine.send(Message { t: session.t, body: MessageBody::Load(load) });
        let Reply::Load(result) = &reply else { panic!("a load answers with a load result: {reply:?}") };
        assert!(result.ok, "the playground loads: {:#?}", result.diagnostics);
        session.diagnostics.extend(result.diagnostics.iter().cloned());
        if let Some(lines) = &mut session.digest {
            lines.push(format!("load: {}", debug_hash(&reply)));
        }
        let launch = Launch {
            seed: 0x5eed,
            environment: environment(),
            storage,
            deep_link: None,
            cursors: Vec::new(),
        };
        session.t = 2.0;
        let reply = session.engine.send(Message { t: session.t, body: MessageBody::Launch(launch) });
        assert!(matches!(reply, Reply::None), "{reply:?}");
        session.t = 3.0;
        session.at("launch");
        session.tick();
        if let Some(project) = project {
            let desen_core::base::json::Json::String(id) = project.get("id").unwrap() else {
                panic!("a seeded project's identity")
            };
            let suffix = format!("/project{}", key(id));
            let identity = session
                .nodes
                .values()
                .find(|node| node.role == "button" && node.id.ends_with(&suffix))
                .expect("the authenticated project's visible row")
                .id
                .clone();
            let row = session.engine.find(&identity).expect("the authenticated project's row");
            let (x, y) = session.center(row);
            session.click(x, y);
            let row = session.page_row("editor-workspace");
            session.select_row(row);
            return session;
        }
        let open = session
            .engine
            .find(&format!("{EDITOR_ROOT}/project-controls/open"))
            .or_else(|| session.engine.find(&format!("{ROOT}/sidebar/project-panel/open")))
            .expect("Open project");
        let (x, y) = session.center(open);
        let out = session.click(x, y);
        let request = out
            .requests
            .iter()
            .find_map(|request| match request {
                desen_frame::Request::Store { id, operation: desen_frame::StoreOperation::Open, .. } => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("Open project requests a folder");
        session.t += 1.0;
        session
            .engine
            .send(Message { t: session.t, body: MessageBody::Data(project::open_reply(request, &archive)) });
        session.tick();
        session
    }

    /// Names the step the following ticks belong to.
    pub fn at(&mut self, step: &str) {
        self.step = step.to_string();
    }

    /// The digest lines kept so far.
    pub fn digest(&self) -> &[String] {
        self.digest.as_deref().unwrap_or_default()
    }

    pub fn tick(&mut self) -> TickOutput {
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

    fn tick_once(&mut self) -> TickOutput {
        self.t += 16.0;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Tick });
        let Reply::Tick(out) = reply else { panic!("a tick answers with a tick") };
        let errors: Vec<_> =
            out.diagnostics.iter().filter(|d| d.severity == desen_frame::Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors at {}: {errors:#?}", self.step);
        if let Some(diff) = &out.semantics {
            for node in diff.add.iter().chain(&diff.update) {
                self.nodes.insert(node.id.clone(), node.clone());
            }
            let mut gone = diff.remove.clone();
            while let Some(id) = gone.pop() {
                self.nodes.remove(&id);
                gone.extend(
                    self.nodes.values().filter(|n| n.parent.as_deref() == Some(&id)).map(|n| n.id.clone()),
                );
            }
        }
        let pixels = match &out.frame {
            Some(frame) => {
                self.renderer.render(frame, &mut self.pixels).unwrap();
                let mut hash = Sha256::new();
                hash.update(&self.pixels);
                to_hex(&hash.finish())
            }
            None => "-".into(),
        };
        for request in &out.requests {
            if let Request::StorageWrite { key, value } = request {
                self.stored.insert(*key, value.clone());
                self.writes.push(value.clone());
            }
        }
        self.diagnostics.extend(out.diagnostics.iter().cloned());
        self.ticks += 1;
        let output_hash = |value: &dyn std::fmt::Debug| {
            let Some(cloud) = &self.cloud else { return debug_hash(value) };
            let text = cloud.canonical_debug(&format!("{value:?}"));
            let mut hash = Sha256::new();
            hash.update(text.as_bytes());
            to_hex(&hash.finish())
        };
        if let Some(lines) = &mut self.digest {
            lines.push(format!(
                "{} {}: frame {} pixels {pixels} semantics {} requests {} inputs {} schedule {} diagnostics {}",
                self.ticks,
                self.step,
                output_hash(&out.frame),
                output_hash(&out.semantics),
                output_hash(&out.requests),
                debug_hash(&out.inputs),
                debug_hash(&out.schedule),
                debug_hash(&out.diagnostics),
            ));
        }
        *out
    }

    pub fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        let id = self.next_id;
        self.next_id += 1;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Input(Input { id, kind }) });
        assert!(matches!(reply, Reply::None), "{reply:?}");
    }

    pub fn pointer(&mut self, phase: PointerPhase, x: f32, y: f32) {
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

    /// A click at a viewport point, then a frame.
    pub fn click(&mut self, x: f32, y: f32) -> TickOutput {
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.tick()
    }

    pub fn wheel(&mut self, x: f32, y: f32, dy: f32) -> TickOutput {
        self.input(InputKind::Wheel(WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.tick()
    }

    /// A fresh two-axis wheel sequence over the intended scroller.
    pub fn pan(&mut self, position: Point, delta: Point) {
        self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        self.input(InputKind::Wheel(WheelInput {
            position,
            delta,
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }

    pub fn key(&mut self, name: &str) {
        for kind in [KeyPhase::Down, KeyPhase::Up] {
            self.input(InputKind::Key(KeyInput {
                kind,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }));
        }
    }

    /// Every thing whose identity passes `test`, in the pipeline's order.
    pub fn find_all(&self, test: impl Fn(&str) -> bool) -> Vec<u64> {
        let things: Vec<u64> = self.engine.pipeline().things().collect();
        things.into_iter().filter(|&t| self.engine.identity(t).is_some_and(|i| test(&i))).collect()
    }

    /// The first thing whose identity passes `test`.
    pub fn find(&self, test: impl Fn(&str) -> bool) -> Option<u64> {
        self.find_all(test).into_iter().next()
    }

    pub fn center(&self, thing: u64) -> (f32, f32) {
        let b = self.engine.bounds(thing).expect("laid out");
        ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
    }

    /// Ticks until nothing is left to draw or due.
    pub fn settle(&mut self) {
        for _ in 0..200 {
            let out = self.tick();
            if out.frame.is_none() && out.schedule.due.is_none() && !out.schedule.vsync {
                return;
            }
        }
        panic!("the frame never settled");
    }

    /// The Properties rows' paths, in the panel's order.
    pub fn row_paths(&self) -> Vec<String> {
        self.find_all(|i| {
            i.contains("/.properties-panel/.group[") && i.contains("/.row[\"") && i.ends_with("\"]")
        })
        .into_iter()
        .filter_map(|t| {
            let identity = self.engine.identity(t)?;
            let start = identity.rfind(".row[\"")? + 6;
            Some(identity[start..identity.len() - 2].to_string())
        })
        .collect()
    }

    /// The field of the Properties row of `path`, scrolled into the window.
    pub fn row_field(&mut self, path: &str) -> u64 {
        let group = path.split_once('.').map_or("arguments", |(group, _)| group);
        self.open_group(group);
        let suffix = format!("/.properties-panel/.group{}/.row{}/.field/text", key(group), key(path));
        let field_of = |s: &Session| s.find(|i| i.ends_with(&suffix));
        let mut field = field_of(self).unwrap_or_else(|| panic!("the {path} row"));
        for _ in 0..60 {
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

    /// Opens an accordion through its real accessible header.
    pub fn open_group(&mut self, group: &str) {
        let identity = format!("{EDITOR_ROOT}/.properties-panel/.group{}/.header", key(group));
        let header = self.engine.find(&identity).unwrap_or_else(|| panic!("the {group} accordion"));
        for i in 0..60 {
            let b = self.engine.bounds(header).expect("the header is laid out");
            if b.y >= 0.0 && b.y + b.height <= f64::from(H) {
                let expanded = self
                    .nodes
                    .get(&identity)
                    .expect("the header's semantics")
                    .states
                    .iter()
                    .find(|(name, _)| name == "expanded")
                    .map(|(_, value)| value.as_str());
                if expanded != Some("true") {
                    let (x, y) = self.center(header);
                    self.click(x, y);
                    self.tick();
                }
                return;
            }
            if i == 0 {
                self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
            }
            self.wheel(W as f32 - 100.0, H as f32 / 2.0, (b.y - 300.0).clamp(-600.0, 600.0) as f32);
            self.tick();
        }
        panic!("the {group} accordion header is not in view");
    }

    pub fn open_all_groups(&mut self) {
        let prefix = format!("{EDITOR_ROOT}/.properties-panel/.group[\"");
        let groups: Vec<_> = self
            .find_all(|i| i.starts_with(&prefix) && i.ends_with("\"]/.header"))
            .into_iter()
            .filter_map(|t| self.engine.identity(t))
            .map(|id| id[prefix.len()..id.len() - "\"]/.header".len()].to_string())
            .collect();
        for group in groups {
            self.open_group(&group);
        }
    }

    /// The rows of the Layers panel, in tree order.
    pub fn layer_rows(&self) -> Vec<u64> {
        self.find_all(|i| {
            i.contains("/layers-panel/layer[") && i.ends_with(']') && !i.contains("%40example%3A")
        })
    }

    /// The rows of the Pages panel, in order.
    pub fn page_rows(&self) -> Vec<u64> {
        self.find_all(|i| {
            (i.contains("/pages-panel/page[") || i.contains("/templates-panel/template[")) && i.ends_with(']')
        })
    }

    /// Selects a thing or page by clicking its row; a Layers row once the
    /// Layers panel is scrolled to show it.
    pub fn select_row(&mut self, row: u64) {
        let is_template = self.engine.identity(row).is_some_and(|i| i.contains("/templates-panel/"));
        let panel_name = if is_template { "templates-panel" } else { "layers-panel" };
        let panel =
            self.find(|i| i == format!("{EDITOR_ROOT}/.sidebar/{panel_name}")).expect("the sidebar panel");
        let panel = self.engine.bounds(panel).expect("laid out");
        let (top, bottom) = (panel.y, (panel.y + panel.height).min(f64::from(H)));
        let in_layers =
            is_template || self.engine.identity(row).is_some_and(|i| i.contains("/layers-panel/"));
        for i in 0..60 {
            let b = self.engine.bounds(row).expect("laid out");
            if !in_layers || b.y >= top && b.y + b.height <= bottom {
                break;
            }
            if i == 0 {
                // A pause before the first wheel, so it begins a new wheel
                // sequence (schema/03 S8).
                self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS;
            }
            let middle = (top + bottom) / 2.0;
            self.wheel(120.0, middle as f32, (b.y - middle).clamp(-600.0, 600.0) as f32);
            self.settle();
        }
        let b = self.engine.bounds(row).expect("laid out");
        assert!(!in_layers || b.y >= top && b.y + b.height <= bottom, "the Layers row is in view");
        let (x, y) = self.center(row);
        self.click(x, y);
        self.tick();
    }

    /// The Layers row of a document thing of the open page.
    pub fn layer_row(&self, identity: &str) -> u64 {
        let row = format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(identity));
        self.engine.find(&row).unwrap_or_else(|| panic!("no Layers row for {identity}"))
    }

    /// The Pages row of a page, by its name.
    pub fn page_row(&self, name: &str) -> u64 {
        let row = format!("{EDITOR_ROOT}/.sidebar/pages-panel/page{}", key(name));
        self.engine
            .find(&row)
            .or_else(|| {
                self.engine.find(&format!("{EDITOR_ROOT}/.sidebar/templates-panel/template{}", key(name)))
            })
            .unwrap_or_else(|| panic!("no workspace row for {name}"))
    }

    /// The thing drawn for the canvas node `id` of the open page, whose root
    /// is `root`.
    pub fn drawn(&self, root: &str, id: &str) -> u64 {
        let identity = drawn_identity(root, id);
        self.engine.find(&identity).unwrap_or_else(|| panic!("nothing drawn at {identity}"))
    }

    pub fn double_click_drawn(&mut self, root: &str, id: &str) {
        self.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
        self.click_drawn(root, id);
        self.click_drawn(root, id);
    }

    /// Clicks the center of what the canvas draws for a canvas node.
    pub fn click_drawn(&mut self, root: &str, id: &str) {
        let (x, y) = self.center(self.drawn(root, id));
        self.click(x, y);
        self.tick();
    }

    pub fn show_example(&mut self, root: &str) {
        let canvas = self
            .engine
            .bounds(self.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap())
            .unwrap();
        let bounds = self.engine.bounds(self.drawn(root, root)).unwrap();
        self.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        self.input(InputKind::Wheel(WheelInput {
            position: Point {
                x: (canvas.x + canvas.width / 2.0) as f32,
                y: (canvas.y + canvas.height / 2.0) as f32,
            },
            delta: Point { x: (bounds.x - canvas.x - 40.0) as f32, y: (bounds.y - canvas.y - 40.0) as f32 },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }
}

/// The document identity of a thing of the playground's own page.
pub fn thing(path: &str) -> String {
    if path.is_empty() { SOURCE.to_string() } else { format!("{SOURCE}/{path}") }
}

/// The canvas node of the playground's thing at `path` in the main example
/// of the playground's page.
pub fn node(path: &str) -> String {
    if path.is_empty() { EMPTY.to_string() } else { format!("{EMPTY}/{path}") }
}

/// The editor of the playground's own package, browsed as the founder
/// would: every step is named for the digest.
pub fn browse(session: &mut Session) {
    session.at("launch settles");
    session.settle();
    session.at("select the Pages title in Layers");
    let row = session.layer_row(&thing("sidebar/pages-panel/header/title"));
    session.select_row(row);
    session.at("scroll the panel");
    session.wheel(1100.0, 400.0, 900.0);
    session.wheel(1100.0, 400.0, -300.0);
    session.at("select the design's workspace in Layers");
    let row = session.layer_row(&thing("stage/workspace"));
    session.select_row(row);
    session.at("click the drawn Layers title");
    session.show_example(IN_USE);
    session.click_drawn(IN_USE, &format!("{IN_USE}/sidebar/layers-panel/title"));
    session.at("click the drawn canvas three times");
    // Its empty area, clear of the Properties panel: the drawn overlay passes
    // the clicks on to the drawn workspace under it.
    let drawn = session.engine.bounds(session.drawn(IN_USE, &format!("{IN_USE}/stage/workspace"))).unwrap();
    for _ in 0..3 {
        session.click((drawn.x + 100.0) as f32, (drawn.y + 100.0) as f32);
        session.tick();
    }
    session.at("click beside the page");
    let canvas = session
        .engine
        .bounds(session.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap())
        .unwrap();
    session.click((canvas.x + 20.0) as f32, (canvas.y + 20.0) as f32);
    session.tick();
    session.at("pan to the drawn toolbar and click its Select tool twice");
    session.input(InputKind::Wheel(WheelInput {
        position: Point { x: 600.0, y: 400.0 },
        delta: Point { x: 300.0, y: 100.0 },
        unit: WheelUnit::Px,
        modifiers: Modifiers::default(),
        source: WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    session.settle();
    session.click_drawn(IN_USE, &format!("{IN_USE}/stage/toolbar/.select"));
    session.click_drawn(IN_USE, &format!("{IN_USE}/stage/toolbar/.select"));
    session.at("a document thing no example draws a node of");
    let row = session.layer_row(&thing("stage/workspace/overlay/name"));
    session.select_row(row);
    session.at("open tool-button");
    let row = session.page_row("tool-button");
    session.select_row(row);
    session.show_example("templates/tool-button.dsn#tool-button[inactive]");
    session.at("select its root on the canvas");
    session.click_drawn(
        "templates/tool-button.dsn#tool-button[inactive]",
        "templates/tool-button.dsn#tool-button[inactive]",
    );
    session.at("open node-view and select its child");
    let row = session.page_row("node-view");
    session.select_row(row);
    let row = session.layer_row("templates/node-view.dsn#node-view/child");
    session.select_row(row);
    session.at("back to the playground");
    let row = session.page_row("editor-workspace");
    session.select_row(row);
    session.at("pan and zoom the canvas");
    session.wheel(600.0, 400.0, 200.0);
    session.input(InputKind::Wheel(WheelInput {
        position: Point { x: 600.0, y: 400.0 },
        delta: Point { x: 0.0, y: -120.0 },
        unit: WheelUnit::Px,
        modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
        source: WheelSource::Mouse,
        phase: None,
        momentum: false,
    }));
    session.tick();
    session.settle();
}
