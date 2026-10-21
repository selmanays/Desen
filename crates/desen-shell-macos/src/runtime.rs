//! The shell's platform-free half is the shared native runtime
//! (`desen-shell-native`): the tick planner, the environment and its
//! changes, the data folder, the load policy and the
//! [`session::Session`] that ties them to the shared host. This module
//! names it as the macOS shell uses it, with what only a Mac reads the
//! same way every time.

#![forbid(unsafe_code)]

use desen_frame::{Modality, Os, PointerKind, RuntimeDiagnostic};

pub use desen_shell_native::{
    Problem, clock, driver, environment, file_save, file_store, load, session, storage, ticks,
};

use environment::Device;

/// The name on this shell's reports.
pub const SHELL: &str = "desen-shell-macos";

/// A Mac (09 §4.5 item 2): a fine pointer that hovers and a keyboard, no
/// touch. AppKit delivers no touches to a view, so this never changes.
pub const DEVICE: Device = Device {
    os: Os::Macos,
    pointer: PointerKind::Fine,
    touch: false,
    hover: true,
    keyboard: true,
    modality: Modality::Pointer,
};

/// macOS has no system-wide text size.
pub const TEXT_SCALE: f64 = 1.0;

/// Tells the developer on stderr ([`desen_shell_native::report`]).
pub fn report(line: &str) {
    desen_shell_native::report(SHELL, line);
}

/// Reports a tick's runtime diagnostics (10 §5).
pub fn report_diagnostics(diagnostics: &[RuntimeDiagnostic]) {
    desen_shell_native::report_diagnostics(SHELL, diagnostics);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_is_a_fine_pointer_that_hovers_with_a_keyboard() {
        assert_eq!(
            (DEVICE.os, DEVICE.pointer, DEVICE.touch, DEVICE.hover, DEVICE.keyboard),
            (Os::Macos, PointerKind::Fine, false, true, true)
        );
        assert_eq!(DEVICE.modality, Modality::Pointer);
        assert_eq!(TEXT_SCALE, 1.0);
    }
}
