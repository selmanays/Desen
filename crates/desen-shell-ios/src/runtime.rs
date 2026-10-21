//! The shell's platform-free half is the shared native runtime
//! (`desen-shell-native`); this module puts the shell's name on its
//! reports.

#![forbid(unsafe_code)]

use desen_frame::RuntimeDiagnostic;

/// The name on this shell's reports.
pub const SHELL: &str = "desen-shell-ios";

/// Tells the developer on stderr ([`desen_shell_native::report`]).
pub fn report(line: &str) {
    desen_shell_native::report(SHELL, line);
}

/// Reports a tick's runtime diagnostics (10 §5).
pub fn report_diagnostics(diagnostics: &[RuntimeDiagnostic]) {
    desen_shell_native::report_diagnostics(SHELL, diagnostics);
}
