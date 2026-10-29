//! The resolved layout properties of one node (schema/01 GEOMETRY and
//! LAYOUT, schema/03 SCROLL). Values are the resolved (for the four frame
//! leaves) or animated values the runtime hands to layout (L11); symbol sets
//! mirror the spec's value sets.

use super::geom::{Matrix, Point};
use crate::base::memory::{Allocation, Memory};
use std::rc::Rc;

/// A `length`: a (px, %) pair (spec 05 §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Length {
    pub px: f64,
    pub percent: f64,
}

impl Length {
    pub const ZERO: Length = Length { px: 0.0, percent: 0.0 };

    pub const fn px(px: f64) -> Self {
        Length { px, percent: 0.0 }
    }

    pub const fn percent(percent: f64) -> Self {
        Length { px: 0.0, percent }
    }

    /// The value against `reference`; `None` when the length has a `%` part
    /// and the reference is not known (L15: it then behaves as `fit`).
    pub fn resolve(self, reference: Option<f64>) -> Option<f64> {
        let px = finite(self.px);
        let percent = finite(self.percent);
        if percent == 0.0 {
            return Some(px);
        }
        reference.map(|r| px + percent / 100.0 * r)
    }

    /// The value, with an unknown reference counting as 0 for the `%` part.
    pub(crate) fn resolve_or_px(self, reference: Option<f64>) -> f64 {
        self.resolve(reference).unwrap_or(finite(self.px))
    }
}

pub(crate) fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// `geometry.size.width` and `.height`: `length | fill | fit`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SizeValue {
    Length(Length),
    Fill,
    #[default]
    Fit,
}

impl SizeValue {
    pub const fn px(px: f64) -> Self {
        SizeValue::Length(Length::px(px))
    }

    pub const fn percent(percent: f64) -> Self {
        SizeValue::Length(Length::percent(percent))
    }
}

/// `geometry.position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PositionMode {
    #[default]
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

impl PositionMode {
    pub fn in_flow(self) -> bool {
        matches!(self, PositionMode::Relative | PositionMode::Sticky)
    }
}

/// `desen::Edge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Start,
    End,
    Left,
    Right,
}

/// A set of `Edge` values (`geometry.position.sticky.edges`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdgeSet(u8);

impl EdgeSet {
    pub const TOP: EdgeSet = EdgeSet(1);

    fn bit(edge: Edge) -> u8 {
        match edge {
            Edge::Top => 1,
            Edge::Bottom => 2,
            Edge::Start => 4,
            Edge::End => 8,
            Edge::Left => 16,
            Edge::Right => 32,
        }
    }

    pub fn of(edges: &[Edge]) -> Self {
        EdgeSet(edges.iter().fold(0, |bits, edge| bits | EdgeSet::bit(*edge)))
    }

    pub fn contains(self, edge: Edge) -> bool {
        self.0 & EdgeSet::bit(edge) != 0
    }
}

/// `desen::Align`, in options order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    TopStart,
    Top,
    TopEnd,
    TopLeft,
    TopRight,
    Start,
    Center,
    End,
    Left,
    Right,
    BottomStart,
    Bottom,
    BottomEnd,
    BottomLeft,
    BottomRight,
}

/// The vertical part of an `Align`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
    Bottom,
}

/// The horizontal part of an `Align`; `Start` and `End` mirror, `Left` and
/// `Right` never do (L2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Start,
    Center,
    End,
    Left,
    Right,
}

impl Align {
    /// The vertical part: `top` or `bottom` when the value names one,
    /// otherwise `center` (schema/01, Position types).
    pub fn vertical(self) -> VAlign {
        use Align::*;
        match self {
            TopStart | Top | TopEnd | TopLeft | TopRight => VAlign::Top,
            BottomStart | Bottom | BottomEnd | BottomLeft | BottomRight => VAlign::Bottom,
            Start | Center | End | Left | Right => VAlign::Center,
        }
    }

    /// The horizontal part: the other word, otherwise `center`.
    pub fn horizontal(self) -> HAlign {
        use Align::*;
        match self {
            TopStart | Start | BottomStart => HAlign::Start,
            TopEnd | End | BottomEnd => HAlign::End,
            TopLeft | Left | BottomLeft => HAlign::Left,
            TopRight | Right | BottomRight => HAlign::Right,
            Top | Center | Bottom => HAlign::Center,
        }
    }
}

/// `layout.direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

/// `layout.flow.wrap.line-alignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineAlignment {
    #[default]
    Start,
    Center,
    End,
}

/// A `desen::Track` of a grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Track {
    Length(Length),
    Fit,
    /// A `desen::Flex` value such as `1fr`.
    Fr(f64),
}

/// `layout.flow` with the configuration of its alternative.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Flow {
    Horizontal,
    #[default]
    Vertical,
    Wrap {
        /// `layout.flow.wrap.line-gap`; `None` uses `layout.distribution.gap`.
        line_gap: Option<f64>,
        line_alignment: LineAlignment,
    },
    Grid {
        /// The declared columns; a number n is n tracks of `1fr`, so the
        /// default `1` is `[Fr(1)]`. An empty list counts as one `1fr` column.
        columns: Vec<Track>,
        /// The declared rows; more rows are added as `fit` tracks.
        rows: Vec<Track>,
        /// `layout.flow.grid.row-gap`; `None` uses `layout.distribution.gap`.
        row_gap: Option<f64>,
    },
    Overlay,
    Free,
}

/// `layout.distribution.padding`, by logical edge (schema/00 §7.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Padding {
    pub top: f64,
    pub end: f64,
    pub bottom: f64,
    pub start: f64,
}

impl Default for Padding {
    fn default() -> Self {
        Padding::all(0.0)
    }
}

impl Padding {
    pub const fn all(v: f64) -> Self {
        Padding { top: v, end: v, bottom: v, start: v }
    }

    pub const fn axes(vertical: f64, horizontal: f64) -> Self {
        Padding { top: vertical, end: horizontal, bottom: vertical, start: horizontal }
    }
}

/// `layout.distribution.alignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignment {
    Start,
    Center,
    End,
    #[default]
    Stretch,
    Baseline,
}

/// `layout.distribution.justification`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justification {
    #[default]
    Start,
    Center,
    End,
}

/// `layout.distribution.distribution`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Distribution {
    #[default]
    Packed,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// `scroll.axis`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxis {
    Horizontal,
    #[default]
    Vertical,
    Both,
}

impl ScrollAxis {
    pub fn scrolls(self, axis: super::geom::Axis) -> bool {
        use super::geom::Axis;
        matches!(
            (self, axis),
            (ScrollAxis::Both, _) | (ScrollAxis::Horizontal, Axis::X) | (ScrollAxis::Vertical, Axis::Y)
        )
    }
}

/// `scroll.pan.bounds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanBounds {
    #[default]
    Content,
    Unbounded,
}

/// The scroller configuration of a thing whose `scroll.scrollable` is true
/// (S1). `offset` and `zoom` are the values the engine should apply before
/// layout's clamps: the lvalue or one-way value, or the engine's own state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    pub axis: ScrollAxis,
    /// `None` is an uncontrolled scroller that has not scrolled yet: it
    /// starts at the logical start (S4), which is `extent.x` on the x axis
    /// of an `rtl` scroller.
    pub offset: Option<Point>,
    pub zoom: f64,
    pub zoom_min: f64,
    pub zoom_max: f64,
    pub pan_bounds: PanBounds,
    pub virtualization: bool,
}

impl Default for Scroll {
    fn default() -> Self {
        Scroll {
            axis: ScrollAxis::Vertical,
            offset: None,
            zoom: 1.0,
            zoom_min: 1.0,
            zoom_max: 1.0,
            pan_bounds: PanBounds::Content,
            virtualization: false,
        }
    }
}

/// `geometry.transform`, split so layout needs no trigonometry: `matrix` is
/// the size-independent part (perspective, rotations, skew and scale, in
/// G12 order) that the runtime computes with the deterministic math module;
/// layout resolves `translate` and `origin` against the laid-out size and
/// composes `T(origin + translate) · matrix · T(−origin)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub translate: [Length; 2],
    pub origin: [Length; 2],
    pub matrix: Matrix,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            translate: [Length::ZERO; 2],
            origin: [Length::percent(50.0), Length::percent(50.0)],
            matrix: Matrix::IDENTITY,
        }
    }
}

/// What the thing itself shows, for its content fit size (L4) and its
/// automatic minimum (L6).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Content {
    #[default]
    None,
    /// Text: measured through [`super::Measure`]. A text input is `Text` too.
    Text,
    /// Image and video: the natural size, scaled down proportionally to the
    /// available width.
    Natural { width: f64, height: f64 },
    /// Vector (viewBox or path bounds) and canvas (the union of its shapes'
    /// bounds from (0, 0)): an extent that never scales.
    Fixed { width: f64, height: f64 },
    /// Independent intrinsic contributions, each fitted at the same width.
    Combined(Rc<ContentGroup>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Intrinsic {
    Text,
    Natural { width: f64, height: f64 },
    Fixed { width: f64, height: f64 },
}
/// A shared immutable composition; clones of layout styles keep its actual
/// allocation alive once. It does not merge aspect ratios before fitting.
#[derive(Debug)]
pub struct ContentGroup {
    pub(super) items: Box<[Intrinsic]>,
    _allocation: Allocation,
}
impl PartialEq for ContentGroup {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}
impl Content {
    pub(super) fn items(&self) -> impl Iterator<Item = Intrinsic> + '_ {
        let single = match self {
            Self::Text => Some(Intrinsic::Text),
            Self::Natural { width, height } => Some(Intrinsic::Natural { width: *width, height: *height }),
            Self::Fixed { width, height } => Some(Intrinsic::Fixed { width: *width, height: *height }),
            _ => None,
        };
        let many = match self {
            Self::Combined(group) => group.items.as_ref(),
            _ => &[],
        };
        single.into_iter().chain(many.iter().copied())
    }
    pub(super) fn has_text(&self) -> bool {
        self.items().any(|item| matches!(item, Intrinsic::Text))
    }
    pub(super) fn reads_available_width(&self) -> bool {
        self.items().any(|item| matches!(item, Intrinsic::Text | Intrinsic::Natural { .. }))
    }
    pub(crate) fn combine(self, other: Self, previous: Option<&Self>, memory: &Memory) -> Self {
        if self == Self::None {
            return other;
        }
        if other == Self::None {
            return self;
        }
        if let Some(previous) = previous
            && previous.items().eq(self.items().chain(other.items()))
        {
            return previous.clone();
        }
        let items: Box<[_]> = self.items().chain(other.items()).collect();
        let lower = items.len() * std::mem::size_of::<Intrinsic>() + std::mem::size_of::<ContentGroup>();
        let upper =
            lower.saturating_add(2 * std::mem::size_of::<usize>() + std::mem::align_of::<ContentGroup>() - 1);
        let allocation = memory.own_bounds(lower, upper);
        Self::Combined(Rc::new(ContentGroup { items, _allocation: allocation }))
    }
}

/// Every layout input of one node. `Default` is the spec's defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// The thing's own resolved `existence.visible`; layout derives the
    /// effective value (E1).
    pub visible: bool,
    /// True while the thing plays an exit motion (a ghost, or a thing that
    /// became invisible): it keeps its layout place (E1, L1).
    pub exiting: bool,

    pub position: PositionMode,
    pub x: Length,
    pub y: Length,
    /// `geometry.position.alignment` (G5).
    pub alignment: Option<Align>,
    pub sticky_edges: EdgeSet,
    pub sticky_offset: f64,

    pub width: SizeValue,
    pub height: SizeValue,
    pub min_width: Option<Length>,
    pub min_height: Option<Length>,
    pub max_width: Option<Length>,
    pub max_height: Option<Length>,
    pub aspect_ratio: Option<f64>,
    pub transform: Option<Transform>,

    pub flow: Flow,
    /// `layout.direction` as written; `None` inherits (L2).
    pub direction: Option<Direction>,
    pub padding: Padding,
    pub gap: f64,
    pub align_children: Alignment,
    pub justification: Justification,
    pub distribution: Distribution,

    pub grow: f64,
    pub shrink: f64,
    pub basis: Option<Length>,
    pub span_columns: u32,
    pub span_rows: u32,
    pub order: f64,

    /// The resolved `appearance.clipping` (for the automatic minimum, L6).
    pub clipping: bool,
    pub scroll: Option<Scroll>,
    /// A text input: it scrolls its own text and ends a virtualization path
    /// (S7).
    pub text_input: bool,
    pub content: Content,
    /// Set on a copy made by a `structure.each`: an id of that `each`,
    /// shared by its copies. Copies under a virtualizing scroller are its
    /// virtual items (S7).
    pub each_group: Option<u32>,
}

impl Default for Style {
    fn default() -> Self {
        Style::DEFAULT
    }
}

impl Style {
    /// Heap buffers held by this style; its inline fields belong to its owner.
    #[cfg(test)]
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        let Style {
            visible: _,
            exiting: _,
            position: _,
            x: _,
            y: _,
            alignment: _,
            sticky_edges: _,
            sticky_offset: _,
            width: _,
            height: _,
            min_width: _,
            min_height: _,
            max_width: _,
            max_height: _,
            aspect_ratio: _,
            transform: _,
            flow,
            direction: _,
            padding: _,
            gap: _,
            align_children: _,
            justification: _,
            distribution: _,
            grow: _,
            shrink: _,
            basis: _,
            span_columns: _,
            span_rows: _,
            order: _,
            clipping: _,
            scroll: _,
            text_input: _,
            content: _,
            each_group: _,
        } = self;
        match flow {
            Flow::Grid { columns, rows, row_gap: _ } => {
                (columns.capacity() + rows.capacity()) * std::mem::size_of::<Track>()
            }
            Flow::Horizontal
            | Flow::Vertical
            | Flow::Wrap { line_gap: _, line_alignment: _ }
            | Flow::Overlay
            | Flow::Free => 0,
        }
    }

    /// The spec's defaults for every layout row.
    pub const DEFAULT: Style = Style {
        visible: true,
        exiting: false,
        position: PositionMode::Relative,
        x: Length::ZERO,
        y: Length::ZERO,
        alignment: None,
        sticky_edges: EdgeSet::TOP,
        sticky_offset: 0.0,
        width: SizeValue::Fit,
        height: SizeValue::Fit,
        min_width: None,
        min_height: None,
        max_width: None,
        max_height: None,
        aspect_ratio: None,
        transform: None,
        flow: Flow::Vertical,
        direction: None,
        padding: Padding::all(0.0),
        gap: 0.0,
        align_children: Alignment::Stretch,
        justification: Justification::Start,
        distribution: Distribution::Packed,
        grow: 0.0,
        shrink: 1.0,
        basis: None,
        span_columns: 1,
        span_rows: 1,
        order: 0.0,
        clipping: false,
        scroll: None,
        text_input: false,
        content: Content::None,
        each_group: None,
    };
}

impl Style {
    pub(crate) fn size(&self, axis: super::geom::Axis) -> SizeValue {
        match axis {
            super::geom::Axis::X => self.width,
            super::geom::Axis::Y => self.height,
        }
    }

    pub(crate) fn min(&self, axis: super::geom::Axis) -> Option<Length> {
        match axis {
            super::geom::Axis::X => self.min_width,
            super::geom::Axis::Y => self.min_height,
        }
    }

    pub(crate) fn max(&self, axis: super::geom::Axis) -> Option<Length> {
        match axis {
            super::geom::Axis::X => self.max_width,
            super::geom::Axis::Y => self.max_height,
        }
    }

    pub(crate) fn offset(&self, axis: super::geom::Axis) -> Length {
        match axis {
            super::geom::Axis::X => self.x,
            super::geom::Axis::Y => self.y,
        }
    }

    /// Whether this thing scrolls along `axis`.
    pub(crate) fn scrolls(&self, axis: super::geom::Axis) -> bool {
        self.scroll.is_some_and(|s| s.axis.scrolls(axis))
    }
}
