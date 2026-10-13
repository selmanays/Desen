use super::package::{MANIFEST, loaded};
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::message::{DataPart, DataReply, ReplyValue};
use desen_frame::{HttpBody, Response, ResponsePart};

#[test]
fn authored_copy_json_and_paste_cross_the_engine_boundary_without_private_data_leaks() {
    let source = "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  interaction.pointer.click: copy { id: 7 }\n  manipulation.clipboard.paste: set $received = event.payload\n  state.local: { $received: any }\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    click(&mut engine, 4.0, 1, 20.0, 20.0);
    let out = tick(&mut engine, 5.0);
    assert!(out.requests.contains(&Request::ClipboardWrite { text: "{\"id\":7}".to_string() }));
    for (time, text, expected) in [
        (
            6.0,
            "{\"id\":7}",
            Value::record([(std::rc::Rc::from("id"), Value::Number(7.0))].into_iter().collect()),
        ),
        (8.0, "external", Value::None),
    ] {
        engine.send(Message {
            t: time,
            body: MessageBody::Input(Input {
                id: time as u64,
                kind: InputKind::Clipboard(desen_frame::ClipboardInput {
                    command: desen_frame::ClipboardCommand::Paste,
                    text: Some(text.to_string()),
                    files: Vec::new(),
                }),
            }),
        });
        let out = tick(&mut engine, time + 1.0);
        assert_eq!(engine.state("screens/app.dsn#app", "received"), Some(expected));
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }
}

#[test]
fn authored_copy_deferred_handles_and_aliases_are_explicitly_rejected() {
    for (declaration, types) in [
        ("$h: handle<text>?", None),
        ("$h: Picker?", Some("type Picker = handle<text>\n")),
        ("$h: Picker", Some("type Picker = handle<text>?\n")),
        ("$h: Picker?", Some("type Picker = handle<text>?\n")),
    ] {
        let source = format!(
            "page app\n\nthing app\n  interaction.pointer.click: copy $h\n  state.local: {{ {declaration} }}\n  structure.screen: true\n"
        );
        let mut files = vec![
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/app.dsn".to_string(), source.as_bytes().to_vec()),
        ];
        if let Some(types) = types {
            files.push(("types.dsn".to_string(), types.as_bytes().to_vec()));
        }
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let package = package.unwrap();
        assert!(!crate::check::check_package(&package).iter().any(|diagnostic| diagnostic.code == "D2705"));
        let unsupported = crate::compile::Program::unimplemented(&package);
        assert_eq!(unsupported.len(), 1, "{unsupported:?}");
        assert_eq!(unsupported[0].code, "R7403");
        assert_eq!(unsupported[0].identity.as_deref(), Some("pages/app.dsn#app@interaction.pointer.click"));
        assert!(unsupported[0].message.contains("handle operand"));
    }
}

#[test]
fn authored_copy_rejects_non_json_types_inside_records_and_aliases() {
    for declaration in
        ["$value: { nodes: list<Expression> }", "$value: Expression?", "$value: handle<Expression>?"]
    {
        let source = format!(
            "page app\n\nthing app\n  interaction.pointer.click: copy $value\n  state.local: {{ {declaration} }}\n  structure.screen: true\n"
        );
        let files = [
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/app.dsn".to_string(), source.as_bytes().to_vec()),
            ("types.dsn".to_string(), b"type Expression = expr\n".to_vec()),
        ];
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let diagnostics = crate::check::check_package(&package.unwrap());
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.code == "D2705"), "{diagnostics:?}");
    }
}

#[test]
fn picker_requests_and_data_replies_cross_the_engine_message_boundary() {
    let source = "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<map<file>>?, $seen: symbol = pending, $responses = 0 }\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    click(&mut engine, 4.0, 1, 20.0, 20.0);
    let out = tick(&mut engine, 5.0);
    assert!(out.requests.contains(&Request::DirectoryOpen { id: 1 }));
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Data(DataReply {
            request: 1,
            part: DataPart::End { value: ReplyValue::Record(vec![]) },
        }),
    });
    let out = tick(&mut engine, 7.0);
    assert_eq!(engine.state("screens/app.dsn#app", "seen"), Some(Value::symbol("success")));
    assert_eq!(engine.state("screens/app.dsn#app", "responses"), Some(Value::Number(1.0)));
    assert!(out.diagnostics.is_empty());
    engine.send(Message {
        t: 8.0,
        body: MessageBody::Data(DataReply { request: 1, part: DataPart::Cancelled }),
    });
    tick(&mut engine, 9.0);
    assert_eq!(engine.state("screens/app.dsn#app", "responses"), Some(Value::Number(1.0)));
}

#[test]
fn loaded_bindings_and_typed_contract_results_cross_the_engine_message_boundary() {
    let source = "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  interaction.pointer.click: set $h = invoke submit(value: 7)\n  network.response($h): if event.status == success and event.result != none then set $value = event.result.value\n  state.local: { $h: handle<{ value: number }>?, $value = 0 }\n";
    let contract = "action submit(value: number): { value: number }\n";
    let bindings = br#"{ "desen": 1, "package": "test/app", "api": "https://example.test/", "actions": { "submit": { "post": "/submit" } } }"#;
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.as_bytes().to_vec() },
        Entry { path: "contract.dsn".into(), bytes: contract.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: Some(bindings.to_vec()) }),
    }) else {
        panic!("a load result")
    };
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    tick(&mut engine, 3.0);
    click(&mut engine, 4.0, 1, 20.0, 20.0);
    let out = tick(&mut engine, 5.0);
    let request = out
        .requests
        .iter()
        .find_map(|r| match r {
            Request::Http(http) => Some(http),
            _ => None,
        })
        .unwrap();
    assert_eq!(request.id, 1);
    assert_eq!(request.url, "https://example.test/submit");
    assert_eq!(request.body, Some(HttpBody::Bytes(b"{\"value\":7}".to_vec())));
    for (time, part) in [
        (6.0, ResponsePart::Head { status: 200, headers: vec![] }),
        (7.0, ResponsePart::Chunk { bytes: b"{\"value\":9}".to_vec() }),
        (8.0, ResponsePart::End),
    ] {
        engine.send(Message { t: time, body: MessageBody::Response(Response { request: 1, part }) });
    }
    let out = tick(&mut engine, 9.0);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(Value::Number(9.0)));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);

    let stream_source = "page app\n\nthing app\n  interaction.pointer.click: invoke submit(value: 7)\n  structure.screen: true\n";
    for contract in [
        "action submit(value: number): stream<text>\n",
        "type Chunks = stream<text>\n\ntype Result = Chunks\n\naction submit(value: number): Result\n",
    ] {
        let files = [
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/app.dsn".to_string(), stream_source.as_bytes().to_vec()),
            ("contract.dsn".to_string(), contract.as_bytes().to_vec()),
        ];
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let unsupported = crate::compile::Program::unimplemented(&package.unwrap());
        assert_eq!(unsupported.len(), 1, "{unsupported:?}");
        assert_eq!(unsupported[0].code, "R7403");
        assert_eq!(unsupported[0].identity.as_deref(), Some("pages/app.dsn#app@interaction.pointer.click"));
        assert!(unsupported[0].message.contains("stream result"));
        let archive =
            Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
                .unwrap()
                .to_bytes();
        let mut rejected = Engine::new();
        let Reply::Load(result) = rejected
            .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            panic!("a load result")
        };
        assert!(!result.ok);
        if contract.starts_with("action") {
            assert_eq!(result.reason, Some(LoadFailure::Engine));
            assert!(result.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7403"));
        } else {
            // A stream alias is itself forbidden in contract.dsn. Unsupported
            // use reporting must still work on a package with check errors.
            assert_eq!(result.reason, Some(LoadFailure::Check));
        }
    }
}
