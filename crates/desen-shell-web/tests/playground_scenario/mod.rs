//! A scripted playground session (docs/mvp.md), shared by the
//! persistence-compat test and the trial guard (scripts/trial-guard.sh).
//!
//! `write_every_kind` builds, through the Properties panel's own inputs, a
//! two-page document holding a value of every kind the panel stores; the
//! session keeps what the engine asks the shell to store. A session can also
//! keep a digest line per tick output, so two engine builds can be compared
//! output for output. Only the engine's message API and the queries the
//! playground tests already use are called here, so the guard can build
//! this file against an older engine.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use desen_core::base::sha256::{Sha256, to_hex};
use desen_core::engine::{Engine, Reply};
use desen_frame::{
    EnvironmentValues, Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers,
    Point, PointerButton, PointerInput, PointerPhase, PointerType, Request, RuntimeDiagnostic, TextEvent,
    TickOutput, Viewport, WheelInput, WheelSource, WheelUnit,
};
use desen_render_cpu::Renderer;

pub const W: u32 = 1280;
pub const H: u32 = 800;
pub const ROOT: &str = "screens/playground.dsn#playground";

pub fn archive() -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    desen_core::base::archive::archive_folder(&dir).unwrap().to_bytes()
}

pub fn environment() -> EnvironmentValues {
    let mut env = desen_core::engine::default_environment();
    env.viewport = Viewport { width: f64::from(W), height: f64::from(H), safe_area: env.viewport.safe_area };
    env
}

/// The storage address of the playground's `$document` (04 §3.2).
pub fn document_address() -> [u8; 32] {
    desen_core::runtime::persist::address("desen", "playground", "document", &[])
}

/// SHA-256 of a value's `Debug` text, streamed.
struct DebugHash(Sha256);

impl std::fmt::Write for DebugHash {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

fn debug_hash(value: &dyn std::fmt::Debug) -> String {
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
}

impl Session {
    /// A launch with an empty storage.
    pub fn start() -> Session {
        Session::launch(Vec::new(), false)
    }

    /// A launch with a storage snapshot (09 §4.3 item 3); `digest` keeps a
    /// line per output.
    pub fn launch(storage: Vec<([u8; 32], Vec<u8>)>, digest: bool) -> Session {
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
        };
        let load = Load { archive: archive(), hash: None, bindings: None };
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
        self.t += 16.0;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Tick });
        let Reply::Tick(out) = reply else { panic!("a tick answers with a tick") };
        let errors: Vec<_> =
            out.diagnostics.iter().filter(|d| d.severity == desen_frame::Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors at {}: {errors:#?}", self.step);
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
        if let Some(lines) = &mut self.digest {
            lines.push(format!(
                "{} {}: frame {} pixels {pixels} semantics {} requests {} inputs {} schedule {} diagnostics {}",
                self.ticks,
                self.step,
                debug_hash(&out.frame),
                debug_hash(&out.semantics),
                debug_hash(&out.requests),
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

    /// The Add tool, then a click on the canvas at a viewport point: a
    /// newborn there (inside the thing drawn under the point), selected.
    pub fn add_thing(&mut self, x: f32, y: f32) {
        let add = self.engine.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
        let (ax, ay) = self.center(add);
        self.click(ax, ay);
        self.click(x, y);
        self.tick();
    }

    /// The Properties rows' paths, in the panel's order.
    pub fn row_paths(&self) -> Vec<String> {
        self.find_all(|i| i.contains("/properties-panel/row[\"") && i.ends_with("\"]"))
            .into_iter()
            .filter_map(|t| {
                let identity = self.engine.identity(t)?;
                let start = identity.rfind("row[\"")? + 5;
                Some(identity[start..identity.len() - 2].to_string())
            })
            .collect()
    }

    /// The field of the Properties row of `path`, scrolled into the window.
    pub fn row_field(&mut self, path: &str) -> u64 {
        let suffix = format!("/properties-panel/row[\"{path}\"]/.field");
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

    /// Types `text` into the empty field of the `path` row and commits it
    /// with Enter; the row must take it without an error.
    pub fn assign(&mut self, path: &str, text: &str) {
        self.at(&format!("assign {path}"));
        let field = self.row_field(path);
        let (x, y) = self.center(field);
        self.click(x, y);
        assert_eq!(self.engine.focused(), Some(field), "the {path} field has focus");
        self.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
        self.tick();
        self.key("Enter");
        self.tick();
        self.tick();
        let error = format!("/properties-panel/row[\"{path}\"]/.error");
        assert!(self.find(|i| i.ends_with(&error)).is_none(), "{path}: `{text}` was refused");
    }

    /// Selects everything in the focused field and types `text` over it,
    /// then commits it with Enter.
    pub fn reassign(&mut self, path: &str, text: &str) {
        self.at(&format!("reassign {path}"));
        let field = self.row_field(path);
        let (x, y) = self.center(field);
        self.click(x, y);
        assert_eq!(self.engine.focused(), Some(field), "the {path} field has focus");
        self.input(InputKind::SelectAll);
        self.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
        self.tick();
        self.key("Enter");
        self.tick();
        self.tick();
    }

    /// The rows of the Layers panel, in tree order.
    pub fn layer_rows(&self) -> Vec<u64> {
        self.find_all(|i| i.contains("/layers-panel/layer[") && i.ends_with(']'))
    }

    /// The open page's root row, first in the Layers panel.
    pub fn page_root_row(&self) -> u64 {
        self.find(|i| i.ends_with("/layers-panel/page-root")).expect("the page's root row")
    }

    /// The rows of the Pages panel, in order.
    pub fn page_rows(&self) -> Vec<u64> {
        self.find_all(|i| i.contains("/pages-panel/page[") && i.ends_with(']'))
    }

    /// Selects a thing or page by clicking its row.
    pub fn select_row(&mut self, row: u64) {
        let (x, y) = self.center(row);
        self.click(x, y);
        self.tick();
    }

    /// The things the canvas draws for the open page, in order.
    pub fn drawn(&self) -> Vec<u64> {
        self.find_all(|i| {
            i.contains("/stage/workspace/board/") && i.ends_with("\"]") && i.contains(".child[\"")
        })
    }
}

/// The values the panel stores, by kind; the texts are typed into the
/// rows exactly as a designer would (docs/mvp.md). Expr nodes of several
/// ops: a state read, a conditional, an interpolated text, a call, an
/// arithmetic, a match, actions, declarations and a custom event list.
pub const CARD: &[(&str, &str)] = &[
    ("identity.metadata", "{ label: \"Card\", note: \"every kind\" }"),
    ("identity.tags", "[card, primary]"),
    ("geometry.size.width", "160"),
    ("geometry.size.height", "120"),
    ("geometry.size.min.width", "10%"),
    ("geometry.transform.rotate.z", "0deg"),
    ("layout.flow", "horizontal"),
    ("layout.distribution.gap", "8"),
    ("layout.flow.grid.columns", "[1fr, 2fr, 120]"),
    ("appearance.fill.color", "#0D99FF"),
    ("appearance.border.color", "#00000080"),
    ("appearance.effect.shadow", "[{ color: #00000040, y: 2, blur: 4 }]"),
    ("content.text.value", "\"Hello\""),
    ("content.text.weight", "600"),
    ("interaction.focus.focusable", "true"),
    ("motion.transition.duration", "200ms"),
    ("motion.transition.properties", "[appearance.fill.color, geometry.size.width]"),
];

pub const LOGIC: &[(&str, &str)] = &[
    ("identity.metadata", "{ label: \"Logic\" }"),
    ("state.local", "{ $count: number = 0, $open = false, $name = \"Ada\" }"),
    ("state.derived", "{ $double = $count * 2 }"),
    ("events.custom", "[press, choose: { id: text }]"),
    ("existence.visible", "$open"),
    ("appearance.fill.color", "self.interaction.pointer.hovered ? #F5F5F5 : #FFFFFF"),
    ("content.text.value", "\"Hello {$name}\""),
    ("content.text.weight", "match $count { 0: 400, _: 600 }"),
    ("geometry.size.width", "max(120, $count * 10)"),
    ("interaction.pointer.click", "[set $count = $count + 1, emit press]"),
];

pub const NESTED: &[(&str, &str)] =
    &[("identity.metadata", "{ label: \"Nested\" }"), ("content.text.value", "\"Inside\"")];

pub const HOME: &[(&str, &str)] = &[("identity.metadata", "{ label: \"Home\" }")];

pub const SECOND: &[(&str, &str)] = &[
    ("identity.metadata", "{ label: \"Second page thing\" }"),
    ("appearance.fill.color", "#F24822"),
    ("geometry.size.width", "80"),
    ("geometry.size.height", "40"),
];

/// Viewport points: where Card is dropped on the first page's board, a
/// point inside Card for its child, and where Logic and Second go.
pub const CARD_AT: (f32, f32) = (400.0, 200.0);
pub const INSIDE_CARD: (f32, f32) = (440.0, 240.0);
pub const LOGIC_AT: (f32, f32) = (400.0, 500.0);
pub const SECOND_AT: (f32, f32) = (500.0, 300.0);

fn assign_all(session: &mut Session, rows: &[(&str, &str)]) {
    for (path, text) in rows {
        session.assign(path, text);
    }
}

/// Builds the every-kind document from an empty playground: the first page
/// labelled Home, with Card (and Nested inside it) and Logic; a second page
/// with one thing.
pub fn write_every_kind(session: &mut Session) {
    session.at("add Card");
    session.add_thing(CARD_AT.0, CARD_AT.1);
    assign_all(session, CARD);
    session.at("add Nested");
    session.add_thing(INSIDE_CARD.0, INSIDE_CARD.1);
    assign_all(session, NESTED);
    session.at("add Logic");
    session.add_thing(LOGIC_AT.0, LOGIC_AT.1);
    assign_all(session, LOGIC);
    session.at("select the first page's root");
    let root = session.page_root_row();
    session.select_row(root);
    // The page was born named "Page 1"; Home replaces that name.
    for (path, text) in HOME {
        session.reassign(path, text);
    }
    session.at("new page");
    let new_page = session.find(|i| i.ends_with("/pages-panel/new-page")).expect("the + Page row");
    session.select_row(new_page);
    session.at("add Second");
    session.add_thing(SECOND_AT.0, SECOND_AT.1);
    assign_all(session, SECOND);
}
