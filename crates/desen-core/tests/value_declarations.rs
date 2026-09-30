//! Declaration values are built through the same typed editor choices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Callable, Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_value};

fn files(body: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        ("package.dsn".into(), b"desen 1\n\npackage acme/declarations\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("types.dsn".into(), b"type Maybe = number?\n\ntype Again = Maybe\n\ntype Required = number\n".to_vec()),
        ("contract.dsn".into(), b"type Item key id\n  id: text\n  label: text\n\ndata items(query: text?, limit: number): list<Item>\n\ndata all(): list<Item>\n\naction save(label: text): none\n".to_vec()),
        ("pages/work.dsn".into(), format!("page work\n\nthing home\n  structure.screen: true\n{body}").into_bytes()),
    ]
}

fn editor() -> Editor {
    let (package, diagnostics) = desen_core::check::check_files(&files(""));
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    Editor::new(&package.unwrap())
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["home".into()] }, key)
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
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) = &choices.iter().find(|c| c.label == label).unwrap().pick else { panic!() };
    let next = editor.complete_value_input(draft, input, text).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn finish(editor: &Editor, draft: &ValueDraft, expected: &str) -> Editor {
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(draft.line().clone(), parse_value(&draft.line().key, expected).unwrap())
    );
    let result = editor.apply(&command).unwrap();
    assert!(result.errors().is_empty(), "{:?}", result.errors());
    result
}

#[test]
fn optional_aliases_accept_the_same_missing_initializer_as_inline_optional_types() {
    for ty in ["number?", "Maybe", "Again"] {
        let (_, diagnostics) =
            desen_core::check::check_files(&files(&format!("  state.local: {{ $amount: {ty} }}\n")));
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{ty}: {diagnostics:?}");
    }
    let (_, diagnostics) = desen_core::check::check_files(&files("  state.local: { $amount: Required }\n"));
    assert!(diagnostics.iter().any(|d| d.code == "D3104"));
}

#[test]
fn local_entries_choose_names_types_and_authored_initializers_without_writing_early() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    draft = choose(&editor, &draft, "<declarations>");
    draft = choose(&editor, &draft, "add entry");
    draft = input(&editor, &draft, "<name>", "title");
    draft = choose(&editor, &draft, "<inferred type>");
    draft = input(&editor, &draft, "<text>", "");
    draft = choose(&editor, &draft, "add entry");
    draft = input(&editor, &draft, "<name>", "busy");
    draft = choose(&editor, &draft, "boolean");
    draft = choose(&editor, &draft, "<value>");
    draft = choose(&editor, &draft, "false");
    draft = choose(&editor, &draft, "add entry");
    draft = input(&editor, &draft, "<name>", "amount");
    draft = choose(&editor, &draft, "Maybe");
    draft = choose(&editor, &draft, "without initializer");
    draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "{ $title = \"\", $busy = false, $amount: Maybe }");
}

#[test]
fn a_later_local_initializer_can_read_an_earlier_entry_in_the_same_draft() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in ["<declarations>", "add entry", "$state1", "number", "<value>"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "7");
    for label in ["add entry", "$state2", "number", "<value>", "<+>", "$state1"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "1");
    for label in [
        "add entry",
        "$state3",
        "number",
        "<value>",
        "<call>",
        "round",
        "add item",
        "$state2",
        "finish",
        "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(
        &editor,
        &draft,
        "{ $state1 = 7, $state2: number = $state1 + 1, $state3: number = round($state2) }",
    );
}

#[test]
fn data_declarations_select_contract_members_and_named_arguments() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("data.binding")).unwrap();
    for label in ["<declarations>", "add entry", "$source1", "items", "limit"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "10");
    draft = choose(&editor, &draft, "finish arguments");
    draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "{ $source1 = items(limit: 10) }");
    use desen_core::base::archive::{Archive, Entry};
    use desen_core::engine::{Engine, Reply};
    use desen_frame::{Launch, Load, Message, MessageBody, Request};
    let archive = Archive::from_entries(
        format_package(after.document())
            .into_iter()
            .map(|(path, text)| Entry { path, bytes: text.into_bytes() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let bindings = br#"{"desen":1,"package":"acme/declarations","api":"https://example.test","data":{"items":{"get":"/items"},"all":{"get":"/all"}},"actions":{"save":{"post":"/items"}}}"#;
    let Reply::Load(result) = engine.send(Message {
        t: 0.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: Some(bindings.to_vec()) }),
    }) else {
        panic!()
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 2.0, body: MessageBody::Tick }) else { panic!() };
    let requests: Vec<_> = out
        .requests
        .iter()
        .filter_map(|request| if let Request::Http(request) = request { Some(request) } else { None })
        .collect();
    assert_eq!(requests.len(), 1, "{out:?}");
    assert_eq!(requests[0].url, "https://example.test/items?limit=10");
}

#[test]
fn structured_types_and_atomic_handles_are_selected_without_type_source_input() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in [
        "<declarations>",
        "add entry",
        "$state1",
        "handle<none>?",
        "without initializer",
        "add entry",
        "$state2",
        "<list type>",
        "number",
        "<value>",
        "<list>",
        "add item",
    ] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "3");
    for label in [
        "finish",
        "add entry",
        "$state3",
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
        "$state4",
        "<symbol type>",
        "symbol-1",
        "add symbol",
        "symbol-2",
        "finish type",
        "<value>",
        "symbol-2",
        "finish",
    ] {
        draft = choose(&editor, &draft, label);
    }
    finish(
        &editor,
        &draft,
        "{ $state1: handle<none>?, $state2: list<number> = [3], $state3: { field-1: text? } = {}, $state4: symbol-1 | symbol-2 = symbol-2 }",
    );
}

#[test]
fn derived_values_use_the_same_reactive_scope_and_change_after_an_event() {
    let (package, diagnostics) = desen_core::check::check_files(&files(
        "  state.local: { $amount = 3 }\n  interaction.pointer.click: increment $amount by 2\n",
    ));
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let mut draft = editor.begin_value(&line("state.derived")).unwrap();
    for label in ["<declarations>", "add entry", "$derived1", "<inferred type>", "<*>", "$amount"] {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "2");
    draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "{ $derived1 = $amount * 2 }");
    use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
    use desen_core::value::Value;
    let mut runtime = Runtime::new(after.document()).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "derived1"), Some(Value::Number(6.0)));
    runtime.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        1.0,
        root,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(runtime.state(&mut host, root, "derived1"), Some(Value::Number(10.0)));
    assert!(runtime.take_diagnostics().is_empty());
}

#[test]
fn initialization_calls_keep_their_nonreactive_rules() {
    let editor = editor();
    let mut local = editor.begin_value(&line("state.local")).unwrap();
    for label in
        ["<declarations>", "add entry", "$state1", "text", "<value>", "<call>", "uid", "finish", "finish"]
    {
        local = choose(&editor, &local, label);
    }
    finish(&editor, &local, "{ $state1: text = uid() }");
    let mut derived = editor.begin_value(&line("state.derived")).unwrap();
    for label in ["<declarations>", "add entry", "$derived1", "text", "<call>"] {
        derived = choose(&editor, &derived, label);
    }
    assert!(!editor.options(&Query::ValuePart(derived)).iter().any(|choice| choice.label == "uid"));
}

#[path = "support/environment.rs"]
mod test_host;

#[test]
fn existing_entries_keep_references_and_initializer_order_while_drafts_remain_atomic() {
    let (package, diagnostics) = desen_core::check::check_files(&files(
        "  state.local: { $state1 = 2 }\n  state.derived: { $mirror = $state1 }\n\n  thing child\n    state.local: { $state2 = false }\n",
    ));
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in ["<declarations>", "add entry", "$state3", "number", "<value>"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|choice| choice.label == "$state1"));
    assert!(!choices.iter().any(|choice| choice.label == "$state3" || choice.label == "$state2"));
    draft = choose(&editor, &draft, "$state1");
    draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "{ $state1 = 2, $state3: number = $state1 }");
    assert!(after.finish_value(&draft).is_err());
    let mut editing = editor.begin_value(&line("state.local")).unwrap();
    for label in ["<declarations>", "$state1", "Maybe", "<value>"] {
        editing = choose(&editor, &editing, label);
    }
    let choices = editor.options(&Query::ValuePart(editing.clone()));
    assert!(!choices.iter().any(|choice| choice.label == "none" || choice.label == "$state1"));
    assert!(editor.finish_value(&editing).is_err());
}

#[test]
fn whole_declaration_probes_keep_initializer_order_without_reintroducing_lambda_locals() {
    let editor = editor();
    let mut draft = editor.begin_value(&line("state.local")).unwrap();
    for label in
        ["<declarations>", "add entry", "$state1", "<list type>", "number", "<value>", "<list>", "add item"]
    {
        draft = choose(&editor, &draft, label);
    }
    draft = input(&editor, &draft, "<number>", "1");
    for label in ["finish", "add entry", "$state2", "<list type>", "number", "<value>", "<call>"] {
        draft = choose(&editor, &draft, label);
    }
    draft = editor.choose_value(&draft, &Pick::Call(Callable::Function("map".into()))).unwrap();
    draft = choose(&editor, &draft, "add item");
    assert!(editor.options(&Query::ValuePart(draft.clone())).iter().any(|c| c.label == "$state1"));
    for label in ["$state1", "add item", "<lambda>"] {
        draft = choose(&editor, &draft, label);
    }
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    assert!(choices.iter().any(|c| c.label == "$x1"), "{choices:?}");
    assert!(!choices.iter().any(|c| c.label == "$state2"), "an initializer cannot read itself");
    draft = choose(&editor, &draft, "<call>");
    draft = editor.choose_value(&draft, &Pick::Call(Callable::Function("round".into()))).unwrap();
    for label in ["add item", "$x1", "finish", "finish", "finish"] {
        draft = choose(&editor, &draft, label);
    }
    finish(
        &editor,
        &draft,
        "{ $state1: list<number> = [1], $state2: list<number> = map($state1, $x1 -> round($x1)) }",
    );
}
