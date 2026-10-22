//! Local authoring transport, with no file or network side effects.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::process::{Command, Stdio};

use desen_core::base::json::{Json, parse};

fn exchange(input: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_desen"))
        .arg("api")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn one_session_responds_to_each_record_and_recovers_from_bad_requests() {
    let output = exchange(
        b"{\"api\":1,\"id\":\"before\",\"method\":\"capabilities\"}\ninvalid\n{\"api\":1,\"id\":\"after\",\"method\":\"capabilities\"}",
    );
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<Json> = text.lines().map(|line| parse(line).unwrap()).collect();
    assert_eq!(responses.len(), 3);
    assert_eq!(responses[0].get("id"), Some(&Json::String("before".into())));
    assert_eq!(responses[0].get("ok"), Some(&Json::Bool(true)));
    assert_eq!(responses[1].get("ok"), Some(&Json::Bool(false)));
    assert_eq!(responses[2].get("id"), Some(&Json::String("after".into())));
    assert_eq!(responses[2].get("ok"), Some(&Json::Bool(true)));
}

#[test]
fn invalid_utf8_is_a_protocol_error_and_the_next_request_still_runs() {
    let output = exchange(b"\xff\n{\"api\":1,\"method\":\"capabilities\"}\n");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<Json> = text.lines().map(|line| parse(line).unwrap()).collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0].get("ok"), Some(&Json::Bool(false)));
    assert_eq!(responses[1].get("ok"), Some(&Json::Bool(true)));
}

#[test]
fn protocol_transport_takes_no_path_or_server_arguments() {
    let help = Command::new(env!("CARGO_BIN_EXE_desen")).args(["api", "--help"]).output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("desen api"));
    let output = Command::new(env!("CARGO_BIN_EXE_desen")).args(["api", "--port", "8000"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}
