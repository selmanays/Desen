//! The binary wire format between the page's JavaScript and the WebAssembly
//! module. `web/wire.js` mirrors it byte for byte; `web/tests/fixtures.json`
//! pins the shared layout.
//!
//! Every buffer starts with [`WIRE_VERSION`]. The JavaScript side sends
//! `desen_frame::Message`s ([`encode_message`], [`decode_message`]); the
//! module answers with an [`Output`] ([`encode_output`], [`decode_output`]).

#![forbid(unsafe_code)]

mod codec;
mod message;
mod output;

pub use codec::{MAX_NESTING, WIRE_VERSION, WireError, WireResult};
pub use message::{decode_message, encode_message};
pub use output::{
    Bitmap, CursorBitmap, FrameReport, Output, PixelRect, ShellRequest, TickReport, decode_output,
    encode_output, encode_output_into,
};

#[cfg(test)]
pub(crate) mod samples;

#[cfg(test)]
mod tests;
