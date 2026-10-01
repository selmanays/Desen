//! Action values use the same typed choices as property expressions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};
use desen_core::types::Type;
use desen_core::value::Value;

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/action-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $flag = false, $count = 0, $label = \"old\", $delay = 2s }\n  state.derived: { $readonly = $count + 1 }\n\n  thing target\n    structure.each: [true, false] key $index\n\n  thing sibling\n    state.local: { $secret = true }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor.apply(&Command::Select(Some(target()))).unwrap()
}

fn target() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }
}

fn line() -> LineRef {
    LineRef::new(&target(), "interaction.pointer.click")
}

fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    editor.options(&Query::ValuePart(draft.clone())).into_iter().map(|c| c.label).collect()
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let pick =
        &choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}")).pick;
    let next = editor.choose_value(draft, pick).unwrap();
    assert_eq!(format_package(editor.document()), before, "choices never author their completion witnesses");
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == label).unwrap().pick else { panic!() };
    editor.complete_value_input(draft, input, text).unwrap()
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) -> Editor {
    assert!(draft.is_complete());
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(
            draft.line().clone(),
            desen_core::syntax::normal::normalize_value(&parse_value(&draft.line().key, source).unwrap())
        )
    );
    let result = editor.apply(&command).unwrap();
    assert!(result.errors().is_empty(), "{:?}", result.errors());
    result
}

#[test]
fn action_forms_are_reachable_from_the_existing_value_question() {
    let editor = editor();
    let choices = editor.options(&Query::SetValue(line()));
    for label in ["<set>", "<toggle>", "<increment>", "<list>"] {
        assert!(choices.iter().any(|c| c.label == label), "{label}: {choices:?}");
    }
    let choices = editor
        .options(&Query::SetTarget(Some(desen_core::editor::Level::Path("interaction.pointer".into()))));
    assert!(choices.iter().any(|c| c.pick == Pick::Line(line())), "{choices:?}");
    for key in ["lifecycle.mount", "logic.when($flag)", "interaction.keyboard.key(\"Enter\", press)"] {
        let draft = editor.begin_value(&LineRef::new(&target(), key)).unwrap();
        let draft = choose(&editor, &draft, "<toggle>");
        let draft = choose(&editor, &draft, "$flag");
        finish(&editor, &draft, "toggle $flag");
    }
    // An invalid handler key may be asked about, but no value is ever written to it.
    let invalid = editor.begin_value(&LineRef::new(&target(), "events.on.unknown")).unwrap();
    let invalid = choose(&editor, &invalid, "<list>");
    assert!(!labels(&editor, &invalid).contains(&"finish".into()), "an invalid handler key gets no value");
    assert!(editor.finish_value(&invalid).is_err());
}

#[test]
fn set_asks_for_a_writable_target_then_its_typed_value() {
    let editor = editor();
    let draft = editor.begin_value(&line()).unwrap();
    let draft = choose(&editor, &draft, "<set>");
    let offered = labels(&editor, &draft);
    for name in ["$flag", "$count", "$label", "$delay"] {
        assert!(offered.contains(&name.to_string()), "{offered:?}");
    }
    for name in ["$readonly", "$item", "$index", "$secret"] {
        assert!(!offered.contains(&name.to_string()), "{offered:?}");
    }
    let draft = choose(&editor, &draft, "$label");
    assert_eq!(draft.expected_type(), Some(&Type::Text));
    assert!(!labels(&editor, &draft).contains(&"<number>".into()));
    let draft = input(&editor, &draft, "<text>", "new label");
    finish(&editor, &draft, "set $label = \"new label\"");
}

#[test]
fn toggle_and_increment_filter_targets_without_choosing_them() {
    let editor = editor();
    let draft = editor.begin_value(&line()).unwrap();
    let toggle = choose(&editor, &draft, "<toggle>");
    assert_eq!(labels(&editor, &toggle), ["$flag"]);
    assert!(!toggle.is_complete());
    let toggle = choose(&editor, &toggle, "$flag");
    finish(&editor, &toggle, "toggle $flag");
    let increment = choose(&editor, &draft, "<increment>");
    assert_eq!(labels(&editor, &increment), ["$count", "$delay"]);
    let increment = choose(&editor, &increment, "$delay");
    assert_eq!(increment.expected_type(), Some(&Type::Duration));
    assert!(!increment.is_complete(), "no step is supplied for the designer");
    let increment = input(&editor, &increment, "<duration>", "250ms");
    finish(&editor, &increment, "increment $delay by 250ms");
}

#[test]
fn action_lists_are_atomic_ordered_and_do_not_nest_directly() {
    let editor = editor();
    let draft = editor.begin_value(&line()).unwrap();
    let draft = choose(&editor, &draft, "<list>");
    assert_eq!(labels(&editor, &draft), ["add item", "finish"]);
    let draft = choose(&editor, &draft, "add item");
    assert!(!labels(&editor, &draft).contains(&"<list>".into()));
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$count");
    let draft = input(&editor, &draft, "<number>", "3");
    let single = choose(&editor, &draft, "finish");
    finish(&editor, &single, "set $count = 3");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "<increment>");
    let draft = choose(&editor, &draft, "$count");
    let draft = input(&editor, &draft, "<number>", "2");
    let draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "[set $count = 3, increment $count by 2]");
    use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut runtime = Runtime::new(after.document()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let target = runtime.find("screens/home.dsn#home/target[0]").unwrap();
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        target,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "count"), Some(Value::Number(5.0)));
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn action_operands_reuse_nested_expression_forms_and_context_validation() {
    let editor = editor();
    let draft = editor.begin_value(&line()).unwrap();
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$label");
    let draft = choose(&editor, &draft, "<conditional>");
    let draft = choose(&editor, &draft, "$flag");
    let draft = input(&editor, &draft, "<text>", "on");
    let draft = input(&editor, &draft, "<text>", "off");
    let after = finish(&editor, &draft, "set $label = $flag ? \"on\" : \"off\"");
    assert!(after.finish_value(&draft).is_err(), "a draft cannot cross a changed document");
    let property = editor.begin_value(&LineRef::new(&target(), "existence.visible")).unwrap();
    assert!(!labels(&editor, &property).contains(&"<set>".into()));
    let incomplete = choose(&editor, &editor.begin_value(&line()).unwrap(), "<set>");
    assert!(editor.choose_value(&incomplete, &Pick::Value(Value::Number(2.0))).is_err());
}

#[test]
fn increment_resolves_named_numeric_types_for_choices_and_execution() {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/named-actions\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("types.dsn".into(), b"type Count = number\ntype Total = Count\ntype Distance = length\ntype Rotation = angle\ntype Delay = duration\ntype Instant = time\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $count: Total = 1, $distance: Distance = 2, $rotation: Rotation = 3deg, $delay: Delay = 4ms, $instant: Instant = now() }\n\n  thing target\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    let canonical = "[increment $count by 5, increment $distance by 6, increment $rotation by 7deg, increment $delay by 8ms, increment $instant by 9ms]";
    let checked = editor.apply(&Command::Set(line(), parse_value(&line().key, canonical).unwrap()));
    assert!(checked.is_ok(), "numeric aliases are structural: {checked:?}");
    let mut draft = editor.begin_value(&line()).unwrap();
    draft = choose(&editor, &draft, "<list>");
    for (target, ty, input_kind, amount) in [
        ("$count", Type::Number, "<number>", "5"),
        ("$distance", Type::Length, "<length>", "6"),
        ("$rotation", Type::Angle, "<angle>", "7deg"),
        ("$delay", Type::Duration, "<duration>", "8ms"),
        ("$instant", Type::Duration, "<duration>", "9ms"),
    ] {
        draft = choose(&editor, &draft, "add item");
        draft = choose(&editor, &draft, "<increment>");
        draft = choose(&editor, &draft, target);
        assert_eq!(draft.expected_type(), Some(&ty));
        draft = input(&editor, &draft, input_kind, amount);
    }
    draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, canonical);
    use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut runtime = Runtime::new(after.document()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let target = runtime.find("screens/home.dsn#home/target").unwrap();
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        target,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    for (name, expected) in [
        ("count", Value::Number(6.0)),
        ("distance", Value::Number(8.0)),
        ("rotation", Value::Angle(10.0)),
        ("delay", Value::Duration(12.0)),
        ("instant", Value::Time(9.0)),
    ] {
        assert_eq!(runtime.state(&mut host, root, name), Some(expected));
    }
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn optional_numeric_aliases_offer_the_same_increment_as_their_definitions() {
    for ty in ["number?", "Maybe", "Again"] {
        let files = [
            (
                "package.dsn".into(),
                b"desen 1\n\npackage acme/optional-actions\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"
                    .to_vec(),
            ),
            ("types.dsn".into(), b"type Count = number\ntype Maybe = Count?\ntype Again = Maybe?\n".to_vec()),
            (
                "pages/home.dsn".into(),
                format!("page home\n\nthing home\n  state.local: {{ $count: {ty} = 1 }}\n\n  thing target\n")
                    .into_bytes(),
            ),
        ];
        let (package, diagnostics) = parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let editor = Editor::new(&package.unwrap());
        assert!(editor.errors().is_empty(), "{:?}", editor.errors());
        let draft = editor.begin_value(&line()).unwrap();
        assert!(labels(&editor, &draft).contains(&"<increment>".into()), "{ty}");
        let draft = choose(&editor, &draft, "<increment>");
        let draft = choose(&editor, &draft, "$count");
        assert_eq!(draft.expected_type(), Some(&Type::Number));
        let draft = input(&editor, &draft, "<number>", "2");
        finish(&editor, &draft, "increment $count by 2");
    }
}
