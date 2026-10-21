//! The iOS shell (spec 09): a UIKit window whose view shows the frames of
//! one engine instance and turns UIKit's touches, keys and text into the
//! message stream. Everything that needs no UIKit is shared: the native
//! runtime (`desen-shell-native`) and, below UIKit, the Objective-C
//! runtime, Foundation, Quartz and HTTP (`desen-shell-apple`).
//!
//! - [`runtime`]: the shell's name on the shared runtime's reports.
//! - [`touches`]: UIKit's touches as pointer inputs.
//! - [`readings`]: UIKit's readings as environment values.
//! - [`keyboard`]: the on-screen keyboard a text-input session asks for.
//! - [`edit_menu`]: the core's edit menu: what to present, which actions act.
//! - `platform` (iOS only): the UIKit bridge, the scene and the app.
//!
//! `unsafe` is denied here and forbidden in every module outside the
//! platform bridge; every block there carries a `// SAFETY:` comment.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod edit_menu;
pub mod keyboard;
pub mod readings;
pub mod runtime;
pub mod touches;

#[cfg(target_os = "ios")]
#[allow(unsafe_code)]
pub mod platform;
