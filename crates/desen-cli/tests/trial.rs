//! The complete Tasks answer key is accepted once sources and ordinary
//! contract action handles are implemented. Both diagnostic formats agree.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::Command;

fn check(args: &[&str]) -> (Option<i32>, String) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks/tasks.desen");
    let output = Command::new(env!("CARGO_BIN_EXE_desen"))
        .arg("check")
        .args(args)
        .arg(".")
        .current_dir(folder)
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn the_complete_answer_key_has_no_missing_engine_constructs() {
    let (code, printed) = check(&[]);
    assert!(printed.is_empty(), "{printed}");
    assert_eq!(code, Some(0));
}

#[test]
fn the_complete_answer_key_json_has_no_diagnostics() {
    let (code, printed) = check(&["--format", "json"]);
    assert_eq!(code, Some(0), "{printed}");
    let json = desen_core::base::json::parse(printed.trim_end()).unwrap();
    let desen_core::base::json::Json::Array(list) = json else { panic!("a list: {printed}") };
    assert!(list.is_empty(), "{printed}");
}
