//! Nested declaration calls preserve capture through the offered choice sequence.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_value};

fn files(body: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        ("package.dsn".into(), b"desen 1\n\npackage acme/declarations\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("types.dsn".into(), b"type Maybe = number?\n\ntype Again = Maybe\n\ntype Required = number\n".to_vec()),
        ("contract.dsn".into(), b"type Item key id\n  id: text\n  label: text\n\ndata items(query: text?, limit: number): list<Item>\n\ndata all(): list<Item>\n\naction save(label: text): none\n".to_vec()),
        ("pages/work.dsn".into(), format!("page work\n\nthing home\n  structure.screen: true\n{body}").into_bytes()),
    ]
}

fn editor() -> Editor {
    let (package, diagnostics) = desen_core::check::check_files(&files(""));
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    Editor::new(&package.unwrap())
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["home".into()] }, key)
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

fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) -> Editor {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), parse_value(&draft.line().key, expected).unwrap())
    );
    let result = editor.apply(&command).unwrap();
    assert!(result.errors().is_empty(), "{:?}", result.errors());
    result
}

#[test]
fn whole_declaration_probes_reconstruct_nested_scopes_and_keep_local_order() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in
        ["<declarations>", "add entry", "$state1", "<list type>", "number", "<value>", "<list>", "add item"]
    {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "1");
    for label in ["finish", "add entry", "$state2", "<list type>", "number", "<value>"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|choice| choice.label == "$state1"), "{choices:?}");
    assert!(!choices.iter().any(|choice| choice.label == "$state2"), "an initializer cannot read itself");
    for label in [
        "<call>", "map", "add item", "$state1", "add item", "<lambda>", "<call>", "sum", "add item",
        "$state1", "add item", "<lambda>", "<+>", "$x1", "$x2", "finish", "finish", "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(
        &editor,
        &draft,
        "{ $state1: list<number> = [1], $state2: list<number> = map($state1, $x1 -> sum($state1, $x2 -> $x1 + $x2)) }",
    );
}
