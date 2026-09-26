//! The CPU renderer: turns a `desen_frame::Frame` into pixels (spec 09 §3).
//!
//! It depends only on `desen-frame`, so it can never see the language.

#![forbid(unsafe_code)]
