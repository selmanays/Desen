//! The UI driver: the rebuild script played in the running playground the
//! way a person or an agent plays it, through the 09 core↔shell protocol.
//!
//! The driver sends Load, Launch, Tick and Input (pointer presses, wheels,
//! select-all, inserted text and Enter) and reads only what each tick
//! gives back: the semantics tree it builds from the diffs, the focus, the
//! requests and the diagnostics. It finds a control by its role and
//! accessible name, or by the end of its semantics id (a Layers row by
//! `/layer[<escaped identity>]`, a Properties field by its row's key), and
//! presses it at the center of the bounds the tree gives, after wheeling
//! its panel until it is in the window. It leaves out what the canvas
//! draws (the nodes under the board), except when it checks the canvas.
//!
//! After every act it checks what a person sees: the text in the field it
//! wrote, no error under any row, the Layers row of the edited thing
//! highlighted, the new `thing-<n>` selected after Add. After the script
//! it opens every page, compares Layers with K's source and expanded trees, and
//! clicks drawn nodes on the canvas, checking the Layers highlight and
//! Properties values (08 §9.4). This independent canvas oracle also reads
//! public settled geometry: accessibility may omit a visible drawn thing.

use std::collections::BTreeMap;

use desen_core::check::check_value;
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::document::Thing;
use desen_core::syntax::parse_key;
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, Rect, Request, SemanticsNode, Severity,
    TextEvent, WheelInput, WheelSource, WheelUnit,
};

use desen_core::base::sha256::{Sha256, to_hex};
use desen_render_cpu::Renderer;

use super::layers;
use super::playground_scenario::{EDITOR_ROOT, H, ROOT, W, debug_hash, environment, key};
use super::playground_scenario::{cloud, project};
use super::script::{Act, AnswerKey, Mistake, Step};
use super::ui;

#[path = "http_bridge.rs"]
mod http_bridge;
#[path = "publish_bridge.rs"]
mod publish_bridge;
#[path = "store_bridge.rs"]
mod store_bridge;

/// A pause that ends a wheel sequence, so the next wheel starts a new one
/// over the scroller under it (schema/03 S8).
const WHEEL_PAUSE_MS: f64 = desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;

/// The text of a copy key (08 §6.2 item 1), the inverse of
/// [`key`]: `inner` is what stands between the brackets.
pub fn unkey(inner: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = inner.as_bytes();
    while let Some((&b, tail)) = rest.split_first() {
        if b == b'%' {
            let hex = tail.get(..2).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
            bytes.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(b);
            rest = tail;
        }
    }
    let decoded = String::from_utf8(bytes).ok()?;
    let quoted = decoded.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next()? } else { c });
    }
    Some(out)
}

/// The actual workspace file, independent of its short display name.
fn workspace_file(node: &SemanticsNode) -> Option<String> {
    let row = node.id.strip_suffix("/.body/name")?;
    let name = last_key(row)?;
    let folder = if row.contains("/pages-panel/page[") {
        "pages"
    } else if row.contains("/templates-panel/template[") {
        "templates"
    } else {
        return None;
    };
    Some(format!("{folder}/{name}.dsn"))
}

/// The key text of the last copy key of a semantics id, when it ends with
/// one.
fn last_key(id: &str) -> Option<String> {
    let inner = id.strip_suffix(']')?;
    let open = inner.rfind('[')?;
    unkey(&inner[open + 1..])
}

fn state<'n>(node: &'n SemanticsNode, name: &str) -> Option<&'n str> {
    node.states.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn center(node: &SemanticsNode) -> (f32, f32) {
    (node.bounds.x + node.bounds.width / 2.0, node.bounds.y + node.bounds.height / 2.0)
}

/// A document identity's thing name: the last step of its path.
fn name_of(identity: &str) -> &str {
    let path = identity.split_once('#').map_or(identity, |(_, p)| p);
    path.rsplit('/').next().unwrap_or(path)
}

/// Where a Properties row stands in the panel (schema/00 §17): the Name
/// row, then argument rows, then the slots in `data.schema` order, each
/// keyed member and pending row just before its path's key row.
fn row_order(slots: &[ui::Row], id: Option<&str>) -> f64 {
    let Some(id) = id else { return -2.0 };
    if let Some(at) = slots.iter().position(|s| s.id == id) {
        return at as f64;
    }
    match slots.iter().position(|s| s.is_key && ui::member_of(id, &s.key)) {
        Some(at) => at as f64 - 0.5,
        None => -1.0,
    }
}

fn row_group(id: &str) -> &str {
    id.split_once('.').map_or("arguments", |(parent, _)| parent)
}

/// The playground's shell side: the protocol, the clock and the semantics
/// tree as the diffs build it.
pub struct Driver {
    engine: Engine,
    t: f64,
    next_id: u64,
    nodes: BTreeMap<String, SemanticsNode>,
    focus: Option<String>,
    slots: Vec<ui::Row>,
    /// The document identity of the thing the script edits, as its acts
    /// leave it.
    edited: Option<String>,
    pub ticks: usize,
    pub inputs: usize,
    /// Runtime errors and storage requests: the editor stores nothing.
    pub faults: Vec<String>,
    requests: Vec<Request>,
    trace: Option<Trace>,
    store: Option<store_bridge::Bridge>,
    cloud: Option<cloud::Cloud>,
    publisher: Option<publish_bridge::Bridge>,
    http: Option<http_bridge::Bridge>,
}

/// A line per tick output, each naming the step it belongs to: its frame,
/// the pixels the CPU renderer draws from it, its semantics diff, its
/// requests, its input results, its schedule and its diagnostics.
struct Trace {
    renderer: Renderer,
    pixels: Vec<u8>,
    step: String,
    lines: Vec<String>,
}

/// A source thing and the exact canvas copy (or its title) to click.
/// Several examples can draw the same source at different positions.
struct CanvasTarget<'k> {
    source: String,
    node: String,
    thing: &'k Thing,
}

impl Driver {
    fn shared_editor(&self) -> bool {
        self.engine.find(EDITOR_ROOT).is_some()
    }

    /// The controls in the actual loaded editor, including captured Store fixtures.
    fn editor_path(&self, path: &str) -> String {
        if self.shared_editor() { format!("{EDITOR_ROOT}/.{path}") } else { format!("{ROOT}/{path}") }
    }

    /// Where the canvas draws the open page: its nodes belong to the design.
    fn board(&self) -> String {
        self.editor_path("stage/workspace/board[")
    }

    /// Loads and launches a package's archive, then lets the first frames
    /// settle.
    pub fn launch(archive: Vec<u8>) -> Driver {
        Driver::start(archive, false)
    }

    fn start(archive: Vec<u8>, traced: bool) -> Driver {
        Self::start_with_bridge(archive, traced, None, true, None, None)
    }

    /// Open the user's durable project through the ordinary Store reply.
    #[allow(dead_code)]
    pub fn start_with_store(archive: Vec<u8>, path: &std::path::Path) -> Result<Driver, String> {
        if cloud::bindings(&archive).is_some() {
            return Err("filesystem authoring needs the captured Store-capable editor baseline".into());
        }
        let bridge = store_bridge::Bridge::new(path)?;
        Ok(Self::start_with_bridge(archive, false, Some(bridge), true, None, None))
    }

    /// Launch an editor with an empty destination; New project and Save are UI acts.
    #[allow(dead_code)]
    pub fn start_with_empty_store(archive: Vec<u8>, path: &std::path::Path) -> Result<Driver, String> {
        if cloud::bindings(&archive).is_some() {
            return Err("filesystem authoring needs the captured Store-capable editor baseline".into());
        }
        let bridge = store_bridge::Bridge::new(path)?;
        if std::fs::read_dir(path).map_err(|error| error.to_string())?.next().is_some() {
            return Err("a new project needs an empty destination".into());
        }
        Ok(Self::start_with_bridge(archive, false, Some(bridge), false, None, None))
    }

    /// The captured editor opens a saved project and publishes through the
    /// existing loopback registry's ordinary HTTP endpoint.
    #[allow(dead_code)]
    pub fn start_with_publication(
        archive: Vec<u8>,
        project: &std::path::Path,
        token: &std::path::Path,
    ) -> Result<Driver, String> {
        if cloud::bindings(&archive).is_some() {
            return Err("bootstrap publication needs the captured Store-capable editor baseline".into());
        }
        let store = store_bridge::Bridge::new(project)?;
        let publisher = publish_bridge::Bridge::new(&archive, token)?;
        Ok(Self::start_with_bridge(archive, false, Some(store), true, Some(publisher), None))
    }

    /// Open an existing owned project through its real account list and
    /// ordinary shell HTTP; the cookie jar stays outside engine bindings.
    #[allow(dead_code)]
    pub fn start_with_http(
        archive: Vec<u8>,
        origin: &str,
        bindings: Vec<u8>,
        cookie_jar: &std::path::Path,
        project: &str,
    ) -> Result<Driver, String> {
        if project.is_empty() || !project.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
            return Err("the selected project ID must be opaque ASCII".into());
        }
        let http = http_bridge::Bridge::new(origin, bindings, cookie_jar)?;
        let mut driver = Self::start_with_bridge(archive, false, None, false, None, Some(http));
        driver.check_faults()?;
        let suffix = format!("/project{}", key(project));
        let row = driver.by_suffix(&suffix)?.ok_or("the selected owned project has no visible row")?;
        driver.press(&row)?;
        driver.check_faults()?;
        if driver.engine.state(ROOT, "cloud").and_then(|value| match value {
            Value::Record(fields) => fields.get("id").cloned(),
            _ => None,
        }) != Some(Value::text(project))
        {
            return Err("the selected project did not open in the real editor".into());
        }
        Ok(driver)
    }

    /// Import a user-chosen saved folder through the visible Open project
    /// control. Its Store reply is then consumed by the designed account action.
    #[allow(dead_code)]
    pub fn start_with_http_import(
        archive: Vec<u8>,
        origin: &str,
        bindings: Vec<u8>,
        cookie_jar: &std::path::Path,
        project: &std::path::Path,
    ) -> Result<Driver, String> {
        if !project.join("desen.package").is_dir() {
            return Err("account import needs the chosen saved project folder".into());
        }
        let store = store_bridge::Bridge::new(project)?;
        let http = http_bridge::Bridge::new(origin, bindings, cookie_jar)?;
        let mut driver = Self::start_with_bridge(archive, false, Some(store), false, None, Some(http));
        driver.check_faults()?;
        let open = driver.control("button", "Open project")?;
        driver.press(&open)?;
        driver.check_faults()?;
        if !matches!(driver.engine.state(ROOT, "cloud"), Some(Value::Record(_))) {
            return Err("the imported folder did not open as an owned account project".into());
        }
        Ok(driver)
    }

    fn start_with_bridge(
        archive: Vec<u8>,
        traced: bool,
        mut store: Option<store_bridge::Bridge>,
        open: bool,
        publisher: Option<publish_bridge::Bridge>,
        http: Option<http_bridge::Bridge>,
    ) -> Driver {
        let bindings = http.as_ref().map(|bridge| bridge.bindings.clone()).or_else(|| {
            publisher.as_ref().map(|bridge| bridge.bindings.clone()).or_else(|| cloud::bindings(&archive))
        });
        let mut cloud = if publisher.is_none() && http.is_none() {
            bindings.as_ref().map(|_| cloud::Cloud::new())
        } else {
            None
        };
        if open && let Some(host) = &mut cloud {
            host.seed(&archive, "Chosen project");
        }
        let mut driver = Driver {
            engine: Engine::new(),
            t: 1.0,
            next_id: 1,
            nodes: BTreeMap::new(),
            focus: None,
            slots: ui::slots(),
            edited: None,
            ticks: 0,
            inputs: 0,
            faults: Vec::new(),
            requests: Vec::new(),
            store: None,
            cloud,
            publisher,
            http,
            trace: traced.then(|| Trace {
                renderer: Renderer::new(),
                pixels: vec![0; (W * H * 4) as usize],
                step: "launch".into(),
                lines: Vec::new(),
            }),
        };
        let load = Load { archive: archive.clone(), hash: None, bindings };
        let reply = driver.engine.send(Message { t: driver.t, body: MessageBody::Load(load) });
        assert!(matches!(&reply, Reply::Load(r) if r.ok), "the playground loads: {reply:?}");
        let launch = Launch {
            seed: 0x5eed,
            environment: environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        };
        driver.t = 2.0;
        let reply = driver.engine.send(Message { t: driver.t, body: MessageBody::Launch(launch) });
        assert!(matches!(reply, Reply::None), "the playground launches: {reply:?}");
        driver.settle();
        if !open {
            driver.store = store;
            return driver;
        }
        if driver.cloud.is_some() {
            let selected =
                driver.control("button", "Chosen project").expect("the authenticated project list");
            driver.press(&selected).expect("open the chosen cloud project");
            driver.open("pages/playground.dsn").expect("choose the editor's authored page");
            return driver;
        }
        let open = driver.control("button", "Open project").expect("the Open project button");
        driver.press(&open).expect("press Open project");
        let request = driver
            .requests
            .iter()
            .find_map(|request| match request {
                Request::Store { id, operation: desen_frame::StoreOperation::Open, .. } => Some(*id),
                _ => None,
            })
            .expect("Open project requests a folder");
        driver.requests.clear();
        driver.t += 1.0;
        let reply = if let Some(bridge) = &mut store {
            bridge.open(request).expect("the selected project opens")
        } else {
            project::open_reply(request, &archive)
        };
        driver.engine.send(Message { t: driver.t, body: MessageBody::Data(reply) });
        driver.store = store;
        driver.settle();
        driver
    }

    /// The one read of the engine's state: the running editor's `$document`,
    /// after the run.
    pub fn document(&mut self) -> Value {
        self.engine.state(ROOT, "document").expect("the editor holds `$document`")
    }

    /// Names the step the following ticks belong to, in the trace.
    pub fn at(&mut self, step: &str) {
        if let Some(trace) = &mut self.trace {
            trace.step = step.to_string();
        }
    }

    /// One frame; whether it changed no semantics and asks for no next
    /// frame.
    fn tick(&mut self) -> bool {
        self.t += 16.0;
        let Reply::Tick(out) = self.engine.send(Message { t: self.t, body: MessageBody::Tick }) else {
            panic!("a tick answers with a tick")
        };
        self.ticks += 1;
        let output_hash = |value: &dyn std::fmt::Debug| {
            let Some(cloud) = &self.cloud else { return debug_hash(value) };
            let text = cloud.canonical_debug(&format!("{value:?}"));
            let mut hash = Sha256::new();
            hash.update(text.as_bytes());
            to_hex(&hash.finish())
        };
        if let Some(trace) = &mut self.trace {
            let pixels = match &out.frame {
                Some(frame) => {
                    trace.renderer.render(frame, &mut trace.pixels).expect("the frame renders");
                    let mut hash = Sha256::new();
                    hash.update(&trace.pixels);
                    to_hex(&hash.finish())
                }
                None => "-".into(),
            };
            trace.lines.push(format!(
                "{} {}: frame {} pixels {pixels} semantics {} requests {} inputs {} schedule {} diagnostics {}",
                self.ticks,
                trace.step,
                output_hash(&out.frame),
                output_hash(&out.semantics),
                output_hash(&out.requests),
                debug_hash(&out.inputs),
                debug_hash(&out.schedule),
                debug_hash(&out.diagnostics),
            ));
        }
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
            self.focus = diff.focus.clone();
        }
        for d in out.diagnostics.iter().filter(|d| d.severity == Severity::Error) {
            self.faults.push(format!("runtime error {}: {}", d.code, d.message));
        }
        for request in &out.requests {
            if matches!(request, Request::StorageWrite { .. } | Request::StorageDelete { .. }) {
                self.faults.push(format!("a storage request: {request:?}"));
            }
        }
        let mut replied = false;
        if let Some(cloud) = &mut self.cloud {
            for request in &out.requests {
                for body in cloud.respond_request(request) {
                    self.t += 1.0;
                    self.engine.send(Message { t: self.t, body });
                    replied = true;
                }
            }
        }
        if let Some(bridge) = &mut self.store {
            for request in &out.requests {
                if matches!(request, Request::Store { .. }) {
                    match bridge.handle(request) {
                        Ok(reply) => {
                            self.t += 1.0;
                            self.engine.send(Message { t: self.t, body: MessageBody::Data(reply) });
                            replied = true;
                        }
                        Err(why) => self.faults.push(why),
                    }
                }
            }
        }
        if let Some(publisher) = &mut self.publisher {
            for request in &out.requests {
                if let Request::Http(request) = request {
                    match publisher.handle(request) {
                        Ok(responses) => {
                            for response in responses {
                                self.t += 1.0;
                                self.engine
                                    .send(Message { t: self.t, body: MessageBody::Response(response) });
                            }
                            replied = true;
                        }
                        Err(why) => self.faults.push(why),
                    }
                }
            }
        }
        if let Some(bridge) = &mut self.http {
            for request in &out.requests {
                if let Request::Http(request) = request {
                    match bridge.handle(request) {
                        Ok(responses) => {
                            for response in responses {
                                self.t += 1.0;
                                self.engine
                                    .send(Message { t: self.t, body: MessageBody::Response(response) });
                            }
                            replied = true;
                        }
                        Err(why) => self.faults.push(why),
                    }
                }
            }
        }
        self.requests.extend(out.requests);
        !replied && out.semantics.is_none() && !out.schedule.vsync
    }

    /// Ticks until a frame changes no semantics and asks for no next frame.
    fn settle(&mut self) {
        for _ in 0..60 {
            if self.tick() {
                return;
            }
        }
        panic!("the frames never settle");
    }

    fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        let id = self.next_id;
        self.next_id += 1;
        self.inputs += 1;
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

    /// A press and release at a window point, then the frames settle.
    fn click(&mut self, x: f32, y: f32) -> Result<(), String> {
        if !(0.0..W as f32).contains(&x) || !(0.0..H as f32).contains(&y) {
            return Err(format!("({x:.0}, {y:.0}) is outside the window"));
        }
        // A person's pause: two presses never make a double click.
        self.t += 1000.0;
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.settle();
        Ok(())
    }

    fn double_click(&mut self, x: f32, y: f32) {
        self.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
        self.pointer(PointerPhase::Move, x, y);
        for _ in 0..2 {
            self.pointer(PointerPhase::Down, x, y);
            self.pointer(PointerPhase::Up, x, y);
            self.settle();
        }
    }

    fn project_viewport(&self, own_panel: bool) -> Result<Rect, String> {
        if !own_panel {
            return Ok(self.control("group", "Project")?.bounds);
        }
        // Entry belongs to the editor's scroller, outside the Project slot.
        let panel = self
            .engine
            .find(&self.editor_path("sidebar/project-panel"))
            .and_then(|panel| self.engine.bounds(panel))
            .ok_or("the editor's project panel is absent")?;
        Ok(Rect::new(panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32))
    }

    /// Presses a control at its center.
    fn press(&mut self, node: &SemanticsNode) -> Result<(), String> {
        let mut node = node.clone();
        let own_project =
            self.shared_editor() && node.id.starts_with(&self.editor_path("sidebar/project-panel/"));
        let project = if self.shared_editor() {
            format!("{EDITOR_ROOT}/project-controls/")
        } else {
            self.editor_path("sidebar/project-panel/")
        };
        if node.id.starts_with(&project) || node.id.starts_with(&self.editor_path("sidebar/project-panel/")) {
            let mut last = None;
            for i in 0..40 {
                let panel = self.project_viewport(own_project)?;
                let top = panel.y;
                let bottom = panel.y + panel.height;
                let (x, y) = center(&node);
                if node.bounds.y >= top && node.bounds.y + node.bounds.height <= bottom {
                    break;
                }
                if last == Some(y) {
                    return Err(format!("Project does not scroll to `{}`", node.name));
                }
                last = Some(y);
                if i == 0 {
                    self.t += WHEEL_PAUSE_MS;
                }
                let middle = (top + bottom) / 2.0;
                self.wheel(x.min(panel.x + panel.width / 2.0), middle, y - middle);
                node = self.nodes.get(&node.id).cloned().ok_or("the project control disappeared")?;
            }
            let panel = self.project_viewport(own_project)?;
            if node.bounds.y < panel.y || node.bounds.y + node.bounds.height > panel.y + panel.height {
                return Err(format!("Project does not show `{}` within its viewport", node.name));
            }
        }
        if node.id.starts_with(&self.editor_path("sidebar/declarations/.body/")) {
            let mut last = None;
            for i in 0..40 {
                let panel = self.control("group", "Declaration controls")?.bounds;
                let top = panel.y;
                let bottom = panel.y + panel.height;
                let (x, y) = center(&node);
                if node.bounds.y >= top && node.bounds.y + node.bounds.height <= bottom {
                    break;
                }
                if last == Some(y) {
                    return Err(format!("Declarations does not scroll to `{}`", node.name));
                }
                last = Some(y);
                if i == 0 {
                    self.t += WHEEL_PAUSE_MS;
                }
                let middle = (top + bottom) / 2.0;
                self.wheel(x.min(panel.x + panel.width / 2.0), middle, y - middle);
                node = self.nodes.get(&node.id).cloned().ok_or("the declaration control disappeared")?;
            }
        }
        if node.id.starts_with(&self.editor_path("sidebar/templates-panel/")) {
            let mut last = None;
            for i in 0..30 {
                // The named group reports the actual viewport; a
                // neighboring panel's heading can itself be scrolled.
                let panel = self.control("group", "Templates")?.bounds;
                let top = panel.y;
                let bottom = panel.y + panel.height;
                let (x, y) = center(&node);
                if node.bounds.y >= top && node.bounds.y + node.bounds.height <= bottom {
                    break;
                }
                if last == Some(y) {
                    return Err(format!(
                        "Templates does not scroll to `{}`: bounds {:?}, viewport {top}..{bottom}",
                        node.name, node.bounds
                    ));
                }
                last = Some(y);
                if i == 0 {
                    self.t += WHEEL_PAUSE_MS;
                }
                let middle = (top + bottom) / 2.0;
                self.wheel(x, middle, y - middle);
                node = self.nodes.get(&node.id).cloned().ok_or("the template control disappeared")?;
            }
        }
        let (x, y) = center(&node);
        self.click(x, y).map_err(|why| format!("`{}` cannot be pressed: {why}", node.name))
    }

    fn wheel(&mut self, x: f32, y: f32, dy: f32) {
        self.input(InputKind::Wheel(WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }

    /// Pan the unselected canvas with a fresh wheel sequence. Opening a
    /// page preserves this view, including after the reconstruction.
    pub fn pan_canvas(&mut self, delta: Point) {
        self.t += WHEEL_PAUSE_MS;
        self.input(InputKind::Wheel(WheelInput {
            position: Point { x: W as f32 / 2.0, y: H as f32 / 2.0 },
            delta,
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.settle();
    }

    fn key_press(&mut self, name: &str) {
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

    /// The editor's own nodes: everything but the design the canvas draws.
    fn editor(&self) -> impl Iterator<Item = &SemanticsNode> {
        let board = self.board();
        self.nodes.values().filter(move |n| !n.id.starts_with(&board))
    }

    /// The design's nodes the canvas draws.
    fn drawn(&self) -> impl Iterator<Item = &SemanticsNode> {
        let board = self.board();
        self.nodes.values().filter(move |n| n.id.starts_with(&board))
    }

    /// The editor's node whose semantics id ends with `suffix`.
    fn by_suffix(&self, suffix: &str) -> Result<Option<SemanticsNode>, String> {
        let found: Vec<&SemanticsNode> = self.editor().filter(|n| n.id.ends_with(suffix)).collect();
        match found.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some((*one).clone())),
            _ => Err(format!("{} nodes end with {suffix}", found.len())),
        }
    }

    /// The editor's control with a role and an accessible name.
    fn control(&self, role: &str, name: &str) -> Result<SemanticsNode, String> {
        let found: Vec<&SemanticsNode> = self.editor().filter(|n| n.role == role && n.name == name).collect();
        match found.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(format!("no {role} named `{name}`")),
            _ => Err(format!("{} {role}s are named `{name}`", found.len())),
        }
    }

    /// The workspace rows, top to bottom, each named by its short name.
    fn page_rows(&self) -> Vec<SemanticsNode> {
        let mut rows: Vec<SemanticsNode> = self
            .editor()
            .filter(|n| {
                n.role == "button"
                    && n.id.strip_suffix("/.body/name").is_some_and(|row| {
                        row.rsplit('/')
                            .next()
                            .is_some_and(|s| s.starts_with("page[") || s.starts_with("template["))
                    })
            })
            .cloned()
            .collect();
        rows.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
        rows
    }

    /// The Layers rows, top to bottom, each with its thing's document
    /// identity.
    fn layer_rows(&self) -> Vec<(String, SemanticsNode)> {
        self.all_layer_rows()
            .into_iter()
            .filter(|(id, _)| desen_core::editor::ThingRef::from_identity(id).is_some())
            .collect()
    }

    /// Every visible Layers row, including variant branches and copies.
    fn all_layer_rows(&self) -> Vec<(String, SemanticsNode)> {
        let mut rows: Vec<(String, SemanticsNode)> = self
            .editor()
            .filter(|n| n.id.rsplit('/').next().is_some_and(|s| s.starts_with("layer[")))
            .filter_map(|n| Some((last_key(&n.id)?, n.clone())))
            .collect();
        rows.sort_by(|a, b| a.1.bounds.y.total_cmp(&b.1.bounds.y));
        rows
    }

    /// The Layers row of a thing.
    fn layer_row(&self, identity: &str) -> Result<SemanticsNode, String> {
        self.by_suffix(&format!("/layer{}", key(identity)))?
            .ok_or_else(|| format!("Layers has no row `{identity}`"))
    }

    /// The panel's own settled viewport; its heading scrolls with the rows.
    fn layers_viewport(&self) -> Result<Rect, String> {
        let panel = self
            .engine
            .find(&self.editor_path("sidebar/layers-panel"))
            .and_then(|panel| self.engine.bounds(panel))
            .ok_or("the editor's Layers panel is absent")?;
        Ok(Rect::new(panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32))
    }

    /// The Layers row of a thing, with the panel wheeled until the row is in
    /// the window.
    fn reveal_layer(&mut self, identity: &str) -> Result<SemanticsNode, String> {
        let mut last = None;
        for i in 0..80 {
            let row = self.layer_row(identity)?;
            let panel = self.layers_viewport()?;
            let top = panel.y;
            let bottom = panel.y + panel.height;
            let (_, y) = center(&row);
            let middle = (top + bottom) / 2.0;
            if row.bounds.y > top && row.bounds.y + row.bounds.height <= bottom {
                return Ok(row);
            }
            if last == Some(y) {
                return Err(format!(
                    "Layers does not scroll to the row `{identity}`: row {:?}, viewport {panel:?}",
                    row.bounds
                ));
            }
            last = Some(y);
            if i == 0 {
                self.t += WHEEL_PAUSE_MS;
            }
            self.wheel(panel.x + panel.width / 2.0, middle, y - middle);
        }
        Err(format!("Layers does not scroll to the row `{identity}`"))
    }

    /// The field of a Properties row: the Name row's for `None`.
    fn field_suffix(&self, row: Option<&str>) -> String {
        let panel = self.editor_path("properties-panel");
        match row {
            Some(id) => {
                format!("{panel}/.group{}/.row{}/.field/text", key(row_group(id)), key(id))
            }
            None => format!("{panel}/.name/.field/text"),
        }
    }

    fn error_suffix(&self, row: Option<&str>) -> String {
        let panel = self.editor_path("properties-panel");
        match row {
            Some(id) => format!("{panel}/.group{}/.row{}/.error", key(row_group(id)), key(id)),
            None => format!("{panel}/.name/.error"),
        }
    }

    /// The Properties fields in the window, each with its row's id.
    fn fields_in_view(&self) -> Vec<(Option<String>, SemanticsNode)> {
        let panel = self.editor_path("properties-panel/");
        self.editor()
            .filter(|n| n.role == "textbox" && n.id.starts_with(&panel) && n.id.ends_with("/.field/text"))
            .filter(|n| n.bounds.y >= 0.0 && n.bounds.y + n.bounds.height <= H as f32)
            .map(|n| {
                let row = n.id.strip_suffix("/.field/text").unwrap_or(&n.id);
                let id =
                    row.rsplit('/').next().filter(|s| s.starts_with(".row[")).and_then(|_| last_key(row));
                (id, n.clone())
            })
            .collect()
    }

    /// The field of a Properties row, with the panel wheeled toward it in
    /// the panel's order until it is in the window.
    fn reveal_field(&mut self, row: Option<&str>) -> Result<SemanticsNode, String> {
        if let Some(row) = row {
            self.open_group(row_group(row))?;
        }
        let suffix = self.field_suffix(row);
        let target = row_order(&self.slots, row);
        let label = row.unwrap_or("Name");
        // Down first when the rows in view do not say which way: rows of
        // the same group (arguments, a path's members) share an order.
        let mut down = true;
        let mut turned = false;
        let mut last: Option<Vec<(Option<String>, i32)>> = None;
        for i in 0..200 {
            let shown = self.fields_in_view();
            let Some((_, any)) = shown.first().cloned() else {
                return Err(format!("the Properties panel shows no row, so `{label}` cannot be reached"));
            };
            let x = center(&any).0;
            let dy = match self.by_suffix(&suffix)? {
                Some(field) if field.bounds.y >= 0.0 && field.bounds.y + field.bounds.height <= H as f32 => {
                    return Ok(field);
                }
                Some(field) => center(&field).1 - H as f32 / 2.0,
                None => {
                    let orders: Vec<f64> =
                        shown.iter().map(|(id, _)| row_order(&self.slots, id.as_deref())).collect();
                    if orders.iter().all(|o| *o < target) {
                        down = true;
                    } else if orders.iter().all(|o| *o > target) {
                        down = false;
                    } else if !orders.contains(&target) {
                        return Err(format!("Properties has no row `{label}`"));
                    }
                    if down { H as f32 * 0.6 } else { -(H as f32) * 0.6 }
                }
            };
            // The rows in view and where they stand: unchanged after a wheel,
            // the panel is at its end that way.
            let now: Vec<(Option<String>, i32)> =
                shown.iter().map(|(id, n)| (id.clone(), n.bounds.y.round() as i32)).collect();
            if last.as_ref() == Some(&now) {
                if turned {
                    return Err(format!("Properties does not scroll to the row `{label}`"));
                }
                turned = true;
                down = !down;
            }
            last = Some(now);
            if i == 0 {
                self.t += WHEEL_PAUSE_MS;
            }
            self.wheel(x, H as f32 / 2.0, dy);
        }
        Err(format!("Properties does not scroll to the row `{label}`"))
    }

    /// Opens a closed accordion by its visible header. An open accordion
    /// already exposes its fields even when the header has scrolled away.
    fn open_group(&mut self, group: &str) -> Result<(), String> {
        let panel = self.editor_path("properties-panel/.group");
        let suffix = format!("{panel}{}/.header", key(group));
        let target = self.slots.iter().position(|s| row_group(&s.id) == group).map_or(-1.0, |i| i as f64);
        let mut last = None;
        for i in 0..200 {
            let headers: Vec<_> = self
                .editor()
                .filter(|n| n.id.starts_with(&panel) && n.id.ends_with("/.header"))
                .filter(|n| n.bounds.y >= 0.0 && n.bounds.y + n.bounds.height <= H as f32)
                .cloned()
                .collect();
            let fields = self.fields_in_view();
            let dy = match self.by_suffix(&suffix)? {
                Some(header) if state(&header, "expanded") == Some("true") => return Ok(()),
                Some(header)
                    if header.bounds.y >= 0.0 && header.bounds.y + header.bounds.height <= H as f32 =>
                {
                    return self.press(&header);
                }
                Some(header) => center(&header).1 - H as f32 / 2.0,
                None => {
                    let above = headers
                        .iter()
                        .map(|h| {
                            self.slots
                                .iter()
                                .position(|s| row_group(&s.id) == h.name)
                                .map_or(-1.0, |i| i as f64)
                        })
                        .chain(fields.iter().map(|(id, _)| row_order(&self.slots, id.as_deref())))
                        .all(|order| order < target);
                    if above { H as f32 * 0.6 } else { -(H as f32) * 0.6 }
                }
            };
            // An expanded group can fill several windows with fields and
            // no header. Those visible fields still show wheel progress.
            let positions: Vec<_> = headers
                .iter()
                .chain(fields.iter().map(|(_, field)| field))
                .map(|n| (n.id.clone(), n.bounds.y.round() as i32))
                .collect();
            if last.as_ref() == Some(&positions) {
                return Err(format!("Properties does not scroll to accordion `{group}`"));
            }
            last = Some(positions);
            if i == 0 {
                self.t += WHEEL_PAUSE_MS;
            }
            self.wheel(W as f32 - 100.0, H as f32 / 2.0, dy);
        }
        Err(format!("Properties does not show accordion `{group}`"))
    }

    /// Writes `text` into a field as a person does: presses it, selects all
    /// its text, types, and presses Enter.
    fn write(&mut self, field: &SemanticsNode, text: &str) -> Result<(), String> {
        self.press(field)?;
        if self.focus.as_deref() != Some(field.id.as_str()) {
            return Err(format!("pressing the field `{}` does not focus it", field.name));
        }
        self.input(InputKind::SelectAll { token: None });
        self.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
        self.key_press("Enter");
        self.settle();
        Ok(())
    }

    /// The text a field shows.
    fn value(&self, suffix: &str) -> Option<String> {
        self.by_suffix(suffix).ok().flatten().map(|n| n.value.clone().unwrap_or_default())
    }

    /// The error texts the editor shows: under a Properties row or under
    /// Package.
    fn errors(&self) -> Vec<(String, String)> {
        self.editor()
            .filter(|n| n.id.ends_with("/.error") || n.id.ends_with("/error"))
            .map(|n| (n.id.clone(), n.name.clone()))
            .collect()
    }

    /// Whether the Properties panel shows a thing.
    fn edits_something(&self) -> bool {
        self.by_suffix(&self.field_suffix(None)).ok().flatten().is_some()
    }

    /// The Layers rows highlighted.
    fn highlighted(&self) -> Vec<String> {
        let mut selected: Vec<String> = self
            .editor()
            .filter(|n| {
                n.id.rsplit('/').next().is_some_and(|s| s.starts_with("layer["))
                    && state(n, "selected") == Some("true")
            })
            .filter_map(|n| Some(last_key(&n.id)?.split("@example:").next()?.to_string()))
            .collect();
        selected.sort();
        selected.dedup();
        selected
    }

    /// What a person sees of a selected thing: its Layers row alone
    /// highlighted and its name in the Name row.
    fn check_selected(&self, identity: &str) -> Result<(), String> {
        let highlighted = self.highlighted();
        if highlighted != [identity] {
            return Err(format!("Layers highlights {highlighted:?}, not `{identity}`"));
        }
        let name = self.value(&self.field_suffix(None));
        if name.as_deref() != Some(name_of(identity)) {
            return Err(format!("the Name row shows {name:?}, not `{}`", name_of(identity)));
        }
        Ok(())
    }

    fn check_canvas_selected(&self, review: &layers::Review, node: &layers::Node) -> Result<(), String> {
        let row = review.row(node).ok_or_else(|| format!("no Layers oracle row for `{}`", node.id))?;
        let wanted = row.id.split("@example:").next().unwrap();
        let selected = self.highlighted();
        if selected != [wanted] {
            return Err(format!("Layers highlights {selected:?}, expected physical node `{wanted}`"));
        }
        let name = self.value(&self.field_suffix(None));
        if name.as_deref() != Some(&node.name) {
            return Err(format!("the Name row shows {name:?}, expected `{}`", node.name));
        }
        Ok(())
    }

    /// The open page's file, as its Pages row shows it.
    fn current_page(&self) -> Option<String> {
        self.page_rows()
            .into_iter()
            .find(|n| state(n, "current") == Some("true"))
            .and_then(|n| workspace_file(&n))
    }

    /// Nothing selected, and `file` is the open page.
    fn check_opened(&self, file: &str) -> Result<(), String> {
        let current = self.current_page();
        if current.as_deref() != Some(file) {
            return Err(format!("Pages shows {current:?} open, not `{file}`"));
        }
        if self.edits_something() || !self.highlighted().is_empty() {
            return Err("something is still selected".into());
        }
        Ok(())
    }

    /// Does one act of the script and checks what it shows.
    pub fn perform(&mut self, step: &Step) -> Result<(), String> {
        if !matches!(
            &step.act,
            Act::CreateDeclaration { .. }
                | Act::SetDeclaration { .. }
                | Act::RemoveDeclaration { .. }
                | Act::DeleteDeclaration { .. }
                | Act::ApplyDeclarations
        ) && let Ok(button) = self.control("button", "Declarations")
            && state(&button, "expanded") == Some("true")
        {
            self.press(&button)?;
        }
        let result = match &step.act {
            Act::NewProject { identity } => self.new_project(identity),
            Act::CreateDeclaration { kind, name, result } => {
                self.create_declaration(kind, name, result.as_deref())
            }
            Act::SetDeclaration { target, text } => self.set_declaration(target, text),
            Act::RemoveDeclaration { target } => self.remove_declaration(target),
            Act::DeleteDeclaration { target } => self.delete_declaration(target),
            Act::ApplyDeclarations => self.apply_declarations(),
            Act::Create { kind } => self.create(kind),
            Act::PageName { text } => self.page_name(text),
            Act::AddRoot => self.add_root(),
            Act::Entry { text } => self.entry(text),
            Act::Place { x, y } => self.place(x, y),
            Act::Open { file } => self.open(file),
            Act::DeleteWorkspace { file } => self.delete_workspace(file),
            Act::DeleteThing { thing } => self.delete_thing(thing),
            Act::Select { thing } => self.select(thing),
            Act::Add { inside } => self.add(inside),
            Act::Name { text } => self.name(text),
            Act::Set { key, text } => self.set(key, text, step.mistake),
            Act::Key { path, form, part } => self.key(path, form, part),
        };
        result?;
        // A mistake shows its one error under its row; any other act none.
        let errors = self.errors();
        let expected = match (&step.act, step.mistake) {
            (Act::Set { key, .. }, Some(_)) => vec![self.error_suffix(Some(key))],
            _ => Vec::new(),
        };
        let matches = errors.len() == expected.len()
            && errors.iter().zip(&expected).all(|((id, _), suffix)| id.ends_with(suffix.as_str()));
        if !matches {
            return Err(format!("the errors shown are {errors:?}"));
        }
        self.check_faults()
    }

    /// No runtime error and no storage request so far.
    pub fn check_faults(&self) -> Result<(), String> {
        if self.faults.is_empty() { Ok(()) } else { Err(self.faults.join("\n")) }
    }

    /// A real press on the App's Save control, followed by its Store reply.
    #[allow(dead_code)]
    pub fn save_project(&mut self) -> Result<(), String> {
        let button =
            self.control("button", "Save now").or_else(|_| self.control("button", "Save project"))?;
        self.press(&button)?;
        self.check_faults()?;
        if let Some(cloud) = &self.cloud {
            if cloud.requests.iter().any(|request| request.method == desen_frame::HttpMethod::Put) {
                return Ok(());
            }
            return Err("Save produced no authenticated project write".into());
        }
        if let Some(http) = &self.http {
            if http.writes == 0 {
                return Err("Save produced no authenticated project write".into());
            }
            if self.engine.state(ROOT, "savedDocument") != self.engine.state(ROOT, "document") {
                return Err("the editor did not confirm its latest document was saved".into());
            }
            return Ok(());
        }
        let bridge = self.store.as_ref().ok_or("no durable project was selected")?;
        if bridge.writes == 0 {
            return Err("Save produced no durable Store write".into());
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn saved_snapshot(&self) -> Option<desen_core::base::json::Json> {
        self.http.as_ref().and_then(|http| http.snapshot.clone())
    }

    /// Publish the selected saved head using visible controls, then save the
    /// version and dependency changes returned by the publication receipt.
    #[allow(dead_code)]
    pub fn publish_saved_project(&mut self) -> Result<desen_core::base::json::Json, String> {
        let button = self.control("button", "Publish")?;
        self.press(&button)?;
        let selected = self.control("button", "Publish selected revision")?;
        self.press(&selected)?;
        self.check_faults()?;
        let receipt = self
            .http
            .as_ref()
            .and_then(|http| http.publication.clone())
            .or_else(|| self.publisher.as_ref().and_then(|publisher| publisher.receipt.clone()))
            .ok_or_else(|| {
                let messages = self
                    .editor()
                    .map(|node| node.name.clone())
                    .filter(|name| !name.is_empty())
                    .collect::<Vec<_>>();
                format!("Publish produced no successful receipt; visible text: {messages:?}")
            })?;
        let text = |key| match receipt.get(key) {
            Some(desen_core::base::json::Json::String(value)) => Ok(value.as_str()),
            _ => Err(format!("publication receipt has no {key}")),
        };
        let result = format!("Published {}@{}", text("identity")?, text("version")?);
        if !self.editor().any(|node| node.name == result) {
            return Err(format!("the App did not display `{result}`"));
        }
        let close = self.control("button", "Close")?;
        self.press(&close)?;
        self.save_project()?;
        Ok(receipt)
    }

    /// Opens Publish and leaves exactly `wanted` of its targets chosen with
    /// the visible toggles; returns the targets the App then holds.
    #[allow(dead_code)]
    pub fn choose_publish_targets(&mut self, wanted: &[&str]) -> Result<Value, String> {
        let button = self.control("button", "Publish")?;
        self.press(&button)?;
        self.check_faults()?;
        for (field, label) in [
            ("web", "Web"),
            ("macos_app", "macOS app"),
            ("macos_package", "macOS package for an installed runner"),
            ("ios", "iOS app"),
        ] {
            if self.publish_target(field)? != wanted.contains(&field) {
                let toggle = self.control("button", label)?;
                self.press(&toggle)?;
                self.check_faults()?;
            }
            if self.publish_target(field)? != wanted.contains(&field) {
                return Err(format!("the {label} target did not change"));
            }
        }
        self.engine.state(ROOT, "publishTargets").ok_or_else(|| "the App holds no publish targets".into())
    }

    /// Opens Publish and reads the targets it shows, changing nothing.
    #[allow(dead_code)]
    pub fn read_publish_targets(&mut self) -> Result<Value, String> {
        let button = self.control("button", "Publish")?;
        self.press(&button)?;
        self.check_faults()?;
        for field in ["web", "macos_app", "macos_package", "ios"] {
            self.publish_target(field)?;
        }
        self.engine.state(ROOT, "publishTargets").ok_or_else(|| "the App holds no publish targets".into())
    }

    /// Whether the open Publish holds `field` as a chosen target.
    fn publish_target(&mut self, field: &str) -> Result<bool, String> {
        match self.engine.state(ROOT, "publishTargets") {
            Some(Value::Record(fields)) => match fields.get(field) {
                Some(Value::Boolean(on)) => Ok(*on),
                _ => Err(format!("the publish targets have no {field}")),
            },
            _ => Err("the App read no publish targets".into()),
        }
    }

    fn new_project(&mut self, identity: &str) -> Result<(), String> {
        let new = self.control("button", "New project")?;
        self.press(&new)?;
        let package = self.control("textbox", "Package (owner/name)")?;
        self.press(&package)?;
        if self.focus.as_deref() != Some(package.id.as_str()) {
            return Err("the creation dialog's Package input is not focused".into());
        }
        self.input(InputKind::SelectAll { token: None });
        self.input(InputKind::Text(TextEvent::Insert { text: identity.into() }));
        self.settle();
        let shown = self.control("textbox", "Package (owner/name)")?.value.unwrap_or_default();
        if shown != identity {
            return Err(format!("Package shows `{shown}`"));
        }
        let create = self.control("button", "Create project")?;
        self.press(&create)?;
        self.edited = None;
        let pages: Vec<String> = self.page_rows().into_iter().map(|n| n.name).collect();
        let layers: Vec<String> = self.layer_rows().into_iter().map(|(_, n)| n.name).collect();
        if pages != ["page-1"] || !layers.is_empty() {
            return Err(format!("the new project shows the pages {pages:?} and the layers {layers:?}"));
        }
        self.check_opened("pages/page-1.dsn")
    }

    fn open_declarations(&mut self) -> Result<(), String> {
        let button = self.control("button", "Declarations")?;
        if state(&button, "expanded") != Some("true") {
            self.press(&button)?;
        }
        Ok(())
    }

    fn create_declaration(&mut self, kind: &str, name: &str, result: Option<&str>) -> Result<(), String> {
        self.open_declarations()?;
        let label = match kind {
            "contract-type" => "Contract type",
            "type" => "Type",
            "data-member" => "Data",
            "action-member" => "Action",
            _ => return Err(format!("unknown declaration kind `{kind}`")),
        };
        let choice = self.control("button", label)?;
        self.press(&choice)?;
        let field = self.control("textbox", "Declaration name")?;
        self.write(&field, name)?;
        if let Some(result) = result {
            let field = self.control("textbox", "Declaration type")?;
            self.write(&field, result)?;
        }
        let add = self.control("button", "Add declaration")?;
        self.press(&add)?;
        let target = match kind {
            "contract-type" => format!("contract.dsn#type:{name}"),
            "type" => format!("types.dsn#type:{name}"),
            "data-member" => format!("contract.dsn#data:{name}"),
            _ => format!("contract.dsn#action:{name}"),
        };
        self.control("button", &target)?;
        Ok(())
    }

    fn set_declaration(&mut self, target: &str, text: &str) -> Result<(), String> {
        self.open_declarations()?;
        let (subject, member) = target.rsplit_once('/').ok_or("declaration value has no member")?;
        let declaration = self.control("button", subject)?;
        self.press(&declaration)?;
        let field = self.control("textbox", "Declaration member")?;
        self.write(&field, member)?;
        let field = self.control("textbox", "Declaration value")?;
        self.write(&field, text)?;
        let apply = self.control("button", "Apply declaration value")?;
        self.press(&apply)?;
        self.control("button", target)?;
        Ok(())
    }

    fn apply_declarations(&mut self) -> Result<(), String> {
        self.open_declarations()?;
        let apply = self.control("button", "Apply declarations")?;
        self.press(&apply)?;
        let discarded = self.control("button", "Discard declarations")?;
        if state(&discarded, "disabled") == Some("true") {
            return Ok(());
        }
        Err("the declaration draft was not committed".into())
    }

    fn remove_declaration(&mut self, target: &str) -> Result<(), String> {
        self.open_declarations()?;
        let (subject, member) = target.rsplit_once('/').ok_or("declaration value has no member")?;
        let declaration = self.control("button", subject)?;
        self.press(&declaration)?;
        let field = self.control("textbox", "Declaration member")?;
        self.write(&field, member)?;
        let remove = self.control("button", "Remove declaration value")?;
        self.press(&remove)?;
        Ok(())
    }

    fn delete_declaration(&mut self, target: &str) -> Result<(), String> {
        self.open_declarations()?;
        let declaration = self.control("button", target)?;
        self.press(&declaration)?;
        let delete = self.control("button", "Delete declaration")?;
        self.press(&delete)?;
        if self.control("button", target).is_ok() {
            return Err(format!("the declaration `{target}` is still visible"));
        }
        Ok(())
    }

    fn create(&mut self, kind: &str) -> Result<(), String> {
        if kind != "page" && kind != "template" {
            return Err(format!("unknown page kind `{kind}`"));
        }
        let before: Vec<String> = self.page_rows().iter().map(|n| workspace_file(n).unwrap()).collect();
        let label = if kind == "template" { "+ Template" } else { "+ Page" };
        let button = self.control("button", label)?;
        self.press(&button)?;
        self.edited = None;
        let added: Vec<String> = self
            .page_rows()
            .iter()
            .map(|n| workspace_file(n).unwrap())
            .filter(|n| !before.contains(n))
            .collect();
        let [file] = added.as_slice() else { return Err(format!("{label} adds the workspaces {added:?}")) };
        if kind == "page" && !self.layer_rows().is_empty() {
            return Err(format!("the new page `{file}` is not empty"));
        }
        if kind == "template" {
            let name = file
                .strip_prefix("templates/")
                .and_then(|f| f.strip_suffix(".dsn"))
                .ok_or("new template file")?;
            let layers: Vec<String> = self.layer_rows().into_iter().map(|(id, _)| id).collect();
            if layers != [format!("{file}#{name}")] {
                return Err(format!("the new template `{file}` has the layers {layers:?}"));
            }
        }
        self.check_opened(file)
    }

    fn page_name(&mut self, name: &str) -> Result<(), String> {
        let row = self
            .page_rows()
            .into_iter()
            .find(|n| state(n, "current") == Some("true"))
            .ok_or("there is no current page row")?;
        let field_id = format!("{}/label", row.id);
        let field = self.nodes.get(&field_id).cloned().ok_or("the page name is absent")?;
        self.press(&field)?;
        self.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
        let field = self.nodes.get(&field_id).cloned().ok_or("the page name disappeared")?;
        let (x, y) = center(&field);
        for _ in 0..2 {
            self.pointer(PointerPhase::Down, x, y);
            self.pointer(PointerPhase::Up, x, y);
            self.settle();
        }
        let field = self.nodes.get(&field_id).cloned().ok_or("the page name disappeared")?;
        if field.role != "textbox" || self.focus.as_deref() != Some(field_id.as_str()) {
            return Err("double-clicking the page name does not start editing".into());
        }
        self.write(&field, name)?;
        let file = format!("pages/{name}.dsn");
        if self.current_page().as_deref() != Some(file.as_str()) {
            return Err(format!("page rename did not open `{file}`"));
        }
        self.edited = None;
        self.check_opened(&file)
    }

    fn add_root(&mut self) -> Result<(), String> {
        let before: Vec<String> = self.layer_rows().into_iter().map(|(i, _)| i).collect();
        let button = self.control("button", "+ Thing")?;
        self.press(&button)?;
        let added: Vec<String> =
            self.layer_rows().into_iter().map(|(i, _)| i).filter(|i| !before.contains(i)).collect();
        let [new] = added.as_slice() else { return Err(format!("+ Thing adds {added:?}")) };
        let path = new.split_once('#').map(|(_, path)| path).ok_or("new thing has no source identity")?;
        if path.contains('/') || !path.starts_with("thing-") {
            return Err(format!("+ Thing did not add an independent plain thing: `{new}`"));
        }
        self.edited = Some(new.clone());
        self.check_selected(new)
    }

    fn entry(&mut self, name: &str) -> Result<(), String> {
        let field = self.control("textbox", "Entry")?;
        self.write(&field, name)?;
        let shown = self.control("textbox", "Entry")?.value.unwrap_or_default();
        if shown != name {
            return Err(format!("Entry shows `{shown}` instead of `{name}`"));
        }
        Ok(())
    }

    fn place(&mut self, x: &str, y: &str) -> Result<(), String> {
        for (label, value) in [("Canvas X", x), ("Canvas Y", y)] {
            let field = self.control("textbox", label)?;
            self.write(&field, value)?;
            let shown = self.control("textbox", label)?.value.unwrap_or_default();
            if shown != value {
                return Err(format!("{label} shows `{shown}` instead of `{value}`"));
            }
        }
        let selected = self.edited.as_ref().ok_or("nothing is selected after placement")?;
        self.check_selected(selected)
    }

    fn open(&mut self, file: &str) -> Result<(), String> {
        let row = self
            .page_rows()
            .into_iter()
            .find(|n| workspace_file(n).as_deref() == Some(file))
            .ok_or_else(|| format!("Pages has no row `{file}`"))?;
        self.press(&row)?;
        self.edited = None;
        self.check_opened(file)
    }

    fn delete_workspace(&mut self, file: &str) -> Result<(), String> {
        self.open(file)?;
        let row = self
            .page_rows()
            .into_iter()
            .find(|row| workspace_file(row).as_deref() == Some(file))
            .ok_or_else(|| format!("Pages has no row `{file}`"))?;
        let remove = format!(
            "{}/.body/remove",
            row.id.strip_suffix("/.body/name").ok_or("workspace row has no name control")?
        );
        let button = self.nodes.get(&remove).cloned().ok_or("workspace has no Delete control")?;
        self.press(&button)?;
        let button = self.nodes.get(&remove).cloned().ok_or("workspace has no Delete confirmation")?;
        if !button.name.starts_with("Confirm deleting ") {
            return Err(format!("Delete did not ask for confirmation: {}", button.name));
        }
        self.press(&button)?;
        if self.page_rows().iter().any(|row| workspace_file(row).as_deref() == Some(file)) {
            return Err(format!("Delete left `{file}` in the workspace list"));
        }
        self.edited = None;
        self.check_faults()
    }

    fn delete_thing(&mut self, thing: &str) -> Result<(), String> {
        let (file, _) = thing.split_once('#').ok_or("the thing has no workspace file")?;
        self.open(file)?;
        self.select(thing)?;
        let button = self.control("button", "Delete")?;
        self.press(&button)?;
        if self.layer_rows().iter().any(|(id, _)| id == thing || id.starts_with(&format!("{thing}/"))) {
            return Err(format!("Delete left `{thing}` in Layers"));
        }
        self.edited = None;
        self.check_faults()
    }

    fn select(&mut self, thing: &str) -> Result<(), String> {
        let row = self.reveal_layer(thing)?;
        // The row's padding is clear of its disclosure and editable name.
        self.click(row.bounds.x + 2.0, row.bounds.y + row.bounds.height / 2.0)?;
        self.edited = Some(thing.to_string());
        self.check_selected(thing)
    }

    fn add(&mut self, inside: &str) -> Result<(), String> {
        self.select(inside)?;
        let before: Vec<String> = self.layer_rows().into_iter().map(|(i, _)| i).collect();
        let tool = self.control("button", "Add")?;
        self.press(&tool)?;
        // Add mode replaces the toolbar with its prompt. The layer row
        // still inserts a child, then returns to the Select toolbar.
        self.control("textbox", "AI design request")?;
        // The name selects or edits the Thing. Add uses the row's left
        // padding, clear of both its name and its expand control.
        let row = self.reveal_layer(inside)?;
        self.click(row.bounds.x + 2.0, row.bounds.y + row.bounds.height / 2.0)?;
        let added: Vec<String> =
            self.layer_rows().into_iter().map(|(i, _)| i).filter(|i| !before.contains(i)).collect();
        let [new] = added.as_slice() else { return Err(format!("Add inside `{inside}` adds {added:?}")) };
        let fresh = name_of(new)
            .strip_prefix("thing-")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if !fresh || *new != format!("{inside}/{}", name_of(new)) {
            return Err(format!("Add inside `{inside}` adds `{new}`, not a new `thing-<n>` inside it"));
        }
        if state(&self.control("button", "Select")?, "pressed") != Some("true") {
            return Err("Select does not come back after Add".into());
        }
        self.edited = Some(new.clone());
        self.check_selected(new)
    }

    fn name(&mut self, text: &str) -> Result<(), String> {
        let edited = self.edited.clone().ok_or("nothing is selected to name")?;
        let field = self.reveal_field(None)?;
        self.write(&field, text)?;
        let (file, path) = edited.split_once('#').ok_or("an identity has a file")?;
        let renamed = match path.rsplit_once('/') {
            Some((parent, _)) => format!("{file}#{parent}/{text}"),
            None if file.starts_with("templates/") => format!("templates/{text}.dsn#{text}"),
            None => format!("{file}#{text}"),
        };
        self.edited = Some(renamed.clone());
        if !path.contains('/') {
            let file = renamed.split_once('#').map_or("", |(f, _)| f);
            if self.current_page().as_deref() != Some(file) {
                return Err(format!("the renamed page `{file}` is not open"));
            }
        }
        self.check_selected(&renamed)
    }

    fn set(&mut self, key: &str, text: &str, mistake: Option<Mistake>) -> Result<(), String> {
        let edited = self.edited.clone().ok_or("nothing is selected to write")?;
        let layers: Vec<String> = self.layer_rows().into_iter().map(|(i, _)| i).collect();
        let field = self.reveal_field(Some(key))?;
        self.write(&field, text)?;
        let shown = self.value(&self.field_suffix(Some(key)));
        if shown.as_deref() != Some(text) && !(text.is_empty() && shown.is_none()) {
            return Err(format!("the row `{key}` shows {shown:?}"));
        }
        let error = self.by_suffix(&self.error_suffix(Some(key)))?.map(|n| n.name);
        match (mistake, error) {
            (None, None) => {}
            (None, Some(error)) => return Err(format!("the row `{key}` shows the error `{error}`")),
            (Some(_), None) => return Err(format!("the mistake `{text}` shows no error under `{key}`")),
            (Some(Mistake::Unknown), Some(error)) if !error.contains(text) => {
                return Err(format!("the refusal `{error}` does not name `{text}`"));
            }
            // The row's own check: `check-value`'s first error on the text.
            (Some(Mistake::Parse | Mistake::Type), Some(error)) => {
                let checked = check_value(key, text);
                let first = checked.diagnostics.iter().find(|d| d.is_error()).map(|d| d.message.as_str());
                if first != Some(error.as_str()) {
                    return Err(format!("the row `{key}` shows `{error}`, `check-value` says {first:?}"));
                }
            }
            (Some(Mistake::Unknown), Some(_)) => {}
        }
        if mistake.is_some() {
            let now: Vec<String> = self.layer_rows().into_iter().map(|(i, _)| i).collect();
            if now != layers {
                return Err(format!("the mistake `{text}` changes Layers to {now:?}"));
            }
        }
        self.check_selected(&edited)
    }

    fn key(&mut self, path: &str, form: &str, part: &str) -> Result<(), String> {
        let edited = self.edited.clone().ok_or("nothing is selected to write")?;
        let row = format!("{path}{form}");
        let field = self.reveal_field(Some(&row))?;
        self.write(&field, part)?;
        let cleared = self.value(&self.field_suffix(Some(&row)));
        if cleared.as_deref() != Some("") {
            return Err(format!("the key row `{row}` keeps {cleared:?}"));
        }
        let pending = parse_key(&format!("{path}{part}")).map_err(|_| format!("`{path}{part}` is no key"))?;
        let shown = self.value(&self.field_suffix(Some(&pending)));
        if shown.as_deref() != Some("") {
            return Err(format!("no empty pending row `{pending}`: {shown:?}"));
        }
        self.check_selected(&edited)
    }

    /// Opens every page of K and checks all source and runtime Layers rows,
    /// opening variant branches first, then clicks a
    /// few of the nodes the canvas draws of it: the root and texts first.
    /// Each click must select the node's thing, highlight its Layers row,
    /// and show the thing's name and K's text of its every argument and
    /// line. Returns the things clicked on each page.
    pub fn check_pages(&mut self, answer_key: &AnswerKey) -> Result<Vec<(String, Vec<String>)>, String> {
        ui::pages(answer_key.package())
            .into_iter()
            .map(|(_, file)| self.check_workspace(answer_key, &file).map(|done| (file, done)))
            .collect()
    }

    /// Run the same complete review on one explicitly chosen workspace.
    /// The acceptance gate still calls `check_pages` for every workspace.
    pub fn check_workspace(&mut self, answer_key: &AnswerKey, file: &str) -> Result<Vec<String>, String> {
        let k = answer_key.package();
        self.open(file).map_err(|why| format!("opening `{file}`: {why}"))?;
        let things = ui::page_things(k, file);
        let review = layers::review(answer_key, file)?;
        let expected = &review.rows;
        for row in expected {
            let shown = self.reveal_layer(&row.id)?;
            if row.branch {
                self.press(&shown)?;
            }
        }
        let shown: Vec<_> = self.all_layer_rows().into_iter().map(|(id, node)| (id, node.name)).collect();
        let wanted: Vec<_> = expected.iter().map(|row| (row.id.clone(), row.name.clone())).collect();
        if shown != wanted {
            return Err(format!(
                "`{file}`: Layers shows {shown:?}, K's source and runtime trees have {wanted:?}"
            ));
        }
        // Every thing, selected from Layers, shows what the document
        // holds: selecting rebuilds its rows from the document.
        for (identity, _, thing) in &things {
            self.select(identity).map_err(|why| format!("selecting `{identity}`: {why}"))?;
            self.check_properties(identity, thing)?;
        }
        // Runtime rows select their exact copy, while Properties edits
        // the source definition. Variant branches select their root.
        for row in expected.iter().filter(|row| row.runtime || row.branch) {
            let shown = self.reveal_layer(&row.id)?;
            self.press(&shown)?;
            if row.runtime {
                let selected: Vec<_> = self
                    .all_layer_rows()
                    .into_iter()
                    .filter(|(_, node)| state(node, "selected") == Some("true"))
                    .map(|(id, _)| id)
                    .collect();
                if selected != [row.id.clone()] {
                    return Err(format!("selecting `{}` highlights {selected:?}", row.id));
                }
                let name = self.value(&self.field_suffix(None));
                if name.as_deref() != Some(name_of(&row.source)) {
                    return Err(format!("selecting `{}` shows the Name {name:?}", row.id));
                }
            } else {
                self.check_selected(&row.source)?;
                let selected: Vec<_> = self
                    .all_layer_rows()
                    .into_iter()
                    .filter(|(_, node)| state(node, "selected") == Some("true"))
                    .map(|(id, _)| id)
                    .collect();
                if selected != [row.source.clone(), row.id.clone()] {
                    return Err(format!("variant {:?} highlights {selected:?}", row.index));
                }
            }
            let source_file = row.source.split_once('#').unwrap().0;
            let source_things = ui::page_things(k, source_file);
            let (_, _, source) = source_things
                .iter()
                .find(|(id, _, _)| *id == row.source)
                .ok_or_else(|| format!("runtime row `{}` has no source `{}` in K", row.id, row.source))?;
            self.check_properties(&row.source, source)?;
        }
        self.open(file)?;
        // A page change keeps the canvas view. Reveal its first root
        // before choosing the nearby text and other drawn targets.
        let title = self.editor_path("stage/workspace/overlay/name[");
        let first = self
            .editor()
            .find(|n| n.id.starts_with(&title) && n.id.ends_with("/.label"))
            .map(|n| n.id.clone());
        if let Some(first) = first {
            self.reveal_canvas(&first, &review)?;
        }
        // A caption can be visible while every drawn child is outside
        // the window. Pan to a real text before choosing the targets.
        let of_page = |node: &SemanticsNode| {
            self.source(node).is_some_and(|source| things.iter().any(|(identity, ..)| *identity == source))
        };
        if !self.drawn().any(|node| of_page(node) && self.canvas_spot(node, &review).is_some()) {
            let first = self
                .drawn()
                .find(|node| {
                    let bounds = node.bounds;
                    of_page(node)
                        && matches!(node.role.as_str(), "static-text" | "heading")
                        && [bounds.x, bounds.y, bounds.width, bounds.height].into_iter().all(f32::is_finite)
                        && bounds.width > 0.0
                        && bounds.height > 0.0
                })
                .map(|node| node.id.clone());
            if let Some(first) = first {
                self.reveal_canvas(&first, &review)?;
            }
        }
        let mut done = Vec::new();
        for target in self.targets(&things, &review).map_err(|why| format!("`{file}`: {why}"))? {
            // Nothing selected: the canvas has the window's width, as
            // when the targets were found.
            self.open(file)?;
            let canvas = last_key(&target.node).ok_or("the target has no canvas identity")?;
            let path = review.path(&canvas).ok_or_else(|| format!("no canvas oracle path to `{canvas}`"))?;
            let owner = if path.len() == 1 {
                0
            } else {
                path.iter().position(|node| node.instance).unwrap_or(path.len() - 1)
            };
            if owner == 0 && path.len() > 1 {
                let label =
                    format!("{}{}", self.editor_path("stage/workspace/overlay/name"), key(&path[0].id));
                let label = if self.nodes.contains_key(&format!("{label}/.label")) {
                    format!("{label}/.label")
                } else {
                    label
                };
                let (x, y) = self.reveal_canvas(&label, &review)?;
                self.click(x, y)?;
                self.check_canvas_selected(&review, path[0])?;
            }
            // A root may be completely covered by its text child. Its
            // authored canvas label selects the root without entering it.
            let identity = if !target.source.split_once('#').unwrap().1.contains('/') {
                let canvas = last_key(&target.node).unwrap();
                let label = format!("{}{}", self.editor_path("stage/workspace/overlay/name"), key(&canvas));
                let field = format!("{label}/.label");
                if self.nodes.contains_key(&field) {
                    field
                } else if self.nodes.contains_key(&label) {
                    label
                } else {
                    target.node.clone()
                }
            } else {
                target.node.clone()
            };
            let (x, y) = self.reveal_canvas(&identity, &review)?;
            self.click(x, y)?;
            self.check_canvas_selected(&review, path[owner])
                .map_err(|why| format!("first click of `{}`: {why}", target.source))?;
            // Each double-click enters the next child in the independent
            // expanded oracle, including private parents of a slot fill.
            for child in &path[owner + 1..] {
                let (x, y) = self.reveal_canvas(&identity, &review)?;
                self.double_click(x, y);
                self.check_canvas_selected(&review, child).map_err(|why| {
                    format!(
                        "entering `{}` on the way to `{}` at ({x}, {y}), target {:?}: {why}",
                        child.id,
                        target.source,
                        self.nodes.get(&identity).map(|n| n.bounds)
                    )
                })?;
            }
            self.check_selected(&target.source)
                .map_err(|why| format!("clicking `{}` of `{}`: {why}", target.node, target.source))?;
            self.check_properties(&target.source, target.thing)?;
            let errors = self.errors();
            if !errors.is_empty() {
                return Err(format!("clicking `{}` shows the errors {errors:?}", target.source));
            }
            self.check_faults()?;
            done.push(target.source);
        }
        Ok(done)
    }

    /// Bring the chosen example copy into view through the canvas's own
    /// scroller. Authored roots can be anywhere, and a previous operation
    /// may have left the canvas panned.
    fn reveal_canvas(&mut self, identity: &str, review: &layers::Review) -> Result<(f32, f32), String> {
        for _ in 0..20 {
            let node = self.nodes.get(identity).ok_or_else(|| format!("no canvas node `{identity}`"))?;
            if let Some(point) = self.canvas_spot(node, review) {
                return Ok(point);
            }
            let (x, y) = center(node);
            self.pan_canvas(Point { x: x - W as f32 / 2.0, y: y - H as f32 / 2.0 });
        }
        let geometry = self.nodes.get(identity).map(|node| (node.bounds, self.spots(node)));
        Err(format!("the canvas did not pan `{identity}` to a clickable point: geometry={geometry:?}"))
    }

    /// Interior points in the window, clear of the editor's controls.
    /// A center may lie under a child; edge insets also expose padding.
    fn spots(&self, node: &SemanticsNode) -> Vec<(f32, f32)> {
        let bounds = node.bounds;
        if ![bounds.x, bounds.y, bounds.width, bounds.height].into_iter().all(f32::is_finite)
            || bounds.width <= 0.0
            || bounds.height <= 0.0
        {
            return Vec::new();
        }
        let mut ancestors = Vec::new();
        let mut parent = node.parent.as_deref();
        while let Some(id) = parent {
            ancestors.push(id);
            parent = self.nodes.get(id).and_then(|node| node.parent.as_deref());
        }
        let dx = (bounds.width / 2.0).min(1.0);
        let dy = (bounds.height / 2.0).min(1.0);
        let xs = [bounds.x + bounds.width / 2.0, bounds.x + dx, bounds.x + bounds.width - dx];
        let ys = [bounds.y + bounds.height / 2.0, bounds.y + dy, bounds.y + bounds.height - dy];
        ys.into_iter()
            .flat_map(|y| xs.into_iter().map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let covered = self.editor().any(|n| {
                    n.id != node.id
                        && !ancestors.contains(&n.id.as_str())
                        && x >= n.bounds.x
                        && x < n.bounds.x + n.bounds.width
                        && y >= n.bounds.y
                        && y < n.bounds.y + n.bounds.height
                });
                (0.0..W as f32).contains(&x) && (0.0..H as f32).contains(&y) && !covered
            })
            .collect()
    }

    fn spot(&self, node: &SemanticsNode) -> Option<(f32, f32)> {
        self.spots(node).into_iter().next()
    }

    /// The editor selects the last visible containing node in expanded
    /// source order. The independent review tree includes drawn things
    /// absent from accessibility; public settled geometry supplies their
    /// bounds, without reading the editor's hover or selection state.
    fn canvas_spot(&self, node: &SemanticsNode, review: &layers::Review) -> Option<(f32, f32)> {
        let points = self.spots(node);
        if !node.id.starts_with(&self.board()) {
            return points.into_iter().next();
        }
        let target = last_key(&node.id)?;
        let board = self.board();
        let tree = desen_core::engine::tree::Tree::new(self.engine.pipeline());
        let drawn: BTreeMap<_, _> = self
            .engine
            .pipeline()
            .things()
            .filter(|&thing| tree.shown(thing))
            .filter_map(|thing| {
                let identity = self.engine.identity(thing)?;
                if !identity.starts_with(&board) || !identity.ends_with(']') {
                    return None;
                }
                Some((last_key(&identity)?, tree.bounds_of(thing)?))
            })
            .collect();
        let order = review.drawing_order();
        // Inside an instance, a hit on a descendant enters the same runtime
        // path one edge at a time. Requiring its parent's uncovered border
        // would hit that parent's resize handles instead of the canvas.
        let instance = review.path(&target).is_some_and(|path| path.iter().any(|n| n.instance));
        points.into_iter().find(|point| {
            let hit = order.iter().rev().copied().find(|id| {
                drawn.get(*id).is_some_and(|bounds| {
                    point.0 >= bounds.x
                        && point.0 < bounds.x + bounds.width
                        && point.1 >= bounds.y
                        && point.1 < bounds.y + bounds.height
                })
            });
            hit.is_some_and(|hit| {
                hit == target
                    || instance
                        && review.path(hit).is_some_and(|path| path.iter().any(|node| node.id == target))
            })
        })
    }

    /// The document thing a drawn node is drawn from, when the node is not
    /// inside an instance: its canvas node with the example step dropped.
    fn source(&self, node: &SemanticsNode) -> Option<String> {
        let canvas = last_key(&node.id)?;
        Self::canvas_source(&canvas)
    }

    fn canvas_source(canvas: &str) -> Option<String> {
        let (file, path) = canvas.split_once('#')?;
        let (root, rest) = path.split_once('/').map_or((path, ""), |(r, s)| (r, s));
        let root = root.split_once('[').map_or(root, |(r, _)| r);
        let rest = if rest.is_empty() { String::new() } else { format!("/{rest}") };
        Some(format!("{file}#{root}{rest}"))
    }

    /// The things of a page the canvas phase clicks, of those the
    /// semantics tree shows drawn (08 §9.4 item 1): every independent
    /// root through its real caption, then three more physical targets, texts
    /// first, each clicked where a person can click it. A drawn node
    /// inside an instance is included when its source is authored here,
    /// including slot fills. A page that draws none of them gives none.
    fn targets<'k>(
        &self,
        things: &[(String, usize, &'k Thing)],
        review: &layers::Review,
    ) -> Result<Vec<CanvasTarget<'k>>, String> {
        // Keep each chosen copy's semantics identity: different examples
        // may show different descendants of the same source.
        let mut drawn: Vec<(u8, CanvasTarget<'k>, bool)> = Vec::new();
        // Every independent root has an authored canvas caption, even if
        // the drawing has no accessibility node or has zero-area content.
        // Keep its real expanded identity; check_workspace must find and
        // physically click the caption before asserting its selection.
        for id in review.drawing_order() {
            let path = review.path(id).ok_or_else(|| format!("no canvas path to `{id}`"))?;
            if path.len() != 1 {
                continue;
            }
            let root = path[0];
            let (_, _, thing) = things
                .iter()
                .find(|(source, depth, _)| *depth == 0 && *source == root.source)
                .ok_or_else(|| format!("no source root `{}`", root.source))?;
            if drawn.iter().any(|(_, target, _)| target.source == root.source) {
                continue;
            }
            drawn.push((
                0,
                CanvasTarget {
                    source: root.source.clone(),
                    node: format!("{}{}", self.editor_path("stage/workspace/board"), key(id)),
                    thing,
                },
                false,
            ));
        }
        for node in self.drawn() {
            let Some(source) = self.source(node) else { continue };
            let Some((_, depth, thing)) = things.iter().find(|(id, _, _)| *id == source) else { continue };
            let passthrough = thing
                .property("interaction.pointer.passthrough")
                .is_some_and(|m| m.value == Value::Boolean(true));
            if passthrough {
                continue;
            }
            let clickable = self.canvas_spot(node, review).is_some();
            match drawn.iter_mut().find(|(_, target, _)| target.source == source) {
                Some((_, target, seen)) => {
                    if !*seen && clickable {
                        target.node = node.id.clone();
                        *seen = true;
                    }
                }
                None => {
                    let rank = match (*depth, node.role.as_str()) {
                        (0, _) => 0,
                        (_, "static-text" | "heading") => 1,
                        _ => 2,
                    };
                    drawn.push((rank, CanvasTarget { source, node: node.id.clone(), thing }, clickable));
                }
            }
        }
        drawn.sort_by_key(|(rank, _, _)| *rank);
        if !drawn.is_empty() && drawn.iter().all(|(rank, _, clickable)| *rank != 0 && !clickable) {
            return Err(format!(
                "no drawn thing can be clicked in the window: {:?}",
                drawn
                    .iter()
                    .map(|(_, target, _)| {
                        let node = &self.nodes[&target.node];
                        (&target.source, node.bounds, self.spots(node).len())
                    })
                    .collect::<Vec<_>>()
            ));
        }
        let roots = drawn.iter().filter(|(rank, _, _)| *rank == 0).count();
        Ok(drawn
            .into_iter()
            .filter(|(rank, _, clickable)| *rank == 0 || *clickable)
            .take(roots + 3)
            .map(|(_, target, _)| target)
            .collect())
    }

    /// The Properties rows of a selected thing show K's text of its every
    /// argument and line.
    fn check_properties(&mut self, identity: &str, thing: &Thing) -> Result<Vec<(String, String)>, String> {
        let mut lines: Vec<_> = thing
            .arguments
            .iter()
            .map(|(k, m)| (k.clone(), m.value.clone()))
            .chain(thing.properties.iter().map(|(k, m)| (k.clone(), m.value.clone())))
            .collect();
        // Visit the same rows in their panel order, retaining source order
        // when arguments or keyed members share a position.
        lines.sort_by(|(a, _), (b, _)| {
            row_order(&self.slots, Some(a)).total_cmp(&row_order(&self.slots, Some(b)))
        });
        let mut read = Vec::with_capacity(lines.len());
        for (key, value) in lines {
            let field = self.reveal_field(Some(&key)).map_err(|why| format!("`{identity}`: {why}"))?;
            let want = ui::shown(&key, &value);
            if field.value.as_deref().unwrap_or_default() != want {
                return Err(format!("`{identity}`: the row `{key}` shows {:?}, K has `{want}`", field.value));
            }
            read.push((key, field.value.unwrap_or_default()));
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_fixture_project(archive: &[u8]) -> Driver {
        let mut driver = Driver::start_with_bridge(
            super::super::playground_scenario::archive(),
            false,
            None,
            false,
            None,
            None,
        );
        driver
            .cloud
            .as_mut()
            .expect("the fixture uses the ordinary account API")
            .seed(archive, "Chosen project");
        let refresh = driver.control("button", "Refresh").unwrap();
        driver.press(&refresh).unwrap();
        let project = driver.control("button", "Chosen project").unwrap();
        driver.press(&project).unwrap();
        driver.check_faults().unwrap();
        driver
    }

    #[test]
    fn zero_area_canvas_nodes_are_not_physical_pointer_targets() {
        use desen_core::base::archive::{Archive, Entry};
        use desen_core::syntax::document::Content;

        let entries = [
            (
                "package.dsn",
                "desen 1\n\npackage acme/pointer-area\n  version: \"0.0.0\"\n  engine: \"0.4\"\n  entry: home\n",
            ),
            (
                "pages/home.dsn",
                "page home\n\nthing root\n  geometry.size.width: 400\n  geometry.size.height: 240\n  accessibility.role: group\n\n  thing empty\n    geometry.size.width: 100\n    geometry.size.height: 0\n    scroll.scrollable: true\n    accessibility.role: group\n    accessibility.label: \"Empty\"\n\n    thing clipped\n      content.text.value: \"Clipped\"\n\n  thing solid\n    geometry.size.width: 100\n    geometry.size.height: 32\n    appearance.fill.color: #336699\n    accessibility.role: button\n    accessibility.label: \"Solid\"\n    interaction.pointer.click: stop\n",
            ),
        ]
        .into_iter()
        .map(|(path, source)| Entry { path: path.into(), bytes: source.as_bytes().to_vec() })
        .collect::<Vec<_>>();
        let key = AnswerKey::new(
            entries
                .iter()
                .map(|entry| (entry.path.clone(), Content::from_bytes(&entry.path, entry.bytes.clone())))
                .collect(),
        );
        let mut driver = open_fixture_project(&Archive::from_entries(entries).unwrap().to_bytes());
        driver.open("pages/home.dsn").unwrap();
        let empty = driver
            .drawn()
            .find(|node| driver.source(node).as_deref() == Some("pages/home.dsn#root/empty"))
            .expect("the zero-height authored group remains in the semantics tree")
            .clone();
        assert_eq!(empty.bounds.height, 0.0, "the fixture has no physical pointer area");
        assert!(
            driver.spot(&empty).is_none(),
            "an empty physical area supplies no click point: {:?}",
            empty.bounds
        );
        let reviewed = driver.check_pages(&key).unwrap();
        let clicked = &reviewed[0].1;
        assert!(!clicked.iter().any(|id| id == "pages/home.dsn#root/empty"));
        assert!(clicked.iter().any(|id| id == "pages/home.dsn#root/solid"));
        driver.check_faults().unwrap();
    }

    #[test]
    fn adding_a_source_child_keeps_expanded_example_copies_distinct() {
        use desen_core::base::archive::{Archive, Entry};

        let archive = std::env::var_os("DESEN_AUTHORING_PROJECT").map_or_else(
            super::super::playground_scenario::archive,
            |project| {
                desen_core::base::archive::archive_folder(
                    &std::path::Path::new(&project).join("desen.package"),
                )
                .unwrap()
                .to_bytes()
            },
        );
        let mut entries = Archive::read(&archive).unwrap().into_entries();
        for (path, source) in [
            (
                "pages/driver-source-copies.dsn",
                "page driver-source-copies\n\nthing scene\n  geometry.size.width: 480\n  geometry.size.height: 320\n  structure.screen: true\n  structure.example: [{ name: first }, { name: second }]\n\n  thing card\n    geometry.size: fill\n    structure.instance: driver-source-slot\n\n    thing content\n      geometry.size: fill\n      structure.slot.fill: body\n",
            ),
            (
                "templates/driver-source-slot.dsn",
                "thing driver-source-slot\n  geometry.size: fill\n  structure.template: true\n\n  thing body\n    geometry.size: fill\n    structure.slot: body\n",
            ),
        ] {
            assert!(!entries.iter().any(|entry| entry.path == path));
            entries.push(Entry { path: path.into(), bytes: source.as_bytes().to_vec() });
        }
        let mut driver = open_fixture_project(&Archive::from_entries(entries).unwrap().to_bytes());
        let file = "pages/driver-source-copies.dsn";
        let parent = "pages/driver-source-copies.dsn#scene/card/content";
        driver.open(file).unwrap();
        driver.add(parent).unwrap();
        driver.name("inserted").unwrap();
        driver.set("content.text.value", "\"Added once\"", None).unwrap();

        let source = format!("{parent}/inserted");
        let rows = driver.layer_rows();
        assert_eq!(rows.iter().filter(|(id, _)| *id == source).count(), 1);
        let copies: Vec<_> = driver
            .all_layer_rows()
            .into_iter()
            .filter(|(id, _)| name_of(id) == "inserted")
            .map(|(id, _)| id)
            .collect();
        assert_eq!(copies.len(), 2, "both drawn examples remain in the full Layers review");
        assert!(copies.iter().any(|id| id == &source));
        assert!(copies.iter().any(|id| desen_core::editor::ThingRef::from_identity(id).is_none()));
        driver.check_selected(&source).unwrap();
        driver.check_faults().unwrap();

        let files = super::super::script::canonical_files(&driver.document()).unwrap();
        let folder = desen_core::syntax::read_folder(
            files
                .into_iter()
                .map(|(path, bytes)| {
                    let content = desen_core::syntax::document::Content::from_bytes(&path, bytes);
                    (path, content)
                })
                .collect(),
            &[],
        );
        let authored = ui::page_things(&folder.package, file);
        let children: Vec<_> =
            authored.iter().filter(|(id, _, _)| id.starts_with(&format!("{parent}/"))).collect();
        assert_eq!(children.len(), 1, "a physical copy is not another authored child");
        assert_eq!(children[0].0, source);
        assert_eq!(children[0].2.property("content.text.value").unwrap().value, Value::text("Added once"));
    }

    #[test]
    #[ignore]
    fn captured_remaining_patch_plays_through_the_fixture_app() {
        use desen_core::base::archive::archive_folder;
        use desen_core::syntax::document::Content;

        let project = std::env::var_os("DESEN_AUTHORING_PROJECT").expect("DESEN_AUTHORING_PROJECT");
        let target = std::env::var_os("DESEN_AUTHORING_TARGET").expect("DESEN_AUTHORING_TARGET");
        let before = archive_folder(&std::path::Path::new(&project).join("desen.package")).unwrap();
        let after = archive_folder(std::path::Path::new(&target)).unwrap();
        let key = |archive: &desen_core::base::archive::Archive| {
            super::super::script::AnswerKey::new(
                archive
                    .entries()
                    .iter()
                    .map(|entry| (entry.path.clone(), Content::from_bytes(&entry.path, entry.bytes.clone())))
                    .collect(),
            )
        };
        let before_key = key(&before);
        let after_key = key(&after);
        let steps = super::super::script::generate_patch(&before_key, &after_key).unwrap();
        assert!(!steps.is_empty(), "the captured partial document still needs its remaining edits");
        let mut driver = open_fixture_project(&before.to_bytes());
        for (index, step) in steps.iter().enumerate() {
            driver
                .perform(step)
                .unwrap_or_else(|why| panic!("act {} {}: {why}", index + 1, step.act.describe()));
        }
        assert_eq!(
            super::super::script::canonical_files(&driver.document()).unwrap(),
            super::super::script::canonical_files(&ui::parsed(after_key.files).0).unwrap(),
            "normal UI acts reproduce the captured target without accessing the live account"
        );
        driver.check_faults().unwrap();
        println!("Validated {} remaining fixture App UI acts", steps.len());
    }

    #[test]
    fn reading_a_visible_property_keeps_an_open_accordion_scrolled() {
        let mut driver = Driver::launch(super::super::playground_scenario::archive());
        driver.open("templates/selection-mark.dsn").unwrap();
        driver.select("templates/selection-mark.dsn#selection-mark").unwrap();
        let first = driver.reveal_field(Some("geometry.transform.skew.x")).unwrap();
        assert!(!first.value.as_deref().unwrap_or_default().is_empty());

        let header = driver
            .by_suffix(&format!(
                "{}/.group{}/.header",
                driver.editor_path("properties-panel"),
                key("geometry")
            ))
            .unwrap()
            .expect("the real accordion header remains in semantics");
        assert_eq!(state(&header, "expanded"), Some("true"));
        assert!(
            header.bounds.y + header.bounds.height <= 0.0,
            "the open header has scrolled above the window"
        );
        let row = Some("geometry.transform.scale.y");
        let shown = driver.by_suffix(&driver.field_suffix(row)).unwrap().expect("the next property exists");
        assert!(shown.bounds.y >= 0.0 && shown.bounds.y + shown.bounds.height <= H as f32);
        assert!(!shown.value.as_deref().unwrap_or_default().is_empty());

        let (inputs, ticks) = (driver.inputs, driver.ticks);
        let again = driver.reveal_field(row).unwrap();
        assert_eq!(again.value, shown.value, "the next field still shows its authored value");
        assert_eq!(driver.inputs, inputs, "reading a visible field needs no wheel input");
        assert_eq!(driver.ticks, ticks, "reading a visible field needs no settle frames");
        driver.check_faults().unwrap();
    }

    #[test]
    fn reading_all_properties_in_panel_order_avoids_source_order_backtracking() {
        let archive = super::super::playground_scenario::archive();
        let files = desen_core::base::archive::Archive::read(&archive)
            .unwrap()
            .entries()
            .iter()
            .map(|entry| {
                (
                    entry.path.clone(),
                    desen_core::syntax::document::Content::from_bytes(&entry.path, entry.bytes.clone()),
                )
            })
            .collect();
        let folder = desen_core::syntax::read_folder(files, &[]);
        let mut thing = folder.package.templates.get("tool-button").unwrap().root().unwrap().clone();
        let slots = ui::slots();
        thing
            .properties
            .sort_by(|(a, _), (b, _)| row_order(&slots, Some(a)).total_cmp(&row_order(&slots, Some(b))));
        // Change only the oracle's source order, alternating the panel's
        // first and last rows. The real document and every value stay exact.
        let mut remaining = std::mem::take(&mut thing.properties).into_iter();
        while let Some(first) = remaining.next() {
            thing.properties.push(first);
            if let Some(last) = remaining.next_back() {
                thing.properties.push(last);
            }
        }
        let expected: BTreeMap<_, _> = thing
            .arguments
            .iter()
            .chain(thing.properties.iter().map(|(key, member)| (key, member)))
            .map(|(key, member)| (key.clone(), ui::shown(key, &member.value)))
            .collect();
        let start = || {
            let mut driver = Driver::launch(archive.clone());
            driver.open("templates/tool-button.dsn").unwrap();
            driver.select("templates/tool-button.dsn#tool-button").unwrap();
            driver
        };
        let mut source = start();
        let before = (source.inputs, source.ticks);
        let mut source_read = Vec::new();
        for (key, member) in
            thing.arguments.iter().chain(thing.properties.iter().map(|(key, member)| (key, member)))
        {
            let field = source.reveal_field(Some(key)).unwrap();
            let shown = field.value.unwrap_or_default();
            assert_eq!(shown, ui::shown(key, &member.value), "source-order row `{key}`");
            source_read.push((key.clone(), shown));
        }
        let source_work = (source.inputs - before.0, source.ticks - before.1);
        source.check_faults().unwrap();

        let mut ordered = start();
        let before = (ordered.inputs, ordered.ticks);
        let ordered_read = ordered.check_properties("templates/tool-button.dsn#tool-button", &thing).unwrap();
        let ordered_work = (ordered.inputs - before.0, ordered.ticks - before.1);
        ordered.check_faults().unwrap();
        assert_eq!(source_read.len(), thing.arguments.len() + thing.properties.len());
        assert_eq!(ordered_read.len(), source_read.len(), "every argument and property is still read");
        assert_eq!(source_read.into_iter().collect::<BTreeMap<_, _>>(), expected);
        assert_eq!(ordered_read.into_iter().collect::<BTreeMap<_, _>>(), expected);
        // Compare actual UI work only after both complete value oracles.
        assert!(
            ordered_work.0 < source_work.0,
            "panel-order inputs {ordered_work:?}, source-order inputs {source_work:?}"
        );
        assert!(
            ordered_work.1 < source_work.1,
            "panel-order ticks {ordered_work:?}, source-order ticks {source_work:?}"
        );
    }
}
