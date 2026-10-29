//! Existing Runtime APIs; source admission is already present in the
//! declared A4 preimage. No new SourceRef/inspection API is needed by tests.
use super::*;
use desen_frame::{Request, Response, ResponsePart};

const BINDINGS: &[u8] =
    br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"feed":{"get":"/feed"}}}"#;
fn launched(source: &str, templates: &[(&str, &str)]) -> Harness {
    let mut files = vec![("screens/s.dsn", source), ("contract.dsn", "data feed(): list<number>\n")];
    files.extend_from_slice(templates);
    let package = package("s", &files);
    assert!(crate::compile::Program::unimplemented(&package).is_empty(), "source capability admission");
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
fn answer(h: &mut Harness, id: u64, body: &[u8]) {
    for part in [
        ResponsePart::Head { status: 200, headers: Vec::new() },
        ResponsePart::Chunk { bytes: body.to_vec() },
        ResponsePart::End,
    ] {
        h.time += 1.0;
        h.rt.response_task(&mut *h.host, h.time, &Response { request: id, part });
    }
}

#[test]
fn source_identity_distinguishes_equal_sources_and_survives_payload_replacement() {
    let mut h = launched(
        "thing s\n  data.binding: { $a = feed(), $b = feed() }\n  content.text.value: $a == $b ? \"same\" : \"distinct\"\n  accessibility.label: $a == $a ? \"self\" : \"different\"\n",
        &[],
    );
    let s = h.find("screens/s.dsn#s");
    let requests = ids(&h.launched);
    assert_eq!(requests.len(), 2);
    let before = h.state(s, "a");
    assert_ne!(before, h.state(s, "b"), "two equal loading payloads are two actual sources");
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("distinct"));
    assert_eq!(h.leaf(s, "accessibility.label"), Value::text("self"));
    answer(&mut h, requests[0], b"[1]");
    assert_eq!(before, h.state(s, "a"), "changing source fields cannot change its capability identity");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn readonly_source_parameters_keep_identity_and_read_live_fields() {
    let source = "thing s\n  data.binding: { $a = feed(), $b = feed() }\n\n  thing view\n    structure.instance: reader\n    first: $a\n    second: $b\n";
    let template = "thing reader\n  structure.template: true\n  structure.parameters: { $first: source<list<number>>, $second: source<list<number>> }\n  content.text.value: $first == $second ? \"same\" : \"{count($first.value)}:{count($second.value)}\"\n";
    let mut h = launched(source, &[("templates/reader.dsn", template)]);
    let s = h.find("screens/s.dsn#s");
    let view = h.find("screens/s.dsn#s/view");
    assert_eq!(h.state(s, "a"), h.state(view, "first"));
    assert_ne!(
        h.state(view, "first"),
        h.state(view, "second"),
        "readonly forwarding keeps the actual source identity"
    );
    assert_eq!(h.leaf(view, "content.text.value"), Value::text("0:0"));
    let requests = ids(&h.launched);
    answer(&mut h, requests[0], b"[1,2]");
    assert_eq!(h.leaf(view, "content.text.value"), Value::text("2:0"));
    assert_eq!(h.state(s, "a"), h.state(view, "first"));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn source_identity_cannot_alias_an_equal_source_in_another_runtime_or_remount() {
    let design = "thing s\n  state.local: { $open = true }\n  interaction.pointer.click: toggle $open\n\n  thing child\n    existence.mounted: $open\n    data.binding: { $feed = feed() }\n";
    let mut a = launched(design, &[]);
    let mut b = launched(design, &[]);
    let root = a.find("screens/s.dsn#s");
    let child = a.find("screens/s.dsn#s/child");
    let other = b.find("screens/s.dsn#s/child");
    let old = a.state(child, "feed");
    assert_ne!(old, b.state(other, "feed"), "equal graph slots in different runtimes have different owners");
    a.click(root);
    assert!(!a.rt.is_mounted(child));
    a.click(root);
    let replacement = a.find("screens/s.dsn#s/child");
    assert_ne!(child, replacement);
    assert_ne!(
        old,
        a.state(replacement, "feed"),
        "a reused graph slot cannot resurrect a retired source capability"
    );
    assert!(a.diagnostics().is_empty());
    assert!(b.diagnostics().is_empty());
}
