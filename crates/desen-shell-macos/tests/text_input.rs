//! The keyboard and the input methods against the real core, without
//! AppKit: presses named by the keys module and what the text input
//! client makes of an input method's calls reach a line input, and the
//! core's sessions come back into the client.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply};
use desen_frame::{
    ColorScheme, Contrast, Direction, InputKind, Insets, KeyPhase, Message, Modifiers, Point, PointerButton,
    PointerInput, PointerPhase, PointerType, Severity, TextInputSession, TextRange, Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell::host::{Core, Host, ShellRequest};
use desen_shell_macos::keys::{KeyFields, KeysDown, key_input};
use desen_shell_macos::runtime::environment::Readings;
use desen_shell_macos::runtime::load::Archives;
use desen_shell_macos::runtime::session::Session;
use desen_shell_macos::runtime::storage::DataDir;
use desen_shell_macos::text_input::{Range16, TextInputClient};

/// A package with one line input at the top left of the window.
const MANIFEST: &str =
    "desen 1\n\npackage test/field\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "thing home\n  geometry.position: relative\n  layout.child.shrink: 1\n  layout.flow: vertical\n  layout.distribution.alignment: stretch\n  layout.distribution.justification: start\n  layout.distribution.distribution: packed\n  geometry.size: fill\n\n  thing field\n    geometry.position: relative\n    geometry.size.height: fit\n    layout.child.shrink: 1\n    content.text.font: sans\n    content.text.weight: 400\n    content.text.alignment: start\n    content.text.vertical-alignment: top\n    content.text.wrapping: words\n    content.text.overflow: visible\n    content.text.fill: #1E1E1E\n    input.editable: true\n    input.keyboard-type: default\n    input.caret.width: 2\n    input.caret.color: #1E1E1E\n    input.placeholder-fill: #00000080\n    content.text.selection.color: #0D99FF40\n    interaction.focus.focusable: auto\n    geometry.size.width: 300\n    layout.distribution.padding: 4\n    content.text.size: 14\n    input.type: line\n    input.value: $text\n    state.local: { $text: text = \"\" }\n";

/// Inside the field.
const FIELD: (f32, f32) = (100.0, 12.0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("desen-macos-text-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Shared(Rc<RefCell<Engine>>);

impl Core for Shared {
    fn send(&mut self, message: Message) -> Reply {
        self.0.borrow_mut().send(message)
    }
}

/// The one-field package in a 1280 × 800 point window behind a session,
/// with the text input client the view keeps.
struct App {
    session: Session,
    client: TextInputClient,
    keys: KeysDown,
    requests: Vec<ShellRequest>,
    /// Every input sent.
    sent: Vec<InputKind>,
    t: f64,
    _data: TempDir,
}

impl App {
    /// Launches and focuses the field.
    fn with_focused_field(name: &str) -> App {
        let data = TempDir::new(name);
        let entries = [("package.dsn", MANIFEST), ("screens/home.dsn", HOME)]
            .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() });
        let archive = Archive::from_entries(entries.to_vec()).unwrap().to_bytes();
        let engine = Rc::new(RefCell::new(Engine::new()));
        let host = Host::new(Box::new(Shared(engine)), Box::new(Renderer::new()), Box::new(Renderer::new()));
        let archives = Archives { given: Some(archive), bundled: None };
        let mut session = Session::with_host(host, 1.0, archives, DataDir::new(data.0.clone()));
        session.set_readings(
            2.0,
            Readings {
                viewport: Viewport {
                    width: 1280.0,
                    height: 800.0,
                    safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
                },
                density: 1.0,
                color_scheme: ColorScheme::Light,
                locale: "en-US".into(),
                direction: Direction::Ltr,
                time_zone: "UTC".into(),
                reduced_motion: false,
                reduced_transparency: false,
                contrast: Contrast::Standard,
                window_focused: true,
                fullscreen: false,
                suspended: false,
            },
        );
        assert!(session.launch(2.0, 7));
        let mut app = App {
            session,
            client: TextInputClient::new(),
            keys: KeysDown::new(),
            requests: Vec::new(),
            sent: Vec::new(),
            t: 3.0,
            _data: data,
        };
        app.tick();
        app.click(FIELD.0, FIELD.1);
        assert!(app.client.uses_input_method(), "the field's session is open: {:?}", app.client.session());
        app
    }

    /// A tick; its text-input sessions go to the client, as the view
    /// applies them.
    fn tick(&mut self) {
        self.t += 16.0;
        let ticked = self.session.tick(self.t);
        let errors: Vec<_> = ticked.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        for request in ticked.requests {
            if let ShellRequest::TextInput(session) = &request {
                self.client.apply(session);
            }
            self.requests.push(request);
        }
    }

    fn send(&mut self, inputs: Vec<InputKind>) {
        for input in inputs {
            self.t += 1.0;
            self.sent.push(input.clone());
            self.session.input(self.t, input).unwrap();
        }
    }

    fn click(&mut self, x: f32, y: f32) {
        for kind in [PointerPhase::Move, PointerPhase::Down, PointerPhase::Up] {
            let button = (kind != PointerPhase::Move).then_some(PointerButton::Primary);
            let buttons = if kind == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() };
            self.send(vec![InputKind::Pointer(PointerInput {
                kind,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button,
                buttons,
                position: Point { x, y },
                pressure: 0.0,
                modifiers: Modifiers::default(),
            })]);
        }
        self.tick();
    }

    /// A press and release as the view handles them while the input method
    /// has presses: `method` is what the input method does with it.
    fn press(&mut self, fields: KeyFields, method: impl FnOnce(&mut TextInputClient) -> Vec<InputKind>) {
        let input = key_input(&fields, KeyPhase::Down);
        self.client.begin_press(input);
        let during = method(&mut self.client);
        let pressed = self.client.end_press();
        if let Some(sent) = &pressed.sent {
            self.keys.pressed(fields.key_code, sent);
        }
        self.send(during);
        self.send(pressed.inputs);
        let up = self.keys.released(fields.key_code, Modifiers::default());
        self.send(up.into_iter().map(InputKind::Key).collect());
        self.tick();
    }

    fn session(&self) -> &TextInputSession {
        self.client.session().expect("the field has focus")
    }
}

fn key(code: u16, characters: &str) -> KeyFields {
    KeyFields {
        key_code: code,
        characters: characters.into(),
        unmodified: characters.into(),
        ignoring: characters.into(),
        modifier_flags: 0,
        repeat: false,
    }
}

#[test]
fn typed_presses_and_commands_edit_the_field() {
    let mut app = App::with_focused_field("typed");
    app.press(key(0x04, "h"), |c| c.insert_text("h", None));
    app.press(key(0x22, "i"), |c| c.insert_text("i", None));
    app.press(key(0x07, "x"), |c| c.insert_text("x", None));
    assert_eq!(app.session().value, "hix");
    // Backspace is a command: the key goes without text and the core's
    // text editing deletes (schema/03 I3).
    app.press(key(0x33, "\u{7f}"), |c| {
        c.do_command();
        Vec::new()
    });
    assert_eq!(app.session().value, "hi");
    // ArrowLeft moves the caret; the character viewer inserts there.
    app.press(key(0x7B, "\u{F702}"), |c| {
        c.do_command();
        Vec::new()
    });
    assert_eq!(app.session().selection, TextRange { start: 1, end: 1 });
    let inserted = app.client.insert_text("😀", None);
    app.send(inserted);
    app.tick();
    assert_eq!(app.session().value, "h😀i");
    assert_eq!(app.client.selected_range(), Some(Range16::caret(3)), "UTF-16 units");
}

#[test]
fn a_composition_shows_as_a_preedit_until_it_is_committed() {
    let mut app = App::with_focused_field("compose");
    app.press(key(0x04, "h"), |c| c.insert_text("h", None));
    // A kana input method: two presses compose, Return commits.
    app.press(key(0x28, "k"), |c| c.set_marked_text("k", Range16::caret(1), None));
    app.press(key(0x00, "a"), |c| c.set_marked_text("か", Range16::caret(1), None));
    assert_eq!(app.session().value, "hか");
    assert_eq!(app.session().preedit, Some(TextRange { start: 1, end: 2 }));
    assert_eq!(app.client.marked_range(), Some(Range16::new(1, 2)));
    app.press(key(0x24, "\r"), |c| c.insert_text("書", None));
    assert_eq!(app.session().value, "h書");
    assert_eq!(app.session().preedit, None);
    assert_eq!(app.client.marked_range(), None);
    // The composition's presses never reached the core as keys; the
    // first press did.
    let keys: Vec<&str> = app
        .sent
        .iter()
        .filter_map(|i| match i {
            InputKind::Key(k) if k.kind == KeyPhase::Down => Some(k.key.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(keys, ["h"]);
    assert!(
        app.requests.iter().any(|r| matches!(r, ShellRequest::TextInput(s) if s.value == "hk")),
        "the preedit showed"
    );
    // Escape during a composition cancels it; the value is untouched.
    app.press(key(0x28, "k"), |c| c.set_marked_text("k", Range16::caret(1), None));
    app.press(key(0x35, "\u{1b}"), |c| c.set_marked_text("", Range16::caret(0), None));
    assert_eq!(app.session().value, "h書");
    assert_eq!(app.session().preedit, None);
}
