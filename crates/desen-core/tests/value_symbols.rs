//! Open symbol literals use the same typed draft and literal name input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/symbol-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Kind = symbol?\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $kind: symbol = original, $maybe: Kind, $closed: yes | no = no }\n\n  thing target\n    structure.instance: card\n".to_vec()),
        ("templates/card.dsn".into(), b"thing card\n  structure.template: true\n  structure.parameters: { $kind: Kind, $payload: any, $closed: yes | no = no }\n".to_vec()),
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
    assert!(choices.iter().any(|c| c.label == label), "missing {label}: {choices:?}");
    let pick = &choices.iter().find(|c| c.label == label).unwrap().pick;
    let next = editor.choose_value(draft, pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
    let Pick::Input(input) = &choice.pick else { panic!() };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), parse_value(&draft.line().key, source).unwrap()));
    let after = editor.apply(&command).unwrap();
    assert!(after.errors().is_empty(), "{:?}", after.errors());
}

#[test]
fn open_symbol_aliases_accept_only_literal_symbol_names() {
    let editor = editor();
    let before = format_package(editor.document());
    let options = editor.options(&Query::SetValue(line("kind")));
    assert!(options.iter().any(|c| c.label == "<symbol>"), "{options:?}");
    let draft = editor.begin_value(&line("kind")).unwrap();
    let draft = choose(&editor, &draft, "<symbol>");
    assert!(!draft.is_complete());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|c| c.label == "symbol-1"), "{choices:?}");
    let Pick::Input(name) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
    for invalid in
        ["true", "false", "none", "text", "a + b", "\"name\"", "$kind", "size(1)", "(name)", " name "]
    {
        assert!(
            editor.complete_value_input(&draft, name, invalid).is_err(),
            "{invalid} is not a symbol name"
        );
    }
    assert!(editor.choose_value(&draft, &Pick::Name("true".into())).is_err());
    let literal = input(&editor, &draft, "<name>", "custom-kind");
    finish(&editor, &literal, "custom-kind");
    finish(&editor, &choose(&editor, &draft, "symbol-1"), "symbol-1");
    assert_eq!(format_package(editor.document()), before);
    let existing = editor.apply(&editor.finish_value(&choose(&editor, &draft, "symbol-1")).unwrap()).unwrap();
    let edit = existing.begin_value(&line("kind")).unwrap();
    let edit = choose(&existing, &edit, "<symbol>");
    finish(&existing, &choose(&existing, &edit, "symbol-2"), "symbol-2");

    let closed = editor.begin_value(&line("closed")).unwrap();
    let choices = editor.options(&Query::ValuePart(closed.clone()));
    assert!(!choices.iter().any(|c| c.label == "<symbol>"), "{choices:?}");
    assert!(choices.iter().any(|c| c.label == "yes"));
    assert!(choices.iter().any(|c| c.label == "no"));
    assert!(editor.complete_value_input(&closed, name, "outside").is_err());
}

#[test]
fn unconstrained_records_and_typed_locals_can_contain_symbols() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("payload")).unwrap();
    for label in ["<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "kind");
    draft = choose(&editor, &draft, "<symbol>");
    draft = input(&editor, &draft, "<name>", "key");
    draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "{ kind: key }");

    let mut local = editor.begin_value(&line("state.local")).unwrap();
    for label in ["<declarations>", "add entry"] {
        local = choose(&editor, &local, label);
    }
    local = input(&editor, &local, "<name>", "status");
    let inferred = choose(&editor, &local, "<inferred type>");
    assert!(!editor.options(&Query::ValuePart(inferred)).iter().any(|c| c.label == "<symbol>"));
    for label in ["symbol", "<value>", "<symbol>", "symbol-1", "finish"] {
        local = choose(&editor, &local, label);
    }
    finish(&editor, &local, "{ $status: symbol = symbol-1 }");
}

#[test]
fn symbol_match_patterns_use_the_real_compatibility_and_exhaustiveness_rules() {
    let editor = editor();
    for subject in ["$kind", "$maybe"] {
        let mut draft = editor.begin_value(&line("content.text.value")).unwrap();
        for label in ["<match>", subject, "add item", "<symbol>", "symbol-1"] {
            draft = choose(&editor, &draft, label);
        }
        draft = input(&editor, &draft, "<text>", "first");
        for label in ["add item", "<symbol>"] {
            draft = choose(&editor, &draft, label);
        }
        let choices = editor.options(&Query::ValuePart(draft.clone()));
        assert!(choices.iter().any(|c| c.label == "symbol-2"), "{choices:?}");
        let Pick::Input(name) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
        let duplicate = editor.complete_value_input(&draft, name, "symbol-1").unwrap();
        let duplicate = input(&editor, &duplicate, "<text>", "duplicate");
        let duplicate = choose(&editor, &duplicate, "add item");
        let duplicate = choose(&editor, &duplicate, "_");
        let duplicate = input(&editor, &duplicate, "<text>", "other");
        let duplicate = choose(&editor, &duplicate, "finish");
        let command = editor.finish_value(&duplicate).unwrap();
        let after = editor.apply(&command).unwrap();
        assert!(after.errors().is_empty(), "{:?}", after.errors());
        draft = input(&editor, &draft, "<name>", "duplicate");
        draft = input(&editor, &draft, "<text>", "second");
        for label in ["add item", "_"] {
            draft = choose(&editor, &draft, label);
        }
        draft = input(&editor, &draft, "<text>", "other");
        draft = choose(&editor, &draft, "finish");
        finish(
            &editor,
            &draft,
            &format!("match {subject} {{ symbol-1: \"first\", duplicate: \"second\", _: \"other\" }}"),
        );
    }
    let mut closed = editor.begin_value(&line("content.text.value")).unwrap();
    for label in ["<match>", "$closed", "add item"] {
        closed = choose(&editor, &closed, label);
    }
    let choices = editor.options(&Query::ValuePart(closed));
    assert!(!choices.iter().any(|c| c.label == "<symbol>"), "{choices:?}");
    assert!(choices.iter().any(|c| c.label == "yes"));
}
