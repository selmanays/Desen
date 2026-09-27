//! `harness = false`: the app itself, in a real window. With
//! `DESEN_WINDOW=1` it runs the binary twice on the playground with a
//! fresh data folder: `--smoke`, which closes its window, then
//! `--smoke quit`, which quits through `terminate:`. Each run checks
//! itself (see `platform::smoke`), must end by itself with exit code 0,
//! and leaves its data folder behind for the checks here. The run bounds
//! each of its steps; the time it took is printed, not judged, so a
//! loaded machine does not fail a run that works.
//! Without `DESEN_WINDOW=1` it prints "skipped": a test run never opens
//! windows unasked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

/// Kills a run that hangs where its own deadline (15 s per step) cannot
/// fire.
const LIMIT: Duration = Duration::from_secs(120);

fn run(args: &[&str]) -> (ExitStatus, Duration) {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_desen-shell-macos")).args(args).spawn().unwrap();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return (status, started.elapsed());
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{args:?} did not end within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn stored(data: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(data.join("storage"))
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect();
    files.sort();
    files
}

fn main() {
    if std::env::var_os("DESEN_WINDOW").is_none_or(|v| v != "1") {
        println!("smoke: skipped (set DESEN_WINDOW=1 to open a window)");
        return;
    }
    let package: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let data = std::env::temp_dir().join(format!("desen-macos-smoke-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let package = package.to_str().unwrap();
    let data_arg = data.to_str().unwrap();

    let (status, took) = run(&["--package", package, "--data", data_arg, "--smoke", "--seed", "7"]);
    println!("smoke close: {status} in {took:?}");
    assert!(status.success(), "the close run failed: {status}");
    let archive = desen_core::base::archive::archive_folder(Path::new(package)).unwrap().to_bytes();
    assert_eq!(std::fs::read(data.join("last-good.dsnpkg")).unwrap(), archive, "last-good is the package");

    let (status, took) = run(&["--package", package, "--data", data_arg, "--smoke", "quit", "--seed", "8"]);
    println!("smoke quit: {status} in {took:?}");
    assert!(status.success(), "the quit run failed: {status}");
    assert_eq!(std::fs::read(data.join("last-good.dsnpkg")).unwrap(), archive);
    assert!(data.join("storage").is_dir(), "the storage folder is there");
    let files = stored(&data);
    for (name, bytes) in &files {
        assert_eq!(name.len(), 64, "only addresses: {name}");
        assert!(!bytes.is_empty(), "{name} is whole");
    }
    println!("smoke: ok, {} stored values", files.len());
    let _ = std::fs::remove_dir_all(&data);
}
