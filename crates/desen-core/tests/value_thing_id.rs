//! Dynamic receivers use the same typed read and call questions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};
use desen_core::value::Value;

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/dynamic-receivers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $wanted = \"target-a\", $optional: text?, $flag = true, $rect: desen::Rect? }\n\n  thing target\n    identity.id: \"target-a\"\n\n  thing repeated\n    structure.each: [{ id: \"target-a\" }] as $n key $n.id\n\n  thing configured\n    structure.instance: configured\n".to_vec()),
        ("templates/configured.dsn".into(), b"thing configured\n  structure.template: true\n  structure.parameters: { $receiver: thing? }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn line(thing: &str, key: &str) -> LineRef {
    let mut path = vec!["home".into()];
    if thing != "home" {
        path.push(thing.into());
    }
    LineRef::new(&ThingRef { page: Page::new("home"), path }, key)
}

fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let labels: Vec<_> = choices.iter().map(|choice| choice.label.clone()).collect();
    for (i, label) in labels.iter().enumerate() {
        assert!(!labels[i + 1..].contains(label), "{labels:?}");
    }
    labels
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|choice| choice.label == label);
    assert!(choice.is_some(), "{label}: {choices:?}");
    let next = editor.choose_value(draft, &choice.unwrap().pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn steps(editor: &Editor, line: &LineRef, labels: &[&str]) -> ValueDraft {
    let mut draft = editor.begin_value(line).unwrap();
    for label in labels {
        draft = choose(editor, &draft, label);
    }
    draft
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let expected = parse_value(&draft.line().key, source).unwrap();
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), desen_core::syntax::normal::normalize_value(&expected))
    );
    assert!(editor.apply(&command).unwrap().errors().is_empty());
}

#[test]
fn dynamic_receivers_are_reachable_and_navigate_actual_capabilities() {
    let editor = editor();
    let line = line("home", "content.text.value");
    let draft = steps(
        &editor,
        &line,
        &["<read>", "<thing id>", "$wanted", "<@{$wanted}.identity>", "@{$wanted}.identity.name"],
    );
    finish(&editor, &draft, "@{$wanted}.identity.name");
}

#[test]
fn nullable_ids_and_optional_thing_arguments_keep_their_authored_values() {
    let editor = editor();
    let target = line("configured", "receiver");
    for (value, result) in [("$optional", "@{$optional}"), ("none", "@{none}")] {
        let draft = steps(&editor, &target, &["<thing id>", value]);
        assert!(!draft.is_complete());
        assert_eq!(draft.value(), parse_value(&target.key, result).unwrap());
        let draft = choose(&editor, &draft, result);
        finish(&editor, &draft, result);
    }
}

#[test]
fn the_id_operand_uses_real_scope_and_rejects_unoffered_values() {
    let editor = editor();
    let draft = steps(&editor, &line("home", "content.text.value"), &["<read>", "<thing id>"]);
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"$wanted".into()) && offered.contains(&"$optional".into()), "{offered:?}");
    assert!(!offered.contains(&"$flag".into()) && !offered.contains(&"<invoke>".into()));
    assert!(editor.choose_value(&draft, &Pick::Value(Value::Number(3.0))).is_err());
    assert!(editor.finish_value(&draft).is_err());
    let static_line = line("target", "structure.screen");
    assert!(!editor.options(&Query::SetValue(static_line)).iter().any(|c| c.label == "<thing id>"));
    let action = steps(&editor, &line("home", "lifecycle.mount"), &["<set>"]);
    assert!(!labels(&editor, &action).contains(&"<thing id>".into()));
}

#[test]
fn dynamic_receivers_use_each_alias_fields_without_a_static_thing_name() {
    let editor = editor();
    let draft = steps(
        &editor,
        &line("repeated", "content.text.value"),
        &["<read>", "<thing id>", "<read>", "<$n>", "$n.id", "<@{$n.id}.identity>", "@{$n.id}.identity.name"],
    );
    finish(&editor, &draft, "@{$n.id}.identity.name");
}

#[test]
fn dynamic_receiver_callables_share_the_existing_argument_builder() {
    let editor = editor();
    let draft = steps(
        &editor,
        &line("home", "lifecycle.mount"),
        &[
            "<set>",
            "$rect",
            "<read>",
            "<thing id>",
            "$wanted",
            "<@{$wanted}.geometry>",
            "<@{$wanted}.geometry.space>",
            "<@{$wanted}.geometry.space.bounds(…)>",
            "add item",
            "viewport",
            "finish",
        ],
    );
    finish(&editor, &draft, "set $rect = @{$wanted}.geometry.space.bounds(viewport)");
}
