//! Type choices have one identity for each canonical authored type.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{normal::normalize_value, parse_package, parse_value};
use desen_core::value::Value;
use std::collections::BTreeSet;

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let choice = editor
        .options(&Query::ValuePart(draft.clone()))
        .into_iter()
        .find(|choice| choice.label == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    editor.choose_value(draft, &choice.pick).unwrap()
}

#[test]
fn declaration_types_use_unique_canonical_choices_without_losing_named_types() {
    let files = vec![
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/types\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("types.dsn".into(), b"type Count = number\ntype Maybe = number?\n".to_vec()),
        ("pages/work.dsn".into(), b"page work\n\nthing root\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let root = ThingRef { page: Page::new("work"), path: vec!["root".into()] };
    let line = LineRef::new(&root, "state.local");
    let mut draft = editor.begin_value(&line).unwrap();
    for label in ["<declarations>", "add entry", "$state1"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let labels: BTreeSet<_> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels.len(), choices.len(), "every offered type needs a unique canonical label");
    for label in ["any", "number", "text", "Count", "Maybe", "desen::Point"] {
        assert!(labels.contains(label), "normalization must preserve {label}");
    }
    for choice in &choices {
        if let Pick::Value(value) = &choice.pick {
            assert_eq!(*value, normalize_value(value), "{} carries its canonical type", choice.label);
        }
    }
    draft = choose(&editor, &draft, "any");
    draft = choose(&editor, &draft, "without initializer");
    draft = choose(&editor, &draft, "finish");
    assert_eq!(
        editor.finish_value(&draft).unwrap(),
        Command::Set(line, parse_value("state.local", "{ $state1: any }").unwrap())
    );
    assert_ne!(draft.value(), Value::None);
}

#[test]
fn a_designed_consumer_receives_distinct_type_choices_from_the_same_bridge() {
    let source = r#"page consumer

thing consumer
  structure.screen: true
  state.local: { $choices: list<desen::EditorChoice> = [] }
  lifecycle.mount: [
    let $document = parse-package({
      "package.dsn": "desen 1\n\npackage test/choice-document\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
      "pages/work.dsn": "page work\n\nthing root\n",
    }).document,
    let $d0 = begin-value($document, "pages/work.dsn#root@state.local").draft,
    if $d0 != none then [
      let $c0 = find(value-options($document, $d0).choices, $c -> $c.label == "<declarations>"),
      if $c0 != none then [
        let $d1 = choose-value($document, $d0, $c0).draft,
        if $d1 != none then [
          let $c1 = find(value-options($document, $d1).choices, $c -> $c.label == "add entry"),
          if $c1 != none then [
            let $d2 = choose-value($document, $d1, $c1).draft,
            if $d2 != none then [
              let $c2 = find(value-options($document, $d2).choices, $c -> $c.label == "$state1"),
              if $c2 != none then [
                let $d3 = choose-value($document, $d2, $c2).draft,
                if $d3 != none then set $choices = value-options($document, $d3).choices,
              ],
            ],
          ],
        ],
      ],
    ],
  ]
"#;
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/choice-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), source.as_bytes().to_vec()),
    ];
    let (package, diagnostics) = desen_core::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let mut runtime = desen_core::runtime::Runtime::new(&package.unwrap()).unwrap();
    let mut host = desen_core::runtime::NoHost;
    runtime.launch(
        &mut host,
        desen_core::runtime::LaunchOptions {
            seed: 7,
            time: 0.0,
            environment: test_host::environment(),
            storage: Vec::new(),
        },
    );
    assert!(runtime.take_diagnostics().is_empty());
    let root = runtime.find("screens/consumer.dsn#consumer").unwrap();
    let Some(Value::List(choices)) = runtime.state(&mut host, root, "choices") else { panic!() };
    assert!(!choices.is_empty(), "the designed consumer must reach the real type question");
    let labels: Vec<_> = choices
        .iter()
        .map(|choice| {
            let Value::Record(fields) = choice else { panic!() };
            let Some(Value::Text(label)) = fields.get("label") else { panic!() };
            label.to_string()
        })
        .collect();
    assert_eq!(
        labels.iter().collect::<BTreeSet<_>>().len(),
        labels.len(),
        "the bridge cannot return colliding row identities"
    );
}
