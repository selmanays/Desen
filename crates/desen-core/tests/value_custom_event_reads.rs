//! Custom payload records use the same member navigation as ordinary records.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Query, ThingRef, ValueDraft};
use desen_core::syntax::{parse_package, parse_value};

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|choice| choice.label == label);
    assert!(choice.is_some(), "{label}: {choices:?}");
    editor.choose_value(draft, &choice.unwrap().pick).unwrap()
}

#[test]
fn custom_payload_fields_and_nested_named_records_are_navigable_in_handler_scope() {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/custom-event-reads\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Payload = { value: number, nested: { label: text } }\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $count = 3, $title = \"\" }\n  events.custom: [plain: { value: number }, submit: Payload]\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    for (event, target, path, source) in [
        ("plain", "$count", vec!["<event>", "event.value"], "set $count = event.value"),
        (
            "submit",
            "$title",
            vec!["<event>", "<event.nested>", "event.nested.label"],
            "set $title = event.nested.label",
        ),
    ] {
        let line = LineRef::new(
            &ThingRef { page: Page::new("home"), path: vec!["home".into()] },
            &format!("events.on.{event}"),
        );
        let mut draft = editor.begin_value(&line).unwrap();
        for label in ["<set>", target, "<read>"].into_iter().chain(path) {
            draft = choose(&editor, &draft, label);
        }
        let command = editor.finish_value(&draft).unwrap();
        assert_eq!(command, Command::Set(line.clone(), parse_value(&line.key, source).unwrap()));
        assert!(editor.apply(&command).unwrap().errors().is_empty());
    }
}

fn network_editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/network-event-reads\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Payload = { value: number }\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $count = 3, $status: success | error | cancelled = success, $kind: symbol = pending, $saving: handle<Payload | text>? }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn network_line() -> LineRef {
    LineRef::new(
        &ThingRef { page: Page::new("home"), path: vec!["home".into()] },
        "network.response($saving)",
    )
}

fn network_steps(editor: &Editor, choices: &[&str]) -> ValueDraft {
    let mut draft = editor.begin_value(&network_line()).unwrap();
    for label in choices {
        draft = choose(editor, &draft, label);
    }
    draft
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let line = network_line();
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(
            line.clone(),
            desen_core::syntax::normal::normalize_value(&parse_value(&line.key, source).unwrap())
        )
    );
    assert!(editor.apply(&command).unwrap().errors().is_empty());
}

#[test]
fn response_status_and_guarded_error_members_follow_the_actual_checker() {
    let editor = network_editor();
    let draft = network_steps(&editor, &["<set>", "$status", "<read>", "<event>", "event.status"]);
    finish(&editor, &draft, "set $status = event.status");
    let draft = network_steps(
        &editor,
        &[
            "<if>",
            "<!=>",
            "<read>",
            "<event>",
            "event.error",
            "none",
            "<set>",
            "$kind",
            "<read>",
            "<event>",
            "<event.error>",
            "event.error.kind",
            "finish",
        ],
    );
    finish(&editor, &draft, "if event.error != none then set $kind = event.error.kind");
}

#[test]
fn union_result_record_fields_are_offered_only_after_the_real_match_guard() {
    let editor = network_editor();
    let before = network_steps(&editor, &["<set>", "$count", "<read>", "<event>"]);
    let labels: Vec<_> =
        editor.options(&Query::ValuePart(before)).into_iter().map(|choice| choice.label).collect();
    assert!(
        !labels.iter().any(|label| label == "<event.result>" || label == "event.result.value"),
        "the union's fields are no number before the guard: {labels:?}"
    );
    let draft = network_steps(
        &editor,
        &[
            "<match>",
            "<read>",
            "<event>",
            "event.result",
            "add item",
            "Payload",
            "<set>",
            "$count",
            "<read>",
            "<event>",
            "<event.result>",
            "event.result.value",
            "add item",
            "_",
            "<list>",
            "finish",
            "finish",
        ],
    );
    finish(&editor, &draft, "match event.result { Payload: set $count = event.result.value, _: [] }");
}
