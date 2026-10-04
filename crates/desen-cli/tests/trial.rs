//! The baseline of the Playground version 2 Tasks trial (docs/playground-v2.md): `desen check` on
//! the answer key reports exactly the constructs this engine build lacks
//! (R7403, 09 §7.3 item 5) and nothing else. As a stage completes one of
//! them for the subset, its line leaves this list.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::Command;

/// Runs `desen check <args> .` in `folder`: the exit code and what it printed.
fn check(folder: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_desen"))
        .arg("check")
        .args(args)
        .arg(".")
        .current_dir(folder)
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8(output.stdout).unwrap())
}

fn answer_key() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks/tasks.desen")
}

#[test]
fn the_answer_key_fails_only_on_the_constructs_this_build_lacks() {
    let expected = [
        "pages/tasks-app.dsn:12:3: E R7403 The key `data.binding` is not implemented by this engine build.",
        "pages/tasks-app.dsn:61:48: E R7403 The action `invoke` is not implemented by this engine build.",
        "pages/tasks-app.dsn:99:34: E R7403 The action `reload` is not implemented by this engine build.",
    ];
    let (code, printed) = check(&answer_key(), &[]);
    assert_eq!(printed.lines().collect::<Vec<_>>(), expected);
    assert_eq!(code, Some(1));
}

/// The same three in the JSON format, with the runtime identity of each use.
#[test]
fn the_answer_key_baseline_names_each_use() {
    let (code, printed) = check(&answer_key(), &["--format", "json"]);
    assert_eq!(code, Some(1));
    let json = desen_core::base::json::parse(printed.trim_end()).unwrap();
    let desen_core::base::json::Json::Array(list) = json else { panic!("a list: {printed}") };
    let text = |d: &desen_core::base::json::Json, key: &str| match d.get(key) {
        Some(desen_core::base::json::Json::String(s)) => s.clone(),
        other => panic!("{key}: {other:?}"),
    };
    let found: Vec<(String, String, String)> =
        list.iter().map(|d| (text(d, "code"), text(d, "severity"), text(d, "identity"))).collect();
    let expected = [
        ("R7403", "error", "pages/tasks-app.dsn#tasks-app@data.binding"),
        ("R7403", "error", "pages/tasks-app.dsn#tasks-app/form/add@interaction.pointer.click"),
        ("R7403", "error", "pages/tasks-app.dsn#tasks-app/failed/retry@interaction.pointer.click"),
    ];
    assert_eq!(found, expected.map(|(c, s, i)| (c.to_string(), s.to_string(), i.to_string())), "{printed}");
}
