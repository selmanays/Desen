//! A closed stderr is no reason to crash: every line the app writes goes
//! through `report`, which drops a write that fails. The app is run with
//! an unknown flag, whose error and usage it reports on a pipe nobody
//! reads, and must still exit with its own code for a usage error.

use std::process::Command;

#[test]
fn a_closed_stderr_does_not_crash_the_app() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_desen-shell-macos"))
        .arg("--frobnicate")
        .stderr(writer)
        .status()
        .unwrap();
    // On other platforms the app only reports that it runs on macOS.
    let expected = if cfg!(target_os = "macos") { 2 } else { 1 };
    assert_eq!(status.code(), Some(expected), "{status}");
}
