//! `desen check` as a process (spec 09 §11 items 4–5): a use of what the
//! CLI's engine build does not implement is an error (R7403), so the check
//! exits with 1; the playground checks clean and exits with 0.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

/// Runs `desen check .` in `folder`: the exit code and what it printed.
fn check(folder: &Path) -> (Option<i32>, String) {
    let output =
        Command::new(env!("CARGO_BIN_EXE_desen")).args(["check", "."]).current_dir(folder).output().unwrap();
    (output.status.code(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn an_unimplemented_construct_fails_the_check() {
    let dir = std::env::temp_dir().join(format!("desen-cli-check-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("pages")).unwrap();
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
    fs::write(dir.join("package.dsn"), manifest).unwrap();
    let home = "page home\n\nthing home\n  structure.screen: true\n  content.text.value: lower($a)\n  state.local: { $a = \"A\" }\n";
    fs::write(dir.join("pages/home.dsn"), home).unwrap();
    let lower =
        "pages/home.dsn:4:23: E R7403 The function `lower` is not implemented by this engine build.\n";
    assert_eq!(check(&dir), (Some(1), lower.to_string()));
    fs::write(dir.join("pages/home.dsn"), home.replace("lower", "trim")).unwrap();
    assert_eq!(check(&dir), (Some(0), String::new()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_playground_checks_clean() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    assert_eq!(check(&dir), (Some(0), String::new()));
}
