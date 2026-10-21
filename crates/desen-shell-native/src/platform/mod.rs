//! Everything that calls the operating system's C library directly.
//! `unsafe` lives only here; every block states why it is sound.
//!
//! - [`directory`]: files below a picked directory, anchored to its open
//!   descriptor (Darwin's libSystem, the same on every Apple platform).

pub mod directory;
