//! `desen-shell-ios`: runs the Desen package bundled with the app
//! (`app.dsnpkg`) in a UIKit window.

#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(target_os = "ios")]
fn main() -> ExitCode {
    desen_shell_ios::platform::app::main()
}

#[cfg(not(target_os = "ios"))]
fn main() -> ExitCode {
    desen_shell_ios::runtime::report("this shell runs on iOS only; the web shell runs everywhere else");
    ExitCode::FAILURE
}
