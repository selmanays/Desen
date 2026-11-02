//! Layout (schema/01 GEOMETRY and LAYOUT, schema/03 SCROLL, spec 07 §7).
//!
//! The runtime builds a [`LayoutTree`] whose nodes carry resolved layout
//! properties ([`Style`]), then calls [`Layout::compute`] with the
//! environment and a [`Measure`] for text. Results persist in [`Layout`]:
//! per-node frames, content boxes, scroll state and virtualization data
//! ([`NodeLayout`]), and the space readouts [`Layout::bounds`] and
//! [`Layout::convert_point`]. Numbers are f64 logical px and never rounded
//! (L14).

mod engine;
mod flow;
mod geom;
mod grid;
mod index;
mod measure;
mod memo;
mod space;
mod style;
mod tree;
mod window;

pub use engine::{Environment, Layout, LayoutReport, NodeLayout, ScrollState, clamp_zoom, zoom_about};
pub use geom::{Axis, Matrix, Point, Rect, Size};
pub use grid::{GRID_CELL_LIMIT, GRID_TRACK_LIMIT};
pub use measure::{Measure, NoText};
pub use space::{Space, SpaceError, SpaceRef};
pub use style::{
    Align, Alignment, Content, Direction, Distribution, Edge, EdgeSet, Flow, HAlign, Justification, Length,
    LineAlignment, Padding, PanBounds, PositionMode, Scroll, ScrollAxis, SizeValue, Style, Track, Transform,
    VAlign,
};
pub use tree::{LayoutTree, MAX_DEPTH, MAX_NODE_ID, NodeId, TreeError};

#[cfg(test)]
mod tests;

pub(crate) use engine::resolve_transform;

pub(crate) use engine::{Pads, physical_pads};
