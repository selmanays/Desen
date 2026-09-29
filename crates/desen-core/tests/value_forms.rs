//! Structured value forms remain reachable through the existing editor API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, Level, LineRef, Page, Pick, Query, ThingRef};
use desen_core::syntax::{parse_package, parse_value};

fn editor() -> Editor {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/value-builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  state.local: { $shown = true, $optional: boolean? }\n\n  thing target\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
    editor.apply(&Command::Select(Some(target()))).unwrap()
}

fn target() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }
}

fn offered(editor: &Editor, key: &str) -> Vec<String> {
    editor.options(&Query::SetValue(LineRef::new(&target(), key))).into_iter().map(|c| c.label).collect()
}

// These regressions use the pre-builder API so their assertions also run
// on the base commit: the missing forms made these values unreachable.

#[test]
fn the_existing_value_question_exposes_required_records() {
    let editor = editor();
    let labels = offered(&editor, "scroll.offset");
    assert!(labels.iter().any(|label| label == "<record>"), "{labels:?}");
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&target(), "scroll.offset"),
            parse_value("scroll.offset", "{ x: 0, y: 0 }").unwrap(),
        ))
        .unwrap();
    let labels = offered(&editor, "scroll.offset");
    assert!(labels.iter().any(|label| label == "<record>"), "{labels:?}");
}

#[test]
fn the_existing_value_question_exposes_lists_of_records() {
    let labels = offered(&editor(), "appearance.effect.shadow");
    assert!(labels.iter().any(|label| label == "<list>"), "{labels:?}");
}

#[test]
fn the_existing_value_question_exposes_conditional_values() {
    let editor = editor();
    let labels = offered(&editor, "existence.visible");
    assert!(labels.iter().any(|label| label == "<conditional>"), "{labels:?}");
    let root = ThingRef { page: Page::new("home"), path: vec!["home".into()] };
    let static_labels: Vec<_> = editor
        .options(&Query::SetValue(LineRef::new(&root, "structure.screen")))
        .into_iter()
        .map(|choice| choice.label)
        .collect();
    assert!(!static_labels.iter().any(|label| label == "<conditional>"), "{static_labels:?}");
}

#[test]
fn a_conditional_is_available_without_a_state_declaration() {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage acme/plain\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n\n  thing target\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    let labels = offered(&editor, "existence.visible");
    assert!(labels.iter().any(|label| label == "<conditional>"), "{labels:?}");
}

#[test]
fn record_and_list_lines_are_reachable_through_the_set_target_tree() {
    let editor = editor();
    for (key, form) in [("scroll.offset", "<record>"), ("appearance.effect.shadow", "<list>")] {
        let mut level = None;
        let line = loop {
            let options = editor.options(&Query::SetTarget(level.clone()));
            if let Some(line) = options.iter().find_map(|choice| match &choice.pick {
                Pick::Line(line) if line.key == key => Some(line.clone()),
                _ => None,
            }) {
                break line;
            }
            let path = options.iter().find_map(|choice| match &choice.pick {
                Pick::Level(Level::Path(path)) if key.starts_with(&format!("{path}.")) => Some(path.clone()),
                _ => None,
            });
            let path = path.unwrap_or_else(|| {
                panic!(
                    "`{key}` is unreachable from {level:?}; offered: {:?}",
                    options.iter().map(|c| &c.label).collect::<Vec<_>>()
                )
            });
            assert_ne!(level, Some(Level::Path(path.clone())), "target traversal must advance");
            level = Some(Level::Path(path));
        };
        assert_eq!(line.thing, target());
        let labels: Vec<_> = editor.options(&Query::SetValue(line)).into_iter().map(|c| c.label).collect();
        assert!(labels.iter().any(|label| label == form), "{key}: {labels:?}");
    }
}
