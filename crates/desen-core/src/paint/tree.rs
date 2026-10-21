//! The paint stage's input: the painted things of a frame, in paint order,
//! with resolved visuals (spec schema/02 APPEARANCE and CONTENT).
//!
//! The tree is rebuilt every frame and keeps its buffers between frames.
//! Variable-length data (shadows, glyphs, …) lives in flat arrays; a node
//! refers to its share by index ranges.

use desen_frame::{Blend, BorderStyle, FilterKind, Rgba8};

use super::geom::{Matrix, Point64, Rect64};
use super::scrollbar::{ScrollbarAxis, Scrollbars};

pub(crate) const NONE: u32 = u32::MAX;

/// A node of a [`PaintTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeError {
    /// The parent is not a node of this tree.
    UnknownParent,
    /// A table would outgrow u32 indices.
    TooLarge,
}

/// A resolved paint. Gradient geometry is in the node's local px (origin at
/// its border box's top-left), already laid out over its paint box (PA2,
/// PA11): stops sorted, `offset` applied and, for `angular`, wrapped.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Rgba8),
    Gradient(Box<Gradient>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientKind {
    Linear {
        from: Point64,
        to: Point64,
    },
    Radial {
        center: Point64,
        radius: f64,
    },
    /// `start` in degrees, clockwise from the top.
    Angular {
        center: Point64,
        start: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub at: f64,
    pub color: Rgba8,
}

/// Physical sides; the runtime has already mirrored `start` and `end`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sides {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Sides {
    pub const fn all(v: f64) -> Self {
        Sides { top: v, right: v, bottom: v, left: v }
    }

    fn any_positive(&self) -> bool {
        self.top > 0.0 || self.right > 0.0 || self.bottom > 0.0 || self.left > 0.0
    }
}

/// `appearance.border.alignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderPlacement {
    #[default]
    Inside,
    Center,
    Outside,
}

/// `appearance.border` (PA4).
#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    pub widths: Sides,
    pub paint: Paint,
    pub style: BorderStyle,
    pub placement: BorderPlacement,
}

/// One `appearance.effect.shadow` entry (PA5). A focus ring is a shadow
/// with a spread and no blur (09 §3.3 item 6); the design draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: Rgba8,
    pub inset: bool,
}

/// One `appearance.effect.filter` entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filter {
    pub kind: FilterKind,
    pub amount: f64,
}

/// A backdrop: `appearance.fill.material` (MATERIAL_BLUR's radius and 1.8
/// saturation) or `appearance.effect.backdrop-blur` (saturation 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    pub blur: f64,
    pub saturation: f64,
}

/// The effective scroll state of a scroller (S2, S4, S6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    /// `scroll.offset`: the world point at the viewport's top-left.
    pub offset: Point64,
    /// `scroll.zoom.value`.
    pub zoom: f64,
}

/// A coloured rectangle in node-local px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Highlight {
    pub rect: Rect64,
    pub color: Rgba8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextStroke {
    pub paint: Paint,
    pub width: f64,
}

/// A shaped glyph. `face` names a face variant exactly (a synthetic oblique
/// is its own face): the outline comes from [`super::GlyphSource`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub face: u32,
    pub glyph: u32,
    /// Pen position in node-local px.
    pub x: f64,
    /// Vertical offset from the run's baseline, down.
    pub dy: f64,
}

/// A solid line drawn with a run: underline, strikethrough, overline, or the
/// IME preedit underline (I3). It moves with its run's snapped baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decoration {
    /// Left edge in node-local px.
    pub x: f64,
    pub width: f64,
    /// Top edge relative to the baseline, down.
    pub offset: f64,
    pub thickness: f64,
    pub color: Rgba8,
}

/// Glyphs sharing a size, paint and stroke on one baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun<'a> {
    /// Pixels per em; at 0 nothing is drawn.
    pub size: f64,
    /// Baseline y in node-local px; snapped to device px (09 §3.4).
    pub baseline: f64,
    pub paint: Paint,
    pub stroke: Option<TextStroke>,
    pub glyphs: &'a [Glyph],
    pub decorations: &'a [Decoration],
}

/// A thing's laid-out text and its editing marks, in node-local px. For a
/// scroller this is world px: it scrolls with the children (S2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text<'a> {
    /// Clips everything below to this rectangle: the content box of a text
    /// input (I9) or of `overflow: clip` (TX10).
    pub clip: Option<Rect64>,
    /// Run backgrounds (TX6).
    pub backgrounds: &'a [Highlight],
    /// Selected graphemes' rectangles (TX13, TX14).
    pub selection: &'a [Rect64],
    /// `content.text.selection.color`.
    pub selection_color: Rgba8,
    pub runs: &'a [TextRun<'a>],
    /// The caret while it is lit.
    pub caret: Option<Highlight>,
    /// Touch selection circles in viewport logical px. Their diameter is
    /// fixed in viewport px by the engine; ancestor transforms do not scale it.
    /// They follow authored content in the interaction plane, outside the
    /// text clip but inside the thing's normal scene clips and effects.
    pub touch_handles: [Option<Highlight>; 2],
    /// Endpoint bars in node-local px, with the ordinary caret's dimensions.
    /// They share the circles' interaction plane and real scene clips/effects.
    pub touch_carets: [Option<Highlight>; 2],
}

/// One painted thing. Fields left at their defaults paint nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Node<'a> {
    /// One mounting of a thing: it keeps the thing's layer and part ids
    /// stable. A remounted thing must get a new key (or be released first).
    pub key: u64,
    /// The border box. `x` and `y` are relative to the parent node's border
    /// box before its transform; a scroller's scrolled children are in its
    /// world space, whose origin is the same point at offset 0 (S2). A
    /// top-level node is relative to the window, in logical px.
    pub rect: Rect64,
    /// A scroller's `absolute` child: not scrolled or zoomed (S2).
    pub unscrolled: bool,
    pub fill_color: Option<Rgba8>,
    pub fill_gradient: Option<Gradient>,
    /// Physical corner radii in px (top-left, top-right, bottom-right,
    /// bottom-left), `%` resolved; PA1's reduction is applied here.
    pub radii: [f64; 4],
    pub border: Option<Border>,
    /// In list order; the first paints on top.
    pub shadows: &'a [Shadow],
    /// Effective `appearance.clipping`; scrollers clip whatever this says.
    pub clipping: bool,
    pub opacity: f64,
    pub blend: Blend,
    pub blur: f64,
    pub filters: &'a [Filter],
    pub backdrop: Option<Backdrop>,
    /// `geometry.transform` resolved around its origin: maps node-local
    /// points to where they are painted, still node-local.
    pub transform: Option<Matrix>,
    /// Motion is running on the transform: nothing below snaps (09 §3.4).
    pub transform_in_motion: bool,
    /// Present exactly on scrollers.
    pub scroll: Option<Scroll>,
    pub scrollbars: Option<Scrollbars>,
    pub text: Option<Text<'a>>,
}

impl<'a> Node<'a> {
    pub fn new(key: u64, rect: Rect64) -> Self {
        Node {
            key,
            rect,
            unscrolled: false,
            fill_color: None,
            fill_gradient: None,
            radii: [0.0; 4],
            border: None,
            shadows: &[],
            clipping: false,
            opacity: 1.0,
            blend: Blend::Normal,
            blur: 0.0,
            filters: &[],
            backdrop: None,
            transform: None,
            transform_in_motion: false,
            scroll: None,
            scrollbars: None,
            text: None,
        }
    }
}

/// An index range into one of the tree's flat arrays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Span {
    start: u32,
    len: u32,
}

impl Span {
    pub(crate) fn is_empty(self) -> bool {
        self.len == 0
    }

    fn range(self) -> std::ops::Range<usize> {
        let start = self.start as usize;
        start..start + self.len as usize
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextData {
    pub clip: Option<Rect64>,
    pub backgrounds: Span,
    pub selection: Span,
    pub selection_color: Rgba8,
    pub runs: Span,
    pub caret: Option<Highlight>,
    pub touch_handles: Span,
    pub touch_carets: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunData {
    pub size: f64,
    pub baseline: f64,
    pub paint: Paint,
    pub stroke: Option<TextStroke>,
    pub glyphs: Span,
    pub decorations: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NodeData {
    pub key: u64,
    pub rect: Rect64,
    pub unscrolled: bool,
    pub fill_color: Option<Rgba8>,
    pub fill_gradient: Option<Gradient>,
    pub radii: [f64; 4],
    pub border: Option<Border>,
    pub shadows: Span,
    pub clipping: bool,
    pub opacity: f64,
    pub blend: Blend,
    pub blur: f64,
    pub filters: Span,
    pub backdrop: Option<Backdrop>,
    pub transform: Option<Matrix>,
    pub transform_in_motion: bool,
    pub scroll: Option<Scroll>,
    pub scrollbars: Option<Scrollbars>,
    pub text: Option<TextData>,
    pub parent: u32,
    pub first_child: u32,
    pub last_child: u32,
    pub next_sibling: u32,
}

/// The painted things of one frame, as an arena in paint order.
#[derive(Debug, Clone, Default)]
pub struct PaintTree {
    nodes: Vec<NodeData>,
    shadows: Vec<Shadow>,
    filters: Vec<Filter>,
    highlights: Vec<Highlight>,
    rects: Vec<Rect64>,
    runs: Vec<RunData>,
    glyphs: Vec<Glyph>,
    decorations: Vec<Decoration>,
    first_root: Option<u32>,
    last_root: Option<u32>,
}

impl PaintTree {
    pub fn new() -> Self {
        PaintTree::default()
    }

    /// Empties the tree and keeps its buffers.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.shadows.clear();
        self.filters.clear();
        self.highlights.clear();
        self.rects.clear();
        self.runs.clear();
        self.glyphs.clear();
        self.decorations.clear();
        self.first_root = None;
        self.last_root = None;
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Appends `node` as the last child of `parent` (a top-level node when
    /// `None`). Siblings paint in push order, so the runtime pushes them in
    /// paint order: `z`, then child order (G4); `fixed` things as top-level
    /// nodes after the tree, in overlay order (G2). Invisible things and
    /// culled virtual items are not pushed. Non-finite numbers become 0 and
    /// lengths below 0 become 0.
    pub fn push(&mut self, parent: Option<NodeId>, node: Node<'_>) -> Result<NodeId, TreeError> {
        let index = u32::try_from(self.nodes.len()).ok().filter(|&i| i != NONE).ok_or(TreeError::TooLarge)?;
        let parent = match parent {
            None => NONE,
            Some(p) if (p.0 as usize) < self.nodes.len() => p.0,
            Some(_) => return Err(TreeError::UnknownParent),
        };
        let shadows = extend(&mut self.shadows, node.shadows.iter().map(sanitize_shadow))?;
        let filters = extend(
            &mut self.filters,
            node.filters.iter().map(|f| Filter { kind: f.kind, amount: finite(f.amount) }),
        )?;
        let text = match &node.text {
            Some(text) => Some(self.push_text(text)?),
            None => None,
        };
        self.nodes.push(NodeData {
            key: node.key,
            rect: sanitize_box(node.rect),
            unscrolled: node.unscrolled,
            fill_color: node.fill_color,
            fill_gradient: node.fill_gradient.map(sanitize_gradient),
            radii: node.radii.map(length),
            border: node.border.map(|b| Border {
                widths: Sides {
                    top: length(b.widths.top),
                    right: length(b.widths.right),
                    bottom: length(b.widths.bottom),
                    left: length(b.widths.left),
                },
                paint: sanitize_paint(b.paint),
                style: b.style,
                placement: b.placement,
            }),
            shadows,
            clipping: node.clipping,
            opacity: if node.opacity.is_finite() { node.opacity.clamp(0.0, 1.0) } else { 1.0 },
            blend: node.blend,
            blur: length(node.blur),
            filters,
            backdrop: node
                .backdrop
                .map(|b| Backdrop { blur: length(b.blur), saturation: length(b.saturation) }),
            transform: node.transform.map(|m| m.map(finite)),
            transform_in_motion: node.transform_in_motion,
            scroll: node.scroll.map(|s| Scroll {
                offset: Point64::new(finite(s.offset.x), finite(s.offset.y)),
                zoom: if s.zoom.is_finite() && s.zoom > 0.0 { s.zoom } else { 1.0 },
            }),
            scrollbars: node.scrollbars.map(sanitize_scrollbars),
            text,
            parent,
            first_child: NONE,
            last_child: NONE,
            next_sibling: NONE,
        });
        if parent == NONE {
            match self.last_root {
                Some(last) => self.set_next_sibling(last, index),
                None => self.first_root = Some(index),
            }
            self.last_root = Some(index);
        } else if let Some(p) = self.nodes.get_mut(parent as usize) {
            let previous = p.last_child;
            p.last_child = index;
            if previous == NONE {
                p.first_child = index;
            } else {
                self.set_next_sibling(previous, index);
            }
        }
        Ok(NodeId(index))
    }

    fn set_next_sibling(&mut self, node: u32, next: u32) {
        if let Some(n) = self.nodes.get_mut(node as usize) {
            n.next_sibling = next;
        }
    }

    fn push_text(&mut self, text: &Text<'_>) -> Result<TextData, TreeError> {
        let backgrounds = extend(
            &mut self.highlights,
            text.backgrounds.iter().map(|h| Highlight { rect: sanitize_box(h.rect), color: h.color }),
        )?;
        let selection = extend(&mut self.rects, text.selection.iter().map(|r| sanitize_box(*r)))?;
        let mut runs = Vec::with_capacity(text.runs.len());
        for run in text.runs {
            let glyphs = extend(
                &mut self.glyphs,
                run.glyphs.iter().map(|g| Glyph {
                    face: g.face,
                    glyph: g.glyph,
                    x: finite(g.x),
                    dy: finite(g.dy),
                }),
            )?;
            let decorations = extend(
                &mut self.decorations,
                run.decorations.iter().map(|d| Decoration {
                    x: finite(d.x),
                    width: length(d.width),
                    offset: finite(d.offset),
                    thickness: length(d.thickness),
                    color: d.color,
                }),
            )?;
            runs.push(RunData {
                size: length(run.size),
                baseline: finite(run.baseline),
                paint: sanitize_paint(run.paint.clone()),
                stroke: run
                    .stroke
                    .as_ref()
                    .map(|s| TextStroke { paint: sanitize_paint(s.paint.clone()), width: length(s.width) }),
                glyphs,
                decorations,
            });
        }
        let runs = extend(&mut self.runs, runs.into_iter())?;
        let mut touch_marks = |marks: &[Option<Highlight>; 2]| {
            if marks.iter().all(Option::is_none) {
                Ok(Span::default())
            } else {
                // Keep both endpoint slots, including an absent endpoint,
                // so each retains its part id when the range changes.
                extend(
                    &mut self.highlights,
                    marks.iter().map(|h| match h {
                        Some(h) => Highlight { rect: sanitize_box(h.rect), color: h.color },
                        None => Highlight { rect: Rect64::default(), color: Rgba8::new(0, 0, 0, 0) },
                    }),
                )
            }
        };
        let touch_handles = touch_marks(&text.touch_handles)?;
        let touch_carets = touch_marks(&text.touch_carets)?;
        Ok(TextData {
            clip: text.clip.map(sanitize_box),
            backgrounds,
            selection,
            selection_color: text.selection_color,
            runs,
            caret: text.caret.map(|h| Highlight { rect: sanitize_box(h.rect), color: h.color }),
            touch_handles,
            touch_carets,
        })
    }

    pub(crate) fn node(&self, index: u32) -> Option<&NodeData> {
        self.nodes.get(index as usize)
    }

    pub(crate) fn first_root(&self) -> u32 {
        self.first_root.unwrap_or(NONE)
    }

    pub(crate) fn shadows(&self, span: Span) -> &[Shadow] {
        self.shadows.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn filters(&self, span: Span) -> &[Filter] {
        self.filters.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn highlights(&self, span: Span) -> &[Highlight] {
        self.highlights.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn rects(&self, span: Span) -> &[Rect64] {
        self.rects.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn runs(&self, span: Span) -> &[RunData] {
        self.runs.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn glyphs(&self, span: Span) -> &[Glyph] {
        self.glyphs.get(span.range()).unwrap_or(&[])
    }

    pub(crate) fn decorations(&self, span: Span) -> &[Decoration] {
        self.decorations.get(span.range()).unwrap_or(&[])
    }
}

impl NodeData {
    pub(crate) fn has_border(&self) -> bool {
        self.border.as_ref().is_some_and(|b| b.widths.any_positive())
    }
}

fn extend<T>(to: &mut Vec<T>, items: impl ExactSizeIterator<Item = T>) -> Result<Span, TreeError> {
    let start = u32::try_from(to.len()).map_err(|_| TreeError::TooLarge)?;
    let len = u32::try_from(items.len()).map_err(|_| TreeError::TooLarge)?;
    if start.checked_add(len).is_none_or(|end| end == NONE) {
        return Err(TreeError::TooLarge);
    }
    to.extend(items);
    Ok(Span { start, len })
}

fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn length(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

fn sanitize_box(r: Rect64) -> Rect64 {
    Rect64::new(finite(r.x), finite(r.y), length(r.width), length(r.height))
}

fn sanitize_point(p: Point64) -> Point64 {
    Point64::new(finite(p.x), finite(p.y))
}

fn sanitize_shadow(s: &Shadow) -> Shadow {
    Shadow { x: finite(s.x), y: finite(s.y), blur: length(s.blur), spread: finite(s.spread), ..*s }
}

fn sanitize_gradient(mut g: Gradient) -> Gradient {
    g.kind = match g.kind {
        GradientKind::Linear { from, to } => {
            GradientKind::Linear { from: sanitize_point(from), to: sanitize_point(to) }
        }
        GradientKind::Radial { center, radius } => {
            GradientKind::Radial { center: sanitize_point(center), radius: length(radius) }
        }
        GradientKind::Angular { center, start } => {
            GradientKind::Angular { center: sanitize_point(center), start: finite(start) }
        }
    };
    for stop in &mut g.stops {
        stop.at = finite(stop.at);
    }
    g
}

fn sanitize_paint(p: Paint) -> Paint {
    match p {
        Paint::Solid(c) => Paint::Solid(c),
        Paint::Gradient(g) => Paint::Gradient(Box::new(sanitize_gradient(*g))),
    }
}

fn sanitize_scrollbars(b: Scrollbars) -> Scrollbars {
    let axis = |a: ScrollbarAxis| ScrollbarAxis {
        content: length(a.content),
        visible: length(a.visible),
        offset: finite(a.offset),
        opacity: if a.opacity.is_finite() { a.opacity.clamp(0.0, 1.0) } else { 0.0 },
    };
    Scrollbars {
        vertical: b.vertical.map(axis),
        horizontal: b.horizontal.map(axis),
        thickness: length(b.thickness),
        ..b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_link_in_push_order() {
        let mut tree = PaintTree::new();
        let root = tree.push(None, Node::new(1, Rect64::new(0.0, 0.0, 10.0, 10.0))).unwrap();
        let a = tree.push(Some(root), Node::new(2, Rect64::default())).unwrap();
        let b = tree.push(Some(root), Node::new(3, Rect64::default())).unwrap();
        let second_root = tree.push(None, Node::new(4, Rect64::default())).unwrap();
        let r = tree.node(root.index()).unwrap();
        assert_eq!((r.first_child, r.last_child), (a.index(), b.index()));
        assert_eq!(tree.node(a.index()).unwrap().next_sibling, b.index());
        assert_eq!(r.next_sibling, second_root.index());
        assert_eq!(tree.first_root(), root.index());
    }

    #[test]
    fn unknown_parents_are_rejected() {
        let mut tree = PaintTree::new();
        assert_eq!(
            tree.push(Some(NodeId(3)), Node::new(1, Rect64::default())),
            Err(TreeError::UnknownParent)
        );
        assert!(tree.is_empty());
    }

    #[test]
    fn numbers_are_sanitized() {
        let mut tree = PaintTree::new();
        let mut node = Node::new(1, Rect64::new(f64::NAN, 2.0, -5.0, f64::INFINITY));
        node.opacity = f64::NAN;
        node.radii = [-1.0, 2.0, f64::NAN, 3.0];
        let id = tree.push(None, node).unwrap();
        let data = tree.node(id.index()).unwrap();
        assert_eq!(data.rect, Rect64::new(0.0, 2.0, 0.0, 0.0));
        assert_eq!(data.opacity, 1.0);
        assert_eq!(data.radii, [0.0, 2.0, 0.0, 3.0]);
    }
}
