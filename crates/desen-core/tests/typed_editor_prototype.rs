//! The authored editor consumes typed choices through pointer and text input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::base::archive::{Archive, Entry, archive_folder};
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::{format_package, format_value};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
    PointerPhase, PointerType, TextEvent, TextRange, TickOutput, WheelInput, WheelSource, WheelUnit,
};
use desen_render_cpu::Renderer;
use std::path::Path;

const ROOT: &str = "screens/editor.dsn#editor";

struct App {
    engine: Engine,
    renderer: Renderer,
    pixels: Vec<u8>,
    time: f64,
    input: u64,
}

impl App {
    fn load(archive: Vec<u8>) -> Self {
        let mut app = Self {
            engine: Engine::new(),
            renderer: Renderer::new(),
            pixels: Vec::new(),
            time: 0.0,
            input: 0,
        };
        let Reply::Load(result) = app
            .engine
            .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            panic!()
        };
        assert!(result.ok, "the authored package loads: {:?}", result.diagnostics);
        app.send(MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }));
        app.tick();
        app
    }

    fn prototype() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/editor.desen");
        let archive = archive_folder(&path).unwrap();
        for entry in archive.entries() {
            let (file, diagnostics) = desen_core::syntax::parse_file(&entry.path, &entry.bytes);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            let canonical = desen_core::syntax::format_file(&file.unwrap()).unwrap();
            assert_eq!(canonical.as_bytes(), entry.bytes, "{} is canonical", entry.path);
        }
        Self::load(archive.to_bytes())
    }

    fn send(&mut self, body: MessageBody) {
        self.time += 16.0;
        self.engine.send(Message { t: self.time, body });
    }

    fn tick(&mut self) -> TickOutput {
        self.time += 16.0;
        let Reply::Tick(out) = self.engine.send(Message { t: self.time, body: MessageBody::Tick }) else {
            panic!()
        };
        if !out.diagnostics.is_empty() {
            let query = self.engine.state(ROOT, "query");
            let choices = self.engine.state(ROOT, "choices");
            panic!("diagnostics: {:?}; query: {query:?}; choices: {choices:?}", out.diagnostics);
        }
        if let Some(frame) = &out.frame {
            self.pixels.resize(frame.size.width as usize * frame.size.height as usize * 4, 0);
            let report = self.renderer.render(frame, &mut self.pixels).unwrap();
            assert!(report.skipped.is_empty(), "{report:?}");
        }
        *out
    }

    fn state(&mut self, name: &str) -> Value {
        self.engine.state(ROOT, name).unwrap()
    }

    fn input(&mut self, kind: InputKind) {
        self.input += 1;
        self.send(MessageBody::Input(Input { id: self.input, kind }));
    }

    fn click_identity(&mut self, identity: &str) {
        let thing = self.engine.find(identity).unwrap_or_else(|| panic!("missing {identity}"));
        let bounds = self.engine.bounds(thing).unwrap_or_else(|| panic!("unmeasured {identity}"));
        assert!(bounds.width > 0.0 && bounds.height > 0.0, "{identity}: {bounds:?}");
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            self.input(InputKind::Pointer(PointerInput {
                kind: phase,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: Some(PointerButton::Primary),
                buttons: if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() },
                position: Point {
                    x: (bounds.x + bounds.width / 2.0) as f32,
                    y: (bounds.y + bounds.height / 2.0) as f32,
                },
                pressure: if phase == PointerPhase::Down { 1.0 } else { 0.0 },
                modifiers: Modifiers::default(),
            }));
            self.tick();
        }
    }

    fn click(&mut self, path: &str) {
        self.click_identity(&format!("{ROOT}/{path}"));
    }

    fn text(&mut self, value: &str) {
        self.click("controls/input");
        let Value::Text(old) = self.state("text") else { panic!() };
        self.input(InputKind::Text(TextEvent::Replace {
            range: TextRange { start: 0, end: old.chars().count() as u32 },
            text: value.into(),
        }));
        self.tick();
        assert_eq!(
            self.state("text"),
            Value::text(value),
            "the real text-input session updates the authored state"
        );
    }

    fn choices(&mut self) -> Vec<Value> {
        let Value::List(choices) = self.state("choices") else { panic!() };
        choices.to_vec()
    }

    fn choose(&mut self, label: &str) {
        let choices = self.choices();
        assert!(
            choices.iter().any(|c| field(c, "label") == Value::text(label)),
            "missing `{label}`; choices: {choices:?}; refusal: {:?}",
            self.state("refusal")
        );
        let key = desen_core::syntax::identity::escape(&format_value("", &Value::text(label), true).unwrap());
        let identity = format!("{ROOT}/options/option[{key}]");
        let scroller = self.engine.find(&format!("{ROOT}/options")).unwrap();
        let viewport = self.engine.bounds(scroller).unwrap();
        let mut visible = false;
        for _ in 0..=choices.len() {
            if let Some(bounds) = self.engine.find(&identity).and_then(|id| self.engine.bounds(id))
                && bounds.y >= viewport.y
                && bounds.y + bounds.height <= viewport.y + viewport.height
            {
                visible = true;
                break;
            }
            self.input(InputKind::Wheel(WheelInput {
                position: Point {
                    x: (viewport.x + viewport.width / 2.0) as f32,
                    y: (viewport.y + viewport.height / 2.0) as f32,
                },
                delta: Point { x: 0.0, y: (viewport.height * 0.75) as f32 },
                unit: WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: WheelSource::Mouse,
                phase: None,
                momentum: false,
            }));
            self.tick();
            self.tick();
        }
        assert!(visible, "the full option list must make `{label}` reachable by scrolling");
        let drafting = self.state("draft") != Value::None || self.state("keyDraft") != Value::None;
        let before = self.state("document");
        self.click_identity(&identity);
        assert_eq!(self.state("refusal"), Value::None, "choosing `{label}`");
        if drafting {
            assert_eq!(self.state("document"), before, "choosing a draft part does not apply it");
        }
    }

    fn literal(&mut self, kind: &str, value: &str) {
        self.choose(kind);
        self.text(value);
        let drafting = self.state("draft") != Value::None || self.state("keyDraft") != Value::None;
        let before = self.state("document");
        self.click("controls/submit");
        assert_eq!(self.state("refusal"), Value::None, "literal `{value}`");
        if drafting {
            assert_eq!(self.state("document"), before, "a draft literal waits for the final command");
        }
    }

    fn property(&mut self, key: &str) {
        self.choose("set");
        loop {
            let choices = self.choices();
            let exact = choices.iter().find(|c| {
                let kind = field(c, "kind");
                (kind == Value::symbol("line") && field(c, "label") == Value::text(key))
                    || (kind == Value::symbol("handler") && field(c, "name") == Value::text(key))
            });
            if let Some(choice) = exact {
                let Value::Text(label) = field(choice, "label") else { panic!() };
                self.choose(&label);
                return;
            }
            let level = choices
                .iter()
                .find(|c| {
                    if field(c, "kind") != Value::symbol("level") {
                        return false;
                    }
                    let Value::Text(path) = field(&field(c, "level"), "path") else {
                        return false;
                    };
                    key.starts_with(&format!("{path}."))
                })
                .unwrap_or_else(|| panic!("no property route to {key}: {choices:?}"));
            let Value::Text(label) = field(level, "label") else { panic!() };
            self.choose(&label);
        }
    }

    fn apply(&mut self) {
        assert_eq!(self.state("complete"), Value::Boolean(true));
        self.click("controls/finish");
        assert_eq!(self.state("refusal"), Value::None);
    }

    fn set_literal(&mut self, key: &str, kind: &str, value: &str) {
        self.property(key);
        self.literal(kind, value);
        self.apply();
    }
}

fn field(value: &Value, key: &str) -> Value {
    let Value::Record(fields) = value else { panic!("not a record: {value:?}") };
    fields.get(key).cloned().unwrap_or(Value::None)
}

#[test]
fn pointer_choices_keep_drafts_atomic_and_export_a_running_design() {
    let mut app = App::prototype();
    assert!(app.renderer.glyph_count() > 0);
    assert_eq!(app.state("document"), Value::None);
    app.text("invalid identity");
    app.click("controls/new");
    assert_eq!(app.state("document"), Value::None);
    assert_ne!(app.state("refusal"), Value::None);
    app.text("test/typed-result");
    app.click("controls/new");
    assert_eq!(app.state("refusal"), Value::None);
    let empty = app.state("document");
    assert_ne!(empty, Value::None);
    app.choose("add");
    app.choose("area(pages/page-1.dsn)");
    let Value::Text(original) = app.state("selection") else { panic!() };
    app.choose("rename");
    app.choose(&original);
    app.literal("<name>", "counter");
    app.property("structure.screen");
    app.choose("true");
    app.apply();
    app.choose("set-entry");
    app.choose("counter");

    let before = app.state("document");
    app.property("geometry.size.width");
    app.choose("<length>");
    app.text("not a length");
    app.click("controls/submit");
    assert_ne!(app.state("refusal"), Value::None);
    assert_eq!(app.state("document"), before);
    assert_ne!(app.state("draft"), Value::None, "a refused input keeps the prior draft");
    app.click("controls/cancel");
    assert_eq!(app.state("document"), before);
    app.set_literal("geometry.size.width", "<length>", "300");
    app.set_literal("geometry.size.height", "<length>", "160");
    app.set_literal("appearance.fill.color", "<color>", "#2468AC");
    app.set_literal("content.text.value", "<text>", "Ready");
    for (key, label) in [
        ("content.text.font", "sans"),
        ("content.text.alignment", "start"),
        ("content.text.vertical-alignment", "center"),
        ("content.text.wrapping", "off"),
        ("content.text.overflow", "visible"),
    ] {
        app.property(key);
        app.choose(label);
        app.apply();
    }
    app.set_literal("content.text.size", "<number>", "20");
    app.set_literal("content.text.weight", "<number>", "400");
    app.set_literal("content.text.fill", "<color>", "#FFFFFF");

    app.property("state.local");
    for label in ["<declarations>", "add entry"] {
        app.choose(label);
    }
    app.literal("<name>", "count");
    for label in ["number", "<value>"] {
        app.choose(label);
    }
    app.literal("<number>", "0");
    app.choose("finish");
    app.apply();

    app.property("content.text.value");
    for label in ["<text template>", "add item"] {
        app.choose(label);
    }
    app.literal("<text>", "Count: ");
    for label in ["add item", "$count", "finish"] {
        app.choose(label);
    }
    app.apply();

    app.property("interaction.pointer.click");
    if app.state("keyDraft") != Value::None {
        app.choose("finish");
        app.apply();
    }
    app.choose("<increment>");
    app.choose("$count");
    app.literal("<number>", "1");
    app.apply();

    app.click("export");
    let Value::Record(files) = app.state("exported") else { panic!() };
    let files: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(path, content)| {
            let Value::Text(text) = content else { panic!("this authored fixture uses no binary assets") };
            (path.to_string(), text.as_bytes().to_vec())
        })
        .collect();
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let canonical = format_package(&package.unwrap());
    assert_eq!(
        canonical,
        files.iter().map(|(p, b)| (p.clone(), String::from_utf8(b.clone()).unwrap())).collect::<Vec<_>>()
    );
    let archive =
        Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
            .unwrap()
            .to_bytes();
    let mut result = App::load(archive);
    let identity = "screens/counter.dsn#counter";
    assert_eq!(result.engine.state(identity, "count"), Some(Value::Number(0.0)));
    assert!(result.renderer.glyph_count() > 0);
    let before_click = result.pixels.clone();
    result.click_identity(identity);
    assert_eq!(result.engine.state(identity, "count"), Some(Value::Number(1.0)));
    assert_ne!(result.pixels, before_click, "the authored reactive text changes the CPU image");
}

#[test]
fn structural_options_keep_pages_templates_and_placement_separate() {
    let mut app = App::prototype();
    app.text("test/structural");
    app.click("controls/new");
    for label in ["create", "page"] {
        app.choose(label);
    }
    app.literal("<name>", "workspace");
    assert_eq!(app.state("page"), Value::text("pages/workspace.dsn"));
    app.choose("add");
    app.choose("area(pages/workspace.dsn)");
    let Value::Text(root) = app.state("selection") else { panic!() };
    app.set_literal("geometry.size.width", "<length>", "42");
    for (axis, value) in [("x", "120"), ("y", "240")] {
        app.choose("place");
        app.choose(&root);
        app.click(&format!("axes/{axis}"));
        app.literal("<number>", value);
    }
    let before = app.state("document");
    let page = field(&field(&before, "pages"), "workspace");
    assert_eq!(field(&field(&field(&page, "placements"), "thing-1"), "x"), Value::Number(120.0));
    assert_eq!(field(&field(&field(&page, "placements"), "thing-1"), "y"), Value::Number(240.0));
    app.choose("remove");
    app.choose("geometry.size.width");
    app.choose("move");
    app.choose(&root);
    app.choose("area(pages/page-1.dsn)");
    assert_eq!(app.state("page"), Value::text("pages/workspace.dsn"));
    let Value::Text(moved) = app.state("selection") else { panic!() };
    app.choose("open");
    app.choose("pages/page-1.dsn");
    app.choose("select");
    app.choose(&moved);
    app.choose("select");
    app.choose("none");
    app.choose("select");
    app.choose(&moved);
    app.choose("delete");
    app.choose(&moved);
    for label in ["create", "template"] {
        app.choose(label);
    }
    app.literal("<name>", "chip");
    assert_eq!(app.state("page"), Value::text("templates/chip.dsn"));
    app.choose("open");
    app.choose("pages/workspace.dsn");
    assert_eq!(app.state("page"), Value::text("pages/workspace.dsn"));
    let document = app.state("document");
    assert_ne!(field(&field(&document, "templates"), "chip"), Value::None);
    assert_eq!(field(&field(&document, "pages"), "chip"), Value::None);
    assert_eq!(field(&field(&field(&document, "pages"), "workspace"), "things"), Value::list(Vec::new()));
}
