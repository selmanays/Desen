//! Structured drafts preserve expression nodes and runtime dependencies.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
use desen_core::schema::Leaf;
use desen_core::syntax::parse_package;
use desen_core::value::Value;

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/container-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $count = 1, $flag = false, $tag: on | off = off }\n  interaction.pointer.click: [increment $count, toggle $flag, set $tag = on]\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let pick = &choices
        .iter()
        .find(|choice| choice.label == label)
        .unwrap_or_else(|| panic!("{label}: {choices:?}"))
        .pick;
    editor.choose_value(draft, pick).unwrap()
}

fn number(editor: &Editor, draft: &ValueDraft, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|choice| choice.label == "<number>").unwrap().pick else {
        panic!()
    };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn draft(editor: &Editor, key: &str) -> ValueDraft {
    editor
        .begin_value(&LineRef::new(&ThingRef { page: Page::new("home"), path: vec!["home".into()] }, key))
        .unwrap()
}

fn verify(editor: &Editor, draft: &ValueDraft, path: &str, before: Value, after: Value) {
    let command = editor.finish_value(draft).unwrap();
    assert!(matches!(command, Command::Set(_, _)));
    let edited = editor.apply(&command).unwrap();
    assert!(edited.errors().is_empty(), "{:?}", edited.errors());
    let mut runtime = Runtime::new(edited.document()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    let leaf = Leaf::of(path).unwrap();
    assert_eq!(runtime.leaf(&mut host, root, leaf), before, "constructed values evaluate their children");
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        root,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.leaf(&mut host, root, leaf), after, "nested state reads remain reactive");
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn a_constructed_list_evaluates_and_tracks_its_lexical_item() {
    let editor = editor();
    let draft = draft(&editor, "identity.tags");
    let draft = choose(&editor, &draft, "<list>");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "$tag");
    let draft = choose(&editor, &draft, "finish");
    verify(
        &editor,
        &draft,
        "identity.tags",
        Value::list(vec![Value::symbol("off")]),
        Value::list(vec![Value::symbol("on")]),
    );
}

#[test]
fn a_constructed_record_evaluates_and_tracks_its_conditional_field() {
    let editor = editor();
    let draft = draft(&editor, "scroll.offset");
    let draft = choose(&editor, &draft, "<record>");
    let draft = choose(&editor, &draft, "x");
    let draft = choose(&editor, &draft, "<conditional>");
    let draft = choose(&editor, &draft, "$flag");
    let draft = choose(&editor, &draft, "$count");
    let draft = number(&editor, &draft, "0");
    let draft = choose(&editor, &draft, "y");
    let draft = number(&editor, &draft, "1");
    let draft = choose(&editor, &draft, "finish");
    let point = |x| {
        Value::record(
            [("x".into(), Value::Number(x)), ("y".into(), Value::Number(1.0))].into_iter().collect(),
        )
    };
    verify(&editor, &draft, "scroll.offset", point(0.0), point(2.0));
}
