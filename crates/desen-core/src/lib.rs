//! The Desen core: the whole language and its runtime (spec 09 §1).
//!
//! Pipeline: package archive → parse → `desen::Package` document → check →
//! compile → thing tree and reactive graph → layout (text shaped here) →
//! paint → `desen_frame::Frame`, semantics and requests.
//!
//! Module map (each module owns one stage; lower modules never import
//! higher ones):
//!
//! - `base`: self-written foundations with no Desen semantics: number text,
//!   deterministic math, SHA-256, JSON, SplitMix64, the package archive.
//! - `unicode`: Unicode 16.0.0 data and algorithms (NFC, UAX #29, UAX #14).
//! - `diag`: diagnostics and the code registry (spec 10).
//! - `syntax`: lexer, parser, the document model, note attachment, the
//!   canonical printer, package folders and the line map (spec 01, 02 §1–§2,
//!   08 §1–§6).
//! - `value`: runtime values (spec 05 §2).
//! - `schema`: `data.schema` (spec schema/00–05).
//! - `types`, `check`: the type model and the checker.
//! - `binding`: the binding adapter: `bindings.json`, the deploy check,
//!   HTTP requests and typed JSON (spec 04 §10–§13).
//! - `compile`, `runtime`: the program and the engine instance (spec 06, 07).
//! - `text`, `layout`, `paint`: fonts and shaping, layout, and the Frame.
//! - `engine`: the message-stream API a shell drives (spec 09 §4–§6).

// Only the test build counts allocations, through one allocator that
// needs `unsafe`.
#![cfg_attr(not(test), forbid(unsafe_code))]
#![cfg_attr(test, deny(unsafe_code))]

pub mod base;
pub mod binding;
pub mod check;
pub mod compile;
pub mod diag;
pub mod editor;
pub mod engine;
pub mod eval;
pub mod interaction;
pub mod layout;
pub mod paint;
pub mod reactive;
pub mod runtime;
pub mod schema;
pub mod syntax;
pub mod text;
pub mod types;
pub mod unicode;
pub mod value;
