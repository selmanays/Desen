//! Everything that touches the Objective-C runtime and the frameworks
//! every Apple platform has. `unsafe` lives only here; every block states
//! why it is sound.
//!
//! - [`ffi`]: the raw foreign declarations.
//! - [`objc`]: typed message sends, owned references, run-time classes.
//! - [`block`]: completion blocks the frameworks call back.
//! - [`foundation`]: strings, arrays, bundles, run loops and timers.
//! - [`quartz`]: the layer's orientation, images, read-backs.
//! - [`surface`]: frames on screen through reused IOSurfaces.
//! - [`frames`]: a view's display link, timer and shown frames.
//! - [`http`]: unary requests and downloads through `NSURLSession`.
//! - [`system`]: the kernel's random source.
//! - [`release`]: the release check's build and requests (09 §7.4).
//! - [`url`]: which external URLs a shell may open.

pub mod block;
pub mod credentials;
pub mod ffi;
pub mod foundation;
pub mod frames;
pub mod http;
pub mod multipart;
pub mod objc;
pub mod quartz;
pub mod release;
pub mod surface;
pub mod system;
pub mod url;

pub mod metal;

pub mod media;

pub mod semantics;
