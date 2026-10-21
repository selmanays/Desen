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

#[test]
fn product_version_is_separate_from_language_compatibility() {
    let product = Command::new(env!("CARGO_BIN_EXE_desen")).arg("--version").output().unwrap();
    assert!(product.status.success());
    assert_eq!(String::from_utf8(product.stdout).unwrap(), format!("desen {}\n", env!("CARGO_PKG_VERSION")));
    let compatibility = Command::new(env!("CARGO_BIN_EXE_desen")).arg("--engine-version").output().unwrap();
    assert!(compatibility.status.success());
    let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
    assert_eq!(
        String::from_utf8(compatibility.stdout).unwrap(),
        format!("desen-engine {major}.{minor}.{patch}\n")
    );
}
