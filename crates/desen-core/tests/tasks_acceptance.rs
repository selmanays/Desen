//! Whole Tasks trial acceptance through ordinary shell messages and CPU paint.
//! The package is loaded unchanged; only the app's binding file is swapped.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::{self, Json};
use desen_core::engine::{Engine, Reply};
use desen_core::value::Value;
use desen_frame::{
    HttpBody, HttpMethod, HttpRequest, Input, InputKind, Launch, Load, Message, MessageBody, Modifiers,
    NetworkFailure, Point, PointerButton, PointerInput, PointerPhase, PointerType, Request, Response,
    ResponsePart, TextEvent, TextRange, TickOutput,
};
use desen_render_cpu::Renderer;
use std::path::Path;

const ROOT: &str = "screens/tasks-app.dsn#tasks-app";

struct Snapshot {
    output: TickOutput,
    pixels: Vec<u8>,
}
struct App {
    engine: Engine,
    renderer: Renderer,
    pixels: Vec<u8>,
    time: f64,
    input: u64,
    trace: Vec<Snapshot>,
}
impl App {
    fn start(binding: &str) -> (Self, TickOutput) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks");
        let archive = Archive::from_entries(
            ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"]
                .into_iter()
                .map(|path| Entry {
                    path: path.into(),
                    bytes: std::fs::read(base.join("tasks.desen").join(path)).unwrap(),
                })
                .collect(),
        )
        .unwrap()
        .to_bytes();
        let mut app = Self {
            engine: Engine::new(),
            renderer: Renderer::new(),
            pixels: Vec::new(),
            time: 0.0,
            input: 0,
            trace: Vec::new(),
        };
        let Reply::Load(result) = app.engine.send(Message {
            t: 0.0,
            body: MessageBody::Load(Load {
                archive,
                hash: None,
                bindings: Some(std::fs::read(base.join(binding)).unwrap()),
            }),
        }) else {
            panic!()
        };
        assert!(result.ok, "the unchanged Tasks package must load: {:?}", result.diagnostics);
        app.send(MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }));
        let out = app.tick();
        assert!(out.frame.is_some(), "the loaded package paints its initial screen");
        assert!(app.renderer.glyph_count() > 0, "authored typography produces actual glyph resources");
        (app, out)
    }
    fn send(&mut self, body: MessageBody) {
        self.time += 1.0;
        self.engine.send(Message { t: self.time, body });
    }
    fn tick(&mut self) -> TickOutput {
        self.time += 1.0;
        let Reply::Tick(out) = self.engine.send(Message { t: self.time, body: MessageBody::Tick }) else {
            panic!()
        };
        assert!(out.diagnostics.is_empty(), "unexpected trial diagnostics: {:?}", out.diagnostics);
        if let Some(frame) = &out.frame {
            self.pixels.resize(frame.size.width as usize * frame.size.height as usize * 4, 0);
            let report = self.renderer.render(frame, &mut self.pixels).unwrap();
            assert!(report.skipped.is_empty(), "{report:?}");
        }
        self.trace.push(Snapshot { output: (*out).clone(), pixels: self.pixels.clone() });
        *out
    }
    fn state(&mut self, name: &str) -> Value {
        self.engine.state(ROOT, name).unwrap()
    }
    fn visible(&self, name: &str, expected: bool) {
        assert_eq!(self.engine.find(&format!("{ROOT}/{name}")).is_some(), expected, "mounted {name}");
    }
    fn status(&self, status: &str) {
        for name in ["loading", "empty", "failed", "list"] {
            self.visible(name, name == status);
        }
    }
    fn input(&mut self, kind: InputKind) {
        self.input += 1;
        self.send(MessageBody::Input(Input { id: self.input, kind }));
    }
    fn click(&mut self, name: &str) -> TickOutput {
        let thing = self.engine.find(&format!("{ROOT}/{name}")).unwrap();
        let bounds = self.engine.bounds(thing).unwrap();
        assert!(bounds.width > 0.0 && bounds.height > 0.0, "actual hit geometry for {name}: {bounds:?}");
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
            if phase == PointerPhase::Down {
                self.tick();
            }
        }
        self.tick()
    }
    fn title(&mut self, text: &str) -> TickOutput {
        self.click("form/title");
        let Value::Text(old) = self.state("title") else { panic!() };
        self.input(InputKind::Text(TextEvent::Replace {
            range: TextRange { start: 0, end: old.chars().count() as u32 },
            text: text.into(),
        }));
        self.tick()
    }
    fn respond(&mut self, id: u64, part: ResponsePart) -> TickOutput {
        self.send(MessageBody::Response(Response { request: id, part }));
        self.tick()
    }
    fn answer(&mut self, id: u64, status: u16, bytes: &[u8]) -> TickOutput {
        self.respond(id, ResponsePart::Head { status, headers: Vec::new() });
        let middle = bytes.len() / 2;
        self.respond(id, ResponsePart::Chunk { bytes: bytes[..middle].to_vec() });
        self.respond(id, ResponsePart::Chunk { bytes: bytes[middle..].to_vec() });
        self.respond(id, ResponsePart::End)
    }
    fn rows(&self) -> usize {
        self.engine
            .pipeline()
            .things()
            .filter(|&thing| {
                self.engine.identity(thing).is_some_and(|name| name.starts_with(&format!("{ROOT}/list/row")))
            })
            .count()
    }
}

fn http(out: &TickOutput) -> Vec<HttpRequest> {
    out.requests
        .iter()
        .filter_map(|r| if let Request::Http(request) = r { Some(request.clone()) } else { None })
        .collect()
}
fn one(out: &TickOutput, method: HttpMethod) -> HttpRequest {
    let requests = http(out);
    assert_eq!(requests.len(), 1, "{requests:?}");
    let request = requests.into_iter().next().unwrap();
    assert_eq!(request.method, method);
    assert_eq!(request.url, "http://127.0.0.1:8000/api/tasks");
    request
}

fn button_name(out: &TickOutput, expected: &str) {
    let semantics = out.semantics.as_ref().expect("the Add button's presentation changed");
    let button = semantics
        .add
        .iter()
        .chain(&semantics.update)
        .find(|node| node.id == format!("{ROOT}/form/add"))
        .expect("the Add button's semantics follows its authored label");
    assert_eq!(button.name, expected);
}
struct Backend {
    alternative: bool,
    titles: Vec<String>,
}
impl Backend {
    fn answer(&mut self, request: &HttpRequest) -> (u16, Vec<u8>) {
        let (status, value) = match request.method {
            HttpMethod::Get => {
                assert!(request.body.is_none());
                let list = Json::Array(
                    self.titles
                        .iter()
                        .enumerate()
                        .map(|(index, title)| {
                            Json::Object(vec![
                                ("id".into(), Json::String((index + 1).to_string())),
                                ("title".into(), Json::String(title.clone())),
                                ("created_at".into(), Json::String("2026-09-30T12:00:00Z".into())),
                            ])
                        })
                        .collect(),
                );
                (200, if self.alternative { list } else { Json::Object(vec![("data".into(), list)]) })
            }
            HttpMethod::Post => {
                let Some(HttpBody::Bytes(bytes)) = &request.body else { panic!("JSON body required") };
                let json = json::parse_bytes(bytes).unwrap();
                let Some(Json::String(title)) = json.get("title") else { panic!("title required") };
                assert!(!title.is_empty());
                if self.titles.contains(title) {
                    (
                        if self.alternative { 400 } else { 409 },
                        Json::Object(vec![(
                            "message".into(),
                            Json::String("A task with this title already exists.".into()),
                        )]),
                    )
                } else {
                    self.titles.push(title.clone());
                    let result =
                        Json::Object(vec![("id".into(), Json::String(self.titles.len().to_string()))]);
                    (201, if self.alternative { result } else { Json::Object(vec![("data".into(), result)]) })
                }
            }
            other => panic!("unexpected method {other:?}"),
        };
        let mut text = String::new();
        json::write(&value, &mut text);
        (status, text.into_bytes())
    }
    fn respond(&mut self, app: &mut App, request: &HttpRequest) -> TickOutput {
        let (status, bytes) = self.answer(request);
        app.answer(request.id, status, &bytes)
    }
}

fn run_case(binding: &str, alternative: bool) -> Vec<Snapshot> {
    let (mut app, initial) = App::start(binding);
    let mut backend = Backend { alternative, titles: Vec::new() };
    app.status("loading");
    button_name(&initial, "Add");
    let first = one(&initial, HttpMethod::Get);
    app.respond(first.id, ResponsePart::Error { reason: NetworkFailure::Network });
    app.status("failed");
    let retry = one(&app.click("failed/retry"), HttpMethod::Get);
    assert_ne!(retry.id, first.id);
    app.status("loading");
    backend.respond(&mut app, &retry);
    app.status("empty");
    assert!(http(&app.click("form/add")).is_empty(), "blank title sends nothing");
    app.visible("message", true);
    assert_eq!(app.state("tried"), Value::Boolean(true));
    app.title("   ");
    assert!(http(&app.click("form/add")).is_empty(), "whitespace also sends nothing");
    app.visible("message", true);
    app.title("  Buy milk  ");
    assert_eq!(app.state("title"), Value::text("  Buy milk  "));
    app.visible("message", false);
    let creating = app.click("form/add");
    button_name(&creating, "Adding…");
    let create = one(&creating, HttpMethod::Post);
    assert_eq!(create.body, Some(HttpBody::Bytes(br#"{"title":"Buy milk"}"#.to_vec())));
    assert!(!app.state("saving").is_none());
    assert!(http(&app.click("form/add")).is_empty(), "disabled add cannot invoke again");
    app.title("attempt during save");
    assert_eq!(app.state("title"), Value::text("  Buy milk  "), "readonly preserves the entered title");
    let failed = app.answer(create.id, 500, br#"{"message":"The server is busy."}"#);
    button_name(&failed, "Add");
    let failed_refresh = one(&failed, HttpMethod::Get);
    assert_eq!(app.state("failure"), Value::text("The task could not be added."));
    assert_eq!(app.state("title"), Value::text("  Buy milk  "));
    assert_eq!(app.state("saving"), Value::None);
    app.visible("message", true);
    backend.respond(&mut app, &failed_refresh);
    app.status("empty");
    let retried = app.click("form/add");
    button_name(&retried, "Adding…");
    let create = one(&retried, HttpMethod::Post);
    assert_eq!(app.state("failure"), Value::None);
    let completed = backend.respond(&mut app, &create);
    button_name(&completed, "Add");
    let refreshed = one(&completed, HttpMethod::Get);
    assert_eq!(app.state("title"), Value::text(""));
    assert_eq!(app.state("saving"), Value::None);
    assert_eq!(app.state("tried"), Value::Boolean(false));
    backend.respond(&mut app, &refreshed);
    app.status("list");
    assert_eq!(app.rows(), 1);
    app.title("Buy milk");
    let duplicate = one(&app.click("form/add"), HttpMethod::Post);
    let duplicate_refresh = one(&backend.respond(&mut app, &duplicate), HttpMethod::Get);
    assert_eq!(app.state("failure"), Value::text("This task is already on the list."));
    assert_eq!(app.state("title"), Value::text("Buy milk"));
    assert_eq!(app.state("saving"), Value::None);
    app.visible("message", true);
    backend.respond(&mut app, &duplicate_refresh);
    assert_eq!(app.rows(), 1);
    app.title("Call Ada");
    let second = one(&app.click("form/add"), HttpMethod::Post);
    assert_eq!(app.state("failure"), Value::None);
    let second_refresh = one(&backend.respond(&mut app, &second), HttpMethod::Get);
    backend.respond(&mut app, &second_refresh);
    app.status("list");
    assert_eq!(app.rows(), 2);
    assert_eq!(app.state("title"), Value::text(""));
    app.visible("message", false);
    assert!(http(&app.tick()).is_empty(), "the final state does not invent another fetch");
    app.trace
}

#[test]
fn the_tasks_trial_is_backend_independent_through_real_inputs_and_cpu_frames() {
    let main = run_case("bindings.json", false);
    let alternative = run_case("bindings-alt.json", true);
    assert_eq!(main.len(), alternative.len());
    for (index, (main, alternative)) in main.iter().zip(alternative.iter()).enumerate() {
        assert!(main.output == alternative.output, "observable TickOutput differs at step {index}");
        assert!(main.pixels == alternative.pixels, "CPU pixels differ at step {index}");
    }
}
