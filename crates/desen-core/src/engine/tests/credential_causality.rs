//! All responses below ingress before one tick; credential effects only
//! return after that tick. No native/web secret backend executes.
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{Response, ResponsePart};
#[test]
fn credential_clear_in_one_frame_rejects_old_source_responses_already_in_the_input_queue() {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let source = r#"thing app
  geometry.size: 200
  state.local: { $logout: handle<none>?, $ready = 0 }
  state.derived: { $status = $feed.status, $length = count($feed.value) }
  data.binding: { $feed = feed() }
  interaction.keyboard.key("o"): set $logout = invoke logout()
  logic.when($feed.status == ready): increment $ready
"#;
    let contract = "data feed(): list<number>\naction logout(): none\n";
    let bindings = br#"{"desen":1,"package":"test/app","api":"https://api.example.test","credentials":{"token":{"header":"Authorization","format":"Bearer {value}"}},"data":{"feed":{"get":"/feed"}},"actions":{"logout":{"post":"/logout","clear":["token"]}}}"#;
    let archive = Archive::from_entries(
        [("package.dsn", manifest), ("screens/app.dsn", source), ("contract.dsn", contract)]
            .into_iter()
            .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: Some(bindings.to_vec()) }),
    }) else {
        panic!("load result")
    };
    assert!(result.ok, "source capability admission: {:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let initial = tick(&mut engine, 3.0);
    let source_id = initial
        .requests
        .iter()
        .find_map(|request| match request {
            Request::Http(request) => Some(request.id),
            _ => None,
        })
        .unwrap();
    engine.send(key(4.0, 22, "o", false));
    let invoked = tick(&mut engine, 5.0);
    let logout_id = invoked
        .requests
        .iter()
        .find_map(|request| match request {
            Request::Http(request) => Some(request.id),
            _ => None,
        })
        .unwrap();
    for (time, request, part) in [
        (6.0, source_id, ResponsePart::Head { status: 200, headers: Vec::new() }),
        (7.0, logout_id, ResponsePart::Head { status: 200, headers: Vec::new() }),
        (7.1, logout_id, ResponsePart::End),
        (8.0, source_id, ResponsePart::Chunk { bytes: b"[9]".to_vec() }),
        (9.0, source_id, ResponsePart::End),
    ] {
        engine.send(Message { t: time, body: MessageBody::Response(Response { request, part }) });
    }
    let out = tick(&mut engine, 10.0);
    assert!(out.requests.iter().any(|request| matches!(request, Request::CredentialClear { slots } if slots.len() == 1 && slots[0] == "token")));
    assert_eq!(
        engine.state("screens/app.dsn#app", "status"),
        Some(Value::symbol("error")),
        "the already-ingressed old result cannot wait for host receipt to discover invalidation"
    );
    assert_eq!(engine.state("screens/app.dsn#app", "length"), Some(Value::Number(0.0)));
    assert_eq!(
        engine.state("screens/app.dsn#app", "ready"),
        Some(Value::Number(0.0)),
        "no stale ready watcher may run"
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}
