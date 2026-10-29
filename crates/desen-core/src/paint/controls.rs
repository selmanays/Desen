//! Native control paint values. Presence and geometry belong to the real
//! retained caret/scroll payload, never to a renderer-created control.
use desen_frame::Rgba8;
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollbarPaint {
    pub thickness: f64,
    pub color: Rgba8,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ControlPaint {
    pub caret_width: Option<f64>,
    pub caret_color: Option<Rgba8>,
    pub scrollbar: Option<ScrollbarPaint>,
}
