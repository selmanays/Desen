//! The shell's platform-free half: what it decides without calling AppKit.
//!
//! - [`clock`]: message times that never go back.
//! - [`ticks`]: when the next tick is owed (07 §2.3, 09 §4.8).
//! - [`environment`]: the platform's readings as the core's environment,
//!   and the changes between two of them (09 §4.5).
//! - [`storage`]: the data folder, stored values on disk (09 §5.5).
//! - [`load`]: which archive to load (09 §7.3, §7.4).
//! - [`session`]: one engine instance with all of the above.

#![forbid(unsafe_code)]

pub mod clock;
pub mod environment;
pub mod load;
pub mod session;
pub mod storage;
pub mod ticks;

use std::fmt;

use desen_frame::RuntimeDiagnostic;

/// Something the shell could not do. The app carries on; [`report`] tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem(pub String);

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The shell's one way to tell the developer: a line on stderr. Load
/// failures, shell problems and the core's runtime diagnostics all come
/// through here.
#[allow(clippy::print_stderr)]
pub fn report(line: &str) {
    eprintln!("desen-shell-macos: {line}");
}

/// Reports a tick's runtime diagnostics (10 §5).
pub fn report_diagnostics(diagnostics: &[RuntimeDiagnostic]) {
    for d in diagnostics {
        match &d.subject {
            Some(subject) => report(&format!("{} {:?}: {} [{subject}]", d.code, d.severity, d.message)),
            None => report(&format!("{} {:?}: {}", d.code, d.severity, d.message)),
        }
    }
}
