//! The App design through the reusable core's public APIs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "model/account.rs"]
mod account;
#[path = "model/canvas.rs"]
mod canvas;
#[path = "model/compile.rs"]
mod compile;
#[path = "model/engine.rs"]
mod engine;
#[path = "model/eval_env.rs"]
mod eval_env;
#[path = "model/expressions.rs"]
mod expressions;
#[path = "model/package.rs"]
mod package;
#[path = "model/persistence.rs"]
mod persistence;
#[path = "model/playground.rs"]
mod playground;
#[path = "model/runtime_support.rs"]
mod runtime_support;

fn source_root() -> std::path::PathBuf {
    std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package"))
}

fn authored_template_count() -> usize {
    desen_core::base::archive::archive_folder(&source_root())
        .unwrap()
        .into_entries()
        .into_iter()
        .filter(|entry| entry.path.starts_with("templates/") && entry.path.ends_with(".dsn"))
        .count()
}
