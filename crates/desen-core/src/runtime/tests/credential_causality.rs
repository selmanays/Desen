//! Existing Runtime protocol. Host credential effects intentionally remain
//! unapplied while old responses are delivered; no secret backend runs.
use super::*;
use desen_frame::{Request, Response, ResponsePart};
const CONTRACT: &str = "data feed(): list<number>\naction old(): text\naction logout(): none\naction login(): none\naction words(): stream<{ text: text }>\n";
const BINDINGS: &[u8] = br#"{"desen":1,"package":"test/app","api":"https://api.example.test","credentials":{"token":{"header":"Authorization","format":"Bearer {value}","persist":false}},"data":{"feed":{"get":"/feed"}},"actions":{"old":{"get":"/old"},"logout":{"post":"/logout","clear":["token"]},"login":{"post":"/login","store":{"token":"/token"}},"words":{"post":"/words","stream":"sse"}}}"#;
fn launched(source: &str) -> Harness {
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", CONTRACT)]);
    assert!(
        crate::compile::Program::unimplemented(&package).is_empty(),
        "source/stream capability admission"
    );
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(BINDINGS));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1000.0));
    Harness { rt, host, launched, time: 1000.0 }
}
fn ids(task: &TaskResult) -> Vec<u64> {
    task.effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Request(Request::Http(request)) => Some(request.id),
            _ => None,
        })
        .collect()
}
fn response(h: &mut Harness, id: u64, part: ResponsePart) -> TaskResult {
    h.time += 1.0;
    h.rt.response_task(&mut *h.host, h.time, &Response { request: id, part })
}
fn answer(h: &mut Harness, id: u64, body: &[u8]) -> TaskResult {
    response(h, id, ResponsePart::Head { status: 200, headers: Vec::new() });
    response(h, id, ResponsePart::Chunk { bytes: body.to_vec() });
    response(h, id, ResponsePart::End)
}

#[test]
fn credential_clear_rejects_old_action_result_before_the_host_receives_the_clear() {
    let mut h = launched(
        r#"thing s
  state.local: { $h: handle<text>?, $logout: handle<none>?, $responses = 0 }
  interaction.pointer.click: set $h = invoke old()
  interaction.pointer.context: set $logout = invoke logout()
  content.text.value: $h == none ? "unset" : "{$h.status}"
  accessibility.label: $logout == none ? "unset" : "{$logout.status}"
  network.response($h): increment $responses
"#,
    );
    let s = h.find("screens/s.dsn#s");
    let (_, old) = h.click(s);
    let old = ids(&old)[0];
    let (_, logout) = h.fire(s, "interaction.pointer.context", Payload::none());
    let logout = ids(&logout)[0];
    let output = answer(&mut h, logout, b"");
    assert!(output.effects.iter().any(|effect| matches!(effect, Effect::Request(Request::CredentialClear { slots }) if slots.len() == 1 && slots[0] == "token")));
    assert_eq!(
        h.leaf(s, "accessibility.label"),
        Value::text("success"),
        "clear cannot change its own action result"
    );
    let output = answer(&mut h, old, br#""stale user result""#);
    assert_eq!(
        h.leaf(s, "content.text.value"),
        Value::text("error"),
        "the old authorization context cannot succeed merely because the host has not applied this frame's effects yet"
    );
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(output.effects.is_empty(), "later parts of the retired id remain inert");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn credential_store_retires_old_source_data_but_a_later_reload_uses_the_new_revision() {
    let mut h = launched(
        r#"thing s
  state.local: { $login: handle<none>? }
  data.binding: { $feed = feed() }
  interaction.pointer.click: set $login = invoke login()
  interaction.pointer.context: reload $feed
  content.text.value: "{$feed.status}:{count($feed.value)}"
  accessibility.label: $login == none ? "unset" : "{$login.status}"
"#,
    );
    let s = h.find("screens/s.dsn#s");
    let first = ids(&h.launched)[0];
    let (_, login) = h.click(s);
    let login = ids(&login)[0];
    let output = answer(&mut h, login, br#"{"token":"fixture-only-value"}"#);
    assert!(output.effects.iter().any(
        |effect| matches!(effect, Effect::Request(Request::CredentialStore { slot, .. }) if slot == "token")
    ));
    assert_eq!(h.leaf(s, "accessibility.label"), Value::text("success"));
    answer(&mut h, first, b"[9]");
    assert_eq!(
        h.leaf(s, "content.text.value"),
        Value::text("error:0"),
        "old source data cannot enter the new credential context"
    );
    let (_, reloaded) = h.fire(s, "interaction.pointer.context", Payload::none());
    let fresh = ids(&reloaded)[0];
    assert_ne!(fresh, first);
    answer(&mut h, fresh, b"[7]");
    assert_eq!(
        h.leaf(s, "content.text.value"),
        Value::text("ready:1"),
        "new requests capture the changed real slot revision"
    );
    assert!(h.diagnostics().is_empty());
}

#[test]
fn credential_clear_rejects_an_old_stream_chunk_before_it_can_run_a_data_subscriber() {
    let mut h = launched(
        r#"thing s
  state.local: { $h: handle<stream<{ text: text }>>?, $logout: handle<none>?, $chunks = 0, $done = 0 }
  interaction.pointer.click: set $h = invoke words()
  interaction.pointer.context: set $logout = invoke logout()
  content.text.value: $h == none ? "unset" : $h.last == none ? "{$h.status}:none" : "{$h.status}:{$h.last.text}"
  network.stream($h): increment $chunks
  network.response($h): increment $done
"#,
    );
    let s = h.find("screens/s.dsn#s");
    let (_, stream) = h.click(s);
    let stream = ids(&stream)[0];
    response(&mut h, stream, ResponsePart::Head { status: 200, headers: Vec::new() });
    response(&mut h, stream, ResponsePart::Chunk { bytes: b"data: {\"text\":\"first\"}\n\n".to_vec() });
    assert_eq!(h.state(s, "chunks"), Value::Number(1.0));
    let (_, logout) = h.fire(s, "interaction.pointer.context", Payload::none());
    let logout = ids(&logout)[0];
    answer(&mut h, logout, b"");
    response(&mut h, stream, ResponsePart::Chunk { bytes: b"data: {\"text\":\"old context\"}\n\n".to_vec() });
    assert_eq!(
        h.state(s, "chunks"),
        Value::Number(1.0),
        "the stale stream is checked before its logical chunk parser/delivery"
    );
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("error:first"));
    response(&mut h, stream, ResponsePart::End);
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}
