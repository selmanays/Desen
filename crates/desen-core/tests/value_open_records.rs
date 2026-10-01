//! Unconstrained records and typed maps are authored through the shared value choices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/open-records\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $maybe: { data: { title: text } }? }\n\n  thing target\n    bag: { initial: \"old\" }\n    structure.instance: card\n".to_vec()),
        ("templates/card.dsn".into(), b"thing card\n  structure.template: true\n  structure.parameters: { $bag: map<text> }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn line(path: &[&str], key: &str) -> LineRef {
    LineRef::new(
        &ThingRef { page: Page::new("home"), path: path.iter().map(|p| p.to_string()).collect() },
        key,
    )
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
    let next = editor.choose_value(draft, &choice.pick).unwrap();
    assert_eq!(format_package(editor.document()), before, "a draft choice does not write a value");
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
    let Pick::Input(input) = &choice.pick else { panic!() };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), parse_value(&draft.line().key, expected).unwrap())
    );
    let written = editor.apply(&command).unwrap();
    assert!(written.errors().is_empty(), "{:?}", written.errors());
}

#[test]
fn map_fields_use_literal_text_keys_and_the_real_item_type() {
    let editor = editor();
    let mut draft = editor.begin_value(&line(&["home", "target"], "bag")).unwrap();
    for label in ["<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", "user/profile");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "<number>"), "map<text> retains its item type");
    draft = input(&editor, &draft, "<text>", "Ada");
    draft = choose(&editor, &draft, "add field");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(key) = &choices.iter().find(|c| c.label == "<text>").unwrap().pick else { panic!() };
    assert!(editor.complete_value_input(&draft, key, "user/profile").is_err(), "duplicate keys are refused");
    draft = input(&editor, &draft, "<text>", "pages/home.dsn#home@state.local:$value");
    draft = input(&editor, &draft, "<text>", "Source identity stays literal");
    draft = choose(&editor, &draft, "finish");
    finish(
        &editor,
        &draft,
        "{ \"user/profile\": \"Ada\", \"pages/home.dsn#home@state.local:$value\": \"Source identity stays literal\" }",
    );
}

#[test]
fn unconstrained_record_fields_and_list_items_reuse_joined_field_names() {
    let editor = editor();
    let mut draft = editor.begin_value(&line(&["home"], "state.derived")).unwrap();
    for label in ["<declarations>", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "summary");
    for label in ["<inferred type>", "<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|c| c.label == "field-1"), "generated names follow 08 section 8.7");
    draft = input(&editor, &draft, "<name>", "nodes");
    for label in ["<list>", "add item", "<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "id");
    draft = input(&editor, &draft, "<text>", "a");
    for label in ["finish", "add item", "<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(
        choices.iter().any(|c| c.label == "id"),
        "a later joined record offers the earlier field: {choices:?}"
    );
    draft = choose(&editor, &draft, "id");
    draft = input(&editor, &draft, "<text>", "b");
    for label in ["finish", "finish", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "count");
    draft = input(&editor, &draft, "<number>", "2");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $summary = { nodes: [{ id: \"a\" }, { id: \"b\" }], count: 2 } }");
}

#[test]
fn an_unconstrained_record_takes_a_dotted_name_as_one_key() {
    let editor = editor();
    let mut draft = editor.begin_value(&line(&["home"], "state.derived")).unwrap();
    for label in ["<declarations>", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "bag");
    for label in ["<inferred type>", "<record>", "add field"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "geometry.position");
    draft = input(&editor, &draft, "<text>", "relative");
    draft = choose(&editor, &draft, "add field");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(key) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
    for refused in ["geometry..position", ".position", "geometry.", "geometry.position"] {
        assert!(editor.complete_value_input(&draft, key, refused).is_err(), "`{refused}` is not a new key");
    }
    draft = input(&editor, &draft, "<name>", "size.width");
    draft = input(&editor, &draft, "<number>", "100");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $bag = { geometry.position: \"relative\", size.width: 100 } }");
}

#[test]
fn an_example_named_like_a_type_is_judged_by_its_line_not_as_a_symbol() {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/example-names\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n".to_vec()),
        ("templates/panel.dsn".into(), b"thing panel\n  structure.template: true\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let line = LineRef::new(
        &ThingRef { page: Page::template("panel"), path: vec!["panel".into()] },
        "structure.example",
    );
    let mut draft = editor.begin_value(&line).unwrap();
    for label in ["<list>", "add item", "<record>", "name", "<symbol>"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "thing");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "[{ name: thing }]");
}

#[test]
fn conditional_record_names_are_choices_without_forcing_the_prior_field_value() {
    let editor = editor();
    let mut draft = editor.begin_value(&line(&["home"], "state.derived")).unwrap();
    for label in [
        "<declarations>",
        "add entry",
        "$derived1",
        "<inferred type>",
        "<conditional>",
        "true",
        "<record>",
        "add field",
    ] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "label");
    draft = input(&editor, &draft, "<text>", "first");
    for label in ["finish", "<record>", "add field", "label"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "3");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $derived1 = true ? { label: \"first\" } : { label: 3 } }");
}

#[test]
fn a_joined_record_read_uses_its_own_guard_facts_for_field_names() {
    let editor = editor();
    let mut draft = editor.begin_value(&line(&["home"], "state.derived")).unwrap();
    for label in [
        "<declarations>",
        "add entry",
        "$derived1",
        "<inferred type>",
        "<guard match>",
        "add item",
        "<!=>",
        "$maybe",
        "none",
        "<read>",
        "<$maybe>",
        "$maybe.data",
        "add item",
        "_",
        "<record>",
        "add field",
        "title",
    ] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", "fallback");
    for label in ["finish", "finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(
        &editor,
        &draft,
        "{ $derived1 = match { $maybe != none: $maybe.data, _: { title: \"fallback\" } } }",
    );
}
