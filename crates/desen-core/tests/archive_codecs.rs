//! File-set codecs are ordinary checked calls and typed editor choices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::base::archive::{Archive, Entry};
use desen_core::editor::{Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::parse_package;
use desen_core::value::Value;
use desen_frame::{Launch, Load, Message, MessageBody};

fn package(source: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/codec\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                .to_vec(),
        ),
        ("pages/home.dsn".into(), source.as_bytes().to_vec()),
        (
            "assets/vectors/mark.svg".into(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><path d=\"M0 0L10 10\"/></svg>"
                .to_vec(),
        ),
    ]
}

#[test]
fn an_ordinary_design_archives_and_reopens_its_actual_loaded_files() {
    let files = package(
        r#"page home

thing home
  state.local: { $archive: any, $decoded: any, $valid = false }
  lifecycle.mount: [
    set $archive = archive-files(self.data.package.files, "chosen.dsnpkg"),
    set $decoded = unarchive-files($archive),
    if $decoded != none then set $valid = count(check(parse-package($decoded).document).diagnostics) == 0,
  ]
  structure.screen: true
"#,
    );
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "ordinary calls are checked: {diagnostics:?}");
    let archive =
        Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
            .unwrap();
    let bytes = archive.to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 0.0,
        body: MessageBody::Load(Load { archive: bytes.clone(), hash: None, bindings: None }),
    }) else {
        panic!()
    };
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    engine.send(Message {
        t: 0.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 16.0, body: MessageBody::Tick }) else { panic!() };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let root = "screens/home.dsn#home";
    assert_eq!(engine.state(root, "valid"), Some(Value::Boolean(true)));
    let Some(Value::File(actual)) = engine.state(root, "archive") else { panic!() };
    assert_eq!(actual.bytes().unwrap(), bytes);
    let Some(Value::Record(decoded)) = engine.state(root, "decoded") else { panic!() };
    assert_eq!(decoded.len(), archive.entries().len());
    let Some(Value::File(vector)) = decoded.get("assets/vectors/mark.svg") else { panic!() };
    assert_eq!(
        vector.bytes().unwrap(),
        archive.entries().iter().find(|e| e.path.ends_with("mark.svg")).unwrap().bytes
    );
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label);
    assert!(choice.is_some(), "the shared typed builder must offer {label}: {choices:?}");
    editor.choose_value(draft, &choice.unwrap().pick).unwrap()
}

#[test]
fn archive_functions_are_constructed_by_the_existing_typed_call_form() {
    let files =
        package("page home\n\nthing home\n  state.local: { $archive: any }\n  structure.screen: true\n");
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let root = ThingRef { page: Page::new("home"), path: vec!["home".into()] };
    let mut draft = editor.begin_value(&LineRef::new(&root, "lifecycle.mount")).unwrap();
    for label in
        ["<set>", "$archive", "<call>", "archive-files", "add item", "<record>", "finish", "add item"]
    {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == "<text>").unwrap();
    let Pick::Input(input) = &choice.pick else { panic!() };
    draft = editor.complete_value_input(&draft, input, "chosen.dsnpkg").unwrap();
    draft = choose(&editor, &draft, "finish");
    let command = editor.finish_value(&draft).unwrap();
    let after = editor.apply(&command).unwrap();
    assert!(after.errors().is_empty(), "{:?}", after.errors());
    let mut draft = after.begin_value(&LineRef::new(&root, "lifecycle.mount")).unwrap();
    for label in ["<set>", "$archive", "<call>"] {
        draft = choose(&after, &draft, label);
    }
    let choices = after.options(&Query::ValuePart(draft));
    assert!(choices.iter().any(|c| c.label == "unarchive-files"), "{choices:?}");
}
