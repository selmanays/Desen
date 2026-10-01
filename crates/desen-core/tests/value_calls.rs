//! Calls and lambdas use the language signatures and the same value draft.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/operators\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $amount = 3, $x1 = 9, $label = \"\", $point: desen::Point = { x: 0, y: 0 }, $flag = true, $observed: boolean?, $maybe: { amount: number }?, $optional: number?, $items: list<number> = [1, 2], $when: time = time(\"2026-01-01T00:00:00Z\") }\n\n  thing target\n".to_vec()),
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
fn calls_keep_optional_and_variadic_arguments_explicit() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "round", "add item", "$amount", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "round($amount)");
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "min", "add item", "$amount", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<number>", "2");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "min($amount, 2)");
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "min", "add item", "$amount", "add item", "$x1", "add item", "$amount", "finish"]
    {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "min($amount, $x1, $amount)");
}

#[test]
fn generic_calls_build_lambdas_with_automatic_scoped_names() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in
        ["<set>", "$items", "<call>", "map", "add item", "$items", "add item", "<lambda>", "<+>", "$x2"]
    {
        draft = choose(&editor, &draft, label);
        if label == "<lambda>" {
            assert_eq!(draft.expected_type(), Some(&desen_core::types::Type::Any));
        }
    }
    let draft = input(&editor, &draft, "<number>", "1");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $items = map($items, $x2 -> $x2 + 1)");
}

#[test]
fn two_parameter_lambdas_use_typed_index_and_actual_predicate_checks() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in [
        "<set>",
        "$items",
        "<call>",
        "filter",
        "add item",
        "$items",
        "add item",
        "<lambda with index>",
        "<>>",
        "$i2",
    ] {
        draft = choose(&editor, &draft, label);
        if label == "<lambda with index>" {
            assert_eq!(draft.expected_type(), Some(&desen_core::types::Type::Boolean));
        }
    }
    let draft = input(&editor, &draft, "<number>", "0");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $items = filter($items, ($x2, $i2) -> $i2 > 0)");
}

#[test]
fn callable_event_members_use_the_same_argument_draft() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.move")).unwrap();
    for label in [
        "<set>",
        "$point",
        "<read>",
        "<event>",
        "<event.position(…)>",
        "add item",
        "<read>",
        "self",
        "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "set $point = event.position(self)");
}

#[test]
fn nested_lambdas_preserve_capture_and_choose_fresh_names() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in [
        "<set>", "$items", "<call>", "map", "add item", "$items", "add item", "<lambda>", "<call>", "sum",
        "add item", "$items", "add item", "<lambda>", "<+>", "$x2", "$x3", "finish", "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "set $items = map($items, $x2 -> sum($items, $x3 -> $x2 + $x3))");
}

#[test]
fn reactive_calls_exclude_uid_while_actions_can_use_it() {
    let editor = editor();
    let draft = editor.begin_value(&line("content.text.value")).unwrap();
    let draft = choose(&editor, &draft, "<call>");
    assert!(!editor.options(&Query::ValuePart(draft)).iter().any(|choice| choice.label == "uid"));
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$label", "<call>", "uid", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "set $label = uid()");
}

#[test]
fn literal_static_slots_do_not_offer_expression_calls() {
    let editor = editor();
    let root = ThingRef { page: Page::new("home"), path: vec!["home".into()] };
    let static_draft = editor.begin_value(&LineRef::new(&root, "structure.screen")).unwrap();
    assert!(!editor.options(&Query::ValuePart(static_draft)).iter().any(|c| c.label == "<call>"));
    let mut draft = editor.begin_value(&line("existence.visible")).unwrap();
    for label in ["<call>", "starts-with", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", "hello");
    let draft = choose(&editor, &draft, "add item");
    let draft = input(&editor, &draft, "<text>", "he");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "starts-with(\"hello\", \"he\")");
}

#[test]
fn literal_overloads_and_constant_result_refinement_use_the_real_checker() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "parse", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", "42");
    let draft = choose(&editor, &draft, "add item");
    let options = editor.options(&Query::ValuePart(draft.clone()));
    assert!(
        options.iter().any(|c| c.label == "numeric"),
        "unsupported formats keep their declared optional choice and runtime diagnostic"
    );
    let draft = choose(&editor, &draft, "json");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "parse(\"42\", json)");

    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$when", "<call>", "time", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<text>", "2026-02-01T00:00:00Z");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $when = time(\"2026-02-01T00:00:00Z\")");
}

#[test]
fn numeric_lambda_results_cannot_escape_signature_constraints() {
    for (body, code) in [("$label", "D2601"), ("$optional", "D2301")] {
        let files = [
            ("package.dsn".into(), b"desen 1\n\npackage test/calls\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
            ("pages/home.dsn".into(), format!("page home\n\nthing home\n  state.local: {{ $items: list<number> = [1], $label = \"x\", $optional: number? }}\n  geometry.position.x: sum($items, $x -> {body})\n").into_bytes()),
        ];
        let (_, diagnostics) = desen_core::check::check_files(&files);
        assert!(diagnostics.iter().any(|d| d.code == code), "{body}: {diagnostics:?}");
    }
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/calls\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $items: list<number> = [1], $optional: number? }\n  state.derived: { $mapped = map($items, $x -> $optional) }\n".to_vec()),
    ];
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = editor();
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "sum", "add item", "$items", "add item", "<lambda>"] {
        draft = choose(&editor, &draft, label);
    }
    let options = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!options.iter().any(|c| matches!(c.label.as_str(), "$label" | "$optional")));
    let draft = choose(&editor, &draft, "$x2");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "sum($items, $x2 -> $x2)");
}

#[test]
fn numeric_signature_variables_follow_transparent_aliases() {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/aliases\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Amount = number\n\ntype Span = duration\n\ntype Maybe = Amount?\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $amount: Amount = 2, $elapsed: Span = 3s, $maybe: Maybe?, $items: list<number> = [1] }\n  state.derived: { $positive = abs($amount), $rest = mod($elapsed, 1s), $total = sum($items, $x -> $amount) }\n\n  thing target\n".to_vec()),
    ];
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let mut draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    for label in ["<call>", "abs", "add item", "$amount", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "abs($amount)");
    let mut draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    for label in ["<set>", "$elapsed", "<call>", "mod", "add item", "$elapsed", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    let draft = input(&editor, &draft, "<duration>", "1s");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "set $elapsed = mod($elapsed, 1s)");
    let draft = editor.begin_value(&line("geometry.position.x")).unwrap();
    let draft = choose(&editor, &draft, "<call>");
    let draft = choose(&editor, &draft, "abs");
    let draft = choose(&editor, &draft, "add item");
    assert!(!editor.options(&Query::ValuePart(draft)).iter().any(|c| c.label == "$maybe"));
}
