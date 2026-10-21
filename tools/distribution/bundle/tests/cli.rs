//! The `desen-bundle` command: a failed run says why, exits 2 and leaves
//! the earlier output as it was.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn bundle(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_desen-bundle")).args(args).output().unwrap()
}

#[test]
fn a_failed_package_run_exits_2_and_leaves_the_earlier_package() {
    let root = std::env::temp_dir().join(format!("desen-bundle-cli-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let package = root.join("notes");
    fs::create_dir_all(package.join("pages")).unwrap();
    fs::write(
        package.join("package.dsn"),
        "desen 1\n\npackage acme/notes\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
    )
    .unwrap();
    fs::write(
        package.join("pages/home.dsn"),
        "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n",
    )
    .unwrap();
    let out = root.join("Notes.desen");
    let path = |p: &Path| p.to_str().unwrap().to_owned();
    let made = bundle(&["--platform", "macos-package", "--package", &path(&package), "--out", &path(&out)]);
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let config = fs::read(out.join("desen.json")).unwrap();
    fs::write(root.join("not-an-archive.dsnpkg"), b"bytes").unwrap();
    fs::write(root.join("other.json"), br#"{"desen":1,"package":"acme/other"}"#).unwrap();
    for args in [
        vec!["--platform", "macos-package", "--archive", "not-an-archive.dsnpkg", "--out", "Notes.desen"],
        vec![
            "--platform",
            "macos-package",
            "--package",
            "notes",
            "--bindings",
            "other.json",
            "--out",
            "Notes.desen",
        ],
        vec![
            "--platform",
            "macos-package",
            "--package",
            "notes",
            "--registry",
            "https://r.example/",
            "--out",
            "Notes.desen",
        ],
        vec!["--platform", "macos-package", "--package", "notes", "--shell", "x", "--out", "Notes.desen"],
        vec!["--platform", "macos-package", "--package", "notes", "--unknown", "--out", "Notes.desen"],
    ] {
        let run =
            Command::new(env!("CARGO_BIN_EXE_desen-bundle")).current_dir(&root).args(&args).output().unwrap();
        assert_eq!(run.status.code(), Some(2), "{args:?}: {}", String::from_utf8_lossy(&run.stderr));
        assert!(String::from_utf8_lossy(&run.stderr).starts_with("desen-bundle: "), "{args:?}");
        assert_eq!(fs::read(out.join("desen.json")).unwrap(), config, "{args:?}: the earlier package stays");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn signing_options_that_cannot_make_a_device_bundle_exit_2() {
    let base = [
        "--platform",
        "ios",
        "--shell",
        "shell",
        "--archive",
        "a.dsnpkg",
        "--id",
        "run.desen.notes",
        "--name",
        "Notes",
        "--out",
        "Notes.app",
    ];
    for extra in [
        &["--sign", "-", "--profile", "p.mobileprovision"][..],
        &["--sign", "-", "--device", "00000000-0000000000000000"],
        &["--device", "00000000-0000000000000000"],
        &["--profile", "p.mobileprovision"],
    ] {
        let run = bundle(&base.iter().chain(extra).copied().collect::<Vec<_>>());
        assert_eq!(run.status.code(), Some(2), "{extra:?}");
        assert!(String::from_utf8_lossy(&run.stderr).starts_with("desen-bundle: --"), "{extra:?}");
    }
}
