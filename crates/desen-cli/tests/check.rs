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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/project/desen.package");
    assert_eq!(check(&dir), (Some(0), String::new()));
}

#[test]
fn native_check_validates_explicit_developer_bindings() {
    let dir = std::env::temp_dir().join(format!("desen-cli-bindings-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("desen.package/pages")).unwrap();
    fs::write(
        dir.join("desen.package/package.dsn"),
        "desen 1\n\npackage acme/test\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
    )
    .unwrap();
    fs::write(
        dir.join("desen.package/pages/home.dsn"),
        "page home\n\nthing home\n  structure.screen: true\n  geometry.size: 100\n",
    )
    .unwrap();
    fs::write(dir.join("desen.package/contract.dsn"), "action submit(order: text): none\n").unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_desen"))
            .args(["check", "--bindings", "bindings.json"])
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    fs::write(dir.join("bindings.json"), r#"{"desen":1,"package":"acme/test","api":"https://api.example/","data":{},"actions":{"submit":{"post":"/orders"}}}"#).unwrap();
    let valid = run();
    assert_eq!(
        valid.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&valid.stdout),
        String::from_utf8_lossy(&valid.stderr)
    );
    fs::write(
        dir.join("bindings.json"),
        r#"{"desen":1,"package":"acme/other","api":"https://api.example/","data":{},"actions":{}}"#,
    )
    .unwrap();
    let incomplete = run();
    assert_eq!(incomplete.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&incomplete.stdout).contains("D4502"));
    fs::remove_file(dir.join("bindings.json")).unwrap();
    assert_eq!(run().status.code(), Some(2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn check_and_fmt_discover_the_canonical_pulled_package_from_its_developer_repository() {
    let dir = std::env::temp_dir().join(format!("desen-cli-canonical-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let source = dir.join("desen/acme/sample/desen.package");
    fs::create_dir_all(source.join("pages")).unwrap();
    fs::write(
        source.join("package.dsn"),
        "desen 1\n\npackage acme/sample\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
    )
    .unwrap();
    fs::write(
        source.join("pages/home.dsn"),
        "page home\n\nthing home\n  structure.screen: true\n  geometry.size: 400\n",
    )
    .unwrap();
    for command in ["check", "fmt"] {
        let output =
            Command::new(env!("CARGO_BIN_EXE_desen")).arg(command).current_dir(&dir).output().unwrap();
        assert!(
            output.status.success(),
            "{command}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(source.join("package.dsn").is_file());
    assert!(!dir.join("desen/sample.desen").exists());
    assert!(!dir.join("desen/acme/sample/history").exists());
    let _ = fs::remove_dir_all(&dir);
}
