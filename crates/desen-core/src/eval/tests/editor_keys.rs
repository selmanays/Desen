//! Handler keys are built through the same public language question API.

use super::*;
use crate::eval::package_map::written_value;

fn symbol(name: &str) -> Value {
    Value::symbol(name)
}

fn eval(vars: &[(&str, Value)], source: &str) -> Value {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    let result = run_in(&mut env, source);
    assert!(result.is_ok(), "{source}: {result:?}");
    result.unwrap()
}

fn field(value: &Value, name: &str) -> Value {
    let Value::Record(record) = value else { panic!("{value:?}") };
    record.get(name).unwrap().clone()
}

fn document() -> Value {
    let files = record(&[
        (
            "package.dsn",
            text(
                "desen 1\n\npackage test/key-options\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
            ),
        ),
        (
            "pages/home.dsn",
            text(
                "page home\n\nthing home\n  structure.screen: true\n  state.local: { $count = 3, $flag = true, $saving: handle<number>?, $stream: handle<stream<{ value: number }>>? }\n  events.custom: [submit]\n\n  thing target\n\n  thing peer\n    state.local: { $hidden: handle<number>? }\n    events.custom: [changed]\n\n  thing first\n    events.custom: [ambiguous]\n\n  thing second\n    events.custom: [ambiguous]\n",
            ),
        ),
    ]);
    let document = field(&eval(&[("files", files)], "parse-package($files)"), "document");
    assert!(!written_value(&document).unwrap().package.pages.is_empty());
    document
}

fn begin(document: &Value, handler: &str) -> Value {
    begin_at(document, "pages/home.dsn#home/target", handler)
}
fn begin_at(document: &Value, target: &str, handler: &str) -> Value {
    let result = eval(
        &[("doc", document.clone()), ("target", text(target)), ("handler", text(handler))],
        "begin-key($doc, $target, $handler)",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    field(&result, "draft")
}
fn options(document: &Value, draft: &Value) -> Value {
    eval(&[("doc", document.clone()), ("draft", draft.clone())], "key-options($doc, $draft)")
}
fn choice(document: &Value, draft: &Value, label: &str) -> Value {
    eval(
        &[("doc", document.clone()), ("draft", draft.clone()), ("label", text(label))],
        "first(filter(key-options($doc, $draft).choices, $c -> $c.label == $label))",
    )
}
fn labels(document: &Value, draft: &Value) -> Vec<Value> {
    let Value::List(choices) = field(&options(document, draft), "choices") else { panic!() };
    let labels: Vec<_> = choices.iter().map(|choice| field(choice, "label")).collect();
    for (index, label) in labels.iter().enumerate() {
        assert!(!labels[index + 1..].contains(label), "{labels:?}");
    }
    labels
}
fn choose(document: &Value, draft: &Value, label: &str, input: Option<&str>) -> Value {
    let before = eval(&[("doc", document.clone())], "format-package($doc)");
    let result = eval(
        &[
            ("doc", document.clone()),
            ("draft", draft.clone()),
            ("choice", choice(document, draft, label)),
            ("input", input.map_or(Value::None, text)),
        ],
        "choose-key($doc, $draft, $choice, $input)",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{label}: {result:?}");
    assert_eq!(eval(&[("doc", document.clone())], "format-package($doc)"), before);
    field(&result, "draft")
}
fn finish(document: &Value, draft: &Value, key: &str) -> Value {
    assert_eq!(field(&options(document, draft), "complete"), Value::Boolean(true));
    let result = eval(&[("doc", document.clone()), ("draft", draft.clone())], "finish-key($doc, $draft)");
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    let expected = crate::editor::LineRef::new(
        &crate::editor::ThingRef::from_identity("pages/home.dsn#home/target").unwrap(),
        key,
    )
    .identity();
    assert_eq!(field(&result, "target"), text(&expected));
    field(&result, "target")
}

#[test]
fn required_handler_keys_are_reachable_from_the_existing_property_question() {
    let document = document();
    for (level, handler) in [
        ("network", "network.response"),
        ("interaction.pointer", "interaction.pointer.press"),
        ("interaction.keyboard", "interaction.keyboard.key"),
        ("events", "events.on"),
    ] {
        let query = record(&[
            ("kind", symbol("set-target")),
            ("level", record(&[("kind", symbol("property-path")), ("path", text(level))])),
        ]);
        let result = eval(
            &[("doc", document.clone()), ("query", query)],
            "editor-options($doc, $query, \"pages/home.dsn#home/target\")",
        );
        let Value::List(choices) = field(&result, "choices") else { panic!() };
        assert!(
            choices.iter().any(|choice| field(choice, "label") == text(handler)
                && field(choice, "kind") == symbol("handler")
                && field(choice, "name") == text(handler)),
            "{handler}: {choices:?}"
        );
    }
}

#[test]
fn handle_key_uses_visible_vars_and_returns_a_line_without_writing() {
    let document = document();
    let draft = begin(&document, "network.response");
    let same = eval(
        &[("doc", document.clone()), ("draft", draft.clone())],
        "editor-options($doc, { kind: key-part, draft: $draft }, \"pages/home.dsn#home/peer\")",
    );
    assert_eq!(field(&same, "refusal"), Value::None, "{same:?}");
    assert_eq!(field(&same, "choices"), field(&options(&document, &draft), "choices"));
    let offered = labels(&document, &draft);
    assert!(offered.contains(&text("$saving")), "{offered:?}");
    assert!(!offered.contains(&text("$hidden")) && !offered.contains(&text("$count")), "{offered:?}");
    let draft = choose(&document, &draft, "$saving", None);
    let target = finish(&document, &draft, "network.response($saving)");
    let mut value =
        field(&eval(&[("doc", document.clone()), ("target", target)], "begin-value($doc, $target)"), "draft");
    for label in ["<increment>", "$count"] {
        value = field(
            &eval(
                &[("doc", document.clone()), ("draft", value), ("label", text(label))],
                "choose-value($doc, $draft, first(filter(value-options($doc, $draft).choices, $c -> $c.label == $label)))",
            ),
            "draft",
        );
    }
    value = field(
        &eval(
            &[("doc", document.clone()), ("draft", value)],
            "choose-value($doc, $draft, first(filter(value-options($doc, $draft).choices, $c -> $c.label == \"<number>\")), \"1\")",
        ),
        "draft",
    );
    let edited = eval(
        &[("doc", document.clone()), ("draft", value)],
        "run-command($doc, finish-value($doc, $draft).command).document",
    );
    assert_ne!(edited, document);
    let written = written_value(&edited).unwrap();
    assert!(written.package.pages["home"].trees[0].things[1].property("network.response($saving)").is_some());
}

#[test]
fn filters_require_explicit_literals_and_validate_key_names_and_chords() {
    let document = document();
    let draft = begin(&document, "interaction.pointer.press");
    assert_eq!(field(&options(&document, &draft), "complete"), Value::Boolean(false));
    let offered = labels(&document, &draft);
    assert!(offered.contains(&text("primary")) && offered.contains(&text("none")), "{offered:?}");
    assert!(
        !offered.iter().any(|label| matches!(label, Value::Text(s) if s.starts_with('<'))),
        "{offered:?}"
    );
    finish(&document, &choose(&document, &draft, "primary", None), "interaction.pointer.press(primary)");
    finish(&document, &choose(&document, &draft, "none", None), "interaction.pointer.press(none)");
    for (handler, label) in [
        ("interaction.pointer.hover", "enter"),
        ("interaction.pointer.release", "back"),
        ("interaction.gesture.pinch", "start"),
        ("interaction.gesture.rotate", "end"),
        ("interaction.keyboard.composition", "update"),
    ] {
        let draft = begin(&document, handler);
        assert_eq!(field(&options(&document, &draft), "complete"), Value::Boolean(false));
        finish(&document, &choose(&document, &draft, label, None), &format!("{handler}({label})"));
    }
    let draft = begin(&document, "interaction.keyboard.key");
    assert!(labels(&document, &draft).contains(&text("<text>")));
    let input = choice(&document, &draft, "<text>");
    let bad = eval(
        &[("doc", document.clone()), ("draft", draft.clone()), ("choice", input)],
        "choose-key($doc, $draft, $choice, \"InvalidKey\")",
    );
    assert_ne!(field(&bad, "refusal"), Value::None);
    let draft = choose(&document, &draft, "<text>", Some("Enter"));
    assert_eq!(labels(&document, &draft), vec![text("press"), text("release")]);
    finish(
        &document,
        &choose(&document, &draft, "release", None),
        "interaction.keyboard.key(\"Enter\", release)",
    );
    let draft = begin(&document, "interaction.keyboard.shortcut");
    finish(
        &document,
        &choose(&document, &draft, "<text>", Some("mod+Enter")),
        "interaction.keyboard.shortcut(\"mod+Enter\")",
    );
}

#[test]
fn trigger_conditions_share_the_expression_builder_without_event_scope() {
    let document = document();
    let draft = choose(&document, &begin(&document, "logic.when"), "condition", None);
    assert_eq!(field(&options(&document, &draft), "test"), Value::Boolean(true));
    let draft = choose(&document, &draft, "<>>", None);
    let draft = choose(&document, &draft, "$count", None);
    let draft = choose(&document, &draft, "<number>", Some("5"));
    finish(&document, &draft, "logic.when($count > 5)");
    let draft = choose(&document, &begin(&document, "logic.when"), "changes", None);
    assert_eq!(field(&options(&document, &draft), "test"), Value::Boolean(false));
    finish(&document, &choose(&document, &draft, "$count", None), "logic.when($count, changes)");
}

#[test]
fn trigger_calls_use_the_actual_result_type_and_key_context() {
    let document = document();
    let draft = choose(&document, &begin(&document, "logic.when"), "condition", None);
    let draft = choose(&document, &draft, "<call>", None);
    let draft = choose(&document, &draft, "contains", None);
    let draft = choose(&document, &draft, "add item", None);
    let draft = choose(&document, &draft, "<text>", Some("sample"));
    let draft = choose(&document, &draft, "add item", None);
    let draft = choose(&document, &draft, "<text>", Some("amp"));
    finish(
        &document,
        &choose(&document, &draft, "finish", None),
        "logic.when(contains(\"sample\", \"amp\"))",
    );
    let draft = choose(&document, &begin(&document, "logic.when"), "condition", None);
    let draft = choose(&document, &draft, "<read>", None);
    assert!(
        !labels(&document, &draft).iter().any(|label| matches!(label, Value::Text(s) if s.contains("event")))
    );
}

#[test]
fn prefix_keys_resolve_custom_names_and_listener_targets_with_the_checker() {
    let document = document();
    let draft = begin(&document, "events.on");
    assert_eq!(labels(&document, &draft), vec![text("submit")]);
    finish(&document, &choose(&document, &draft, "submit", None), "events.on.submit");
    let root = begin_at(&document, "pages/home.dsn#home", "events.on");
    assert!(!labels(&document, &root).contains(&text("ambiguous")));
    let draft = begin(&document, "events.capture");
    assert!(
        !labels(&document, &draft).contains(&text("lifecycle.mount")),
        "nonbubbling capture must be absent"
    );
    let draft = choose(&document, &draft, "interaction.pointer.press", None);
    finish(
        &document,
        &choose(&document, &draft, "primary", None),
        "events.capture.interaction.pointer.press(primary)",
    );
    let draft = begin(&document, "events.listen");
    assert_eq!(
        labels(&document, &draft),
        ["home", "target", "peer", "first", "second"].into_iter().map(text).collect::<Vec<_>>()
    );
    let draft = choose(&document, &draft, "peer", None);
    assert!(labels(&document, &draft).contains(&text("changed")));
    finish(&document, &choose(&document, &draft, "changed", None), "events.listen.peer.changed");
}

#[test]
fn key_bridge_rejects_incomplete_forged_and_stale_drafts() {
    let document = document();
    let draft = begin(&document, "network.response");
    let result = eval(&[("doc", document.clone()), ("draft", draft.clone())], "finish-key($doc, $draft)");
    assert_ne!(field(&result, "refusal"), Value::None);
    let Value::Record(mut forged) = draft.clone() else { panic!() };
    Rc::make_mut(&mut forged).insert(Rc::from("source"), Value::Number(8.0));
    let result =
        eval(&[("doc", document.clone()), ("draft", Value::Record(forged))], "key-options($doc, $draft)");
    assert_ne!(field(&result, "refusal"), Value::None);
    let mut forged_choice = choice(&document, &draft, "$saving");
    let Value::Record(fields) = &mut forged_choice else { panic!() };
    Rc::make_mut(fields).insert(Rc::from("value"), crate::syntax::parse_expr("$hidden").unwrap());
    let result = eval(
        &[("doc", document.clone()), ("draft", draft.clone()), ("choice", forged_choice)],
        "choose-key($doc, $draft, $choice)",
    );
    assert_ne!(field(&result, "refusal"), Value::None);
    let changed = eval(
        &[("doc", document.clone())],
        "run-command($doc, { op: set, target: \"pages/home.dsn#home/target@existence.visible\", value: true }).document",
    );
    let result = eval(&[("doc", changed), ("draft", draft)], "key-options($doc, $draft)");
    assert_ne!(field(&result, "refusal"), Value::None);

    let Value::Record(mut resources) = document.clone() else { panic!() };
    Rc::make_mut(&mut resources).insert(
        Rc::from("vectors"),
        list(vec![record(&[
            ("name", text("mark")),
            ("variant", Value::None),
            ("format", symbol("svg")),
            (
                "data",
                Value::File(crate::value::FileRef::new("mark.svg", "image/svg+xml", b"<svg/>".to_vec())),
            ),
        ])]),
    );
    let resources = Value::Record(resources);
    assert_eq!(written_value(&resources).unwrap().package, written_value(&document).unwrap().package);
    let draft = begin(&resources, "network.response");
    let result = eval(&[("doc", document), ("draft", draft)], "key-options($doc, $draft)");
    assert_ne!(field(&result, "refusal"), Value::None, "Resource-only changes must reject the baseline.");
}

#[test]
fn an_existing_empty_action_does_not_hide_the_same_valid_key() {
    let document = document();
    let document = eval(
        &[("doc", document)],
        "run-command($doc, { op: set, target: \"pages/home.dsn#home/target@network.response($saving)\", value: [] }).document",
    );
    let draft = choose(&document, &begin(&document, "network.response"), "$saving", None);
    finish(&document, &draft, "network.response($saving)");
}

#[test]
fn an_authored_typed_consumer_builds_a_filtered_handler_and_its_action() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/key-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-keys.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{LaunchOptions, NoHost, Runtime};
    let mut runtime = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(runtime.take_diagnostics().is_empty());
    let root = runtime.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(runtime.state(&mut host, root, "refusal"), Some(Value::None));
    let written = written_value(&runtime.state(&mut host, root, "edited").unwrap()).unwrap();
    let value = &written.package.pages["home"].trees[0].things[1]
        .property("network.response($saving)")
        .unwrap()
        .value;
    assert_eq!(
        crate::syntax::format_value("network.response($saving)", value, true).unwrap(),
        "increment $count by 1"
    );
    assert!(!crate::check::check_package(&written.package).iter().any(|d| d.is_error()));
}
