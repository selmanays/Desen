//! `desen-shell-macos`: runs a Desen package in a macOS window.
//!
//! ```text
//! cargo run -p desen-shell-macos -- --package path/to/desen.package
//! ```

#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(target_os = "macos")]
fn main() -> ExitCode {
    desen_shell_macos::platform::app::main()
}

#[cfg(not(target_os = "macos"))]
fn main() -> ExitCode {
    desen_shell_macos::runtime::report("this shell runs on macOS only; the web shell runs everywhere else");
    ExitCode::FAILURE
}
