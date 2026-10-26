#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::{Path, PathBuf};
use std::process::Command;
fn app_root() -> PathBuf {
    std::env::var_os("DESEN_APP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}
fn check(folder: &Path) -> (Option<i32>, String) {
    let output =
        Command::new(std::env::var_os("DESEN_CLI").expect("set DESEN_CLI to the installed Desen executable"))
            .args(["check", "."])
            .current_dir(folder)
            .output()
            .unwrap();
    (output.status.code(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn the_playground_checks_clean() {
    let dir = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| app_root().join("desen.package"));
    assert_eq!(check(&dir), (Some(0), String::new()));
}
