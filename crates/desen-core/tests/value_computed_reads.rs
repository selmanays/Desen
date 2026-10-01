//! Computed receivers keep the source language's member and write rules.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/computed-reads\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $rows: map<{ title: text }> = { a: { title: \"hello\" } }, $cards: list<{ title: text }> = [{ title: \"first\" }], $label = \"\" }\n  state.derived: { $readonlyRows = $rows }\n\n  thing target\n\n  thing bound\n    structure.instance: bound\n    value: $label\n".to_vec()),
        ("templates/bound.dsn".into(), b"thing bound\n  structure.template: true\n  structure.parameters: { $value: bind text }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }, key)
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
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

fn member(editor: &Editor, draft: &ValueDraft, source: &str) -> ValueDraft {
    let value = parse_value(&draft.line().key, source).unwrap();
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices
        .iter()
        .find(|c| c.pick == Pick::Value(value.clone()))
        .unwrap_or_else(|| panic!("{source}: {choices:?}"));
    let next = editor.choose_value(draft, &choice.pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), parse_value(&draft.line().key, source).unwrap()));
    assert!(editor.apply(&command).unwrap().errors().is_empty());
}

#[test]
fn indexed_optional_record_members_are_built_without_source_input() {
    let editor = editor();
    let proof = editor
        .apply(&Command::Set(
            line("content.text.value"),
            parse_value("content.text.value", "$rows[\"a\"].title").unwrap(),
        ))
        .unwrap();
    assert!(proof.errors().is_empty(), "{:?}", proof.errors());
    let mut draft = editor.begin_value(&line("content.text.value")).unwrap();
    for label in ["<read>", "<expression receiver>", "<index>", "$rows"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", "a");
    assert!(!draft.is_complete());
    assert!(editor.finish_value(&draft).is_err());
    let draft = member(&editor, &draft, "$rows[\"a\"].title");
    finish(&editor, &draft, "$rows[\"a\"].title");
}

#[test]
fn call_results_share_the_checker_member_navigator() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("content.text.value")).unwrap();
    for label in ["<read>", "<expression receiver>", "<call>", "first", "add item", "$cards", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = member(&editor, &draft, "first($cards).title");
    finish(&editor, &draft, "first($cards).title");
}

#[test]
fn computed_receivers_preserve_bind_target_rules() {
    let editor = editor();
    let line = LineRef::new(
        &ThingRef { page: Page::new("home"), path: vec!["home".into(), "bound".into()] },
        "value",
    );
    let proof = editor
        .apply(&Command::Set(line.clone(), parse_value("value", "$rows[\"a\"].title").unwrap()))
        .unwrap();
    assert!(proof.errors().is_empty(), "{:?}", proof.errors());
    let draft = editor.begin_value(&line).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<expression receiver>");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "<call>"));
    let draft = choose(&editor, &draft, "<index>");
    let draft = choose(&editor, &draft, "$rows");
    let draft = input(&editor, &draft, "<text>", "a");
    let draft = member(&editor, &draft, "$rows[\"a\"].title");
    finish(&editor, &draft, "$rows[\"a\"].title");

    let draft = editor.begin_value(&line).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<expression receiver>");
    let draft = choose(&editor, &draft, "<index>");
    let choices = editor.options(&Query::ValuePart(draft));
    assert!(
        choices.iter().any(|c| c.label == "$readonlyRows"),
        "existing read alias semantics stay available"
    );
}

#[test]
fn computed_bind_index_keys_can_use_the_same_call_forms() {
    let editor = editor();
    let line = LineRef::new(
        &ThingRef { page: Page::new("home"), path: vec!["home".into(), "bound".into()] },
        "value",
    );
    let source = "$rows[trim(\" a \")].title";
    let proof = editor.apply(&Command::Set(line.clone(), parse_value("value", source).unwrap())).unwrap();
    assert!(proof.errors().is_empty(), "{:?}", proof.errors());
    let mut draft = editor.begin_value(&line).unwrap();
    for label in ["<read>", "<expression receiver>", "<index>", "$rows", "<call>", "trim", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", " a ");
    let draft = choose(&editor, &draft, "finish");
    let draft = member(&editor, &draft, source);
    finish(&editor, &draft, source);
}

#[test]
fn open_map_member_names_use_the_existing_name_input() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("content.text.value")).unwrap();
    for label in ["<read>", "<$rows>"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<member name>", "a");
    let draft = member(&editor, &draft, "$rows.a.title");
    finish(&editor, &draft, "$rows.a.title");
}

#[test]
fn member_names_follow_name_grammar_including_keywords() {
    let editor = editor();
    for name in ["true", "none", "if", "_"] {
        let draft = editor.begin_value(&line("content.text.value")).unwrap();
        let draft = choose(&editor, &draft, "<read>");
        let draft = choose(&editor, &draft, "<$rows>");
        let before = format_package(editor.document());
        let choices = editor.options(&Query::ValuePart(draft.clone()));
        let Pick::Input(name_input) = &choices.iter().find(|c| c.label == "<member name>").unwrap().pick
        else {
            panic!()
        };
        assert!(editor.complete_value_input(&draft, name_input, "title.code()").is_err());
        assert_eq!(format_package(editor.document()), before);
        let draft = input(&editor, &draft, "<member name>", name);
        let source = format!("$rows.{name}.title");
        let draft = member(&editor, &draft, &source);
        finish(&editor, &draft, &source);
    }
}

#[test]
fn nested_calls_in_open_receiver_records_keep_future_fields() {
    let editor = editor();
    let source = "({ title: trim(\" hello \"), count: 3 }).title";
    let proof = editor
        .apply(&Command::Set(line("content.text.value"), parse_value("content.text.value", source).unwrap()))
        .unwrap();
    assert!(proof.errors().is_empty(), "{:?}", proof.errors());
    let mut draft = editor.begin_value(&line("content.text.value")).unwrap();
    for label in ["<read>", "<expression receiver>", "<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    let mut draft = input(&editor, &draft, "<name>", "title");
    for label in ["<call>", "trim", "add item"] {
        if label == "add item" {
            assert!(!editor.options(&Query::ValuePart(draft.clone())).iter().any(|c| c.label == "finish"));
        }
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", " hello ");
    let draft = choose(&editor, &draft, "finish");
    let draft = choose(&editor, &draft, "add field");
    let draft = input(&editor, &draft, "<name>", "count");
    let draft = input(&editor, &draft, "<number>", "3");
    let draft = choose(&editor, &draft, "finish");
    let draft = member(&editor, &draft, source);
    finish(&editor, &draft, source);
}
