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
