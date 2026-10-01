//! Lexical locals and event payloads use the existing public draft API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/effect-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("contract.dsn".into(), b"action save(value: number): number\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $count = 3, $let1 = 0, $flag = true, $saving: handle<number>? }\n  events.custom: [ping, save: { value: number }, maybe: { note: text? }, report: { count: number }]\n\n  thing target\n\n  thing other\n    events.custom: [childonly]\n".to_vec()),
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

fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let labels: Vec<_> = choices.iter().map(|c| c.label.clone()).collect();
    for (i, label) in labels.iter().enumerate() {
        assert!(!labels[i + 1..].contains(label), "{labels:?}");
    }
    labels
}

fn step(editor: &Editor, draft: &ValueDraft, label: &str, text: Option<&str>) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice = choices.iter().find(|c| c.label == label);
    assert!(choice.is_some(), "{label}: {choices:?}");
    let next = match (&choice.unwrap().pick, text) {
        (Pick::Input(input), Some(text)) => editor.complete_value_input(draft, input, text),
        (pick, None) => editor.choose_value(draft, pick),
        _ => panic!("{label} requires a literal input"),
    };
    assert_eq!(format_package(editor.document()), before);
    next.unwrap()
}

fn steps(editor: &Editor, key: &str, choices: &[(&str, Option<&str>)]) -> ValueDraft {
    let mut draft = editor.begin_value(&line(key)).unwrap();
    for (label, text) in choices {
        draft = step(editor, &draft, label, *text);
    }
    draft
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let command = editor.finish_value(draft).unwrap();
    let expected =
        desen_core::syntax::normal::normalize_value(&parse_value(&draft.line().key, source).unwrap());
    assert_eq!(command, Command::Set(draft.line().clone(), expected));
    let result = editor.apply(&command).unwrap();
    assert!(result.errors().is_empty(), "{:?}", result.errors());
}

#[test]
fn lets_and_emits_are_reachable_from_the_existing_value_question() {
    let editor = editor();
    let labels: Vec<_> = editor
        .options(&Query::SetValue(line("interaction.pointer.click")))
        .into_iter()
        .map(|choice| choice.label)
        .collect();
    assert!(labels.contains(&"<let>".into()) && labels.contains(&"<emit>".into()), "{labels:?}");
}

#[test]
fn let_prefix_reads_keep_the_real_type_and_immutable_local() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("<name>", Some("snapshot")),
            ("$count", None),
            ("add item", None),
            ("<set>", None),
        ],
    );
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"$count".into()) && !offered.contains(&"$snapshot".into()), "{offered:?}");
    let draft = step(&editor, &draft, "$count", None);
    assert!(labels(&editor, &draft).contains(&"$snapshot".into()));
    let draft = step(&editor, &draft, "$snapshot", None);
    let draft = step(&editor, &draft, "finish", None);
    finish(&editor, &draft, "[let $snapshot = $count, set $count = $snapshot]");
}

#[test]
fn let_rhs_can_capture_an_invoke_handle_with_its_actual_type() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("<name>", Some("pending")),
            ("<invoke>", None),
            ("save", None),
            ("value", None),
            ("$count", None),
            ("finish", None),
            ("add item", None),
            ("<set>", None),
            ("$saving", None),
        ],
    );
    assert!(labels(&editor, &draft).contains(&"$pending".into()));
    let draft = step(&editor, &draft, "$pending", None);
    let draft = step(&editor, &draft, "finish", None);
    finish(&editor, &draft, "[let $pending = invoke save(value: $count), set $saving = $pending]");
}

#[test]
fn let_names_use_the_subtree_inventory_and_reject_invalid_or_visible_names() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &[("<let>", None)]);
    assert!(labels(&editor, &draft).contains(&"$let2".into()));
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
    for invalid in ["count", "bad-name", "x = 1", ""] {
        assert!(editor.complete_value_input(&draft, input, invalid).is_err(), "{invalid}");
    }
    let draft = step(&editor, &draft, "$let2", None);
    let draft = step(&editor, &draft, "$count", None);
    finish(&editor, &draft, "let $let2 = $count");
}

#[test]
fn sibling_branches_may_reuse_a_local_name_but_a_later_item_of_its_list_may_not() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            ("<if>", None),
            ("true", None),
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("<name>", Some("note")),
            ("$count", None),
            ("finish", None),
            ("else", None),
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("<name>", Some("note")),
            ("$count", None),
            ("finish", None),
            ("finish", None),
        ],
    );
    finish(&editor, &draft, "if true then let $note = $count else let $note = $count");

    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[("<list>", None), ("add item", None), ("<let>", None), ("<name>", Some("note")), ("$count", None)],
    );
    let draft = step(&editor, &draft, "add item", None);
    let draft = step(&editor, &draft, "<let>", None);
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
    assert!(editor.complete_value_input(&draft, input, "note").is_err(), "a visible local is not redeclared");
}

#[test]
fn a_nested_list_local_does_not_escape_into_the_following_outer_item() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            ("<list>", None),
            ("add item", None),
            ("<if>", None),
            ("true", None),
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("<name>", Some("inside")),
            ("$count", None),
            ("add item", None),
            ("<set>", None),
            ("$count", None),
            ("$inside", None),
            ("finish", None),
            ("finish", None),
            ("add item", None),
            ("<set>", None),
            ("$count", None),
        ],
    );
    assert!(!labels(&editor, &draft).contains(&"$inside".into()));
    let draft = step(&editor, &draft, "$count", None);
    let draft = step(&editor, &draft, "finish", None);
    finish(
        &editor,
        &draft,
        "[if true then [let $inside = $count, set $count = $inside], set $count = $count]",
    );
}

#[test]
fn emit_names_and_payload_presence_follow_the_real_custom_event_checker() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &[("<emit>", None)]);
    let offered = labels(&editor, &draft);
    for name in ["ping", "save", "maybe", "report"] {
        assert!(offered.contains(&name.into()), "{offered:?}");
    }
    assert!(!offered.contains(&"childonly".into()));
    let plain = step(&editor, &draft, "ping", None);
    finish(&editor, &plain, "emit ping");
    let optional = step(&editor, &draft, "maybe", None);
    let optional = step(&editor, &optional, "without payload", None);
    finish(&editor, &optional, "emit maybe");
    let required = step(&editor, &draft, "save", None);
    assert!(!labels(&editor, &required).contains(&"without payload".into()));
    assert!(editor.finish_value(&required).is_err());
    let required = step(&editor, &required, "payload", None);
    let required = step(&editor, &required, "<record>", None);
    assert!(!labels(&editor, &required).contains(&"finish".into()));
    let required = step(&editor, &required, "value", None);
    let required = step(&editor, &required, "$count", None);
    let required = step(&editor, &required, "finish", None);
    finish(&editor, &required, "emit save { value: $count }");
}

#[test]
fn an_emit_payload_keeps_handler_event_scope_without_allowing_invoke() {
    let editor = editor();
    let draft = steps(
        &editor,
        "events.on.save",
        &[("<emit>", None), ("report", None), ("payload", None), ("<record>", None), ("count", None)],
    );
    assert!(!labels(&editor, &draft).contains(&"<invoke>".into()));
    let draft = step(&editor, &draft, "<read>", None);
    let draft = step(&editor, &draft, "<event>", None);
    let draft = step(&editor, &draft, "event.value", None);
    let draft = step(&editor, &draft, "finish", None);
    finish(&editor, &draft, "emit report { count: event.value }");
}

#[test]
fn draft_local_names_remain_unique_when_adding_another_let() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            ("<list>", None),
            ("add item", None),
            ("<let>", None),
            ("$let2", None),
            ("$count", None),
            ("add item", None),
            ("<let>", None),
        ],
    );
    assert!(labels(&editor, &draft).contains(&"$let3".into()));
    let draft = step(&editor, &draft, "$let3", None);
    let draft = step(&editor, &draft, "$let2", None);
    let draft = step(&editor, &draft, "finish", None);
    finish(&editor, &draft, "[let $let2 = $count, let $let3 = $let2]");
}
