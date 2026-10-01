//! Read navigation uses the line's real checker scope and leaves no
//! intermediate receiver in the authored document.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/read-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.local: { $prefs: { title: text, amount: number } = { title: \"hello\", amount: 2 }, $flag = true, $maybe: { title: text }?, $label = \"old\" }\n  geometry.size.height: 20\n\n  thing target\n    geometry.size.width: 10\n\n  thing other\n    state.local: { $secret = \"hidden\" }\n".to_vec()),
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
    let pick =
        &choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}")).pick;
    let next = editor.choose_value(draft, pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(command, Command::Set(draft.line().clone(), parse_value(&draft.line().key, source).unwrap()));
    assert!(editor.apply(&command).unwrap().errors().is_empty());
}

#[test]
fn nested_record_read_is_built_through_checker_members() {
    let editor = editor();
    let draft = editor.begin_value(&line("content.text.value")).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<$prefs>");
    assert!(!draft.is_complete());
    assert!(editor.finish_value(&draft).is_err());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(!choices.iter().any(|c| c.label == "$prefs.amount"));
    let draft = choose(&editor, &draft, "$prefs.title");
    finish(&editor, &draft, "$prefs.title");
}

#[test]
fn parent_properties_are_navigated_without_an_own_leaf_cycle() {
    let editor = editor();
    let draft = editor.begin_value(&line("geometry.size.width")).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<parent>");
    let draft = choose(&editor, &draft, "<parent.geometry>");
    let draft = choose(&editor, &draft, "<parent.geometry.size>");
    let draft = choose(&editor, &draft, "parent.geometry.size.height");
    finish(&editor, &draft, "parent.geometry.size.height");
    let draft = editor.begin_value(&line("geometry.size.width")).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<self>");
    let draft = choose(&editor, &draft, "<self.geometry>");
    let draft = choose(&editor, &draft, "<self.geometry.size>");
    assert!(!editor.options(&Query::ValuePart(draft)).iter().any(|c| c.label == "self.geometry.size.width"));
}

#[test]
fn handler_event_members_share_the_actual_payload_scope() {
    let editor = editor();
    let draft = editor.begin_value(&line("interaction.keyboard.key(\"Enter\", press)")).unwrap();
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$label");
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<event>");
    let draft = choose(&editor, &draft, "event.key");
    finish(&editor, &draft, "set $label = event.key");
    let draft = editor.begin_value(&line("content.text.value")).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let choices = editor.options(&Query::ValuePart(draft));
    assert!(!choices.iter().any(|c| c.label.contains("event")));
    assert!(!choices.iter().any(|c| c.label.contains("secret")));
}

#[test]
fn optional_observations_can_fill_values_but_are_not_boolean_tests() {
    let editor = editor();
    let draft = editor.begin_value(&line("existence.visible")).unwrap();
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<self>");
    let draft = choose(&editor, &draft, "<self.interaction>");
    let draft = choose(&editor, &draft, "<self.interaction.pointer>");
    let draft = choose(&editor, &draft, "self.interaction.pointer.hovered");
    finish(&editor, &draft, "self.interaction.pointer.hovered");
    let draft = editor.begin_value(&line("existence.visible")).unwrap();
    let draft = choose(&editor, &draft, "<conditional>");
    let draft = choose(&editor, &draft, "<read>");
    assert!(draft.is_test());
    assert!(
        editor
            .choose_value(
                &draft,
                &Pick::Value(parse_value("existence.visible", "self.interaction.pointer.hovered").unwrap())
            )
            .is_err()
    );
    let draft = choose(&editor, &draft, "$flag");
    let draft = choose(&editor, &draft, "true");
    let draft = choose(&editor, &draft, "false");
    finish(&editor, &draft, "$flag ? true : false");
}

#[test]
fn conditional_presence_narrows_member_options_only_in_its_positive_branch() {
    let editor = editor();
    let draft = editor.begin_value(&line("interaction.pointer.click")).unwrap();
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$label");
    let draft = choose(&editor, &draft, "<conditional>");
    let draft = choose(&editor, &draft, "$maybe");
    let draft = choose(&editor, &draft, "<read>");
    let draft = choose(&editor, &draft, "<$maybe>");
    let draft = choose(&editor, &draft, "$maybe.title");
    let otherwise = choose(&editor, &draft, "<read>");
    assert!(!editor.options(&Query::ValuePart(otherwise)).iter().any(|c| c.label == "<$maybe>"));
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == "<text>").unwrap().pick else { panic!() };
    let draft = editor.complete_value_input(&draft, input, "missing").unwrap();
    finish(&editor, &draft, "set $label = $maybe ? $maybe.title : \"missing\"");
}

#[test]
fn mode_groups_keep_their_checker_valid_read_members() {
    let editor = editor();
    let line = line("geometry.size.width");
    let source = "self.geometry.position.x";
    let command = Command::Set(line.clone(), parse_value(&line.key, source).unwrap());
    assert!(editor.apply(&command).unwrap().errors().is_empty());

    let mut draft = editor.begin_value(&line).unwrap();
    for label in ["<read>", "<self>", "<self.geometry>", "<self.geometry.position>", source] {
        draft = choose(&editor, &draft, label);
    }
    finish(&editor, &draft, source);
}

/// A derived entry's own lambda names its parameter `x1`, the first name the
/// editor gives a lambda. Reading that entry from inside a new lambda must not
/// make the two clash and hide the entry from the options.
#[test]
fn a_derived_entry_with_its_own_lambda_is_readable_inside_another_lambda() {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/lambda-reads\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  state.derived: { $ids = map([1, 2], $x1 -> $x1 + 1), $total = sum([1, 2], $x1 -> $x1) }\n\n  thing target\n    geometry.size.width: 10\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    let draft = editor.begin_value(&line("geometry.size.width")).unwrap();
    let draft = choose(&editor, &draft, "<call>");
    let draft = choose(&editor, &draft, "sum");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "$ids");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "<lambda>");
    let labels: Vec<_> =
        editor.options(&Query::ValuePart(draft)).into_iter().map(|choice| choice.label).collect();
    assert!(labels.contains(&"$total".to_string()), "{labels:?}");
}
