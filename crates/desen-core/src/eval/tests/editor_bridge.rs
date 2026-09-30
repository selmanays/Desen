//! The same typed editor choices reached through ordinary Desen functions.

use super::*;
use crate::editor::{Editor, LineRef, Page, Query, ThingRef as DocumentThing};
use crate::eval::package_map::written_value;

fn eval(vars: &[(&str, Value)], source: &str) -> Value {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source).unwrap_or_else(|e| panic!("{source}: {e:?}"))
}

fn field(value: &Value, name: &str) -> Value {
    let Value::Record(record) = value else { panic!("not a record: {value:?}") };
    record.get(name).unwrap_or_else(|| panic!("no {name}: {value:?}")).clone()
}

fn document() -> Value {
    let files = record(&[
        ("package.dsn", text("desen 1\n\npackage test/bridge\n  version: \"0.0.0\"\n  engine: \"1.0\"\n")),
        (
            "pages/home.dsn",
            text("page home\n\nthing home\n  state.local: { $shown = true }\n\n  thing target\n"),
        ),
    ]);
    field(&eval(&[("files", files)], "parse-package($files)"), "document")
}

fn target(key: &str) -> String {
    format!("pages/home.dsn#home/target@{key}")
}

fn begin(document: &Value, key: &str) -> Value {
    let result =
        eval(&[("doc", document.clone()), ("target", text(&target(key)))], "begin-value($doc, $target)");
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    field(&result, "draft")
}

fn choose(document: &Value, draft: &Value, label: &str, input: Option<&str>) -> Value {
    let result = eval(
        &[
            ("doc", document.clone()),
            ("draft", draft.clone()),
            ("label", text(label)),
            ("input", input.map_or(Value::None, text)),
        ],
        "choose-value($doc, $draft, first(filter(value-options($doc, $draft).choices, $c -> $c.label == $label)), $input)",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{label}: {result:?}");
    field(&result, "draft")
}

#[test]
fn language_options_are_the_core_options() {
    let document = document();
    let result = eval(
        &[("doc", document.clone()), ("target", text(&target("scroll.offset")))],
        "editor-options($doc, { kind: set-value, target: $target })",
    );
    assert_eq!(field(&result, "refusal"), Value::None);
    let Value::List(choices) = field(&result, "choices") else { panic!() };
    let editor = Editor::new(&written_value(&document).unwrap().package);
    let thing = DocumentThing { page: Page::new("home"), path: vec!["home".into(), "target".into()] };
    let expected: Vec<_> = editor
        .options(&Query::SetValue(LineRef::new(&thing, "scroll.offset")))
        .into_iter()
        .map(|choice| text(&choice.label))
        .collect();
    assert_eq!(choices.iter().map(|choice| field(choice, "label")).collect::<Vec<_>>(), expected);
    assert!(choices.iter().any(|choice| field(choice, "label") == text("<record>")));
}

#[test]
fn a_language_record_draft_only_changes_the_document_on_run_command() {
    let document = document();
    let before = eval(&[("doc", document.clone())], "format-package($doc)");
    let mut draft = begin(&document, "scroll.offset");
    for (label, input) in [
        ("<record>", None),
        ("x", None),
        ("<number>", Some("12")),
        ("y", None),
        ("<number>", Some("-3")),
        ("finish", None),
    ] {
        draft = choose(&document, &draft, label, input);
        assert_eq!(eval(&[("doc", document.clone())], "format-package($doc)"), before);
    }
    let finished = eval(&[("doc", document.clone()), ("draft", draft.clone())], "finish-value($doc, $draft)");
    assert_eq!(field(&finished, "refusal"), Value::None, "{finished:?}");
    let changed = eval(
        &[("doc", document.clone()), ("command", field(&finished, "command"))],
        "run-command($doc, $command).document",
    );
    assert_ne!(changed, document);
    let result = eval(&[("doc", changed), ("draft", draft)], "finish-value($doc, $draft)");
    assert_ne!(field(&result, "refusal"), Value::None, "stale draft must fail");
}

#[test]
fn a_designed_consumer_gets_real_choices_at_mount() {
    let files = vec![
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n"
                .to_vec(),
        ),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-options.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let mut runtime = crate::runtime::Runtime::new(&package.unwrap()).unwrap();
    let mut host = crate::runtime::NoHost;
    runtime.launch(&mut host, crate::runtime::LaunchOptions::headless(7, 0.0));
    let diagnostics = runtime.take_diagnostics();
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let root = runtime.find("screens/consumer.dsn#consumer").unwrap();
    let Value::List(choices) = runtime.state(&mut host, root, "choices").unwrap() else { panic!() };
    assert!(choices.iter().any(|choice| field(choice, "label") == text("<record>")), "{choices:?}");
    let edited = runtime.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    assert_eq!(
        written.package.pages["work"].trees[0].root().unwrap().property("existence.visible").unwrap().value,
        Value::Boolean(true)
    );
}

fn replace(mut value: Value, name: &str, replacement: Value) -> Value {
    let Value::Record(fields) = &mut value else { panic!("not a record") };
    Rc::make_mut(fields).insert(Rc::from(name), replacement);
    value
}

fn pick(document: &Value, draft: &Value, label: &str) -> Value {
    eval(
        &[("doc", document.clone()), ("draft", draft.clone()), ("label", text(label))],
        "first(filter(value-options($doc, $draft).choices, $c -> $c.label == $label))",
    )
}

fn refused(result: &Value, output: &str) {
    assert_ne!(field(result, "refusal"), Value::None, "{result:?}");
    assert_eq!(field(result, output), Value::None, "{result:?}");
}

#[test]
fn replay_rejects_incomplete_forged_and_changed_source_drafts() {
    let document = document();
    let draft = begin(&document, "existence.visible");
    refused(
        &eval(&[("doc", document.clone()), ("draft", draft.clone())], "finish-value($doc, $draft)"),
        "command",
    );
    let choice = pick(&document, &draft, "true");
    let forged = replace(choice.clone(), "value", text("not a boolean"));
    refused(
        &eval(
            &[("doc", document.clone()), ("draft", draft.clone()), ("choice", forged)],
            "choose-value($doc, $draft, $choice)",
        ),
        "draft",
    );
    let next = choose(&document, &draft, "true", None);
    let forged_source = replace(next.clone(), "source", Value::Boolean(false));
    refused(
        &eval(&[("doc", document.clone()), ("draft", forged_source)], "finish-value($doc, $draft)"),
        "command",
    );
    let forged_step = replace(
        next,
        "steps",
        Value::list(vec![record(&[
            ("choice", replace(choice, "kind", Value::symbol("form"))),
            ("input", Value::None),
        ])]),
    );
    refused(
        &eval(&[("doc", document.clone()), ("draft", forged_step)], "finish-value($doc, $draft)"),
        "command",
    );
    assert_eq!(document, self::document());
}

#[test]
fn literal_input_requires_the_offered_kind_and_rejects_expression_source() {
    let document = document();
    let draft = begin(&document, "existence.opacity");
    let choice = pick(&document, &draft, "<number>");
    for input in [None, Some("1 + 2"), Some("$shown")] {
        let result = eval(
            &[
                ("doc", document.clone()),
                ("draft", draft.clone()),
                ("choice", choice.clone()),
                ("input", input.map_or(Value::None, text)),
            ],
            "choose-value($doc, $draft, $choice, $input)",
        );
        refused(&result, "draft");
    }
    let forged = replace(
        choice.clone(),
        "input",
        record(&[("kind", text("number")), ("key", text("different.key")), ("range", Value::None)]),
    );
    refused(
        &eval(
            &[("doc", document.clone()), ("draft", draft.clone()), ("choice", forged)],
            "choose-value($doc, $draft, $choice, \"0.5\")",
        ),
        "draft",
    );
    let completed = choose(&document, &draft, "<number>", Some("0.5"));
    assert_eq!(field(&completed, "source"), Value::Number(0.5));
}

#[test]
fn list_and_conditional_forms_round_trip_through_language_values() {
    let document = document();
    let mut draft = begin(&document, "appearance.effect.shadow");
    for (label, input) in [
        ("<list>", None),
        ("add item", None),
        ("<record>", None),
        ("color", None),
        ("<color>", Some("#102030")),
        ("finish", None),
        ("finish", None),
    ] {
        draft = choose(&document, &draft, label, input);
    }
    let Value::List(items) = field(&draft, "source") else { panic!() };
    let Value::Record(shadow) = &items[0] else { panic!() };
    assert_eq!(shadow.len(), 1, "unselected optional fields stay absent");
    assert_eq!(
        eval(&[("doc", document.clone()), ("draft", draft)], "finish-value($doc, $draft).refusal"),
        Value::None
    );

    let mut draft = begin(&document, "existence.visible");
    draft = choose(&document, &draft, "<conditional>", None);
    assert_eq!(
        eval(&[("doc", document.clone()), ("draft", draft.clone())], "value-options($doc, $draft).test"),
        Value::Boolean(true)
    );
    for label in ["$shown", "true", "false"] {
        draft = choose(&document, &draft, label, None);
    }
    assert_eq!(
        eval(&[("doc", document.clone()), ("draft", draft.clone())], "value-options($doc, $draft).complete"),
        Value::Boolean(true)
    );
    assert_eq!(
        eval(&[("doc", document), ("draft", draft)], "format-expr(finish-value($doc, $draft).command.value)"),
        text("$shown ? true : false")
    );
}

#[test]
fn input_completion_and_property_navigation_use_the_same_questions() {
    let document = document();
    let choices = eval(
        &[("doc", document.clone())],
        "editor-options($doc, {kind: set-target}, \"pages/home.dsn#home/target\").choices",
    );
    let Value::List(items) = choices else { panic!() };
    let level = items.iter().find(|v| field(v, "label") == text("geometry.*")).unwrap();
    let result = eval(
        &[("doc", document.clone()), ("level", field(level, "level"))],
        "editor-options($doc, {kind: set-target, level: $level}, \"pages/home.dsn#home/target\")",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    assert!(matches!(field(&result, "choices"), Value::List(items) if !items.is_empty()));

    let query = record(&[("kind", Value::symbol("create-name")), ("create", Value::symbol("page"))]);
    let choice = eval(
        &[("doc", document.clone()), ("query", query.clone())],
        "first(filter(editor-options($doc, $query).choices, $c -> $c.kind == input))",
    );
    let result = eval(
        &[("doc", document.clone()), ("query", query.clone()), ("choice", choice.clone())],
        "complete-editor-input($doc, $query, $choice, \"new-work\")",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    assert_eq!(field(&field(&result, "command"), "name"), text("new-work"));
    let edited = eval(
        &[("doc", document.clone()), ("command", field(&result, "command"))],
        "run-command($doc, $command).document",
    );
    assert_ne!(edited, document);
    refused(
        &eval(
            &[("doc", document), ("query", query), ("choice", replace(choice, "label", text("forged")))],
            "complete-editor-input($doc, $query, $choice, \"new-work\")",
        ),
        "command",
    );
}

#[test]
fn malformed_questions_and_unknown_choice_tags_are_not_silently_accepted() {
    let document = document();
    let result =
        eval(&[("doc", document.clone())], "editor-options($doc, {kind: command, target: \"ignored\"})");
    assert_ne!(field(&result, "refusal"), Value::None);
    assert_eq!(field(&result, "choices"), Value::list(Vec::new()));
    let mut env = FakeEnv::new();
    env.vars.insert("doc".into(), document.clone());
    assert_eq!(run_in(&mut env, "editor-options($doc, {kind: unknown-question})").unwrap_err().code, "R7006");
    let draft = begin(&document, "existence.visible");
    env.vars.insert("draft".into(), draft.clone());
    env.vars.insert(
        "choice".into(),
        replace(pick(&document, &draft, "true"), "kind", Value::symbol("unknown-choice")),
    );
    assert_eq!(run_in(&mut env, "choose-value($doc, $draft, $choice)").unwrap_err().code, "R7006");
    let form = pick(&document, &draft, "<conditional>");
    let form = replace(form, "form", record(&[("kind", text("unknown-form"))]));
    refused(
        &eval(
            &[("doc", document), ("draft", draft), ("choice", form)],
            "choose-value($doc, $draft, $choice)",
        ),
        "draft",
    );
}

#[test]
fn an_authored_consumer_constructs_state_actions_that_execute_as_a_list() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/actions-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-actions.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    let target = &written.package.pages["home"].trees[0].things[1];
    assert_eq!(
        crate::syntax::format_value(
            "interaction.pointer.click",
            &target.property("interaction.pointer.click").unwrap().value,
            true
        )
        .unwrap(),
        "[set $count = 3, toggle $flag, increment $count by 2]"
    );
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "count"), Some(Value::Number(0.0)));
    assert_eq!(runtime.state(&mut host, root, "flag"), Some(Value::Boolean(false)));
    let target = runtime.find("screens/home.dsn#home/target").unwrap();
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        target,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.state(&mut host, root, "count"), Some(Value::Number(5.0)));
    assert_eq!(runtime.state(&mut host, root, "flag"), Some(Value::Boolean(true)));
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn an_authored_consumer_replays_scoped_reads_events_and_branch_guards() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/reads-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-reads.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    let target = &written.package.pages["home"].trees[0].things[1];
    for (key, source) in [
        ("lifecycle.mount", "set $read = $prefs.title"),
        ("interaction.keyboard.key(\"Enter\", press)", "set $label = event.key"),
        ("interaction.pointer.click", "set $label = $maybe ? $maybe.title : \"missing\""),
    ] {
        assert_eq!(
            crate::syntax::format_value(key, &target.property(key).unwrap().value, true).unwrap(),
            source
        );
    }
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    let target = runtime.find("screens/home.dsn#home/target").unwrap();
    assert_eq!(runtime.state(&mut host, root, "read"), Some(text("hello")));
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        target,
        &Event::Ontology {
            path: "interaction.keyboard.key",
            filters: vec![(Rc::from("name"), text("Enter")), (Rc::from("phase"), Value::symbol("press"))],
        },
        &Payload::record(record(&[("key", text("Enter")), ("phase", Value::symbol("press"))])),
    );
    assert_eq!(runtime.state(&mut host, root, "label"), Some(text("Enter")));
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        2.0,
        target,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.state(&mut host, root, "label"), Some(text("present")));
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn an_authored_consumer_replays_operator_drafts_before_running_their_result() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/operators-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-operators.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    let target = &written.package.pages["home"].trees[0].things[1];
    assert_eq!(
        crate::syntax::format_value(
            "interaction.pointer.click",
            &target.property("interaction.pointer.click").unwrap().value,
            true
        )
        .unwrap(),
        "set $count = -$count + 2"
    );
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "count"), Some(Value::Number(3.0)));
    let target = runtime.find("screens/home.dsn#home/target").unwrap();
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        target,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.state(&mut host, root, "count"), Some(Value::Number(-1.0)));
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn an_authored_consumer_replays_call_and_lambda_drafts_before_running_their_result() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/calls-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-calls.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    let target = &written.package.pages["home"].trees[0].things[1];
    assert_eq!(
        crate::syntax::format_value(
            "interaction.pointer.click",
            &target.property("interaction.pointer.click").unwrap().value,
            true
        )
        .unwrap(),
        "set $items = map($items, $x2 -> $x2 + 1)"
    );
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(
        runtime.state(&mut host, root, "items"),
        Some(Value::list(vec![Value::Number(1.0), Value::Number(2.0)]))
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
    assert_eq!(
        runtime.state(&mut host, root, "items"),
        Some(Value::list(vec![Value::Number(2.0), Value::Number(3.0)]))
    );
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn declaration_types_names_and_initializers_replay_through_language_choices() {
    let document = document();
    let before = eval(&[("doc", document.clone())], "format-package($doc)");
    let mut draft = begin(&document, "state.local");
    for (label, input) in [
        ("<declarations>", None),
        ("add entry", None),
        ("<name>", Some("count")),
        ("number", None),
        ("<value>", None),
        ("<number>", Some("12")),
        ("finish", None),
    ] {
        draft = choose(&document, &draft, label, input);
        assert_eq!(eval(&[("doc", document.clone())], "format-package($doc)"), before);
    }
    let finished = eval(&[("doc", document.clone()), ("draft", draft)], "finish-value($doc, $draft)");
    assert_eq!(field(&finished, "refusal"), Value::None);
    let command = field(&finished, "command");
    assert_eq!(field(&command, "op"), Value::symbol("set"));
    let result = eval(&[("doc", document), ("command", command)], "run-command($doc, $command)");
    assert_eq!(field(&result, "refusal"), Value::None);
    let written = written_value(&field(&result, "document")).unwrap();
    let entry =
        written.package.pages["home"].trees[0].things.iter().find(|thing| thing.name == "target").unwrap();
    assert_eq!(
        entry.property("state.local").unwrap().value,
        crate::syntax::parse_value("state.local", "{ $count = 12 }").unwrap()
    );
}

#[test]
fn an_authored_consumer_replays_control_and_contract_drafts_through_the_same_choices() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/control-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-control.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{LaunchOptions, NoHost, Runtime};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let diagnostics = consumer.take_diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = written_value(&edited).unwrap();
    let target = &written.package.pages["home"].trees[0].things[1];
    let value = &target.property("interaction.pointer.click").unwrap().value;
    let expected = crate::syntax::parse_value("interaction.pointer.click", "[if $flag then match $count { number: increment $count by 1 }, set $saving = invoke save(value: $count), reload $rows]").unwrap();
    assert_eq!(
        crate::syntax::normal::normalize_value(value),
        crate::syntax::normal::normalize_value(&expected)
    );
    assert!(!crate::check::check_package(&written.package).iter().any(|d| d.is_error()));
}
