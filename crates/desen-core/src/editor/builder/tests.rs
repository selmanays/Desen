#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use crate::editor::{Page, Target, ThingRef};

fn editor(body: &str) -> Editor {
    editor_with_files(body, &[])
}

fn editor_with_files(body: &str, extra: &[(&str, &str)]) -> Editor {
    let mut files = vec![
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/workspace.dsn".to_string(), format!("page workspace\n\n{body}").into_bytes()),
    ];
    files.extend(extra.iter().map(|(file, text)| (file.to_string(), text.as_bytes().to_vec())));
    let (package, diagnostics) = crate::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
    editor
}

#[test]
fn an_existing_empty_list_can_be_built_into_a_nonempty_list() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: caption\n  items: []\n",
        &[(
            "templates/caption.dsn",
            "thing caption\n  structure.template: true\n  structure.parameters: { $items: list<text> = [] }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "items")).unwrap();
    let builder = choose(builder, "list");
    let builder = enter(builder, "<text>", "hello");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("items: [\"hello\"]"))
    );
}

#[test]
fn expression_form_labels_cannot_collide_with_authored_symbols() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: caption\n  phase: ready\n",
        &[(
            "templates/caption.dsn",
            "thing caption\n  structure.template: true\n  structure.parameters: { $phase: conditional | ready = ready }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "phase")).unwrap();
    let question = builder.question().unwrap();
    let labels = question
        .choices
        .iter()
        .map(|choice| choice.label.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(labels.len(), question.choices.len());
    assert!(
        question
            .choices
            .iter()
            .any(|choice| choice.label == "conditional" && matches!(choice.pick, BuilderPick::Value(_)))
    );
    assert!(
        question
            .choices
            .iter()
            .any(|choice| choice.label == "<conditional>" && choice.pick == BuilderPick::Conditional)
    );
}

#[test]
fn an_existing_atomic_action_can_be_replaced_by_a_built_state_action() {
    let editor =
        editor("thing form\n  state.local: { $count = 0 }\n  interaction.pointer.click: focus none\n");
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "interaction.pointer.click")).unwrap();
    let builder = choose(builder, "increment $count");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("increment $count"))
    );
}

fn thing(path: &str) -> ThingRef {
    ThingRef { page: Page::new("workspace"), path: path.split('/').map(str::to_string).collect() }
}

fn choice(builder: &ValueBuilder, label: &str) -> BuilderChoice {
    let question = builder.question().expect("an unfinished question");
    question
        .choices
        .iter()
        .find(|choice| choice.label == label)
        .cloned()
        .unwrap_or_else(|| panic!("{label} was not offered: {question:#?}"))
}

fn choose(builder: ValueBuilder, label: &str) -> ValueBuilder {
    builder.choose(&choice(&builder, label)).unwrap()
}

fn enter(builder: ValueBuilder, kind: &str, text: &str) -> ValueBuilder {
    builder.enter(&choice(&builder, kind), text).unwrap()
}

#[test]
fn typed_records_require_explicit_fields_and_preserve_nested_field_types() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n  payload: { title: \"Before\", count: 0, meta: { enabled: false }, tags: [] }\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $payload: { title: text, count: number, meta: { enabled: boolean, note: text? }, tags: list<text> } }\n",
        )],
    );
    let before = editor.document().clone();
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "payload")).unwrap();
    let builder = choose(builder, "record");
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "finish"));
    assert!(builder.finish(&editor).is_err());
    let builder = choose(builder, "add field title");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Text));
    let builder = enter(builder, "<text>", "After");
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "add field title"));
    let builder = choose(builder, "add field count");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Number));
    let builder = enter(builder, "<number>", "7");
    let builder = choose(builder, "add field meta");
    let builder = choose(builder, "record");
    let builder = choose(builder, "add field enabled");
    let builder = choose(builder, "true");
    let builder = choose(builder, "add field note");
    let builder = enter(builder, "<text>", "Explicit optional field");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "add field tags");
    let builder = choose(builder, "list");
    let builder = enter(builder, "<text>", "new");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    assert!(builder.question().is_none());
    assert_eq!(editor.document(), &before);
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
    assert!(crate::syntax::format_package(next.document()).iter().any(|(_, source)| source.contains(
        "payload: { title: \"After\", count: 7, meta: { enabled: true, note: \"Explicit optional field\" }, tags: [\"new\"] }"
    )));
}

#[test]
fn named_record_arguments_start_without_a_preexisting_literal() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n",
        &[
            ("types.dsn", "type Payload = { title: text, count: number, note: text? }\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $payload: Payload = { title: \"Default\", count: 0 } }\n",
            ),
        ],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "payload"));
    assert!(builder.is_ok(), "a record completion must be available: {builder:?}");
    let builder = choose(builder.unwrap(), "record");
    let builder = choose(builder, "add field count");
    let builder = enter(builder, "<number>", "12");
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "finish"));
    let builder = choose(builder, "add field title");
    let builder = enter(builder, "<text>", "Chosen");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("payload: { count: 12, title: \"Chosen\" }"))
    );
    assert!(!crate::syntax::normal::has_hole(&builder.draft()));
}

#[test]
fn typed_maps_ask_for_literal_keys_and_reject_normalized_duplicates() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n  labels: { old: \"Before\" }\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $labels: map<text> = {} }\n",
        )],
    );
    let before = editor.document().clone();
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "labels")).unwrap();
    let builder = choose(builder, "map");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Text));
    assert!(builder.finish(&editor).is_err());
    let builder = enter(builder, "<text>", "user.name");
    let builder = enter(builder, "<text>", "Chosen");
    let builder = choose(builder, "add entry");
    let builder = enter(builder, "<text>", "e\u{301}");
    let builder = enter(builder, "<text>", "Accent");
    let builder = choose(builder, "add entry");
    let pending = builder.draft();
    assert!(builder.enter(&choice(&builder, "<text>"), "é").is_err());
    assert_eq!(builder.draft(), pending);
    assert_eq!(editor.document(), &before);
    let builder = enter(builder, "<text>", "last");
    let builder = enter(builder, "<text>", "End");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    let actual = &tree::thing(next.document(), &thing("form")).unwrap().arguments["labels"].value;
    let expected =
        crate::syntax::parse_expr(r#"{ "user.name": "Chosen", "é": "Accent", last: "End" }"#).unwrap();
    assert_eq!(actual, &expected);
}

#[test]
fn anonymous_records_use_name_inputs_and_typed_value_questions() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n  payload: { existing: \"Before\" }\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $payload: any }\n",
        )],
    );
    let before = editor.document().clone();
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "payload")).unwrap();
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "none"));
    let builder = choose(builder, "record");
    assert!(builder.enter(&choice(&builder, "<name>"), "not a name").is_err());
    let builder = enter(builder, "<name>", "title");
    let builder = enter(builder, "<text>", "Chosen");
    let builder = choose(builder, "add field");
    assert!(builder.enter(&choice(&builder, "<name>"), "title").is_err());
    let builder = choose(builder, "field-1");
    let builder = choose(builder, "true");
    let builder = choose(builder, "add field");
    let builder = enter(builder, "<name>", "items");
    let builder = choose(builder, "list");
    let builder = enter(builder, "<number>", "7");
    let builder = choose(builder, "add item");
    let builder = choose(builder, "none");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    assert_eq!(editor.document(), &before);
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    let actual = &tree::thing(next.document(), &thing("form")).unwrap().arguments["payload"].value;
    let expected =
        crate::syntax::parse_expr(r#"{ title: "Chosen", field-1: true, items: [7, none] }"#).unwrap();
    assert_eq!(actual, &expected);
}

#[test]
fn later_untyped_list_records_offer_prior_join_field_names() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n  items: []\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $items: list<any> = [] }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "items")).unwrap();
    let builder = choose(builder, "list");
    let builder = choose(builder, "record");
    let builder = enter(builder, "<name>", "title");
    let builder = enter(builder, "<text>", "First");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "add item");
    let builder = choose(builder, "record");
    let builder = choose(builder, "title");
    let builder = enter(builder, "<text>", "Second");
    let builder = choose(builder, "add field");
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "title"));
    let builder = choose(builder, "field-1");
    let builder = enter(builder, "<number>", "2");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    let actual = &tree::thing(next.document(), &thing("form")).unwrap().arguments["items"].value;
    let expected =
        crate::syntax::parse_expr(r#"[{ title: "First" }, { title: "Second", field-1: 2 }]"#).unwrap();
    assert_eq!(actual, &expected);
}

#[test]
fn a_record_can_replace_a_typed_record_reference_without_losing_the_construction_choice() {
    let editor = editor_with_files(
        "thing form\n  state.local: { $seed: { title: text, count: number } = { title: \"State\", count: 3 } }\n\n  thing card-holder\n    structure.instance: card\n    payload: $seed\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $payload: { title: text, count: number } }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form/card-holder"), "payload")).unwrap();
    let builder = choose(builder, "record");
    let builder = choose(builder, "add field title");
    let builder = enter(builder, "<text>", "Explicit");
    let builder = choose(builder, "add field count");
    let builder = enter(builder, "<number>", "9");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(crate::syntax::format_package(next.document()).iter().any(|(_, source)| {
        source.contains("payload: { title: \"Explicit\", count: 9 }")
            && source.contains("$seed: { title: text, count: number } = { title: \"State\", count: 3 }")
    }));
}

#[test]
fn bind_arguments_offer_only_compatible_writable_references() {
    let editor = editor_with_files(
        "thing form\n  state.local: { $first = \"First\", $second = \"Second\", $count = 0 }\n  state.derived: { $computed = $first }\n\n  thing input\n    structure.instance: field\n",
        &[(
            "templates/field.dsn",
            "thing field\n  structure.template: true\n  structure.parameters: { $value: bind text = \"\" }\n",
        )],
    );
    let line = LineRef::new(&thing("form/input"), "value");
    let builder = editor.value_builder(&line);
    assert!(builder.is_ok(), "a bind argument must have typed lvalue questions: {builder:?}");
    let builder = builder.unwrap();
    let labels =
        builder.question().unwrap().choices.into_iter().map(|choice| choice.label).collect::<Vec<_>>();
    assert!(labels.contains(&"$first".to_string()) && labels.contains(&"$second".to_string()));
    assert_eq!(labels.len(), 2, "literals, computed values and incompatible cells are not bind targets");
    let builder = choose(builder, "$second");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("value: $second"))
    );
    assert!(builder.finish(&next).is_err());
}

#[test]
fn bind_argument_choices_exclude_overlapping_host_cells() {
    let editor = editor_with_files(
        "thing form\n  state.local: { $first = \"First\", $second = \"Second\" }\n\n  thing input\n    structure.instance: field\n    left: $first\n",
        &[(
            "templates/field.dsn",
            "thing field\n  structure.template: true\n  structure.parameters: { $left: bind text = \"\", $right: bind text = \"\" }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form/input"), "right"));
    assert!(builder.is_ok(), "a non-overlapping host cell must be offered: {builder:?}");
    let builder = builder.unwrap();
    let choices = builder.question().unwrap().choices;
    assert!(!choices.iter().any(|choice| choice.label == "$first"));
    let next = editor.apply(&choose(builder, "$second").finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
}

#[test]
fn a_conditional_is_built_from_typed_questions_without_source_or_document_holes() {
    let editor = editor(
        "thing form\n  state.local: { $enabled = false }\n\n  thing label\n    content.text.value: \"Ready\"\n",
    );
    let before = editor.document().clone();
    let line = LineRef::new(&thing("form/label"), "content.text.value");
    let builder = editor.value_builder(&line).unwrap();
    assert_eq!(builder.question().unwrap().expected, Some(Type::Text));
    assert!(builder.finish(&editor).is_err());
    let builder = choose(builder, "conditional");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Boolean));
    assert!(
        !builder
            .question()
            .unwrap()
            .choices
            .iter()
            .any(|choice| matches!(choice.pick, BuilderPick::Value(Value::Boolean(_))))
    );
    let builder = choose(builder, "$enabled");
    let builder = enter(builder, "<text>", "Enabled");
    let builder = enter(builder, "<text>", "Disabled");
    assert!(builder.question().is_none());
    assert_eq!(editor.document(), &before);
    let command = builder.finish(&editor).unwrap();
    let next = editor.apply(&command).unwrap();
    assert!(next.errors().is_empty());
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("$enabled ? \"Enabled\" : \"Disabled\""))
    );
}

#[test]
fn typed_state_and_form_action_share_the_same_builder() {
    let editor = editor("thing form\n\n  thing field\n    input.type: line\n");
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "state.local")).unwrap();
    let builder = choose(builder, "add text state");
    let builder = enter(builder, "<text>", "");
    let builder = choose(builder, "add text state");
    let builder = enter(builder, "<text>", "");
    let builder = choose(builder, "finish");
    let editor = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    let binding = editor.value_builder(&LineRef::new(&thing("form/field"), "input.value")).unwrap();
    let binding = choose(binding, "$state1");
    let editor = editor.apply(&binding.finish(&editor).unwrap()).unwrap();
    let line = LineRef::new(&thing("form/field"), "input.commit");
    let builder = editor.value_builder(&line).unwrap();
    let builder = choose(builder, "set $state2");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Text));
    let event_value = builder
        .scope()
        .iter()
        .find(|binding| binding.label == "event.value")
        .cloned()
        .expect("typed input event payload");
    assert_eq!(event_value.ty, Type::Text);
    let builder = choose(builder, "event.value");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("set $state2 = event.value"))
    );
}

#[test]
fn a_contract_action_is_built_from_its_declared_argument_types() {
    let editor = editor_with_files(
        "thing form\n  structure.screen: true\n\n  thing send\n",
        &[
            ("contract.dsn", "action submit(message: text, retries: number): none\n"),
            ("samples/submit.dsn", "sample submit\n"),
        ],
    );
    let builder =
        editor.value_builder(&LineRef::new(&thing("form/send"), "interaction.pointer.click")).unwrap();
    let builder = choose(builder, "invoke submit");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Text));
    let builder = enter(builder, "<text>", "Send this message");
    assert_eq!(builder.question().unwrap().expected, Some(Type::Number));
    let builder = enter(builder, "<number>", "3");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("invoke submit(message: \"Send this message\", retries: 3)"))
    );
}

#[test]
fn scope_types_come_from_the_checker_and_renamed_bindings_require_a_new_draft() {
    let editor = editor(
        "thing form\n  state.local: { $enabled = false }\n\n  thing label\n    content.text.value: \"Ready\"\n",
    );
    let line = LineRef::new(&thing("form/label"), "content.text.value");
    let builder = enter(editor.value_builder(&line).unwrap(), "<text>", "Changed");
    let renamed =
        editor.apply(&Command::Rename(Target::Thing(thing("form/label")), "title".to_string())).unwrap();
    assert!(builder.finish(&renamed).is_err());
    let builder = renamed.value_builder(&LineRef::new(&thing("form/title"), "content.text.value")).unwrap();
    assert!(builder.scope().iter().any(|binding| binding.label == "$enabled" && binding.ty == Type::Boolean));
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "$enabled"));
}

#[test]
fn invalid_literals_and_forged_answers_cannot_change_a_draft_or_the_editor() {
    let editor = editor("thing form\n  existence.opacity: 0.5\n");
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "existence.opacity")).unwrap();
    let before = builder.draft();
    let input = choice(&builder, "<number>");
    assert!(
        !builder
            .question()
            .unwrap()
            .choices
            .iter()
            .any(|choice| { matches!(choice.pick, BuilderPick::Value(Value::Number(_))) })
    );
    assert!(builder.enter(&input, "2").is_err());
    assert!(builder.enter(&input, "$invented").is_err());
    let forged = BuilderChoice {
        label: "arbitrary expression".to_string(),
        pick: BuilderPick::Value(expr(Node::Var { name: Rc::from("invented") })),
    };
    assert!(builder.choose(&forged).is_err());
    assert_eq!(builder.draft(), before);
    assert!(editor.errors().is_empty());
}

#[test]
fn generated_state_names_skip_locals_and_aliases_in_the_whole_independent_subtree() {
    let editor = editor(
        "thing form\n  state.local: { $state1 = 0 }\n\n  thing button\n    interaction.pointer.click: [let $state2 = 1, copy $state2]\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "state.local")).unwrap();
    let builder = choose(builder, "add text state");
    let builder = enter(builder, "<text>", "");
    let builder = choose(builder, "finish");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    let source = crate::syntax::format_package(next.document())
        .into_iter()
        .find(|(file, _)| file == "pages/workspace.dsn")
        .unwrap()
        .1;
    assert!(source.contains("$state3: text"));
    assert!(source.contains("let $state2 = 1"));
}

#[test]
fn global_validation_keeps_read_only_scope_bindings_out_of_action_targets() {
    let editor = editor(
        "thing form\n  state.local: { $count = 0 }\n  state.derived: { $doubled = $count + $count }\n  interaction.pointer.click: increment $count\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "interaction.pointer.click")).unwrap();
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|choice| choice.label == "set $count"));
    assert!(!question.choices.iter().any(|choice| choice.label == "set $doubled"));
    let builder = choose(builder, "set $count");
    let builder = enter(builder, "<number>", "42");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn existing_errors_are_kept_without_allowing_a_new_builder_error() {
    let mut editor = editor("thing form\n\n  thing label\n");
    let mut package = editor.document().clone();
    let field = package.pages.get_mut("workspace").unwrap().trees[0]
        .things
        .iter_mut()
        .find(|thing| thing.name == "label")
        .unwrap();
    field.properties.push((
        "content.text.value".to_string(),
        crate::syntax::document::Member::new(expr(Node::Var { name: Rc::from("missing") })),
    ));
    editor = Editor::new(&package);
    assert!(!editor.errors().is_empty());
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "existence.opacity")).unwrap();
    let builder = enter(builder, "<number>", "0.8");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert_eq!(next.errors().len(), editor.errors().len());
}

#[test]
fn adding_a_state_cannot_preserve_an_unfilled_action_name_in_an_old_default() {
    let editor = editor("thing form\n  structure.screen: true\n");
    let mut package = editor.document().clone();
    let builtin = |name: &str| expr(Node::TBuiltin { name: Rc::from(name), args: Vec::new() });
    let ty = expr(Node::TOptional {
        ty: expr(Node::TBuiltin { name: Rc::from("handle"), args: vec![builtin("none")] }),
    });
    let default = expr(Node::Invoke { target: crate::syntax::node::NameOrHole::Hole, arguments: Vec::new() });
    package.pages.get_mut("workspace").unwrap().trees[0].things[0].properties.push((
        "state.local".to_string(),
        crate::syntax::document::Member::new(expr(Node::Declarations {
            entries: vec![crate::syntax::node::DeclEntry {
                name: Rc::from("pending"),
                ty: Some(ty),
                range: None,
                value: Some(default),
                key: None,
            }],
        })),
    ));
    let editor = Editor::new(&package);
    assert!(editor.errors().iter().any(|diagnostic| diagnostic.code == "D2707"));
    let before = crate::syntax::format_package(editor.document());
    assert!(editor.value_builder(&LineRef::new(&thing("form"), "state.local")).is_err());
    assert_eq!(crate::syntax::format_package(editor.document()), before);
}

#[test]
fn a_comparison_operand_uses_its_own_type_inside_a_ranged_property() {
    let editor = editor("thing form\n  existence.opacity: 0.5\n  state.local: { $count = 0 }\n");
    let builder = editor.value_builder(&LineRef::new(&thing("form"), "existence.opacity")).unwrap();
    let builder = choose(builder, "conditional");
    let builder = choose(builder, "== (number)");
    let builder = choose(builder, "$count");
    let builder = enter(builder, "<number>", "10");
    let builder = enter(builder, "<number>", "0.5");
    let builder = enter(builder, "<number>", "1");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
    assert!(
        crate::syntax::format_package(next.document())
            .iter()
            .any(|(_, source)| source.contains("$count == 10 ? 0.5 : 1"))
    );
}

#[test]
fn an_authored_map_reorder_invalidates_a_draft_even_when_language_values_are_equal() {
    let editor = editor(
        "thing form\n  identity.metadata: { a: \"one\", b: \"two\" }\n\n  thing label\n    content.text.value: \"Ready\"\n",
    );
    let line = LineRef::new(&thing("form/label"), "content.text.value");
    let builder = enter(editor.value_builder(&line).unwrap(), "<text>", "Updated");
    let reordered = Value::record(
        [(Rc::from("b"), Value::text("two")), (Rc::from("a"), Value::text("one"))].into_iter().collect(),
    );
    let next =
        editor.apply(&Command::Set(LineRef::new(&thing("form"), "identity.metadata"), reordered)).unwrap();
    assert_eq!(editor.document(), next.document(), "language equality ignores map order");
    assert_ne!(
        crate::syntax::format_package(editor.document()),
        crate::syntax::format_package(next.document())
    );
    assert!(builder.finish(&next).is_err());
    let selected = editor.apply(&Command::Select(Some(thing("form/label")))).unwrap();
    assert!(builder.finish(&selected).is_ok(), "selection does not replace the document snapshot");
}

#[test]
fn repeated_operator_expansion_stops_at_the_language_source_limit() {
    let editor = editor("thing form\n");
    let mut builder = editor.value_builder(&LineRef::new(&thing("form"), "existence.visible")).unwrap();
    let mut expanded = 0;
    for _ in 0..=crate::syntax::lexer::MAX_NESTING {
        let next = builder.question().unwrap().choices.into_iter().find(|choice| choice.label == "not");
        let Some(next) = next else { break };
        builder = builder.choose(&next).unwrap();
        expanded += 1;
    }
    assert!(expanded > 0 && expanded < crate::syntax::lexer::MAX_NESTING);
    assert!(!builder.question().unwrap().choices.iter().any(|choice| choice.label == "not"));
    let builder = choose(builder, "false");
    let next = editor.apply(&builder.finish(&editor).unwrap()).unwrap();
    assert!(next.errors().is_empty());
}

#[test]
fn nested_list_records_offer_only_fields_at_the_same_join_position() {
    let editor = editor_with_files(
        "thing form\n  structure.instance: card\n  items: []\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $items: list<any> = [] }\n",
        )],
    );
    let builder = choose(editor.value_builder(&LineRef::new(&thing("form"), "items")).unwrap(), "list");
    let builder = choose(builder, "list");
    let builder = choose(builder, "record");
    let builder = enter(builder, "<name>", "meta");
    let builder = choose(builder, "record");
    let builder = enter(builder, "<name>", "title");
    let builder = enter(builder, "<text>", "First");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "add field");
    let builder = enter(builder, "<name>", "outer");
    let builder = enter(builder, "<number>", "1");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "add item");
    let builder = choose(builder, "list");
    let builder = choose(builder, "record");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "meta"), "{question:#?}");
    assert!(question.choices.iter().any(|c| c.label == "outer"));
    assert!(!question.choices.iter().any(|c| c.label == "title"));
    let builder = choose(builder, "meta");
    let builder = choose(builder, "record");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "title"), "{question:#?}");
    assert!(!question.choices.iter().any(|c| c.label == "outer"));
    let builder = choose(builder, "title");
    let builder = enter(builder, "<text>", "Second");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    let builder = choose(builder, "finish");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn conditional_questions_use_checker_narrowed_bindings_without_leaking_to_else() {
    let editor = editor_with_files(
        "thing owner\n  state.local: { $label: text? }\n\n  thing form\n    structure.instance: card\n    title: \"Before\"\n",
        &[(
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("owner/form"), "title")).unwrap();
    let builder = choose(builder, "conditional");
    let builder = choose(builder, "!= (text?)");
    let builder = choose(builder, "$label");
    let builder = choose(builder, "none");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "$label"), "{question:#?}");
    let builder = choose(builder, "$label");
    assert!(!builder.question().unwrap().choices.iter().any(|c| c.label == "$label"));
    let builder = enter(builder, "<text>", "Empty");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn conditional_leaf_holes_offer_none_from_the_checkers_optional_context() {
    let editor = editor(
        "thing form\n  state.local: { $ready = false }\n\n  thing label\n    content.text.value: \"Before\"\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form/label"), "content.text.value")).unwrap();
    let builder = choose(builder, "conditional");
    let builder = choose(builder, "$ready");
    let builder = enter(builder, "<text>", "Ready");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "none"), "{question:#?}");
    let builder = choose(builder, "none");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn test_holes_offer_presence_and_any_without_optional_boolean_or_nested_presence() {
    let editor = editor(
        "thing owner\n  state.local: { $title: text?, $ready: boolean?, $raw: any = 0 }\n\n  thing label\n    content.text.value: \"Before\"\n",
    );
    let line = LineRef::new(&thing("owner/label"), "content.text.value");
    let start = editor.value_builder(&line).unwrap();
    let builder = choose(start.clone(), "conditional");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "$title"), "{question:#?}");
    assert!(question.choices.iter().any(|c| c.label == "$raw"));
    assert!(!question.choices.iter().any(|c| c.label == "$ready"));
    let negated = choose(builder.clone(), "not");
    assert!(!negated.question().unwrap().choices.iter().any(|c| c.label == "$title"));
    let conjunction = choose(builder.clone(), "and");
    assert!(!conjunction.question().unwrap().choices.iter().any(|c| c.label == "$title"));
    let builder = choose(builder, "$title");
    let builder = choose(builder, "$title");
    let builder = enter(builder, "<text>", "Empty");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
    let builder = choose(start, "conditional");
    let builder = choose(builder, "$raw");
    let builder = enter(builder, "<text>", "Present");
    let builder = choose(builder, "none");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn custom_handler_builders_read_payload_and_changes_use_the_same_scope_query() {
    let editor = editor(
        "thing owner\n  state.local: { $count = 0, $observed = 0 }\n  events.custom: [picked: { amount: number }]\n  events.on.picked: focus none\n  logic.when($count, changes): focus none\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("owner"), "events.on.picked"));
    assert!(builder.is_ok(), "{builder:?}");
    let builder = choose(builder.unwrap(), "set $count");
    let builder = choose(builder, "event.amount");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
    let builder =
        editor.value_builder(&LineRef::new(&thing("owner"), "logic.when($count, changes)")).unwrap();
    let builder = choose(builder, "set $observed");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "event.previous"));
    let builder = choose(builder, "event.value");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn capture_handler_builders_read_the_ontology_event_payload() {
    let editor = editor(
        "thing owner\n  state.local: { $count = 0 }\n  events.capture.interaction.pointer.click: focus none\n",
    );
    let builder =
        editor.value_builder(&LineRef::new(&thing("owner"), "events.capture.interaction.pointer.click"));
    assert!(builder.is_ok(), "{builder:?}");
    let builder = choose(builder.unwrap(), "set $count");
    let builder = choose(builder, "event.count");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn listener_handler_builders_read_the_listened_custom_event_payload() {
    let editor = editor(
        "thing owner\n  state.local: { $count = 0 }\n\n  thing sender\n    events.custom: [picked: { amount: number }]\n\n  thing listener\n    events.listen.sender.picked: focus none\n",
    );
    let builder =
        editor.value_builder(&LineRef::new(&thing("owner/listener"), "events.listen.sender.picked"));
    assert!(builder.is_ok(), "{builder:?}");
    let builder = choose(builder.unwrap(), "set $count");
    let builder = choose(builder, "event.amount");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn handle_handler_builders_read_the_optional_result_payload() {
    let editor = editor(
        "thing owner\n  state.local: { $pending: handle<number>?, $result: number? }\n\n  thing receiver\n    network.response($pending): focus none\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("owner/receiver"), "network.response($pending)"));
    assert!(builder.is_ok(), "{builder:?}");
    let builder = choose(builder.unwrap(), "set $result");
    let builder = choose(builder, "event.result");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn event_values_are_offered_for_whole_record_and_scalar_stream_payloads() {
    let editor = editor(
        "thing owner\n  state.local: { $count = 0, $change: { value: number, previous: number } = { value: 0, previous: 0 } }\n  logic.when($count, changes): focus none\n",
    );
    let builder =
        editor.value_builder(&LineRef::new(&thing("owner"), "logic.when($count, changes)")).unwrap();
    let builder = choose(builder, "set $change");
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "event"), "{question:#?}");
    let builder = choose(builder, "event");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());

    let stream = super::tests::editor(
        "thing owner\n  state.local: { $pending: handle<stream<number>>?, $seen = 0 }\n\n  thing receiver\n    network.stream($pending): focus none\n",
    );
    let builder =
        stream.value_builder(&LineRef::new(&thing("owner/receiver"), "network.stream($pending)")).unwrap();
    let builder = choose(builder, "set $seen");
    let builder = choose(builder, "event");
    assert!(stream.apply(&builder.finish(&stream).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn record_member_references_use_checked_types_and_optional_prefixes() {
    let extra = [
        ("types.dsn", "type User = { name: text, note: text? }\n"),
        (
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text }\n",
        ),
    ];
    let editor = editor_with_files(
        "thing owner\n  state.local: { $user: User = { name: \"Before\" } }\n\n  thing form\n    structure.instance: card\n    title: \"Original\"\n",
        &extra,
    );
    let line = LineRef::new(&thing("owner/form"), "title");
    let builder = editor.value_builder(&line).unwrap();
    let question = builder.question().unwrap();
    assert!(question.choices.iter().any(|c| c.label == "$user.name"), "{question:#?}");
    assert!(!question.choices.iter().any(|c| c.label == "$user.note"));
    let builder = choose(builder, "$user.name");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());

    let optional = editor_with_files(
        "thing owner\n  state.local: { $user: User? }\n\n  thing form\n    structure.instance: card\n    title: \"Original\"\n",
        &extra,
    );
    let builder = optional.value_builder(&line).unwrap();
    assert!(!builder.question().unwrap().choices.iter().any(|c| c.label == "$user.name"));
    let builder = choose(builder, "conditional");
    let builder = choose(builder, "$user");
    let builder = choose(builder, "$user.name");
    assert!(!builder.question().unwrap().choices.iter().any(|c| c.label == "$user.name"));
    let builder = enter(builder, "<text>", "No user");
    assert!(optional.apply(&builder.finish(&optional).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn shared_record_type_graphs_offer_direct_members_without_flattening_descendants() {
    let mut types = "type T0 = { value: text? }\n".to_string();
    for depth in 1..=20 {
        let previous = depth - 1;
        types.push_str(&format!("type T{depth} = {{ left: T{previous}?, right: T{previous}? }}\n"));
    }
    let editor = editor_with_files(
        "thing owner\n  state.local: { $node: T20? }\n\n  thing form\n    structure.instance: card\n    payload: 0\n",
        &[
            ("types.dsn", types.as_str()),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $payload: any }\n",
            ),
        ],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("owner/form"), "payload")).unwrap();
    let fields = builder
        .scope()
        .iter()
        .filter(|b| b.label.starts_with("$node."))
        .map(|b| b.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(fields, ["$node.left", "$node.right"]);
    let builder = choose(builder, "$node.left");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn bind_builders_offer_compatible_record_cells_and_reject_readonly_paths() {
    let editor = editor_with_files(
        "thing form\n  state.local: { $profile: { name: text, note: text? } = { name: \"First\" } }\n  state.derived: { $computed = $profile }\n\n  thing input\n    structure.instance: field\n",
        &[(
            "templates/field.dsn",
            "thing field\n  structure.template: true\n  structure.parameters: { $value: bind text = \"\" }\n",
        )],
    );
    let builder = editor.value_builder(&LineRef::new(&thing("form/input"), "value"));
    assert!(builder.is_ok(), "a compatible record cell must be offered: {builder:?}");
    let builder = builder.unwrap();
    let choices = builder.question().unwrap().choices;
    assert_eq!(choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["$profile.name"]);
    let builder = choose(builder, "$profile.name");
    assert!(editor.apply(&builder.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn state_action_builders_offer_writable_record_members_with_declared_types() {
    let editor = editor(
        "thing owner\n  state.local: { $profile: { name: text, flag: boolean, count: number } = { name: \"First\", flag: false, count: 0 } }\n  state.derived: { $computed = $profile }\n\n  thing edit\n    lifecycle.mount: focus none\n",
    );
    let line = LineRef::new(&thing("owner/edit"), "lifecycle.mount");
    let builder = editor.value_builder(&line).unwrap();
    let choices = builder.question().unwrap().choices;
    assert!(choices.iter().any(|c| c.label == "set $profile.name"), "{choices:#?}");
    assert!(!choices.iter().any(|c| c.label.starts_with("set $computed")));
    let renamed = enter(choose(builder.clone(), "set $profile.name"), "<text>", "Chosen");
    assert!(editor.apply(&renamed.finish(&editor).unwrap()).unwrap().errors().is_empty());
    let toggled = choose(builder.clone(), "toggle $profile.flag");
    assert!(editor.apply(&toggled.finish(&editor).unwrap()).unwrap().errors().is_empty());
    let incremented = choose(builder, "increment $profile.count");
    assert!(editor.apply(&incremented.finish(&editor).unwrap()).unwrap().errors().is_empty());
}

#[test]
fn reference_roots_include_self_without_eager_thing_capability_expansion() {
    let editor = editor(
        "thing owner\n  geometry.size.width: 320\n  geometry.size.height: 240\n\n  thing label\n    content.text.value: \"Original\"\n",
    );
    let builder = editor.value_builder(&LineRef::new(&thing("owner/label"), "content.text.value")).unwrap();
    assert!(builder.scope().iter().any(|entry| entry.label == "self"), "{:#?}", builder.scope());
    assert!(builder.scope().iter().any(|entry| entry.label == "parent"));
    assert!(!builder.scope().iter().any(|entry| entry.label.starts_with("self.")
        || entry.label.starts_with("parent.")
        || entry.label.starts_with("@") && entry.label.contains('.')));
}
