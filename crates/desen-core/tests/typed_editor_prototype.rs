//! The authored editor consumes typed choices through pointer and text input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::base::archive::{Archive, Entry, archive_folder};
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::{format_package, format_value};
use desen_core::value::Value;
use desen_frame::{
    DataErrorKind, DataPart, DataReply, File, Input, InputKind, Launch, Load, Message, MessageBody,
    Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType, ReplyValue, Request, TextEvent,
    TextRange, TickOutput, WheelInput, WheelSource, WheelUnit,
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

    fn click_requests(&mut self, identity: &str) -> Vec<Request> {
        let thing = self.engine.find(identity).unwrap_or_else(|| panic!("missing {identity}"));
        let bounds = self.engine.bounds(thing).unwrap_or_else(|| panic!("unmeasured {identity}"));
        assert!(bounds.width > 0.0 && bounds.height > 0.0, "{identity}: {bounds:?}");
        let mut requests = Vec::new();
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
            requests.extend(self.tick().requests);
        }
        requests.retain(|request| !matches!(request, Request::Cursor { .. }));
        requests
    }

    fn click_identity(&mut self, identity: &str) {
        self.click_requests(identity);
    }

    fn file_request(&mut self, action: &str) -> Request {
        let requests = self.click_requests(&format!("{ROOT}/files/{action}"));
        let [request] = requests.as_slice() else { panic!("{requests:?}") };
        request.clone()
    }

    fn data(&mut self, request: u64, part: DataPart) {
        self.send(MessageBody::Data(DataReply { request, part }));
        self.tick();
    }

    fn picked(&mut self, id: u64, name: &str, bytes: Vec<u8>) {
        let file = File {
            reference: id + 100,
            name: name.into(),
            mime_type: String::new(),
            size: bytes.len() as u64,
            bytes: Some(bytes),
        };
        self.data(id, DataPart::End { value: ReplyValue::List(vec![ReplyValue::File(file)]) });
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
            let direction = self
                .engine
                .find(&identity)
                .and_then(|id| self.engine.bounds(id))
                .map_or(1.0, |bounds| if bounds.y < viewport.y { -1.0 } else { 1.0 });
            self.input(InputKind::Wheel(WheelInput {
                position: Point {
                    x: (viewport.x + viewport.width / 2.0) as f32,
                    y: (viewport.y + viewport.height / 2.0) as f32,
                },
                delta: Point { x: 0.0, y: (viewport.height * 0.75 * direction) as f32 },
                unit: WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: WheelSource::Mouse,
                phase: None,
                momentum: false,
            }));
            self.tick();
            self.tick();
        }
        assert!(
            visible,
            "the full option list must make `{label}` reachable by scrolling; viewport {viewport:?}; row {:?}; offset {:?}",
            self.engine.find(&identity).and_then(|id| self.engine.bounds(id)),
            self.engine.state(&format!("{ROOT}/options"), "offset")
        );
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
fn back_returns_a_draft_to_its_previous_question_and_cancel_still_drops_it() {
    let mut app = App::prototype();
    app.text("test/back");
    app.click("controls/new");
    app.choose("add");
    app.choose("area(pages/page-1.dsn)");
    let before = app.state("document");
    app.property("content.text.value");
    assert_ne!(app.state("draft"), Value::None);
    let first = app.choices();
    // With no step taken, Back has nothing to return to.
    app.click("controls/back");
    assert_eq!(app.choices(), first);
    app.choose("<text template>");
    let second = app.choices();
    assert_ne!(second, first);
    app.click("controls/back");
    assert_eq!(app.choices(), first, "Back asks the previous question again");
    assert_ne!(app.state("draft"), Value::None, "Back keeps the draft");
    assert_eq!(app.state("document"), before, "Back writes nothing");
    app.choose("<text template>");
    assert_eq!(app.choices(), second, "the same choice leads to the same question");
    app.click("controls/cancel");
    assert_eq!(app.state("draft"), Value::None);
    app.click("controls/back");
    assert_eq!(app.state("draft"), Value::None, "Back after Cancel opens nothing");
    assert_eq!(app.state("document"), before);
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

fn opened_archive(page: &str) -> Archive {
    Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/opened\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        },
        Entry { path: "pages/home.dsn".into(), bytes: page.as_bytes().to_vec() },
        Entry {
            path: "assets/vectors/mark.svg".into(),
            bytes: b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"/>".to_vec(),
        },
    ])
    .unwrap()
}

fn assert_document_content(left: &Value, right: &Value) {
    match (left, right) {
        (Value::File(left), Value::File(right)) => {
            // Reopening allocates new references; the saved design keeps
            // the file metadata and actual bytes, not a live file identity.
            assert_eq!(left.name(), right.name());
            assert_eq!(left.mime_type(), right.mime_type());
            assert_eq!(left.size(), right.size());
            assert_eq!(left.bytes(), right.bytes());
        }
        (Value::Record(left), Value::Record(right)) => {
            assert_eq!(left.len(), right.len());
            for (key, value) in left.iter() {
                assert_document_content(value, right.get(key).unwrap());
            }
        }
        (Value::List(left), Value::List(right)) => {
            assert_eq!(left.len(), right.len());
            for (left, right) in left.iter().zip(right.iter()) {
                assert_document_content(left, right);
            }
        }
        _ => assert_eq!(left, right),
    }
}

#[test]
fn pointer_file_actions_open_edit_and_save_a_real_archive_without_asset_loss() {
    let mut app = App::prototype();
    let archive = opened_archive("page home\n\nthing root\n");
    let Request::FileOpen { id, multiple, accept } = app.file_request("open") else { panic!() };
    assert!(!multiple);
    assert_eq!(accept, [".dsnpkg"]);
    assert_eq!(app.state("fileBusy"), Value::Boolean(true));
    app.picked(id, "opened.dsnpkg", archive.to_bytes());
    assert_eq!(app.state("filename"), Value::text("opened.dsnpkg"));
    assert_eq!(app.state("fileBusy"), Value::Boolean(false));
    for label in ["select", "pages/home.dsn#root"] {
        app.choose(label);
    }
    app.set_literal("geometry.size.width", "<length>", "80");
    let document = app.state("document");
    let Request::FileSave { id, name, content, url } = app.file_request("save") else { panic!() };
    assert_eq!(name, "opened.dsnpkg");
    assert_eq!(url, None);
    let saved = Archive::read(&content.unwrap()).unwrap();
    let vector =
        |a: &Archive| a.entries().iter().find(|e| e.path == "assets/vectors/mark.svg").unwrap().bytes.clone();
    assert_eq!(vector(&saved), vector(&archive));
    let page = saved.entries().iter().find(|e| e.path == "pages/home.dsn").unwrap();
    assert!(String::from_utf8(page.bytes.clone()).unwrap().contains("geometry.size.width: 80"));
    app.data(id, DataPart::End { value: ReplyValue::None });
    assert_eq!(app.state("fileStatus"), Value::text("Archive saved"));
    assert_eq!(app.state("document"), document, "saving is not a document edit");
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "reopened.dsnpkg", saved.to_bytes());
    assert_document_content(&app.state("document"), &document);
    assert_eq!(app.state("selection"), Value::None);
    assert_eq!(app.state("draft"), Value::None);
}

#[test]
fn cancelled_failed_and_unreadable_file_actions_preserve_the_open_project() {
    let mut app = App::prototype();
    app.text("test/kept");
    app.click("controls/new");
    let document = app.state("document");
    let filename = app.state("filename");
    for part in [
        DataPart::Cancelled,
        DataPart::Error { kind: DataErrorKind::Unsupported, message: "picker unavailable".into() },
    ] {
        let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
        app.data(id, part);
        assert_eq!(app.state("document"), document);
        assert_eq!(app.state("filename"), filename);
        assert_eq!(app.state("fileBusy"), Value::Boolean(false));
    }
    assert_eq!(app.state("refusal"), Value::text("picker unavailable"));
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "broken.dsnpkg", vec![0, 255, 12]);
    assert_ne!(app.state("refusal"), Value::None);
    assert_eq!(app.state("document"), document);
    assert_eq!(app.state("filename"), filename);
    for part in
        [DataPart::Cancelled, DataPart::Error { kind: DataErrorKind::Denied, message: "write denied".into() }]
    {
        let Request::FileSave { id, .. } = app.file_request("save") else { panic!() };
        app.data(id, part);
        assert_eq!(app.state("document"), document);
        assert_eq!(app.state("fileBusy"), Value::Boolean(false));
        assert_ne!(app.state("fileStatus"), Value::text("Archive saved"));
    }
    assert_eq!(app.state("refusal"), Value::text("write denied"));
}

#[test]
fn a_parseable_design_with_checker_errors_remains_editable_and_serializable() {
    let mut app = App::prototype();
    let archive = opened_archive("page home\n\nthing root\n  geometry.size.width: ?\n");
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "unfinished.dsnpkg", archive.to_bytes());
    assert_ne!(app.state("document"), Value::None);
    let Value::List(diagnostics) = app.state("diagnostics") else { panic!() };
    assert!(diagnostics.iter().any(|d| field(d, "code") == Value::text("D6203")), "{diagnostics:?}");
    assert_eq!(app.state("refusal"), Value::None);
    for label in ["select", "pages/home.dsn#root"] {
        app.choose(label);
    }
    app.set_literal("geometry.size.width", "<length>", "42");
    let Request::FileSave { id, content, .. } = app.file_request("save") else { panic!() };
    let archive = Archive::read(&content.unwrap()).unwrap();
    let page = archive.entries().iter().find(|e| e.path == "pages/home.dsn").unwrap();
    assert!(String::from_utf8(page.bytes.clone()).unwrap().contains("geometry.size.width: 42"));
    app.data(id, DataPart::End { value: ReplyValue::None });
}

#[test]
fn opening_partial_parse_results_keeps_unparsed_bytes_and_the_engine_diagnostics() {
    let mut app = App::prototype();
    let mut entries = opened_archive("page home\n\nthing root\n").entries().to_vec();
    let broken = b"page unfinished\n\nthing {\n".to_vec();
    entries.push(Entry { path: "pages/unfinished.dsn".into(), bytes: broken.clone() });
    let archive = Archive::from_entries(entries).unwrap();
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "partial.dsnpkg", archive.to_bytes());
    assert_ne!(app.state("document"), Value::None);
    let Value::List(diagnostics) = app.state("parseDiagnostics") else { panic!() };
    assert!(!diagnostics.is_empty());
    assert!(diagnostics.iter().any(|d| field(d, "file") == Value::text("pages/unfinished.dsn")));
    for label in ["select", "pages/home.dsn#root"] {
        app.choose(label);
    }
    app.set_literal("geometry.size.width", "<length>", "90");
    assert_eq!(app.state("parseDiagnostics"), Value::List(diagnostics));
    let Request::FileSave { id, content, .. } = app.file_request("save") else { panic!() };
    let saved = Archive::read(&content.unwrap()).unwrap();
    assert_eq!(saved.entries().iter().find(|e| e.path == "pages/unfinished.dsn").unwrap().bytes, broken);
    let page = saved.entries().iter().find(|e| e.path == "pages/home.dsn").unwrap();
    assert!(String::from_utf8(page.bytes.clone()).unwrap().contains("geometry.size.width: 90"));
    app.data(id, DataPart::End { value: ReplyValue::None });
}

#[test]
fn commands_cannot_create_a_page_over_an_unparsed_file() {
    let mut app = App::prototype();
    let mut entries = opened_archive("page home\n\nthing root\n").entries().to_vec();
    entries
        .push(Entry { path: "pages/unfinished.dsn".into(), bytes: b"page unfinished\n\nthing {\n".to_vec() });
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "partial.dsnpkg", Archive::from_entries(entries).unwrap().to_bytes());
    let before = app.state("document");
    for label in ["create", "page", "<name>"] {
        app.choose(label);
    }
    app.text("unfinished");
    app.click("controls/submit");
    assert_ne!(app.state("refusal"), Value::None);
    assert_eq!(app.state("document"), before, "the readonly path refuses before replacing the document");
}

#[test]
fn the_last_successfully_saved_file_supplies_readonly_content_on_reopening() {
    let mut app = App::prototype();
    let mut entries = opened_archive("page home\n\nthing root\n").entries().to_vec();
    entries.push(Entry {
        path: "pages/unfinished.dsn".into(),
        bytes: b"page unfinished\n\nthing last-good\n  geometry.size.width: 10\n".to_vec(),
    });
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "complete.dsnpkg", Archive::from_entries(entries).unwrap().to_bytes());
    for label in ["open", "pages/unfinished.dsn", "select", "pages/unfinished.dsn#last-good"] {
        app.choose(label);
    }
    app.set_literal("geometry.size.width", "<length>", "80");
    let Request::FileSave { id, .. } = app.file_request("save") else { panic!() };
    app.data(id, DataPart::End { value: ReplyValue::None });
    let mut broken = opened_archive("page home\n\nthing root\n").entries().to_vec();
    broken
        .push(Entry { path: "pages/unfinished.dsn".into(), bytes: b"page unfinished\n\nthing {\n".to_vec() });
    let Request::FileOpen { id, .. } = app.file_request("open") else { panic!() };
    app.picked(id, "changed.dsnpkg", Archive::from_entries(broken).unwrap().to_bytes());
    let document = app.state("document");
    let page = field(&field(&document, "pages"), "unfinished");
    let Value::List(things) = field(&page, "things") else { panic!() };
    assert_eq!(field(&things[0], "name"), Value::text("last-good"));
    assert_eq!(
        field(&field(&field(&things[0], "properties"), "geometry.size.width"), "value"),
        Value::Number(80.0)
    );
    for label in ["open", "pages/unfinished.dsn", "select", "pages/unfinished.dsn#last-good"] {
        app.choose(label);
    }
    app.property("geometry.size.width");
    app.literal("<length>", "90");
    app.click("controls/finish");
    assert_ne!(app.state("refusal"), Value::None);
    assert_eq!(
        app.state("document"),
        document,
        "the last good file is readonly while the actual file is unparsed"
    );
}
