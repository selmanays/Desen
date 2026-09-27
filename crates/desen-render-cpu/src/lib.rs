//! The CPU renderer: turns a `desen_frame::Frame` into pixels (spec 09 §3).
//!
//! It depends only on `desen-frame`, so it can never see the language.
//!
//! A [`Renderer`] keeps glyph resources and cached glyph coverage across
//! frames and paints each frame into a caller-owned premultiplied RGBA8
//! buffer that holds the previous frame, repainting only the damage.
//! Output is a pure function of the frame sequence: the same frames give the
//! same bytes on every platform.

#![forbid(unsafe_code)]

mod blend;
mod blur;
mod composite;
mod geom;
mod glyph;
mod paint;
mod path;
mod raster;
mod region;
mod render;

pub use geom::PixelRect;
pub use render::Renderer;

/// Frame content this renderer leaves out. Everything else in the frame is
/// still painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Skipped(u32);

impl Skipped {
    pub const NONE: Skipped = Skipped(0);
    /// Image parts (image and media resources are not kept).
    pub const IMAGE: Skipped = Skipped(1 << 0);
    /// Blurred shadows under a projective transform or with a device σ
    /// above 64 px.
    pub const SHADOW: Skipped = Skipped(1 << 1);
    /// Dashed and dotted border sides.
    pub const BORDER_STYLE: Skipped = Skipped(1 << 2);
    /// Path and text strokes.
    pub const STROKE: Skipped = Skipped(1 << 3);
    /// Angular gradients.
    pub const ANGULAR_GRADIENT: Skipped = Skipped(1 << 4);
    /// Layer blur.
    pub const LAYER_BLUR: Skipped = Skipped(1 << 5);
    /// Layer filters.
    pub const FILTER: Skipped = Skipped(1 << 6);
    /// Layer backdrops.
    pub const BACKDROP: Skipped = Skipped(1 << 7);
    /// Glyphs whose resource was never added.
    pub const MISSING_GLYPH: Skipped = Skipped(1 << 8);
    /// Layers nested deeper than the renderer's limit.
    pub const TOO_DEEP: Skipped = Skipped(1 << 9);
    /// Geometry or transforms with non-finite numbers.
    pub const NON_FINITE: Skipped = Skipped(1 << 10);

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Skipped) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Skipped) {
        self.0 |= other.0;
    }
}

/// What one call to [`Renderer::render`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderReport {
    /// The bounding box of the repainted pixels; empty when nothing changed.
    pub painted: PixelRect,
    pub skipped: Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    /// The pixel buffer is not `width × height × 4` bytes.
    BufferSize { expected: usize, actual: usize },
    /// A frame side is larger than [`MAX_SIDE`], or the buffer size does not
    /// fit in `usize`.
    TooLarge,
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::BufferSize { expected, actual } => {
                write!(f, "pixel buffer has {actual} bytes, the frame needs {expected}")
            }
            RenderError::TooLarge => write!(f, "frame side exceeds {MAX_SIDE} pixels"),
        }
    }
}

impl std::error::Error for RenderError {}

/// The largest frame width or height, in device pixels.
pub const MAX_SIDE: u32 = 1 << 15;
