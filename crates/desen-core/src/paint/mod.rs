//! Paint: laid-out things with resolved visuals → `desen_frame::Frame`
//! (spec 09 §3, schema/02 APPEARANCE and CONTENT).
//!
//! Each frame the runtime fills a [`PaintTree`] from property values and
//! layout results: the painted things in paint order, each with its border
//! box, visuals, shaped text and editing marks. A [`FrameBuilder`], one per
//! engine instance, turns it into a Frame:
//!
//! - which things get layers, and the part order inside a thing (PA9, PA10);
//! - layer and part ids, never reused and stable per thing key (09 §3.2 item 5);
//! - glyph resources sent on first use and released when unused (items 7–8);
//! - pixel snapping (09 §3.4) and the f64 → f32 conversion (item 1);
//! - damage, and `None` when nothing changed (items 6 and 14).
//!
//! Every length here is a logical px in the node's own space until the root
//! layer's density scale takes it to device px.

mod builder;
pub mod canvas;
pub(crate) use builder::DragPreview;
mod damage;
mod effects;
mod frames;
mod geom;
mod glyphs;
mod ids;
pub mod images;
pub use frames::{CaptureError, FrameContent, FrameContext, FrameSnapshot};
pub use ids::FrameIds;
pub(crate) mod booleans;
mod scrollbar;
pub mod svg;
mod tree;
pub(crate) mod vectors;
mod visual;
pub use vectors::Vector;
mod controls;
pub(crate) use controls::{ControlPaint, ScrollbarPaint};
pub(crate) use tree::{FrozenText, NodeData};
pub use visual::VisualStyle;

pub use builder::{FrameBuilder, Window};
pub use effects::{resolve_blend, resolve_filters, resolve_paint, resolve_shadows};
pub use geom::{IDENTITY, Matrix, Point64, Rect64};
pub use glyphs::{GlyphOutline, GlyphSource};
pub use scrollbar::{
    SCROLLBAR_HIT_EXTRA, SCROLLBAR_INSET, SCROLLBAR_MIN_THUMB, ScrollbarAxis, ScrollbarGeometry, Scrollbars,
    scrollbar_geometry,
};
pub use tree::{
    Backdrop, Border, BorderPlacement, Decoration, Filter, Glyph, Gradient, GradientKind, GradientStop,
    Highlight, Node, NodeId, Paint, PaintTree, Scroll, Shadow, Sides, Text, TextRun, TextStroke, TreeError,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod jpeg_ingress_tests;

#[cfg(test)]
mod image_ownership_tests;
#[cfg(test)]
mod image_validation_tests;

#[cfg(test)]
mod jpeg_deferred_tests;

#[cfg(test)]
mod image_task_tests;

#[cfg(test)]
mod png_reserved_tests;

#[cfg(test)]
mod image_url_tests;

#[cfg(test)]
mod image_content_fit_tests;

#[cfg(test)]
mod image_source_use_tests;

#[cfg(test)]
mod image_fill_tests;

#[cfg(test)]
mod file_image_tests;

#[cfg(test)]
mod png_ingress_tests;

#[cfg(test)]
pub(crate) use builder::bytes::check_native_builder_capture_allocations;
#[cfg(test)]
pub(crate) use frames::bytes::tests::{
    check_native_resource_last_alias, check_shared_native_snapshot_allocations,
};
