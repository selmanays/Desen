//! Everything that touches UIKit. `unsafe` lives only here; every block
//! states why it is sound. The runtime, Foundation, Quartz, IOSurface and
//! `NSURLSession` halves are the shared Apple layer's
//! (`desen_shell_apple::platform`), named here as the shell uses them.
//!
//! - [`ffi`]: UIKit's raw declarations, and the shared ones.
//! - [`view`]: `DesenView`, which owns the session and shows its frames.
//! - [`text`]: the view as UIKit's text input client.
//! - [`menu`]: the core's edit menu as a `UIEditMenuInteraction`.
//! - [`app`]: the application's and the scene's delegates and the run.
//! - `smoke` (`native-tests` feature): the development checks.
//! - `observation` (`native-tests` feature): counts of what UIKit delivered.

pub mod app;
pub mod drop;
pub mod ffi;
pub mod menu;
#[cfg(feature = "native-tests")]
pub mod observation;
#[cfg(feature = "native-tests")]
pub mod smoke;
pub mod text;
pub mod view;

pub use desen_shell_apple::platform::{foundation, frames, http, objc, quartz};
