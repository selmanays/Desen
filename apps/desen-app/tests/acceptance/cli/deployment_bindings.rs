//! Deployment bindings must satisfy the published designs' real contracts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "desen-deployment-bindings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn generated_deployment_bindings_satisfy_the_real_app_and_run_contracts() {
    let root = std::env::var_os("DESEN_APP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let scratch = Scratch::new();
    {
        let kind = "app";
        let bindings = scratch.0.join(format!("{kind}.json"));
        let generated = Command::new("python3")
            .arg(root.join("scripts/bindings.py"))
            .arg(kind)
            .arg(&bindings)
            .output()
            .unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let checked = Command::new(
            std::env::var_os("DESEN_CLI").expect("set DESEN_CLI to the installed Desen executable"),
        )
        .args(["check", "--package"])
        .arg(
            std::env::var_os("DESEN_APP_TEST_SOURCE")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("desen.package")),
        )
        .arg("--bindings")
        .arg(bindings)
        .output()
        .unwrap();
        assert!(
            checked.status.success(),
            "{kind} deployment bindings failed the real CLI checker:\n{}{}",
            String::from_utf8_lossy(&checked.stdout),
            String::from_utf8_lossy(&checked.stderr)
        );
    }
}
