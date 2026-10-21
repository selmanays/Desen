//! Everything that touches the Objective-C runtime and the frameworks.
//! `unsafe` lives only here; every block states why it is sound. The
//! runtime, Foundation, Quartz, IOSurface and `NSURLSession` halves are the
//! shared Apple layer's (`desen_shell_apple::platform`), named here as the
//! shell uses them.
//!
//! - [`ffi`]: AppKit's raw declarations, and the shared ones.
//! - [`objc`]: typed message sends, owned references, run-time classes.
//! - [`foundation`]: strings, arrays, bundles, run loops and timers.
//! - [`appkit`]: the application, menus, the window, events, settings.
//! - [`quartz`]: the hosted layer, images, read-backs.
//! - [`surface`]: frames on screen through reused IOSurfaces.
//! - [`http`]: binding requests and downloads through `NSURLSession`.
//! - [`view`]: `DesenView`, which owns the session and shows its frames.
//! - [`keyboard`]: the view's key presses, releases and modifier keys.
//! - [`text`]: the view as a text input client of the input methods.
//! - [`pasteboard`]: the clipboard.
//! - [`edit`]: the Edit menu's commands.
//! - [`cursor`]: `cursor` requests as `NSCursor`s.
//! - [`menu`]: the menu bar and the text's edit menu.
//! - [`settings`]: the user's settings and the environment's changes.
//! - [`app`]: the application delegate, the window and the run.
//! - `smoke` (`app-tests` feature): the development window checks.

pub mod app;
pub mod appkit;
pub mod cursor;
pub mod edit;
pub mod ffi;
pub mod foundation;
pub mod http;
pub mod keyboard;
pub mod menu;
pub mod objc;
pub mod pasteboard;
pub mod picker;
pub mod quartz;
pub mod settings;
#[cfg(feature = "app-tests")]
#[path = "../../../../app/tests/native/smoke.rs"]
pub mod smoke;
pub mod surface;
pub mod text;
pub mod url;
pub mod view;

#[cfg(test)]
mod tests;
