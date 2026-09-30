//! Interface declarations share the ordinary typed value draft.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Callable, Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_value};

fn editor(template: &str) -> Editor {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/interfaces\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("types.dsn".into(), b"type Label = text?\n\ntype Payload\n  id: text\n".to_vec()),
        ("pages/work.dsn".into(), b"page work\n\nthing home\n  state.local: { $title = \"Start\", $count = 0 }\n  state.derived: { $upper = upper($title) }\n  structure.screen: true\n\n  thing child\n    state.local: { $title2 = \"Child\" }\n    state.persistence: { $title2 key \"title\" }\n".to_vec()),
        ("templates/card.dsn".into(), format!("thing card\n  structure.template: true\n{template}").into_bytes()),
    ];
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    Editor::new(&package.unwrap())
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::template("card"), path: vec!["card".into()] }, key)
}
fn home(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["home".into()] }, key)
}
fn begin(editor: &Editor, line: &LineRef) -> ValueDraft {
    let result = editor.begin_value(line);
    assert!(result.is_ok(), "{} must have a typed declaration draft: {result:?}", line.key);
    result.unwrap()
}
fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let choice =
        choices.iter().find(|choice| choice.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}"));
    let next = editor.choose_value(draft, &choice.pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}
fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|choice| choice.label == label).unwrap().pick else {
        panic!()
    };
    editor.complete_value_input(draft, input, text).unwrap()
}
fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    editor.options(&Query::ValuePart(draft.clone())).into_iter().map(|choice| choice.label).collect()
}
fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) -> Editor {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), parse_value(&draft.line().key, expected).unwrap())
    );
    let next = editor.apply(&command).unwrap();
    assert!(next.errors().is_empty(), "{:?}", next.errors());
    next
}

#[test]
fn parameters_choose_required_optional_bind_and_explicit_defaults() {
    let editor = editor("  state.local: { $param1 = 1 }\n");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in ["<declarations>", "add entry", "$param2", "text", "without initializer", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "hint");
    draft = choose(&editor, &draft, "Label");
    assert!(!labels(&editor, &draft).contains(&"<value>".into()));
    for label in ["without initializer", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "active");
    for label in ["<bind type>", "boolean", "<value>", "false", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param2: text, $hint: Label, $active: bind boolean = false }");
}

#[test]
fn parameter_defaults_allow_constant_calls_but_never_runtime_reads() {
    let editor = editor("  state.local: { $clock: time = now() }\n");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in ["<declarations>", "add entry", "$param1", "time", "<value>"] {
        draft = choose(&editor, &draft, label);
    }
    assert!(!labels(&editor, &draft).contains(&"$clock".into()));
    draft = choose(&editor, &draft, "<call>");
    assert!(editor.choose_value(&draft, &Pick::Call(Callable::Function("now".into()))).is_err());
    draft = editor.choose_value(&draft, &Pick::Call(Callable::Function("time".into()))).unwrap();
    draft = choose(&editor, &draft, "add item");
    draft = input(&editor, &draft, "<text>", "2026-01-01T00:00:00Z");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param1: time = time(\"2026-01-01T00:00:00Z\") }");
}

#[test]
fn parameters_use_the_same_nested_type_and_value_parts_as_locals() {
    let editor = editor("");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in [
        "<declarations>",
        "add entry",
        "$param1",
        "<record type>",
        "add field",
        "field-1",
        "<optional type>",
        "text",
        "finish type",
        "<value>",
        "<record>",
        "finish",
        "add entry",
        "$param2",
        "<list type>",
        "text",
        "<value>",
        "<list>",
        "add item",
    ] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", "A");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param1: { field-1: text? } = {}, $param2: list<text> = [\"A\"] }");
}

#[test]
fn event_entries_keep_other_events_and_build_record_payloads() {
    let editor = editor("  events.custom: [press]\n");
    let mut draft = begin(&editor, &line("events.custom"));
    for label in ["<declarations>", "add entry", "event-1"] {
        draft = choose(&editor, &draft, label);
    }
    let offered = labels(&editor, &draft);
    assert!(!offered.contains(&"text".into()));
    assert!(!offered.contains(&"any".into()));
    for label in ["Payload", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<name>", "choose");
    for label in ["<record type>", "add field", "field-1", "desen::Command", "finish type", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(name) = &choices.iter().find(|c| c.label == "<name>").unwrap().pick else { panic!() };
    for bad in ["press", "else", "not a name"] {
        assert!(editor.complete_value_input(&draft, name, bad).is_err(), "{bad}");
    }
    draft = input(&editor, &draft, "<name>", "remove");
    for label in ["without payload", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    let next =
        finish(&editor, &draft, "[press, event-1: Payload, choose: { field-1: desen::Command }, remove]");
    let mut draft = begin(&next, &line("events.custom"));
    for label in ["<declarations>", "event-1", "without payload", "finish"] {
        draft = choose(&next, &draft, label);
    }
    finish(&next, &draft, "[press, event-1, choose: { field-1: desen::Command }, remove]");
}

#[test]
fn persistence_selects_actual_local_cells_and_authored_package_unique_keys() {
    let editor = editor("");
    let mut draft = begin(&editor, &home("state.persistence"));
    for label in ["<declarations>", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"$title".into()));
    assert!(!offered.contains(&"$upper".into()));
    assert!(!offered.contains(&"$title2".into()));
    draft = choose(&editor, &draft, "$title");
    assert!(!draft.is_complete());
    draft = choose(&editor, &draft, "\"title-2\"");
    for label in ["add entry", "$count"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(text) = &choices.iter().find(|c| c.label == "<text>").unwrap().pick else { panic!() };
    for bad in ["", "title", "not a key"] {
        assert!(editor.complete_value_input(&draft, text, bad).is_err(), "{bad}");
    }
    draft = input(&editor, &draft, "<text>", "count.v2");
    draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "{ $title key \"title-2\", $count key \"count.v2\" }");
}

#[test]
fn parameter_bind_and_persistence_options_keep_their_real_definition_restrictions() {
    let editor = editor("");
    let mut draft = begin(&editor, &home("structure.parameters"));
    for label in ["<declarations>", "add entry", "$param1"] {
        draft = choose(&editor, &draft, label);
    }
    assert!(!labels(&editor, &draft).contains(&"<bind type>".into()));
    draft = choose(&editor, &draft, "text?");
    for label in ["without initializer", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param1: text? }");
    let draft = begin(&editor, &line("state.persistence"));
    assert!(labels(&editor, &draft).is_empty());
}

#[test]
fn persistence_free_input_uses_the_real_available_key_witness() {
    let editor = editor("");
    let child = ThingRef { page: Page::new("work"), path: vec!["home".into(), "child".into()] };
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&child, "state.persistence"),
            parse_value("state.persistence", "{ $title2 key \"Text\" }").unwrap(),
        ))
        .unwrap();
    let mut draft = begin(&editor, &home("state.persistence"));
    for label in ["<declarations>", "add entry", "$count"] {
        draft = choose(&editor, &draft, label);
    }
    assert!(labels(&editor, &draft).contains(&"<text>".into()));
    draft = input(&editor, &draft, "<text>", "counter.v2");
    draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "{ $count key \"counter.v2\" }");
}

#[test]
fn a_long_local_name_still_accepts_an_explicit_valid_persistence_key() {
    let name = "long".repeat(20);
    let editor = editor("");
    let editor = editor
        .apply(&Command::Set(
            home("state.local"),
            parse_value("state.local", &format!("{{ $title = \"Start\", $count = 0, ${name} = 0 }}"))
                .unwrap(),
        ))
        .unwrap();
    let child = ThingRef { page: Page::new("work"), path: vec!["home".into(), "child".into()] };
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&child, "state.persistence"),
            parse_value("state.persistence", "{ $title2 key \"Text\" }").unwrap(),
        ))
        .unwrap();
    let mut draft = begin(&editor, &home("state.persistence"));
    for label in ["<declarations>", "add entry"] {
        draft = choose(&editor, &draft, label);
    }
    draft = choose(&editor, &draft, &format!("${name}"));
    assert!(!labels(&editor, &draft).contains(&format!("\"{name}\"")));
    draft = input(&editor, &draft, "<text>", "long-cell");
    draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, &format!("{{ ${name} key \"long-cell\" }}"));
}

#[test]
fn constant_expression_data_parameters_keep_the_real_node_codec() {
    let editor = editor("");
    let mut draft = begin(&editor, &home("structure.parameters"));
    for label in ["<declarations>", "add entry", "$param1", "expr", "<value>", "<call>", "expr", "add item"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", "hole");
    for label in ["add item", "<record>", "finish", "finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param1: expr = expr(\"hole\", {}) }");
}

#[test]
fn constant_time_arguments_keep_nested_text_calls_available() {
    let editor = editor("");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in [
        "<declarations>",
        "add entry",
        "$param1",
        "time",
        "<value>",
        "<call>",
        "time",
        "add item",
        "<call>",
        "trim",
        "add item",
    ] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<text>", " 2026-01-01T00:00:00Z ");
    for label in ["finish", "finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, "{ $param1: time = time(trim(\" 2026-01-01T00:00:00Z \")) }");
}

#[test]
fn completed_whole_value_put_accepts_constant_times_and_record_projection() {
    let editor = editor("");
    let source = "{ $clock: time = put(time(\"2026-01-01\"), [], time(\"2026-01-02\")) }";
    let command =
        Command::Set(line("structure.parameters"), parse_value("structure.parameters", source).unwrap());
    let outcome = editor.apply(&command);
    assert!(outcome.is_ok(), "{:?}", outcome.err());
    let editor = editor
        .apply(&Command::Set(
            home("state.local"),
            parse_value(
                "state.local",
                "{ $title = \"Start\", $count = 0, $r: { count: number } = { count: 1 }, $m: map<number> = { \"count\": 2 } }",
            )
            .unwrap(),
        ))
        .unwrap();
    let command = Command::Set(
        home("state.derived"),
        parse_value("state.derived", "{ $projected = put($r, [], $m) }").unwrap(),
    );
    let outcome = editor.apply(&command);
    assert!(outcome.is_ok(), "{:?}", outcome.err());
}

#[test]
fn completed_merge_keeps_record_list_and_expression_roots() {
    let editor = editor("");
    let source = r#"{
      $record: { count: number } = merge({ count: 1 }, [], { count: 2 }),
      $items: list<{ count: number }> = merge([{ count: 1 }], [0], { count: 2 }),
      $node: expr = merge(expr("record", { entries: [{ key: "item", value: { count: 1 } }] }), ["entries", 0, "value"], { count: 2 })
    }"#;
    let command =
        Command::Set(line("structure.parameters"), parse_value("structure.parameters", source).unwrap());
    let result = editor.apply(&command);
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn unsupported_text_calls_remain_declared_without_claiming_a_time_fold() {
    let editor = editor("");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in ["<declarations>", "add entry", "$param1", "text", "<value>", "<call>"] {
        draft = choose(&editor, &draft, label);
    }
    draft = editor.choose_value(&draft, &Pick::Call(Callable::Function("lower".into()))).unwrap();
    draft = choose(&editor, &draft, "add item");
    draft = input(&editor, &draft, "<text>", "LABEL");
    for label in ["finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, r#"{ $param1: text = lower("LABEL") }"#);
}

#[test]
fn constant_time_can_transform_serialized_text_before_parsing() {
    let editor = editor("");
    let source = r#"{ $clock: time = time(replace(format-json("2026-01-01"), "\"", "")) }"#;
    let command =
        Command::Set(line("structure.parameters"), parse_value("structure.parameters", source).unwrap());
    assert!(editor.apply(&command).is_ok());
}

#[test]
fn serialized_text_calls_can_be_selected_inside_a_transform() {
    let editor = editor("");
    let mut draft = begin(&editor, &line("structure.parameters"));
    for label in
        ["<declarations>", "add entry", "$param1", "time", "<value>", "<call>", "time", "add item", "<call>"]
    {
        draft = choose(&editor, &draft, label);
    }
    draft = editor.choose_value(&draft, &Pick::Call(Callable::Function("replace".into()))).unwrap();
    draft = choose(&editor, &draft, "add item");
    draft = choose(&editor, &draft, "<call>");
    assert!(editor.choose_value(&draft, &Pick::Call(Callable::Function("format-json".into()))).is_ok());
}
