//! The web shell: WebAssembly plus a small JavaScript glue (spec 09).
//!
//! `unsafe` is allowed only in the `platform` module, each block with a
//! `// SAFETY:` comment.
