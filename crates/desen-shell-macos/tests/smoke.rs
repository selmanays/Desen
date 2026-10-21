//! `harness = false`: the app itself, in a real window. With
//! `DESEN_WINDOW=1` it runs the binary twice on `app/tests/fixtures/smoke.desen` with a
//! fresh data folder: `--smoke`, which closes its window, then
//! `--smoke quit`, which quits through `terminate:`. Each run checks
//! itself (see `platform::smoke`), must end by itself with exit code 0,
//! and leaves its data folder behind for the checks here; the quit run
//! must have written its queued stored values before it ended. The run bounds
//! each of its steps; the time it took is printed, not judged, so a
//! loaded machine does not fail a run that works.
//! Without `DESEN_WINDOW=1` it prints "skipped": a test run never opens
//! windows unasked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

/// Kills a run that hangs where its own deadline (15 s per step) cannot
/// fire.
const LIMIT: Duration = Duration::from_secs(120);

/// Runs the app; returns how it ended, how long it took and what it
/// reported, which is printed too.
fn run(args: &[&str]) -> (ExitStatus, Duration, String) {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_desen-shell-macos"))
        .args(args)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
        text
    });
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let reported = reader.join().unwrap();
            eprint!("{reported}");
            return (status, started.elapsed(), reported);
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

/// The last-good archive's bytes, as the folder's record names them.
fn last_good(data: &Path) -> Vec<u8> {
    let folder = desen_shell_macos::runtime::storage::DataDir::new(data.to_path_buf());
    std::fs::read(folder.last_good_archive().expect("a last-good record")).unwrap()
}

fn main() {
    if std::env::var_os("DESEN_WINDOW").is_none_or(|v| v != "1") {
        println!("smoke: skipped (set DESEN_WINDOW=1 to open a window)");
        return;
    }
    // An editor that edits and stores a scratch document: the playground as
    // it was before it became a viewer of its own package, kept for the
    // shell's checks, which type, compose, paste and store.
    let package: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/tests/fixtures/smoke.desen");
    let data = std::env::temp_dir().join(format!("desen-macos-smoke-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let package = package.to_str().unwrap();
    let data_arg = data.to_str().unwrap();

    let (status, took, _) =
        run(&["--package", package, "--data", data_arg, "--size", "1280x800", "--smoke", "--seed", "7"]);
    println!("smoke close: {status} in {took:?}");
    assert!(status.success(), "the close run failed: {status}");
    let archive = desen_core::base::archive::archive_folder(Path::new(package)).unwrap().to_bytes();
    assert_eq!(last_good(&data), archive, "last-good is the package");

    let (status, took, reported) = run(&[
        "--package",
        package,
        "--data",
        data_arg,
        "--size",
        "1280x800",
        "--smoke",
        "quit",
        "--seed",
        "8",
    ]);
    println!("smoke quit: {status} in {took:?}");
    assert!(status.success(), "the quit run failed: {status}");
    // Quitting ends with `exit`: the stored values queued for the writer
    // thread were written before it.
    assert!(
        reported.contains("smoke: quit: the stored values are on disk"),
        "no writer thread was flushed before quitting"
    );
    assert_eq!(last_good(&data), archive);
    assert!(data.join("storage").is_dir(), "the storage folder is there");
    let files = stored(&data);
    for (name, bytes) in &files {
        assert_eq!(name.len(), 64, "only addresses: {name}");
        assert!(!bytes.is_empty(), "{name} is whole");
    }
    println!("smoke: ok, {} stored values", files.len());
    let _ = std::fs::remove_dir_all(&data);
}
