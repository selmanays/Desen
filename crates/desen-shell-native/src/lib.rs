//! What every native shell decides without calling its platform: the
//! macOS and iOS shells run one engine instance through this crate and
//! keep only their framework bridge.
//!
//! - [`clock`]: message times that never go back.
//! - [`ticks`]: when the next tick is owed (07 §2.3, 09 §4.8).
//! - [`environment`]: the platform's readings as the core's environment,
//!   and the changes between two of them (09 §4.5).
//! - [`storage`]: the data folder, stored values on disk (09 §5.5).
//! - [`load`]: which archive to load (09 §7.3, §7.4).
//! - [`update`]: the open-time release check (09 §7.4).
//! - [`session`]: one engine instance with all of the above.
//! - [`driver`]: a window's session as its view drives it from callbacks.
//! - [`files`], [`file_store`], [`file_save`]: files given to the app,
//!   the versioned file store and saved files (09 §5.3, §5.6).
//! - `platform` (Apple targets): the C library calls, the directory reader.
//!
//! `unsafe` is denied here and forbidden in every module outside
//! `platform`; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod app_package;
pub mod clock;
pub mod driver;
pub mod environment;
pub mod file_save;
pub mod file_store;
pub mod files;
pub mod load;
#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
mod platform;
pub mod session;
pub mod storage;
pub mod ticks;
pub mod update;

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

/// The shell's one way to tell the developer: a line on stderr, after the
/// name of the `shell` that tells it. Load failures, shell problems and
/// the core's runtime diagnostics all come through here. It never panics:
/// it runs inside the framework's callbacks, where a panic aborts, and
/// stderr may be a closed pipe.
pub fn report(shell: &str, line: &str) {
    report_to(&mut std::io::stderr().lock(), shell, line);
}

/// Writes the report's line to `out`; a failed write is dropped, as there
/// is nowhere left to tell of it.
fn report_to(out: &mut impl Write, shell: &str, line: &str) {
    let _ = writeln!(out, "{shell}: {line}");
}

/// Reports a tick's runtime diagnostics (10 §5).
pub fn report_diagnostics(shell: &str, diagnostics: &[RuntimeDiagnostic]) {
    for d in diagnostics {
        match &d.subject {
            Some(subject) => {
                report(shell, &format!("{} {:?}: {} [{subject}]", d.code, d.severity, d.message))
            }
            None => report(shell, &format!("{} {:?}: {}", d.code, d.severity, d.message)),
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
        report_to(&mut out, "desen-shell-macos", "the given archive did not load");
        assert_eq!(out, b"desen-shell-macos: the given archive did not load\n");
    }

    #[test]
    fn a_failed_write_is_not_a_panic() {
        report_to(&mut ClosedPipe, "desen-shell-ios", "nobody reads this");
    }
}
