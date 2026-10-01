//! What the quick check offers and hides while a value is built (08 §8.6
//! item 4): calls by their signature, widening next arguments, repeat
//! sources, path inputs, arithmetic by the expected type, and the dead
//! ends the check is not meant to catch.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/quick-checks\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  state.local: { $rows: list<number> = [1, 2], $lookup: map<number> = { a: 1 }, $amount = 3, $title = \"hello\" }\n\n  thing target\n    state.local: { $own = true }\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
    editor
}

fn target() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }
}

fn root() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into()] }
}

fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    editor.options(&Query::ValuePart(draft.clone())).into_iter().map(|choice| choice.label).collect()
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let pick = &choices
        .iter()
        .find(|choice| choice.label == label)
        .unwrap_or_else(|| {
            panic!("`{label}` is not offered: {:?}", choices.iter().map(|c| &c.label).collect::<Vec<_>>())
        })
        .pick;
    editor.choose_value(draft, pick).unwrap()
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Some(Pick::Input(input)) =
        choices.iter().find(|choice| choice.label == label).map(|c| c.pick.clone())
    else {
        panic!("`{label}` is not an input: {:?}", choices.iter().map(|c| &c.label).collect::<Vec<_>>())
    };
    editor.complete_value_input(draft, &input, text).unwrap()
}

fn steps(editor: &Editor, thing: &ThingRef, key: &str, picks: &[&str]) -> ValueDraft {
    let mut draft = editor.begin_value(&LineRef::new(thing, key)).unwrap();
    for pick in picks {
        draft = choose(editor, &draft, pick);
    }
    draft
}

fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) -> Editor {
    let command = editor.finish_value(draft).unwrap();
    let value = parse_value(&draft.line().key, expected).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), value));
    let after = editor.apply(&command).unwrap();
    assert!(after.errors().is_empty(), "{:#?}", after.errors());
    after
}

#[test]
fn a_call_is_finished_only_with_its_arguments_and_takes_no_more_than_its_signature() {
    let editor = editor();
    let before = format_package(editor.document());
    let draft = steps(&editor, &target(), "content.text.value", &["<call>", "trim"]);
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"add item".to_string()), "{offered:?}");
    assert!(!offered.contains(&"finish".to_string()), "a missing argument cannot be skipped: {offered:?}");
    let draft = choose(&editor, &draft, "add item");
    let draft = input(&editor, &draft, "<text>", "padded");
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"finish".to_string()), "{offered:?}");
    assert!(!offered.contains(&"add item".to_string()), "`trim` takes one argument: {offered:?}");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "trim(\"padded\")");
    assert_eq!(format_package(editor.document()), before);
}

#[test]
fn only_functions_whose_results_can_stand_are_listed_after_the_call_form() {
    let editor = editor();
    let draft = steps(&editor, &target(), "existence.visible", &["<call>"]);
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"starts-with".to_string()), "a boolean function stands here");
    assert!(!offered.contains(&"abs".to_string()), "a number function cannot stand in a boolean line");
}

#[test]
fn arithmetic_is_offered_only_where_a_numeric_result_can_stand() {
    let editor = editor();
    let flow = labels(&editor, &editor.begin_value(&LineRef::new(&target(), "layout.flow")).unwrap());
    for hidden in ["<negate>", "<+>", "<->", "<*>", "</>"] {
        assert!(!flow.contains(&hidden.to_string()), "{hidden} cannot make a layout flow: {flow:?}");
    }
    let width =
        labels(&editor, &editor.begin_value(&LineRef::new(&target(), "geometry.size.width")).unwrap());
    for shown in ["<negate>", "<+>", "<->", "<*>", "</>"] {
        assert!(width.contains(&shown.to_string()), "{shown} can make a width: {width:?}");
    }
}

#[test]
fn the_source_of_a_repeat_is_a_list_or_a_map() {
    let editor = editor();
    let draft = steps(&editor, &root(), "structure.each", &["<repeat>"]);
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"$rows".to_string()), "{offered:?}");
    assert!(offered.contains(&"$lookup".to_string()), "{offered:?}");
    assert!(!offered.contains(&"$amount".to_string()), "a number is no source: {offered:?}");
    assert!(!offered.contains(&"$title".to_string()), "a text is no source: {offered:?}");
    let draft = choose(&editor, &draft, "$rows");
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"finish".to_string()), "{offered:?}");
}

#[test]
fn a_path_is_typed_where_the_line_takes_property_paths() {
    let editor = editor();
    let draft = steps(&editor, &target(), "motion.transition.properties", &["<list>", "add item"]);
    assert!(labels(&editor, &draft).contains(&"<path>".to_string()));
    let draft = input(&editor, &draft, "<path>", "existence.visible");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "[existence.visible]");
}

#[test]
fn a_later_argument_can_widen_what_the_earlier_ones_bound() {
    let editor = editor();
    let draft = steps(&editor, &target(), "geometry.transform.rotate.x", &["<call>", "min", "add item"]);
    let draft = input(&editor, &draft, "<number>", "5");
    let draft = choose(&editor, &draft, "add item");
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"<angle>".to_string()), "`min(5, …)` can still take an angle: {offered:?}");
    let draft = input(&editor, &draft, "<angle>", "10deg");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "min(5, 10deg)");
}
