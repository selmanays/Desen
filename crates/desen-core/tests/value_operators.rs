//! Operator drafts share the actual checker and keep operands outside the document.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/operators\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $amount = 3, $flag = true, $observed: boolean?, $maybe: { amount: number }?, $optional: number?, $items: list<number> = [1, 2], $when: time = time(\"2026-01-01T00:00:00Z\") }\n\n  thing target\n".to_vec()),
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
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) =
        &choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}")).pick
    else {
        panic!()
    };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), parse_value(&draft.line().key, source).unwrap()));
    assert!(editor.apply(&command).unwrap().errors().is_empty());
}

#[test]
fn arithmetic_operands_can_contain_other_operator_forms() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<+>", "<negate>", "$amount"] {
        draft = choose(&editor, &draft, label);
    }
    assert!(!draft.is_complete());
    assert!(editor.finish_value(&draft).is_err());
    let draft = input(&editor, &draft, "<number>", "2");
    finish(&editor, &draft, "-$amount + 2");
}

#[test]
fn short_circuit_operands_use_the_same_narrowing_as_the_checker() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("existence.visible")).unwrap();
    for label in ["<and>", "<!=>", "$maybe", "none", "<>>", "<read>", "<$maybe>", "$maybe.amount"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<number>", "0");
    finish(&editor, &draft, "$maybe != none and $maybe.amount > 0");
}

#[test]
fn optional_booleans_require_an_explicit_comparison_or_coalesce() {
    let editor = editor();
    let draft = editor.begin_value(&line("existence.visible")).unwrap();
    let negation = choose(&editor, &draft, "<not>");
    assert!(!editor.options(&Query::ValuePart(negation.clone())).iter().any(|c| c.label == "$observed"));
    let negation = choose(&editor, &negation, "$flag");
    finish(&editor, &negation, "not $flag");
    let equality = choose(&editor, &draft, "<==>");
    let equality = choose(&editor, &equality, "$observed");
    let equality = choose(&editor, &equality, "true");
    finish(&editor, &equality, "$observed == true");
    let fallback = choose(&editor, &draft, "<??>");
    let fallback = choose(&editor, &fallback, "$observed");
    assert_eq!(fallback.expected_type(), Some(&desen_core::types::Type::Boolean));
    let fallback = choose(&editor, &fallback, "false");
    finish(&editor, &fallback, "$observed ?? false");
}

#[test]
fn membership_builds_a_typed_collection_after_selecting_its_item() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("existence.visible")).unwrap();
    for label in ["<in>", "$amount", "<list>", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<number>", "3");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "$amount in [3]");
}

#[test]
fn operator_forms_preserve_time_and_collection_overloads() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$when", "<+>", "$when"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<duration>", "1s");
    finish(&editor, &draft, "set $when = $when + 1s");

    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$items", "<+>", "$items", "<list>", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<number>", "3");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $items = $items + [3]");

    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$items", "<+>", "$items", "<+>", "<list>", "finish", "<list>", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<number>", "3");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $items = $items + ([] + [3])");
}
