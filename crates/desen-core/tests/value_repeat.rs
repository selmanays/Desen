//! Repeats and their expressions use the public typed value choices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/repeat-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Row = { id: text, label: text }\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $rows: list<Row> = [{ id: \"a\", label: \"A\" }], $labels: list<text> = [\"A\", \"B\"], $lookup: map<text> = { a: \"A\" }, $amount = 2, $label = \"items\", $flag = true }\n\n  thing target\n\n  thing outer\n    structure.each: [[\"outer\"]] key $index\n\n    thing nested\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn line(path: &[&str], key: &str) -> LineRef {
    LineRef::new(
        &ThingRef { page: Page::new("home"), path: path.iter().map(|s| s.to_string()).collect() },
        key,
    )
}

fn begin(editor: &Editor, line: &LineRef) -> ValueDraft {
    let draft = editor.begin_value(line);
    assert!(draft.is_ok(), "the typed builder must open {}: {draft:?}", line.key);
    draft.unwrap()
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|c| c.label == label), "missing {label}: {choices:?}");
    let choice = choices.iter().find(|c| c.label == label).unwrap();
    let next = editor.choose_value(draft, &choice.pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
    let Pick::Input(input) = &choice.pick else { panic!("{choice:?}") };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) -> Editor {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), parse_value(&draft.line().key, source).unwrap()));
    let editor = editor.apply(&command).unwrap();
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

#[test]
fn repeat_sources_have_explicit_aliases_and_required_inline_keys() {
    let editor = editor();
    let target = line(&["home", "target"], "structure.each");
    assert!(editor.options(&Query::SetValue(target.clone())).iter().any(|choice| choice.label == "<repeat>"));
    let mut draft = begin(&editor, &target);
    draft = choose(&editor, &draft, "<repeat>");
    draft = choose(&editor, &draft, "$rows");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "finish"), "record elements need a key");
    assert!(editor.choose_value(&draft, &Pick::Finish).is_err());
    draft = choose(&editor, &draft, "item");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(name) = &choices.iter().find(|choice| choice.label == "<name>").unwrap().pick else {
        panic!()
    };
    assert!(
        editor.complete_value_input(&draft, name, "rows").is_err(),
        "an alias cannot shadow the source declaration"
    );
    draft = input(&editor, &draft, "<name>", "row");
    for label in ["key", "<read>", "<$row>", "$row.id", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    let editor = finish(&editor, &draft, "$rows as $row key $row.id");
    let mut label = begin(&editor, &line(&["home", "target"], "content.text.value"));
    for choice in ["<read>", "<$row>", "$row.label"] {
        label = choose(&editor, &label, choice);
    }
    finish(&editor, &label, "$row.label");
}

#[test]
fn repeat_generated_aliases_avoid_an_enclosing_implicit_alias() {
    let editor = editor();
    let mut draft = begin(&editor, &line(&["home", "outer", "nested"], "structure.each"));
    for label in ["<repeat>", "$item", "index", "index1", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    let editor = finish(&editor, &draft, "$item as $item1, $index1");
    let mut index = begin(&editor, &line(&["home", "outer", "nested"], "geometry.position.x"));
    index = choose(&editor, &index, "$index1");
    finish(&editor, &index, "$index1");
}

#[test]
fn indexes_use_collection_key_types_and_return_optional_values() {
    let editor = editor();
    let mut draft = begin(&editor, &line(&["home", "target"], "content.text.value"));
    for label in ["<index>", "$labels"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|c| c.label == "<number>"), "{choices:?}");
    assert!(!choices.iter().any(|c| c.label == "<text>"), "{choices:?}");
    draft = input(&editor, &draft, "<number>", "0");
    finish(&editor, &draft, "$labels[0]");

    let mut draft = begin(&editor, &line(&["home", "target"], "content.text.value"));
    for label in ["<index>", "$lookup"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "<number>"), "{choices:?}");
    draft = input(&editor, &draft, "<text>", "a");
    finish(&editor, &draft, "$lookup[\"a\"]");
}

#[test]
fn text_templates_mix_literal_chunks_with_typed_expressions() {
    let editor = editor();
    let mut draft = begin(&editor, &line(&["home", "target"], "content.text.value"));
    for label in ["<text template>", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", "Count: ");
    draft = choose(&editor, &draft, "add item");
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "$flag"), "boolean is not interpolatable: {choices:?}");
    for label in ["$amount", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", " ");
    for label in ["add item", "$label", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "\"Count: {$amount} {$label}\"");
}

#[test]
fn repeat_call_results_can_wait_for_their_required_key() {
    let editor = editor();
    let mut draft = begin(&editor, &line(&["home", "target"], "structure.each"));
    for label in
        ["<repeat>", "<call>", "map", "add item", "$rows", "add item", "<lambda>", "$x1", "finish", "item"]
    {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "row");
    for label in ["key", "<read>", "<$row>", "$row.id", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "map($rows, $x1 -> $x1) as $row key $row.id");
}
