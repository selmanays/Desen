//! The H0 console consumes real displayed options and exports only after an
//! explicit act. These tests run the public executable with ordinary stdin.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "../../desen-core/tests/support/environment.rs"]
mod test_host;

static NEXT: AtomicUsize = AtomicUsize::new(0);
const VECTOR: &[u8] =
    b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><path d=\"M0 0L10 10\"/></svg>";

struct Console {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    root: PathBuf,
    transcript: String,
}

impl Console {
    fn new() -> Self {
        Self::with_home(
            "pages/home.dsn",
            "page home\n\nthing home\n  state.local: { $amount = 3 }\n  structure.screen: true\n",
        )
    }

    fn with_home(path: &str, source: &str) -> Self {
        Self::with_assets(path, source, &[])
    }

    fn with_assets(path: &str, source: &str, assets: &[(&str, &[u8])]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "desen-choose-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("seed/pages")).unwrap();
        std::fs::create_dir_all(root.join("seed/assets/vectors")).unwrap();
        std::fs::write(
            root.join("seed/package.dsn"),
            "desen 1\n\npackage test/console\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        )
        .unwrap();
        let home = root.join("seed").join(path);
        std::fs::create_dir_all(home.parent().unwrap()).unwrap();
        std::fs::write(home, source).unwrap();
        std::fs::write(root.join("seed/assets/vectors/probe.svg"), VECTOR).unwrap();
        for (path, bytes) in assets {
            let file = root.join("seed").join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_desen"))
            .arg("choose")
            .arg("--package")
            .arg(root.join("seed"))
            .arg("--output")
            .arg(root.join("export"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            root,
            transcript: String::new(),
        }
    }

    fn until(&mut self, prompt: &str) -> String {
        let mut block = String::new();
        loop {
            let mut line = String::new();
            let read = self.output.read_line(&mut line).unwrap();
            if read == 0 {
                let mut error = String::new();
                self.child.stderr.as_mut().unwrap().read_to_string(&mut error).unwrap();
                panic!("expected {prompt}; stderr: {error}; output: {}{block}", self.transcript);
            }
            self.transcript.push_str(&line);
            block.push_str(&line);
            if line.trim_end() == prompt {
                return block;
            }
        }
    }

    fn send(&mut self, text: &str) {
        writeln!(self.input, "{text}").unwrap();
        self.input.flush().unwrap();
    }

    fn choose(&mut self, label: &str) {
        let block = self.until("number>");
        let number = block
            .lines()
            .filter_map(|line| line.split_once(". "))
            .find_map(|(number, text)| (text == label).then_some(number))
            .unwrap_or_else(|| panic!("no displayed option {label} in {block}"));
        self.send(number);
    }

    fn choose_prefix(&mut self, prefix: &str) {
        let block = self.until("number>");
        let number = block
            .lines()
            .filter_map(|line| line.split_once(". "))
            .find_map(|(number, text)| text.starts_with(prefix).then_some(number))
            .unwrap_or_else(|| panic!("no displayed option starting {prefix} in {block}"));
        self.send(number);
    }

    fn literal(&mut self, text: &str) {
        self.until("text>");
        self.send(text);
    }

    fn select_home(&mut self) {
        self.choose("select");
        self.choose("pages/home.dsn#home");
    }

    fn finish(&mut self) -> String {
        self.output.read_to_string(&mut self.transcript).unwrap();
        let status = self.child.wait().unwrap();
        let mut error = String::new();
        self.child.stderr.as_mut().unwrap().read_to_string(&mut error).unwrap();
        assert!(status.success(), "{status}: {error}\n{}", self.transcript);
        self.transcript.clone()
    }

    fn exported(&self) -> String {
        std::fs::read_to_string(self.root.join("export/pages/home.dsn")).unwrap()
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_numbered_operator_draft_executes_after_export_and_preserves_assets() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("interaction.*");
    console.choose("interaction.pointer.*");
    console.choose("interaction.pointer.click");
    console.choose("<set>");
    console.choose("$amount");
    console.choose("<+>");
    console.choose("<negate>");
    console.choose("$amount");
    console.choose("<number>");
    console.literal("2");
    console.choose("Apply completed value");
    console.choose("Export");
    let report = console.finish();
    assert!(console.exported().contains("interaction.pointer.click: set $amount = -$amount + 2"));
    assert_eq!(std::fs::read(console.root.join("export/assets/vectors/probe.svg")).unwrap(), VECTOR);
    assert!(report.contains("code=0") && report.contains("refused=0"), "{report}");
    use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let files: Vec<_> = desen_core::base::archive::read_folder(&console.root.join("export"))
        .unwrap()
        .files
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect();
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let mut runtime = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        root,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.state(&mut host, root, "amount"), Some(desen_core::value::Value::Number(-1.0)));
}

#[test]
fn cancelling_a_partial_draft_exports_the_original_document() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("appearance.*");
    console.choose("appearance.fill.*");
    console.choose("appearance.fill.color");
    console.choose("<conditional>");
    console.choose("Cancel");
    console.choose("Export");
    console.finish();
    let original = std::fs::read_to_string(console.root.join("seed/pages/home.dsn")).unwrap();
    assert_eq!(console.exported(), original);
}

#[test]
fn source_text_is_refused_in_a_numeric_input_without_losing_the_draft() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("geometry.*");
    console.choose("geometry.position.*");
    console.choose("geometry.position.x");
    console.choose("<length>");
    console.literal("set $amount = 9");
    console.choose("<length>");
    console.literal("17");
    console.choose("Apply completed value");
    console.choose("Export");
    let report = console.finish();
    assert!(report.contains("refused=1"), "{report}");
    assert!(console.exported().contains("geometry.position.x: 17"));
    assert!(!console.exported().contains("$amount = 9"));
}

#[test]
fn both_canvas_coordinates_are_updated_through_separate_core_commands() {
    let mut console = Console::new();
    console.select_home();
    console.choose("place");
    console.choose("pages/home.dsn#home");
    console.choose("X");
    console.choose("<number>");
    console.literal("120");
    console.choose("Apply completed command");
    console.choose("place");
    console.choose("pages/home.dsn#home");
    console.choose("Y");
    console.choose("<number>");
    console.literal("240");
    console.choose("Apply completed command");
    console.choose("Export");
    console.finish();
    assert!(
        console.exported().contains("placements: { home: { x: 120, y: 240 } }"),
        "{}",
        console.exported()
    );
}

#[test]
fn quitting_and_cancelling_a_coordinate_do_not_write_a_package() {
    let mut console = Console::new();
    console.select_home();
    console.choose("place");
    console.choose("pages/home.dsn#home");
    console.choose("X");
    console.choose("<number>");
    console.literal("120");
    console.choose("Cancel");
    console.choose("Quit");
    console.finish();
    assert!(!console.root.join("export").exists());
}

#[test]
fn exporting_an_imported_screen_keeps_only_its_canonical_page_and_the_assets() {
    let mut console = Console::with_home("screens/home.dsn", "thing home\n");
    console.choose("Export");
    console.finish();
    assert!(!console.root.join("export/screens/home.dsn").exists());
    assert!(console.exported().contains("structure.screen: true"));
    assert_eq!(std::fs::read(console.root.join("export/assets/vectors/probe.svg")).unwrap(), VECTOR);
    let files: Vec<_> = desen_core::base::archive::read_folder(&console.root.join("export"))
        .unwrap()
        .files
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect();
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
}

#[test]
fn either_coordinate_can_change_while_the_other_keeps_its_existing_value() {
    for (axis, value, expected) in [("X", "180", "x: 180, y: 240"), ("Y", "300", "x: 120, y: 300")] {
        let mut console = Console::with_home(
            "pages/home.dsn",
            "page home\n  placements: { home: { x: 120, y: 240 } }\n\nthing home\n  structure.screen: true\n",
        );
        console.select_home();
        console.choose("place");
        console.choose("pages/home.dsn#home");
        console.choose(axis);
        console.choose("<number>");
        console.literal("999");
        console.choose("Cancel");
        console.choose("place");
        console.choose("pages/home.dsn#home");
        console.choose(axis);
        console.choose("<number>");
        console.literal(value);
        console.choose("Apply completed command");
        console.choose("Export");
        let report = console.finish();
        assert!(report.contains("commands=2, refused=0"), "{report}");
        assert!(console.exported().contains(expected), "{}", console.exported());
    }
}

#[test]
fn loaded_font_families_are_offered_and_exported_with_their_faces() {
    let font = include_bytes!("../../desen-core/fonts/google-sans.ttf");
    let mut console = Console::with_assets(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n",
        &[("assets/fonts/brand/400.ttf", font)],
    );
    console.select_home();
    console.choose("set");
    console.choose("content.*");
    console.choose("content.text.*");
    console.choose("content.text.font");
    console.choose("brand");
    console.choose("Apply completed value");
    console.choose("Export");
    let report = console.finish();
    assert!(console.exported().contains("content.text.font: brand"));
    assert_eq!(std::fs::read(console.root.join("export/assets/fonts/brand/400.ttf")).unwrap(), font);
    assert!(report.contains("code=0") && report.contains("refused=0"), "{report}");
}

#[test]
fn a_numbered_handler_key_continues_to_one_completed_value_command() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("interaction.*");
    console.choose("interaction.keyboard.*");
    console.choose_prefix("interaction.keyboard.key");
    console.choose("<text>");
    console.literal("Enter");
    console.choose("press");
    console.choose("<set>");
    console.choose("$amount");
    console.choose("<number>");
    console.literal("4");
    console.choose("Apply completed value");
    console.choose("Export");
    let report = console.finish();
    assert!(
        console.exported().contains("interaction.keyboard.key(\"Enter\", press): set $amount = 4"),
        "{}",
        console.exported()
    );
    assert!(report.contains("commands=2, refused=0"), "{report}");
    let files = desen_core::base::archive::read_folder(&console.root.join("export"))
        .unwrap()
        .files
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
}

#[test]
fn cancelling_a_handler_key_writes_no_line() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("interaction.*");
    console.choose("interaction.keyboard.*");
    console.choose_prefix("interaction.keyboard.key");
    console.choose("<text>");
    console.literal("Enter");
    console.choose("Cancel");
    console.choose("Export");
    let report = console.finish();
    let original = std::fs::read_to_string(console.root.join("seed/pages/home.dsn")).unwrap();
    assert_eq!(console.exported(), original);
    assert!(report.contains("commands=1, refused=0"), "{report}");
}

#[test]
fn a_draft_steps_back_to_its_previous_question_and_the_first_one_has_no_step_back() {
    let mut console = Console::new();
    console.select_home();
    console.choose("set");
    console.choose("interaction.*");
    console.choose("interaction.pointer.*");
    console.choose("interaction.pointer.click");
    let first = console.until("number>");
    assert!(!first.contains("b. Back"), "{first}");
    let number = first
        .lines()
        .filter_map(|line| line.split_once(". "))
        .find_map(|(number, text)| (text == "<set>").then_some(number))
        .unwrap_or_else(|| panic!("no <set> in {first}"));
    console.send(number);
    let second = console.until("number>");
    assert!(second.contains("b. Back") && second.contains("$amount"), "{second}");
    console.send("b");
    let again = console.until("number>");
    assert!(again.contains("<set>") && !again.contains("b. Back"), "{again}");
    console.send("0");
    console.choose("Quit");
    console.finish();
}
