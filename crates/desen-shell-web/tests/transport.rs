//! The web wire around HTTP before the core uses it (MVP 2 stage A1): a
//! `load` message carrying the app's bindings loads a package as
//! `desen_load` does, and `response` and `data` messages for requests the
//! core never made change nothing (spec 09 §4.6 item 2). Both shells run
//! the real engine and renderer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../desen-core/tests/support/environment.rs"]
mod test_host;

// Test helpers outside `#[test]` functions may unwrap.

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::Engine;
use desen_frame::{
    DataErrorKind, DataPart, DataReply, Header, Launch, Load, LoadResult, Message, MessageBody,
    NetworkFailure, ReplyValue, Response, ResponsePart,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, decode_output, encode_message};

const MANIFEST: &str =
    "desen 1\n\npackage acme/app\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

const HOME: &str = "page home

thing home
  structure.screen: true
  geometry.size.width: fill
  geometry.size.height: fill
  layout.flow: vertical
  layout.distribution.padding: 16
  appearance.fill.color: #FFFFFF

  thing title
    content.text.value: \"Tasks\"
    content.text.size: 20
";

const BINDINGS: &[u8] =
    br#"{ "desen": 1, "package": "acme/app", "api": "http://127.0.0.1:8787/api", "data": {} }"#;

fn archive() -> Vec<u8> {
    let entries = [("package.dsn", MANIFEST), ("pages/home.dsn", HOME)]
        .into_iter()
        .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() })
        .collect();
    Archive::from_entries(entries).unwrap().to_bytes()
}

fn shell() -> Shell {
    Shell::new(Box::new(Engine::new()), Box::new(Renderer::new()), Box::new(Renderer::new()))
}

fn load_result(bytes: &[u8]) -> LoadResult {
    match decode_output(bytes).unwrap() {
        Output::Load(result) => result,
        other => panic!("a load result, got {other:?}"),
    }
}

fn launch(shell: &mut Shell) {
    let mut environment = test_host::environment();
    environment.viewport.width = 320.0;
    environment.viewport.height = 200.0;
    let launch = Launch { seed: 1, environment, storage: Vec::new(), deep_link: None, cursors: Vec::new() };
    shell.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
}

/// The web shell's two ways to load: `desen_load` (no bindings) and the
/// wire's load message with the bindings.
fn loaded_both_ways() -> (Shell, Shell) {
    let mut plain = shell();
    let without = load_result(plain.load(1.0, archive()));
    let mut bound = shell();
    let load = Load { archive: archive(), hash: None, bindings: Some(BINDINGS.to_vec()) };
    let with =
        load_result(bound.send_encoded(&encode_message(&Message { t: 1.0, body: MessageBody::Load(load) })));
    assert!(without.ok, "{:?}", without.diagnostics);
    assert_eq!(with, without);
    (plain, bound)
}

#[test]
fn a_load_message_with_bindings_runs_the_package_as_desen_load_does() {
    let (mut plain, mut bound) = loaded_both_ways();
    launch(&mut plain);
    launch(&mut bound);
    let first = plain.tick(3.0).to_vec();
    assert_eq!(bound.tick(3.0), first.as_slice());
    let Output::Tick(report) = decode_output(&first).unwrap() else { panic!("a tick") };
    assert!(report.frame.is_some(), "the first frame");
    assert_eq!(bound.pixels(), plain.pixels());
    assert!(plain.pixels().iter().any(|&b| b != 0));
}

#[test]
fn responses_and_data_for_requests_never_made_change_nothing() {
    let (mut plain, mut bound) = loaded_both_ways();
    launch(&mut plain);
    launch(&mut bound);
    plain.tick(3.0);
    bound.tick(3.0);
    let response =
        |request, part| Message { t: 4.0, body: MessageBody::Response(Response { request, part }) };
    let data = |request, part| Message { t: 4.0, body: MessageBody::Data(DataReply { request, part }) };
    let head = ResponsePart::Head {
        status: 200,
        headers: vec![Header { name: "content-type".into(), value: "application/json".into() }],
    };
    let stray = [
        response(1, head),
        response(1, ResponsePart::Progress { value: 0.5 }),
        response(1, ResponsePart::Chunk { bytes: br#"{"data":[]}"#.to_vec() }),
        response(1, ResponsePart::End),
        response(2, ResponsePart::Error { reason: NetworkFailure::Timeout }),
        response(3, ResponsePart::Error { reason: NetworkFailure::Network }),
        data(4, DataPart::Update { value: ReplyValue::Text("x".into()) }),
        data(4, DataPart::End { value: ReplyValue::None }),
        data(5, DataPart::Error { kind: DataErrorKind::Denied, message: "no".into() }),
        data(6, DataPart::Cancelled),
    ];
    for message in stray {
        let output = decode_output(bound.send_encoded(&encode_message(&message))).unwrap();
        assert_eq!(output, Output::None);
    }
    let quiet = plain.tick(5.0).to_vec();
    assert_eq!(bound.tick(5.0), quiet.as_slice());
    let Output::Tick(report) = decode_output(&quiet).unwrap() else { panic!("a tick") };
    assert!(
        report.frame.is_none() && report.requests.is_empty() && report.diagnostics.is_empty(),
        "{report:?}"
    );
    assert_eq!(bound.pixels(), plain.pixels());
}
