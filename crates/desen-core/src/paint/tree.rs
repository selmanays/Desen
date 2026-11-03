//! The paint stage's input: the painted things of a frame, in paint order,
//! with resolved visuals (spec schema/02 APPEARANCE and CONTENT).
//!
//! The tree is rebuilt every frame and keeps its buffers between frames.
//! Variable-length data (shadows, glyphs, …) lives in flat arrays; a node
//! refers to its share by index ranges.

use desen_frame::{Blend, BorderStyle, FilterKind, Rgba8};

use super::geom::{Matrix, Point64, Rect64};
use super::images::Image;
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
    UnknownNode,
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
    /// L4 mirror supplied by actual shaping origin, not inferred from an ID.
    pub mirrored: bool,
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

/// The requested root projection, distinct from a failed native admission.
#[derive(Debug, Clone, Copy)]
pub(crate) enum FrozenText<'a> {
    Retain,
    Replace(&'a Text<'a>),
    Failed,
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
    pub image: Option<Image>,
    pub video: Option<Image>,
    pub fill_image: Option<Image>,
    pub frame: Option<super::FrameContent>,
    pub vector: Option<super::Vector>,
    pub canvas: Option<std::rc::Rc<super::canvas::Drawing>>,
    pub(crate) boolean: Option<super::booleans::BooleanPaint>,
    pub(crate) boolean_suppressed: bool,
    pub(crate) svg: Option<super::svg::SourcePaint>,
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
            image: None,
            video: None,
            fill_image: None,
            frame: None,
            vector: None,
            canvas: None,
            boolean: None,
            boolean_suppressed: false,
            svg: None,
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
    pub image: Option<u32>,
    pub video: Option<u32>,
    pub fill_image: Option<u32>,
    pub frame: Option<u32>,
    pub vector: Option<super::Vector>,
    pub canvas: Option<std::rc::Rc<super::canvas::Drawing>>,
    pub(crate) boolean: Option<super::booleans::BooleanPaint>,
    pub(crate) boolean_suppressed: bool,
    pub svg: Option<super::svg::SourcePaint>,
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
    images: Vec<Image>,
    frames: Vec<super::FrameContent>,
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
        self.images.clear();
        self.frames.clear();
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

    fn push_image(&mut self, image: Option<Image>) -> Result<Option<u32>, TreeError> {
        let Some(image) = image else { return Ok(None) };
        let index =
            u32::try_from(self.images.len()).ok().filter(|&i| i != NONE).ok_or(TreeError::TooLarge)?;
        self.images.push(image);
        Ok(Some(index))
    }
    pub(crate) fn frame(&self, index: u32) -> Option<&super::FrameContent> {
        self.frames.get(index as usize)
    }

    pub fn set_frame(&mut self, node: NodeId, frame: super::FrameContent) -> Result<(), TreeError> {
        let target = self.nodes.get_mut(node.0 as usize).ok_or(TreeError::UnknownNode)?;
        let index = u32::try_from(self.frames.len()).map_err(|_| TreeError::TooLarge)?;
        self.frames.push(frame);
        target.frame = Some(index);
        Ok(())
    }

    pub(crate) fn refresh_frames<'a>(
        &mut self,
        frames: impl IntoIterator<Item = (u64, &'a super::FrameSnapshot)>,
    ) {
        let frames: std::collections::BTreeMap<_, _> = frames.into_iter().collect();
        for node in &self.nodes {
            if let Some(slot) = node.frame.and_then(|slot| self.frames.get_mut(slot as usize))
                && let Some(frame) = frames.get(&node.key)
            {
                slot.frame = (**frame).clone();
            }
        }
    }

    pub(crate) fn image(&self, index: u32) -> Option<&Image> {
        self.images.get(index as usize)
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
        let image = self.push_image(node.image)?;
        let video = self.push_image(node.video)?;
        let fill_image = self.push_image(node.fill_image)?;
        let frame = match node.frame {
            Some(frame) => {
                let index = u32::try_from(self.frames.len()).map_err(|_| TreeError::TooLarge)?;
                self.frames.push(frame);
                Some(index)
            }
            None => None,
        };
        self.nodes.push(NodeData {
            key: node.key,
            rect: sanitize_box(node.rect),
            unscrolled: node.unscrolled,
            fill_color: node.fill_color,
            fill_gradient: node.fill_gradient.map(sanitize_gradient),
            image,
            video,
            fill_image,
            frame,
            vector: node.vector,
            canvas: node.canvas,
            boolean: node.boolean,
            boolean_suppressed: node.boolean_suppressed,
            svg: node.svg,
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
                    mirrored: g.mirrored,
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

    pub(crate) fn node_mut(&mut self, index: u32) -> Option<&mut NodeData> {
        self.nodes.get_mut(index as usize)
    }
    /// The actual native rect/transform/scroll chain retained by this paint tree.
    /// Used only by an exit operand that deliberately no longer has a hit node.
    pub(crate) fn local_to_root(&self, index: u32) -> Option<Matrix> {
        let mut chain = Vec::new();
        let mut at = index;
        while at != NONE {
            if chain.len() > self.nodes.len() {
                return None;
            }
            let node = self.node(at)?;
            chain.push(at);
            at = node.parent;
        }
        let mut matrix = super::geom::IDENTITY;
        let mut parent = None::<&NodeData>;
        for index in chain.into_iter().rev() {
            let node = self.node(index)?;
            if !node.unscrolled
                && let Some(scroll) = parent.and_then(|parent| parent.scroll)
            {
                let s = [
                    scroll.zoom,
                    0.0,
                    -scroll.offset.x * scroll.zoom,
                    0.0,
                    scroll.zoom,
                    -scroll.offset.y * scroll.zoom,
                    0.0,
                    0.0,
                    1.0,
                ];
                matrix = super::geom::multiply(&matrix, &s);
            }
            matrix = super::geom::multiply(
                &matrix,
                &super::geom::translation(Point64::new(node.rect.x, node.rect.y)),
            );
            if let Some(transform) = node.transform {
                matrix = super::geom::multiply(&matrix, &transform);
            }
            parent = Some(node);
        }
        matrix.iter().all(|n| n.is_finite()).then_some(matrix)
    }

    /// A one-source preparation lookup; no retained second identity table.
    pub(crate) fn node_index(&self, key: u64) -> Option<u32> {
        self.nodes.iter().position(|node| node.key == key).and_then(|i| u32::try_from(i).ok())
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

// An owned subtree copies only its real variable-length spans. Clone node
// data before remapping spans so opaque asset/media owners survive unchanged.
impl PaintTree {
    /// One lookup pass over the actual painted tree for this committed
    /// batch, with scratch storage only for requested exit roots. Frozen
    /// branches keep the existing opaque/resource/span-copy owner path.
    pub(crate) fn freeze_many(
        &self,
        keys: &std::collections::BTreeSet<u64>,
    ) -> std::collections::BTreeMap<u64, Result<Self, TreeError>> {
        if keys.is_empty() {
            return std::collections::BTreeMap::new();
        }
        let mut roots = std::collections::BTreeMap::new();
        for (index, node) in self.nodes.iter().enumerate() {
            if keys.contains(&node.key) {
                roots.entry(node.key).or_insert(index as u32);
            }
        }
        roots
            .into_iter()
            .map(|(key, root)| {
                let mut frozen = Self::new();
                let result =
                    frozen.append_branch(self, root, None, None, FrozenText::Retain, None).map(|_| frozen);
                (key, result)
            })
            .collect()
    }
    pub(crate) fn frozen_keys(&self) -> impl Iterator<Item = u64> + '_ {
        self.nodes.iter().map(|node| node.key)
    }
    pub(crate) fn frozen_root(&self) -> Option<&NodeData> {
        self.nodes.first()
    }
    pub(crate) fn edit_frozen_root(&mut self, edit: impl FnOnce(&mut NodeData)) {
        if let Some(root) = self.nodes.first_mut() {
            edit(root);
        }
    }
    /// Replace only the frozen root's two real raster references. Child
    /// image indices/spans remain untouched, and subsequent samples reuse
    /// the root's existing slot instead of growing a per-frame image list.
    pub(crate) fn set_frozen_images(
        &mut self,
        image: Option<Image>,
        fill: Option<Image>,
        video: Option<Image>,
    ) -> Result<(), TreeError> {
        fn replace(
            images: &mut Vec<Image>,
            old: Option<u32>,
            next: Option<Image>,
        ) -> Result<Option<u32>, TreeError> {
            let Some(next) = next else { return Ok(None) };
            if let Some(index) = old {
                let slot = images.get_mut(index as usize).ok_or(TreeError::UnknownNode)?;
                *slot = next;
                return Ok(Some(index));
            }
            let index = u32::try_from(images.len()).map_err(|_| TreeError::TooLarge)?;
            images.push(next);
            Ok(Some(index))
        }
        let Some(root) = self.nodes.first_mut() else { return Err(TreeError::UnknownNode) };
        root.image = replace(&mut self.images, root.image, image)?;
        root.fill_image = replace(&mut self.images, root.fill_image, fill)?;
        root.video = replace(&mut self.images, root.video, video)?;
        Ok(())
    }
    pub(crate) fn append_frozen(
        &mut self,
        source: &Self,
        parent: Option<NodeId>,
        visuals: Option<&super::VisualStyle>,
        text: FrozenText<'_>,
        controls: Option<&super::ControlPaint>,
    ) -> Result<Option<NodeId>, TreeError> {
        if source.nodes.is_empty() {
            return Ok(None);
        }
        self.append_branch(source, 0, parent, visuals, text, controls).map(Some)
    }
    fn append_branch(
        &mut self,
        source: &Self,
        root: u32,
        parent: Option<NodeId>,
        visuals: Option<&super::VisualStyle>,
        text_override: FrozenText<'_>,
        controls: Option<&super::ControlPaint>,
    ) -> Result<NodeId, TreeError> {
        let mut stack = vec![(root, parent)];
        let mut first = None;
        while let Some((index, parent)) = stack.pop() {
            let Some(original) = source.nodes.get(index as usize) else {
                return Err(TreeError::UnknownParent);
            };
            let parent_index = match parent {
                None => NONE,
                Some(parent) if (parent.0 as usize) < self.nodes.len() => parent.0,
                _ => return Err(TreeError::UnknownParent),
            };
            let id =
                u32::try_from(self.nodes.len()).ok().filter(|id| *id != NONE).ok_or(TreeError::TooLarge)?;
            let mut node = original.clone();
            if index == root
                && let Some(visuals) = visuals
            {
                node.fill_color = visuals.fill_color;
                node.fill_gradient = visuals.fill_gradient.clone();
                node.border = visuals.border.clone();
                node.radii = visuals.radii;
                let scale = [
                    (node.rect.width / (node.radii[0] + node.radii[1])),
                    (node.rect.width / (node.radii[3] + node.radii[2])),
                    (node.rect.height / (node.radii[0] + node.radii[3])),
                    (node.rect.height / (node.radii[1] + node.radii[2])),
                ]
                .into_iter()
                .fold(1.0_f64, f64::min);
                if scale < 1.0 {
                    node.radii = node.radii.map(|radius| radius * scale);
                }
                node.clipping = visuals.clipping;
                node.opacity = visuals.opacity;
                node.blend = visuals.blend;
                node.blur = visuals.blur;
                node.backdrop = visuals.backdrop;
            }

            let image = original
                .image
                .map(|index| source.image(index).cloned().ok_or(TreeError::UnknownParent))
                .transpose()?;
            let fill_image = original
                .fill_image
                .map(|index| source.image(index).cloned().ok_or(TreeError::UnknownParent))
                .transpose()?;
            node.image = self.push_image(image)?;
            let video = original
                .video
                .map(|index| source.image(index).cloned().ok_or(TreeError::UnknownParent))
                .transpose()?;
            node.video = self.push_image(video)?;
            node.fill_image = self.push_image(fill_image)?;
            node.frame = match original.frame {
                Some(index) => {
                    let frame = source.frame(index).cloned().ok_or(TreeError::UnknownNode)?;
                    let index = u32::try_from(self.frames.len()).map_err(|_| TreeError::TooLarge)?;
                    self.frames.push(frame);
                    Some(index)
                }
                None => None,
            };
            node.parent = parent_index;
            node.first_child = NONE;
            node.last_child = NONE;
            node.next_sibling = NONE;
            node.shadows = extend(
                &mut self.shadows,
                (if index == root {
                    visuals.map_or_else(
                        || source.shadows(original.shadows),
                        |visuals| visuals.shadows.as_slice(),
                    )
                } else {
                    source.shadows(original.shadows)
                })
                .iter()
                .copied(),
            )?;
            node.filters = extend(
                &mut self.filters,
                (if index == root {
                    visuals.map_or_else(
                        || source.filters(original.filters),
                        |visuals| visuals.filters.as_slice(),
                    )
                } else {
                    source.filters(original.filters)
                })
                .iter()
                .copied(),
            )?;
            if index == root && matches!(text_override, FrozenText::Failed) {
                // A failed native text projection is not an absent override.
                // Its glyphs and every text-owned mark must stay suppressed;
                // the captured box, effects and valid children still append.
                node.text = None;
            } else if index == root
                && let FrozenText::Replace(replacement) = text_override
            {
                let mut text = self.push_text(replacement)?;
                // Selection/caret marks are the last actual painted inert
                // snapshot, never another live editing session after unmount.
                if let Some(previous) = &original.text {
                    text.selection =
                        extend(&mut self.rects, source.rects(previous.selection).iter().copied())?;
                    text.caret = previous.caret;
                    text.touch_handles = extend(
                        &mut self.highlights,
                        source.highlights(previous.touch_handles).iter().copied(),
                    )?;
                    text.touch_carets = extend(
                        &mut self.highlights,
                        source.highlights(previous.touch_carets).iter().copied(),
                    )?;
                }
                node.text = Some(text);
            } else if let Some(text) = node.text.as_mut() {
                text.backgrounds =
                    extend(&mut self.highlights, source.highlights(text.backgrounds).iter().copied())?;
                text.selection = extend(&mut self.rects, source.rects(text.selection).iter().copied())?;
                text.touch_handles =
                    extend(&mut self.highlights, source.highlights(text.touch_handles).iter().copied())?;
                text.touch_carets =
                    extend(&mut self.highlights, source.highlights(text.touch_carets).iter().copied())?;
                let mut runs = Vec::new();
                for original in source.runs(text.runs) {
                    let mut run = original.clone();
                    run.glyphs = extend(&mut self.glyphs, source.glyphs(run.glyphs).iter().copied())?;
                    run.decorations =
                        extend(&mut self.decorations, source.decorations(run.decorations).iter().copied())?;
                    runs.push(run);
                }
                text.runs = extend(&mut self.runs, runs.into_iter())?;
            }
            if index == root
                && let Some(controls) = controls
            {
                if let (Some(bars), Some(style)) = (node.scrollbars.as_mut(), controls.scrollbar) {
                    bars.thickness = style.thickness;
                    bars.color = style.color;
                }
                if let Some(text) = node.text.as_mut() {
                    if let Some(caret) = text.caret.as_mut() {
                        if let Some(width) = controls.caret_width {
                            caret.rect.width = width;
                        }
                        if let Some(color) = controls.caret_color {
                            caret.color = color;
                        }
                    }
                    // Endpoint bars share the real caret's width, but their
                    // colour belongs to the selection, not caret.color.
                    if let Some(width) = controls.caret_width {
                        for caret in &mut self.highlights[text.touch_carets.range()] {
                            caret.rect.width = width;
                        }
                    }
                }
            }
            self.nodes.push(node);
            if parent_index == NONE {
                match self.last_root {
                    Some(last) => self.set_next_sibling(last, id),
                    None => self.first_root = Some(id),
                }
                self.last_root = Some(id);
            } else {
                let previous = self.nodes[parent_index as usize].last_child;
                self.nodes[parent_index as usize].last_child = id;
                if previous == NONE {
                    self.nodes[parent_index as usize].first_child = id;
                } else {
                    self.set_next_sibling(previous, id);
                }
            }
            let current = NodeId(id);
            first.get_or_insert(current);
            let mut children = Vec::new();
            let mut child = original.first_child;
            while child != NONE {
                children.push(child);
                child = source.nodes.get(child as usize).ok_or(TreeError::UnknownParent)?.next_sibling;
            }
            stack.extend(children.into_iter().rev().map(|child| (child, Some(current))));
        }
        first.ok_or(TreeError::UnknownParent)
    }
}

#[cfg(test)]
impl PaintTree {
    pub(crate) fn frozen_heap_bytes(&self) -> usize {
        use std::mem::size_of;
        fn paint(value: &Paint) -> usize {
            match value {
                Paint::Solid(_) => 0,
                Paint::Gradient(gradient) => {
                    size_of::<Gradient>() + gradient.stops.capacity() * size_of::<GradientStop>()
                }
            }
        }
        let Self {
            nodes,
            images,
            frames,
            shadows,
            filters,
            highlights,
            rects,
            runs,
            glyphs,
            decorations,
            first_root: _,
            last_root: _,
        } = self;
        // Pixels carry their shared allocation through Image's Rc. Count
        // this tree's image slots here; the common Memory ledger owns pixels.
        let mut bytes = nodes.capacity() * size_of::<NodeData>()
            + images.capacity() * size_of::<Image>()
            + frames.capacity() * size_of::<super::FrameContent>()
            + shadows.capacity() * size_of::<Shadow>()
            + filters.capacity() * size_of::<Filter>()
            + highlights.capacity() * size_of::<Highlight>()
            + rects.capacity() * size_of::<Rect64>()
            + runs.capacity() * size_of::<RunData>()
            + glyphs.capacity() * size_of::<Glyph>()
            + decorations.capacity() * size_of::<Decoration>();
        for node in nodes {
            let NodeData {
                key: _,
                rect: _,
                unscrolled: _,
                fill_color: _,
                fill_gradient,
                image: _,
                video: _,
                fill_image: _,
                frame: _,
                vector: _,
                canvas: _,
                boolean: _,
                boolean_suppressed: _,
                svg,
                radii: _,
                border,
                shadows: _,
                clipping: _,
                opacity: _,
                blend: _,
                blur: _,
                filters: _,
                backdrop: _,
                transform: _,
                transform_in_motion: _,
                scroll: _,
                scrollbars: _,
                text: _,
                parent: _,
                first_child: _,
                last_child: _,
                next_sibling: _,
            } = node;
            bytes += svg.as_ref().map_or(0, super::svg::SourcePaint::heap_bytes);
            bytes += fill_gradient
                .as_ref()
                .map_or(0, |gradient| gradient.stops.capacity() * size_of::<GradientStop>())
                + border.as_ref().map_or(0, |border| paint(&border.paint));
        }
        for run in runs {
            bytes += paint(&run.paint) + run.stroke.as_ref().map_or(0, |stroke| paint(&stroke.paint));
        }
        bytes
    }
}

#[cfg(test)]
impl PaintTree {
    pub(crate) fn vector_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.nodes
            .iter()
            .filter_map(|node| node.canvas.as_ref())
            .map(|drawing| super::canvas::Drawing::shared_heap(drawing, count, seen))
            .sum::<usize>()
            + self
                .nodes
                .iter()
                .filter_map(|node| node.vector.as_ref())
                .map(|vector| vector.heap_bytes(count, seen))
                .sum::<usize>()
            + self
                .nodes
                .iter()
                .filter_map(|node| node.boolean.as_ref())
                .map(|value| value.heap_bytes(count, seen))
                .sum::<usize>()
    }
    pub(crate) fn snapshot_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.frames.iter().map(|content| content.retained_heap_bytes(count, seen)).sum()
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
