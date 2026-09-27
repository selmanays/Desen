//! Exit codes of the `desen` binary (spec 09 §11 item 5): `2` for a usage
//! error. Every case fails while reading its arguments, so nothing is read
//! from disk and no server starts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

fn exit_code(args: &[&str]) -> Option<i32> {
    let output = Command::new(env!("CARGO_BIN_EXE_desen")).args(args).output().unwrap();
    output.status.code()
}

#[test]
fn serve_usage_errors_exit_with_2() {
    for args in [
        &["serve", "--bogus"][..],
        &["serve", "--port", "abc"],
        &["serve", "--port=70000"],
        &["serve", "--port"],
        &["serve", "--package"],
        &["serve", "a", "b"],
    ] {
        assert_eq!(exit_code(args), Some(2), "desen {}", args.join(" "));
    }
}

#[test]
fn other_usage_errors_exit_with_2() {
    for args in [&["check", "--bogus"][..], &["fmt", "--format", "json"], &["bogus"]] {
        assert_eq!(exit_code(args), Some(2), "desen {}", args.join(" "));
    }
    assert_eq!(exit_code(&["--version"]), Some(0));
}
