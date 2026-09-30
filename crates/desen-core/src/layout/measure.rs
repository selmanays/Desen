//! The hook layout uses to size text content (L4, L6, L12; schema/02 TX9,
//! TX10). The text module implements it with shaping and line breaking;
//! layout never shapes text itself.

use super::geom::Rect;
use super::tree::NodeId;

/// Measures the text content of nodes whose style has `Content::Text`.
/// Every width is a content-box width in logical px. Implementations must
/// return finite, non-negative values; layout sanitizes anything else to 0.
pub trait Measure {
    /// The max-content width: the widest line when lines break only at
    /// forced breaks (`\n`).
    fn max_content_width(&mut self, node: NodeId) -> f64;

    /// The height of the text broken at `width` (TX9), counting the lines a
    /// `fit` height shows (TX10: every line, or at most `max-lines`).
    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64;

    /// The L6 content minimum on the inline axis: the widest unbreakable
    /// piece for `wrapping: words`, the widest grapheme for `characters`,
    /// the full line width for `off`, and 0 when `overflow` is not `visible`.
    fn min_content_width(&mut self, node: NodeId) -> f64;

    /// The L6 content minimum on the block axis at `width`: the height of
    /// the text broken there, or 0 when `overflow` is not `visible`.
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64;

    /// The first baseline, from the top of the content box, of the text laid
    /// out at `width`; `None` when the text has no line (L12).
    fn first_baseline(&mut self, node: NodeId, width: f64) -> Option<f64>;

    /// A conservative bound of the glyphs actually painted in `content`,
    /// in node-local px, including Frame conversion and a baseline shift
    /// of at most `baseline_margin`. `None` means unknown; an empty
    /// rectangle means the producer paints no ink.
    fn ink_bounds(&mut self, _node: NodeId, _content: Rect, _baseline_margin: f64) -> Option<Rect> {
        None
    }
}

/// A measurer for trees without text: every text measures as empty.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoText;

impl Measure for NoText {
    fn max_content_width(&mut self, _node: NodeId) -> f64 {
        0.0
    }

    fn height_for_width(&mut self, _node: NodeId, _width: f64) -> f64 {
        0.0
    }

    fn min_content_width(&mut self, _node: NodeId) -> f64 {
        0.0
    }

    fn min_content_height(&mut self, _node: NodeId, _width: f64) -> f64 {
        0.0
    }

    fn first_baseline(&mut self, _node: NodeId, _width: f64) -> Option<f64> {
        None
    }
}
