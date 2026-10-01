//! Callable initializers use the ordinary signatures and scoped value draft.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::runtime::{LaunchOptions, NoHost, Runtime};
use desen_core::syntax::{format_package, parse_value};
use desen_core::value::Value;

fn editor() -> Editor {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage acme/initializers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                .to_vec(),
        ),
        (
            "types.dsn".into(),
            b"type Moment = time\n\ntype Snapshot\n  created: Moment\n  seen: list<Moment>\n".to_vec(),
        ),
        (
            "contract.dsn".into(),
            b"type Stored\n  created: time\n  seen: list<time>\n\naction store(value: Stored): none\n"
                .to_vec(),
        ),
        ("pages/work.dsn".into(), b"page work\n\nthing home\n  structure.screen: true\n".to_vec()),
    ];
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    Editor::new(&package.unwrap())
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["home".into()] }, key)
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices
        .iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("{label}: {:?}", choices.iter().map(|c| &c.label).collect::<Vec<_>>()));
    let next = editor.choose_value(draft, &choice.pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == label).unwrap().pick else { panic!() };
    let next = editor.complete_value_input(draft, input, text).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) -> Editor {
    let before = format_package(editor.document());
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), parse_value(&draft.line().key, expected).unwrap())
    );
    assert_eq!(format_package(editor.document()), before);
    let after = editor.apply(&command).unwrap();
    assert!(after.errors().is_empty(), "{:?}", after.errors());
    after
}

fn state(editor: &Editor, name: &str, time: f64) -> Value {
    let mut runtime = Runtime::new(editor.document()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time, environment: test_host::environment(), storage: Vec::new() },
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    let value = runtime.state(&mut host, root, name).unwrap();
    assert!(runtime.take_diagnostics().is_empty());
    value
}

#[test]
fn nonoptional_types_with_callable_initializers_can_be_chosen() {
    for ty in ["time", "Moment"] {
        let editor = editor();
        let mut draft = editor.begin_value(&line("state.local")).unwrap();
        for label in
            ["<declarations>", "add entry", "$state1", ty, "<value>", "<call>", "now", "finish", "finish"]
        {
            draft = choose(&editor, &draft, label);
        }
        let after = finish(&editor, &draft, &format!("{{ $state1: {ty} = now() }}"));
        assert_eq!(state(&after, "state1", 1234.0), Value::Time(1234.0));
        assert_eq!(state(&after, "state1", 5678.0), Value::Time(5678.0));
    }
    check_reactive_initializer_rules();
}

#[test]
fn callable_values_complete_required_record_fields_and_list_items() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in [
        "<declarations>",
        "add entry",
        "$state1",
        "Snapshot",
        "<value>",
        "<record>",
        "created",
        "<call>",
        "now",
        "finish",
        "seen",
        "<list>",
        "add item",
        "<call>",
        "now",
        "finish",
        "finish",
        "finish",
        "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    let after = finish(&editor, &draft, "{ $state1: Snapshot = { created: now(), seen: [now()] } }");
    let value = state(&after, "state1", 2468.0);
    let Value::Record(fields) = value else { panic!("record state") };
    assert_eq!(fields.get("created"), Some(&Value::Time(2468.0)));
    assert_eq!(fields.get("seen"), Some(&Value::list(vec![Value::Time(2468.0)])));
}

#[test]
fn callable_values_keep_their_context_inside_named_action_arguments() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in [
        "<invoke>", "store", "value", "<record>", "created", "<call>", "now", "finish", "seen", "<list>",
        "add item", "<call>", "now", "finish", "finish", "finish", "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "invoke store(value: { created: now(), seen: [now()] })");
}

fn check_reactive_initializer_rules() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.derived")).unwrap();
    for label in ["<declarations>", "add entry", "$derived1", "time", "<call>", "now"] {
        draft = choose(&editor, &draft, label);
    }
    assert!(!editor.options(&Query::ValuePart(draft.clone())).iter().any(|c| c.label == "finish"));
    draft = choose(&editor, &draft, "add item");
    draft = input(&editor, &draft, "<duration>", "100ms");
    draft = choose(&editor, &draft, "finish");
    draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "{ $derived1: time = now(100ms) }");
    assert_eq!(state(&after, "derived1", 1234.0), Value::Time(1200.0));
}

#[path = "support/environment.rs"]
mod test_host;

#[test]
fn formatted_text_arguments_keep_authored_input_and_real_codec_results() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in ["<declarations>", "add entry", "$state1", "time", "<value>", "<call>", "time", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|choice| choice.label == "<text>").unwrap().pick else {
        panic!()
    };
    // The text is read as written; a call that cannot be finished with it leaves no way to finish.
    let invalid = editor.complete_value_input(&draft, input, "invalid").unwrap();
    assert!(!editor.options(&Query::ValuePart(invalid)).iter().any(|c| c.label == "finish"));
    assert_eq!(format_package(editor.document()), before);
    draft = editor.complete_value_input(&draft, input, "2026-01-01T00:00:00Z").unwrap();
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    let after = finish(&editor, &draft, "{ $state1: time = time(\"2026-01-01T00:00:00Z\") }");
    assert_eq!(state(&after, "state1", 789.0), Value::Time(1767225600000.0));
}
