//! Pixel buffers: damage rectangles in whole pixels and the conversion from
//! the renderer's premultiplied RGBA8 to the straight alpha a canvas
//! `ImageData` expects. Shared with every shell (`desen_shell::pixels`).

#![forbid(unsafe_code)]

pub use desen_shell::pixels::{
    MAX_BUFFER_BYTES, PixelRect, buffer_len, pixel_rect, present_rect, unpremultiply, unpremultiply_rect,
};
