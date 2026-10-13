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
pub mod file_save;
pub mod file_store;
pub mod load;
pub mod session;
pub mod storage;
pub mod ticks;

use std::fmt;
use std::io::Write;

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
/// through here. It never panics: it runs inside AppKit's callbacks,
/// where a panic aborts, and stderr may be a closed pipe.
pub fn report(line: &str) {
    report_to(&mut std::io::stderr().lock(), line);
}

/// Writes the report's line to `out`; a failed write is dropped, as there
/// is nowhere left to tell of it.
fn report_to(out: &mut impl Write, line: &str) {
    let _ = writeln!(out, "desen-shell-macos: {line}");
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

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    /// A stderr whose reader has gone: every write fails.
    struct ClosedPipe;

    impl Write for ClosedPipe {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn a_report_is_one_line() {
        let mut out = Vec::new();
        report_to(&mut out, "the given archive did not load");
        assert_eq!(out, b"desen-shell-macos: the given archive did not load\n");
    }

    #[test]
    fn a_failed_write_is_not_a_panic() {
        report_to(&mut ClosedPipe, "nobody reads this");
    }
}
