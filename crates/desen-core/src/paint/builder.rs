//! The FrameBuilder: a [`PaintTree`] → a [`Frame`] (spec 09 §3), with ids
//! kept stable per thing, pixel snapping, glyph resources and damage.
//!
//! Layout of a thing in the Frame (schema/02 PA9, PA10; 09 §3.3):
//!
//! ```text
//! [effect layer: opacity, blend, blur, filters, backdrop, transform]   when any is set
//!   fill part: outer shadows, fill.color, inset shadows (and the border when nothing
//!              is painted between them)
//!   gradient part: fill.gradient, inset shadows                           when set
//!   [clip layer: the box shape]                                          when it clips
//!     [scroll layer: offset and zoom]                                    on a scroller
//!       [text clip layer] backgrounds, selection, text runs, decorations, caret
//!       children, in paint order (a scroller's absolute children sit between
//!       scroll layers, unscrolled)
//!     scrollbar thumbs
//!   border part                                                          unclipped
//! ```
//! Touch selection circles follow the authored scene in one interaction
//! layer, replaying their owner's transform, effect and scene-clip chain.

mod booleans;
#[cfg(test)]
pub(super) mod bytes;

use desen_frame::{
    self as frame, Borders, Clip, Command, FillRule, Frame, Layer, Part, PartKind, PathPart, PositionedGlyph,
    RectPart, Resource, Resources, Rgba8, Size, TextPart,
};

use crate::base::hash::WordMap;
use crate::base::sha256::Digest;
use std::collections::BTreeMap;

use super::damage::{Damage, IRect, LayerProps, LayerRecord, Leaf, PartRecord, Records, diff};
use super::geom::{
    Aabb, IDENTITY, Matrix, Point64, Rect64, Snap, as_sent, f32_of, fit_radii, frame_matrix, frame_point,
    frame_radii, frame_rect, inverse, multiply, round_half_up, sent_matrix, translation,
};
use super::glyphs::{GlyphCache, GlyphSource, Use};
use super::scrollbar::{Scrollbars, scrollbar_geometry};
use super::tree::{
    Backdrop, Border, BorderPlacement, Decoration, Gradient, GradientKind, NONE, NodeData, Paint, PaintTree,
    RunData, Shadow, Span, TextData,
};

/// The window a frame is painted for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Device px.
    pub size: Size,
    /// Device px per logical px; the root layer's scale.
    pub density: f64,
}

/// Turns paint trees into Frames for one engine instance. It remembers the
/// previous frame: ids, glyph resources in use and what was painted.
#[derive(Debug)]
pub struct FrameBuilder {
    next_id: super::ids::Ids,
    frame_slots: WordMap<u64, FrameSlots>,
    frame_resources: WordMap<u64, u64>,
    frame_errors: Vec<(u64, super::CaptureError)>,
    vector_errors: Vec<(u64, String)>,
    frame_store: Option<Box<super::frames::FrameStore>>,
    frame_context: Option<super::FrameContext>,
    last_density: Option<f64>,
    last_snap: Option<Snap>,
    root: u64,
    slots: WordMap<u64, NodeSlots>,
    preview_slots: WordMap<u64, NodeSlots>,
    preview_frame_slots: WordMap<u64, FrameSlots>,
    preview_interaction: LayerIds,
    preview_root: LayerIds,
    preview_bounds: Option<Aabb>,
    prepared_projection: Option<Box<Layer>>,
    glyphs: GlyphCache,
    images: BTreeMap<Digest, (u64, u64)>,
    media: BTreeMap<u64, ((u32, u32), u64)>,
    serial: u64,
    last_size: Option<Size>,
    records: Records,
    spare: Records,
    stack: Vec<Open>,
    open: Vec<OpenNode>,
    steps: Vec<Step>,
    interaction: LayerIds,
    interactions: Vec<Interaction>,
    #[cfg(test)]
    retained_tables: bytes::TableCapacities,
}

impl Default for FrameBuilder {
    fn default() -> Self {
        FrameBuilder::new()
    }
}

impl FrameBuilder {
    pub fn new() -> Self {
        FrameBuilder {
            next_id: super::ids::Ids::default(),
            frame_slots: WordMap::default(),
            frame_resources: WordMap::default(),
            frame_errors: Vec::new(),
            vector_errors: Vec::new(),
            frame_store: None,
            frame_context: None,
            last_density: None,
            last_snap: None,
            root: 0,
            slots: WordMap::default(),
            preview_slots: WordMap::default(),
            preview_frame_slots: WordMap::default(),
            preview_interaction: LayerIds::default(),
            preview_root: LayerIds::default(),
            preview_bounds: None,
            prepared_projection: None,
            glyphs: GlyphCache::default(),
            images: BTreeMap::new(),
            media: BTreeMap::new(),
            serial: 0,
            last_size: None,
            records: Records::default(),
            spare: Records::default(),
            stack: Vec::new(),
            open: Vec::new(),
            steps: Vec::new(),
            interaction: LayerIds::default(),
            interactions: Vec::new(),
            #[cfg(test)]
            retained_tables: Default::default(),
        }
    }

    pub(crate) fn drag_image(&self, position: frame::Point, density: f64) -> Option<frame::DragImage> {
        if self.preview_root.layer == 0 {
            return None;
        }
        let matrix = self.frame_context.map(|context| context.matrix).unwrap_or_else(|| {
            let density = super::frames::normalized_density(density);
            sent_matrix(&[density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0])
        });
        let at = crate::layout::Matrix(matrix)
            .apply(crate::layout::Point::new(f64::from(position.x), f64::from(position.y)))?;
        let bounds = self.preview_bounds?;
        if ![bounds.x0, bounds.y0, bounds.x1, bounds.y1].iter().all(|x| x.is_finite()) {
            return None;
        }
        Some(frame::DragImage {
            layer: self.preview_root.layer,
            bounds: [bounds.x0, bounds.y0, bounds.x1, bounds.y1],
            position: frame::Point { x: at.x as f32, y: at.y as f32 },
        })
    }

    /// The one requested box in the last real typed paint projection. Only
    /// its ancestor path is replayed; no parts, ids or resources are emitted.
    pub(crate) fn last_painted_pose(&self, tree: &PaintTree, key: u64) -> Option<(Matrix, Rect64)> {
        let slot = self.slots.get(&key)?;
        if slot.seen != self.serial || self.last_density.is_none() {
            return None;
        }
        let mut index = tree.node_index(key)?;
        let mut path = Vec::new();
        loop {
            let node = tree.node(index)?;
            path.push(index);
            if node.parent == NONE {
                break;
            }
            index = node.parent;
        }
        let mut matrix = IDENTITY;
        let mut snap = self.last_snap;
        let mut origin = Point64::default();
        let mut parent: Option<&NodeData> = None;
        for index in path.into_iter().rev() {
            let node = tree.node(index)?;
            if node.boolean_suppressed || node.opacity == 0.0 {
                return None;
            }
            let mut at = Point64::new(node.rect.x, node.rect.y);
            if let Some(parent) = parent {
                if let Some(scroll) = parent.scroll.filter(|_| !node.unscrolled) {
                    let camera = scroll_matrix(origin, scroll);
                    snap = layer_snap(snap, &camera, false);
                    matrix = multiply(&matrix, &sent_matrix(&camera));
                } else {
                    at = at.offset(origin);
                }
            }
            origin = at;
            if needs_own_layer(node) {
                let (effect, transformed) = effect_matrix(node, origin);
                snap = layer_snap(snap, &effect, transformed && node.transform_in_motion);
                matrix = multiply(&matrix, &sent_matrix(&effect));
                if transformed {
                    origin = Point64::default();
                }
            }
            if node.key == key {
                // Use the exact same snapping owner and final f32 boundary as
                // the actual rect part, including a fractional snapped origin.
                let shape = shape_rect(node, origin, snap);
                let rect = frame_rect(shape);
                let matrix =
                    multiply(&matrix, &translation(Point64::new(f64::from(rect.x), f64::from(rect.y))));
                let bounds = Rect64::new(0.0, 0.0, f64::from(rect.width), f64::from(rect.height));
                return matrix.iter().all(|v| v.is_finite()).then_some((matrix, bounds));
            }
            parent = Some(node);
        }
        None
    }

    pub(crate) fn take_prepared_projection(&mut self) -> Option<Box<Layer>> {
        self.prepared_projection.take()
    }

    pub(crate) fn drag_input_basis(&self, density: f64) -> Option<frame::Transform> {
        let matrix = self.frame_context.map(|context| context.matrix).unwrap_or_else(|| {
            let density = super::frames::normalized_density(density);
            sent_matrix(&[density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0])
        });
        inverse(&matrix).map(|matrix| frame_matrix(&matrix))
    }

    pub fn ids(&mut self) -> super::FrameIds {
        self.next_id.shared()
    }

    /// A new builder joins its actual destination window before any id is
    /// published. An already painted builder keeps its existing authority.
    pub(crate) fn share_ids(&mut self, ids: &super::FrameIds) -> bool {
        if self.next_id.same(ids) {
            return true;
        }
        if self.root != 0 {
            return false;
        }
        self.next_id = super::ids::Ids::Shared(ids.clone());
        true
    }

    pub fn set_context(&mut self, context: Option<super::FrameContext>) -> bool {
        let changed = self.frame_context != context;
        self.frame_context = context;
        changed
    }

    pub fn capture(&mut self, frame: Frame) -> Result<super::FrameSnapshot, super::CaptureError> {
        let Some(density) = self.last_density else { return Err(super::CaptureError::Owner) };
        if !density.is_finite() || density <= 0.0 {
            return Err(super::CaptureError::Owner);
        }
        if frame.root.id != self.root || self.last_size != Some(frame.size) {
            return Err(super::CaptureError::Owner);
        }
        let ids = self.next_id.shared();
        self.frame_store.get_or_insert_with(Default::default).capture(frame, density, ids)
    }

    pub(crate) fn take_vector_errors(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.vector_errors)
    }

    pub fn take_frame_errors(&mut self) -> Vec<(u64, super::CaptureError)> {
        std::mem::take(&mut self.frame_errors)
    }
    pub(crate) fn frame_error(&mut self, key: u64, error: super::CaptureError) {
        self.frame_errors.push((key, error));
    }

    /// Paints `tree`. Returns `None` when no layer, part or resource changed
    /// since the previous frame and the size is the same (09 §3.2 item 14).
    pub fn build(&mut self, tree: &PaintTree, window: Window, glyphs: &mut dyn GlyphSource) -> Option<Frame> {
        self.build_with_drag(tree, window, glyphs, None)
    }

    pub(crate) fn build_with_drag(
        &mut self,
        tree: &PaintTree,
        window: Window,
        glyphs: &mut dyn GlyphSource,
        drag: Option<DragPreview>,
    ) -> Option<Frame> {
        self.preview_bounds = None;
        self.prepared_projection = None;
        if drag.is_none() {
            self.preview_slots = WordMap::default();
            self.preview_frame_slots = WordMap::default();
            self.preview_interaction = LayerIds::default();
            self.preview_root = LayerIds::default();
            #[cfg(test)]
            {
                self.retained_tables.preview_slots = 0;
                self.retained_tables.preview_frame_slots = 0;
            }
        }
        self.serial = self.serial.wrapping_add(1).max(1);
        if self.root == 0 {
            self.root = next(&self.next_id);
        }
        let density = super::frames::normalized_density(window.density);
        self.last_density = Some(f64::from(f32_of(density)));
        self.frame_errors.clear();
        self.vector_errors.clear();
        let snap = match self.frame_context {
            Some(context) if context.snap => Snap::DEVICE.then(&context.matrix),
            Some(_) => None,
            None => Snap::DEVICE.then(&sent_matrix(&[density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0])),
        };
        self.last_snap = snap;
        let width = i64::from(window.size.width);
        let height = i64::from(window.size.height);
        let mut records = std::mem::take(&mut self.spare);
        records.clear();

        let mut walk = Walk {
            tree,
            source: glyphs,
            next_id: &self.next_id,
            frame_slots: &mut self.frame_slots,
            frame_resources: &mut self.frame_resources,
            frame_errors: &mut self.frame_errors,
            vector_errors: &mut self.vector_errors,
            slots: &mut self.slots,
            preview_slots: &mut self.preview_slots,
            preview_frame_slots: &mut self.preview_frame_slots,
            preview_interaction: &mut self.preview_interaction,
            preview_root: &mut self.preview_root,
            preview_bounds: &mut self.preview_bounds,
            prepared_projection: &mut self.prepared_projection,
            preview_matrix: self.frame_context.map(|context| context.matrix),
            drag,
            drag_root: None,
            previewing: false,
            glyphs: &mut self.glyphs,
            images: &mut self.images,
            media: &mut self.media,
            stack: &mut self.stack,
            open: &mut self.open,
            steps: &mut self.steps,
            interaction: &mut self.interaction,
            interactions: &mut self.interactions,
            interaction_count: 0,
            records: &mut records,
            added: Vec::new(),
            serial: self.serial,
            width,
            height,
        };
        let root = walk.run(self.root, density, snap);
        let added = walk.added;
        #[cfg(test)]
        self.retain_table_capacities();

        let mut removed = Vec::new();
        self.glyphs.sweep(self.serial, &mut removed);
        self.frame_resources.retain(|id, used| {
            if *used == self.serial {
                true
            } else {
                removed.push(*id);
                false
            }
        });
        self.images.retain(|_, (id, used)| {
            if *used == self.serial {
                true
            } else {
                removed.push(*id);
                false
            }
        });
        self.media.retain(|id, (_, used)| {
            if *used == self.serial {
                true
            } else {
                removed.push(*id);
                false
            }
        });
        let full = self.last_size != Some(window.size);
        self.last_size = Some(window.size);
        let mut damage = Damage::new();
        let changed = full || diff(&self.records, &records, &mut damage);
        self.spare = std::mem::replace(&mut self.records, records);
        if !changed && added.is_empty() && removed.is_empty() && !drag.is_some_and(|drag| drag.preparing) {
            return None;
        }
        let damage = if !full {
            damage.to_frame()
        } else if width > 0 && height > 0 {
            vec![frame::Rect::new(0.0, 0.0, width as f32, height as f32)]
        } else {
            Vec::new()
        };
        Some(Frame { size: window.size, root, resources: Resources { add: added, remove: removed }, damage })
    }

    /// Forgets a thing's ids: call it when the thing unmounts. Its key, if
    /// it is ever painted again, gets new ids (09 §3.2 item 5).
    pub fn release(&mut self, key: u64) {
        #[cfg(test)]
        self.retain_table_capacities();
        self.slots.remove(&key);
        self.frame_slots.remove(&key);
        self.preview_slots.remove(&key);
        self.preview_frame_slots.remove(&key);
    }
}

/// The next id of the engine instance; ids are never reused.
pub(crate) fn next(counter: &super::ids::Ids) -> u64 {
    counter.next()
}

#[derive(Debug, Default)]
struct FrameSlots {
    viewport: LayerIds,
    root: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct LayerIds {
    layer: u64,
    /// The `layer` part that places the layer in its parent.
    part: u64,
}

#[derive(Debug, Default)]
struct TouchHandleSlots {
    layer: LayerIds,
    caret_clip: LayerIds,
    scopes: Vec<LayerIds>,
    parts: [u64; 4],
}

#[derive(Debug, Default)]
struct FillImageSlots {
    layer: LayerIds,
    image: u64,
    inset: u64,
}

#[derive(Debug, Default)]
struct SvgSlots {
    layers: Vec<LayerIds>,
    parts: Vec<u64>,
}

/// The ids of one thing's layers and parts, assigned on first use.
#[derive(Debug, Default)]
struct NodeSlots {
    /// The frame serial that last painted this key.
    seen: u64,
    effect: LayerIds,
    clip: LayerIds,
    text_clip: LayerIds,
    touch_handles: Option<Box<TouchHandleSlots>>,
    scroll: Vec<LayerIds>,
    fill: u64,
    gradient: u64,
    image: u64,
    video: u64,
    vector: u64,
    boolean: Option<Box<crate::paint::booleans::Retained>>,
    svg: Option<Box<SvgSlots>>,
    canvas: Option<Box<SvgSlots>>,
    fill_image: Option<Box<FillImageSlots>>,
    border: u64,
    caret: u64,
    vertical_bar: u64,
    horizontal_bar: u64,
    backgrounds: Vec<u64>,
    selection: Vec<u64>,
    runs: Vec<u64>,
    decorations: Vec<u64>,
}

struct GlyphRun<'a> {
    glyphs: &'a [super::Glyph],
    size: f64,
    baseline: f64,
    paint: &'a Paint,
    stroke: Option<&'a super::TextStroke>,
    paint_origin: Point64,
}

#[derive(Debug, Clone, Copy)]
enum PartSlot {
    Fill,
    Gradient,
    Image,
    Video,
    Vector,
    Svg(usize),
    Canvas(usize),
    FillImage,
    FillInset,
    Border,
    Caret,
    TouchHandle(usize),
    TouchCaret(usize),
    VerticalBar,
    HorizontalBar,
    Background(usize),
    Selection(usize),
    Run(usize),
    Decoration(usize),
}

#[derive(Debug, Clone, Copy)]
enum LayerSlot {
    Svg(usize),
    Canvas(usize),
    Effect,
    Clip,
    TextClip,
    FillImage,
    TouchHandles,
    TouchCaretClip,
    TouchScope(usize),
    Scroll(usize),
}

impl NodeSlots {
    fn part(&mut self, slot: PartSlot, counter: &super::ids::Ids) -> u64 {
        let cell = match slot {
            PartSlot::Fill => &mut self.fill,
            PartSlot::Gradient => &mut self.gradient,
            PartSlot::Image => &mut self.image,
            PartSlot::Video => &mut self.video,
            PartSlot::Vector => &mut self.vector,
            PartSlot::Svg(i) => at(&mut self.svg.get_or_insert_with(Box::default).parts, i),
            PartSlot::Canvas(i) => at(&mut self.canvas.get_or_insert_with(Box::default).parts, i),
            PartSlot::FillImage => &mut self.fill_image.get_or_insert_with(Box::default).image,
            PartSlot::FillInset => &mut self.fill_image.get_or_insert_with(Box::default).inset,
            PartSlot::Border => &mut self.border,
            PartSlot::Caret => &mut self.caret,
            PartSlot::TouchHandle(i) => &mut self.touch_handles.get_or_insert_with(Box::default).parts[i],
            PartSlot::TouchCaret(i) => &mut self.touch_handles.get_or_insert_with(Box::default).parts[i + 2],
            PartSlot::VerticalBar => &mut self.vertical_bar,
            PartSlot::HorizontalBar => &mut self.horizontal_bar,
            PartSlot::Background(i) => at(&mut self.backgrounds, i),
            PartSlot::Selection(i) => at(&mut self.selection, i),
            PartSlot::Run(i) => at(&mut self.runs, i),
            PartSlot::Decoration(i) => at(&mut self.decorations, i),
        };
        if *cell == 0 {
            *cell = next(counter);
        }
        *cell
    }

    fn layer(&mut self, slot: LayerSlot, counter: &super::ids::Ids) -> LayerIds {
        let cell = match slot {
            LayerSlot::Svg(i) => {
                let layers = &mut self.svg.get_or_insert_with(Box::default).layers;
                if layers.len() <= i {
                    layers.resize(i + 1, LayerIds::default());
                }
                &mut layers[i]
            }
            LayerSlot::Canvas(i) => {
                let layers = &mut self.canvas.get_or_insert_with(Box::default).layers;
                if layers.len() <= i {
                    layers.resize(i + 1, LayerIds::default());
                }
                &mut layers[i]
            }
            LayerSlot::Effect => &mut self.effect,
            LayerSlot::Clip => &mut self.clip,
            LayerSlot::TextClip => &mut self.text_clip,
            LayerSlot::FillImage => &mut self.fill_image.get_or_insert_with(Box::default).layer,
            LayerSlot::TouchHandles => &mut self.touch_handles.get_or_insert_with(Box::default).layer,
            LayerSlot::TouchCaretClip => &mut self.touch_handles.get_or_insert_with(Box::default).caret_clip,
            LayerSlot::TouchScope(i) => {
                let scopes = &mut self.touch_handles.get_or_insert_with(Box::default).scopes;
                if scopes.len() <= i {
                    scopes.resize(i + 1, LayerIds::default());
                }
                &mut scopes[i]
            }
            LayerSlot::Scroll(i) => {
                if self.scroll.len() <= i {
                    self.scroll.resize(i + 1, LayerIds::default());
                }
                &mut self.scroll[i]
            }
        };
        if cell.layer == 0 {
            cell.layer = next(counter);
            cell.part = next(counter);
        }
        *cell
    }
}

fn at(ids: &mut Vec<u64>, i: usize) -> &mut u64 {
    if ids.len() <= i {
        ids.resize(i + 1, 0);
    }
    &mut ids[i]
}

/// A layer being filled.
#[derive(Debug)]
struct Open {
    layer: Layer,
    part: u64,
    /// The transform as sent, in f64.
    matrix: Matrix,
    snap: Option<Snap>,
    clip: Option<Aabb>,
    blur: f64,
    record: usize,
}

/// Only inherited drawing state is replayed, never authored parts or a
/// backdrop. The interaction plane is separate from authored opacity groups.
#[derive(Debug)]
struct InteractionScope {
    matrix: Matrix,
    snap: Option<Snap>,
    clip: Option<Aabb>,
    opacity: f32,
    blend: frame::Blend,
    blur: f32,
    filters: Vec<frame::Filter>,
    shape: Option<Clip>,
}

impl Default for InteractionScope {
    fn default() -> Self {
        Self {
            matrix: IDENTITY,
            snap: None,
            clip: None,
            opacity: 1.0,
            blend: frame::Blend::Normal,
            blur: 0.0,
            filters: Vec::new(),
            shape: None,
        }
    }
}

#[derive(Debug, Default)]
struct Interaction {
    key: u64,
    handles: Span,
    carets: Span,
    origin: Point64,
    caret_clip: Option<Rect64>,
    scopes: Vec<InteractionScope>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BorderPlan {
    None,
    /// On the last fill part: nothing is painted between fill and border.
    WithFill,
    Separate,
}

/// The box shape: the snapped border box and its PA1 radii.
#[derive(Debug, Clone, Copy)]
struct Shape {
    rect: Rect64,
    radii: [(f64, f64); 4],
}

/// A thing whose children are being painted.
#[derive(Debug)]
struct OpenNode {
    node: u32,
    key: u64,
    /// Its border box's top-left in its own layer.
    origin: Point64,
    shape: Shape,
    effect: bool,
    clip: bool,
    segment_open: bool,
    segments: usize,
    border: BorderPlan,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Visit this node and then its following siblings.
    Next(u32),
    Visit(u32),
    Exit,
}

/// How far a Gaussian blur of this radius reaches: 3σ with σ = radius ÷ 2
/// (BLUR_SIGMA), plus a pixel for the renderer's rounding.
pub(super) fn blur_reach(radius: f64) -> f64 {
    1.5 * radius + 1.0
}

/// A second physical presentation of the same authored subtree. Source
/// identity/resources are unchanged; its render-use slots are independent.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DragPreview {
    pub source: u64,
    pub matrix: Matrix,
    pub bounds: Rect64,
    pub opacity: f64,
    pub lifted: bool,
    pub visible: bool,
    pub preparing: bool,
}

struct Walk<'b> {
    tree: &'b PaintTree,
    source: &'b mut dyn GlyphSource,
    next_id: &'b super::ids::Ids,
    frame_slots: &'b mut WordMap<u64, FrameSlots>,
    frame_resources: &'b mut WordMap<u64, u64>,
    frame_errors: &'b mut Vec<(u64, super::CaptureError)>,
    vector_errors: &'b mut Vec<(u64, String)>,
    slots: &'b mut WordMap<u64, NodeSlots>,
    preview_slots: &'b mut WordMap<u64, NodeSlots>,
    preview_frame_slots: &'b mut WordMap<u64, FrameSlots>,
    preview_interaction: &'b mut LayerIds,
    preview_root: &'b mut LayerIds,
    preview_bounds: &'b mut Option<Aabb>,
    prepared_projection: &'b mut Option<Box<Layer>>,
    preview_matrix: Option<Matrix>,
    drag: Option<DragPreview>,
    drag_root: Option<u32>,
    previewing: bool,
    glyphs: &'b mut GlyphCache,
    images: &'b mut BTreeMap<Digest, (u64, u64)>,
    media: &'b mut BTreeMap<u64, ((u32, u32), u64)>,
    stack: &'b mut Vec<Open>,
    open: &'b mut Vec<OpenNode>,
    steps: &'b mut Vec<Step>,
    interaction: &'b mut LayerIds,
    interactions: &'b mut Vec<Interaction>,
    interaction_count: usize,
    records: &'b mut Records,
    added: Vec<Resource>,
    serial: u64,
    width: i64,
    height: i64,
}

impl Walk<'_> {
    fn run(&mut self, root_id: u64, density: f64, snap: Option<Snap>) -> Layer {
        self.stack.clear();
        self.open.clear();
        self.steps.clear();
        let matrix = sent_matrix(&[density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0]);
        let mut layer = Layer::plain(root_id);
        layer.transform = frame_matrix(&matrix);
        self.records.layers.push(LayerRecord { id: root_id, parent: 0, props: None, kept: true });
        self.stack.push(Open { layer, part: 0, matrix, snap, clip: None, blur: 0.0, record: 0 });
        self.steps.push(Step::Next(self.tree.first_root()));
        self.run_steps();
        while self.stack.len() > 1 {
            self.pop_layer();
        }
        self.emit_interactions();
        if let Some(index) = self.drag_root
            && self.drag.is_some_and(|drag| drag.visible)
        {
            // Use the SAME typed tree, geometry, glyph/image catalogue and
            // renderer. Only the physical render-use ID slots are distinct.
            self.previewing = true;
            if self.preview_root.layer == 0 {
                self.preview_root.layer = next(self.next_id);
                self.preview_root.part = next(self.next_id);
            }
            self.push_layer(*self.preview_root, &IDENTITY, false);
            if let Some(open) = self.stack.last_mut() {
                // The normative M2 opacity makes this real wrapper isolated.
                // Authored opacity remains on the ordinary subtree owner.
                open.layer.opacity = self.drag.map_or(1.0, |drag| drag.opacity as f32);
            }
            std::mem::swap(&mut self.slots, &mut self.preview_slots);
            std::mem::swap(&mut self.frame_slots, &mut self.preview_frame_slots);
            std::mem::swap(&mut self.interaction, &mut self.preview_interaction);
            self.interaction_count = 0;
            self.interactions.clear();
            self.steps.push(Step::Visit(index));
            self.run_steps();
            while self.stack.len() > 2 {
                self.pop_layer();
            }
            self.emit_interactions();
            self.pop_layer();
            if self.drag.is_some_and(|drag| drag.preparing)
                && let Some(root) = self.stack.last_mut()
                && root.layer.parts.last().is_some_and(|part| part.id == self.preview_root.part)
                && let Some(Part { kind: PartKind::Layer(mut layer), .. }) = root.layer.parts.pop()
            {
                // Same physical basis used by preview_bounds at stack index0.
                // Detaching must neither lose density nor apply Source twice.
                let basis = self.preview_matrix.as_ref().unwrap_or(&root.matrix);
                let local = layer.transform.map(f64::from);
                layer.transform = frame_matrix(&multiply(basis, &local));
                *self.prepared_projection = Some(layer);
            }
            std::mem::swap(&mut self.slots, &mut self.preview_slots);
            std::mem::swap(&mut self.frame_slots, &mut self.preview_frame_slots);
            std::mem::swap(&mut self.interaction, &mut self.preview_interaction);
            self.previewing = false;
        }
        match self.stack.pop() {
            Some(root) => {
                if let Some(record) = self.records.layers.get_mut(root.record) {
                    record.props = Some(LayerProps::of(&root.layer));
                }
                root.layer
            }
            None => Layer::plain(root_id),
        }
    }

    fn run_steps(&mut self) {
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Next(index) => {
                    if let Some(node) = self.tree.node(index) {
                        self.steps.push(Step::Next(node.next_sibling));
                        self.steps.push(Step::Visit(index));
                    }
                }
                Step::Visit(index) => self.enter(index),
                Step::Exit => self.exit(),
            }
        }
    }

    fn enter(&mut self, index: u32) {
        let tree = self.tree;
        let Some(node) = tree.node(index) else { return };
        if !self.previewing && self.drag.is_some_and(|drag| drag.source == node.key) {
            self.drag_root = Some(index);
            if self.drag.is_some_and(|drag| drag.lifted) {
                return;
            }
        }
        let projected;
        let node = if self.previewing && self.drag_root == Some(index) {
            let Some(drag) = self.drag else { return };
            if !drag.matrix.iter().all(|value| value.is_finite()) {
                return;
            }
            projected = {
                let mut actual = node.clone();
                actual.parent = NONE;
                actual.rect = drag.bounds;
                actual.rect.x = 0.0;
                actual.rect.y = 0.0;
                actual.transform = Some(drag.matrix);
                actual.transform_in_motion = true;
                actual.unscrolled = true;
                actual
            };
            &projected
        } else {
            node
        };
        if node.boolean_suppressed {
            return;
        }
        if node.boolean.is_none() {
            self.slots.entry(node.key).or_default().boolean = None;
        }
        // Exact zero opacity makes the whole isolated subtree contribute
        // nothing. Its source, geometry and input owners remain untouched.
        if node.opacity == 0.0 {
            return;
        }
        let Some(mut origin) = self.place(node) else { return };
        // A key painted twice in one frame would share ids: the repeat is skipped.
        let slots = self.slots.entry(node.key).or_default();
        if slots.seen == self.serial {
            return;
        }
        slots.seen = self.serial;

        let effect = needs_own_layer(node);
        if effect {
            let ids = self.layer_ids(node.key, LayerSlot::Effect);
            let (matrix, transformed) = effect_matrix(node, origin);
            self.push_layer(ids, &matrix, transformed && node.transform_in_motion);
            if transformed {
                origin = Point64::default();
            }
            self.set_effects(node);
        }
        let shape = self.shape(node, origin);
        if let (true, Some(backdrop)) = (effect, node.backdrop) {
            self.set_backdrop(shape, backdrop);
        }
        let has_inner = node.image.is_some()
            || node.video.is_some()
            || node.vector.is_some()
            || node.canvas.is_some()
            || node.svg.is_some()
            || node.text.is_some()
            || node.frame.is_some()
            || node.first_child != NONE;
        let border = match &node.border {
            Some(b) if node.has_border() => {
                let alone = !has_inner && node.scrollbars.is_none();
                if b.placement == BorderPlacement::Inside && alone {
                    BorderPlan::WithFill
                } else {
                    BorderPlan::Separate
                }
            }
            _ => BorderPlan::None,
        };
        self.emit_fill(node, origin, shape, border == BorderPlan::WithFill);
        let clip = has_inner && (node.clipping || node.scroll.is_some());
        if clip {
            let ids = self.layer_ids(node.key, LayerSlot::Clip);
            self.push_layer(ids, &IDENTITY, false);
            self.set_clip(shape.rect, shape.radii);
        }
        self.open.push(OpenNode {
            node: index,
            key: node.key,
            origin,
            shape,
            effect,
            clip,
            segment_open: false,
            segments: 0,
            border,
        });
        if let Some(image) = node.image.and_then(|index| tree.image(index)) {
            self.emit_image(node.key, image, origin, PartSlot::Image);
        }
        if let Some(video) = node.video.and_then(|index| tree.image(index)) {
            self.emit_image(node.key, video, origin, PartSlot::Video);
        }
        if let Some(boolean) = &node.boolean {
            self.emit_boolean(node.key, boolean, origin);
        }
        if let Some(vector) = &node.vector {
            self.emit_vector(node.key, vector, origin, PartSlot::Vector);
        }
        if let Some(svg) = &node.svg {
            self.emit_svg(node.key, svg, origin);
        }
        if let Some(canvas) = &node.canvas {
            if node.scroll.is_some() && clip {
                self.open_segment(self.open.len().saturating_sub(1));
                self.emit_canvas(node.key, canvas, Point64::default());
            } else {
                self.emit_canvas(node.key, canvas, origin);
            }
        }
        if let Some(text) = &node.text {
            if node.scroll.is_some() && clip {
                self.open_segment(self.open.len().saturating_sub(1));
                self.emit_text(node.key, text, Point64::default());
            } else {
                self.emit_text(node.key, text, origin);
            }
        }
        if let Some(frame) = node.frame.and_then(|index| tree.frame(index)) {
            self.close_segment(self.open.len().saturating_sub(1));
            self.emit_frame(node.key, frame, origin);
        }
        self.steps.push(Step::Exit);
        self.steps.push(Step::Next(node.first_child));
    }

    fn emit_canvas(&mut self, key: u64, canvas: &super::canvas::Drawing, origin: Point64) {
        for (index, shape) in canvas.shapes.iter().enumerate() {
            if shape.opacity <= 0.0 {
                continue;
            }
            let isolated = shape.opacity != 1.0;
            if isolated {
                let ids = self.layer_ids(key, LayerSlot::Canvas(index));
                self.push_layer(ids, &IDENTITY, false);
                if let Some(layer) = self.stack.last_mut() {
                    layer.layer.opacity = f32_of(shape.opacity);
                }
            }
            match &shape.kind {
                Some(super::canvas::Kind::Path(vector)) => {
                    self.emit_vector(key, vector, origin, PartSlot::Canvas(index))
                }
                Some(super::canvas::Kind::Picture(image)) => {
                    self.emit_image(key, image, origin, PartSlot::Canvas(index))
                }
                Some(super::canvas::Kind::Label(label)) => self.emit_glyph_run(
                    key,
                    PartSlot::Canvas(index),
                    GlyphRun {
                        glyphs: &label.glyphs,
                        size: label.size,
                        baseline: label.baseline,
                        paint: &label.paint,
                        stroke: label.stroke.as_ref(),
                        paint_origin: label.paint_origin.offset(origin),
                    },
                    origin,
                ),
                None => {}
            }
            if isolated {
                self.pop_layer();
            }
        }
    }

    fn emit_vector(&mut self, key: u64, vector: &super::Vector, origin: Point64, slot: PartSlot) {
        use super::vectors::PathCommand;
        if vector.fill.is_none() && vector.stroke.is_none() {
            return;
        }
        let Some(bounds) = vector.geometry.bounds else { return };
        let at = vector.origin.offset(origin);
        let point = |p: Point64| frame_point(p.offset(at));
        let mut commands = Vec::with_capacity(vector.geometry.commands.len());
        for command in &vector.geometry.commands {
            commands.push(match *command {
                PathCommand::Move(p) => Command::Move(point(p)),
                PathCommand::Line(p) => Command::Line(point(p)),
                PathCommand::Quad(c, p) => Command::Quad(point(c), point(p)),
                PathCommand::Conic(c, p, weight) => Command::Conic(point(c), point(p), f32_of(weight)),
                PathCommand::Cubic(c, d, p) => Command::Cubic(point(c), point(d), point(p)),
                PathCommand::Close => Command::Close,
                PathCommand::Arc { .. } => continue, // Its exact rational segments follow the source marker.
            });
        }
        let paint_origin = Point64::new(at.x + bounds.x, at.y + bounds.y);
        let fill = vector.fill.as_ref().map(|p| frame_paint(p, paint_origin));
        let stroke = vector.stroke.as_ref().map(|s| frame::Stroke {
            paint: frame_paint(&s.paint, paint_origin),
            width: f32_of(s.width),
            cap: s.cap,
            join: s.join,
            miter: f32_of(s.miter),
            dash: s.dash.iter().map(|&d| f32_of(d)).collect(),
            offset: f32_of(s.offset),
        });
        // The control extrema are exact; the miter limit gives a conservative
        // real stroke damage reach. Renderer coverage still uses the path.
        let reach = vector.stroke.as_ref().map_or(0.0, |s| s.width * 0.5 * s.miter.max(2.0));
        let local = Aabb::of(bounds.offset(at)).expand(reach);
        let id = self.part_id(key, slot);
        self.emit(
            id,
            PartKind::Path(PathPart { commands, fill_rule: vector.winding, fill, stroke }),
            Some(local),
        );
    }

    fn emit_svg(&mut self, key: u64, source: &super::svg::SourcePaint, origin: Point64) {
        if source.content.width <= 0.0 || source.content.height <= 0.0 {
            return;
        }
        let mut matrix = source.matrix();
        matrix[2] += origin.x;
        matrix[5] += origin.y;
        let ids = self.layer_ids(key, LayerSlot::Svg(0));
        self.push_layer(ids, &matrix, false);
        if let Some(open) = self.stack.last_mut() {
            open.layer.clip = Some(frame::Clip {
                rect: frame_rect(source.document.view_box),
                radii: frame::Radii::default(),
            });
            open.clip = Some(Aabb::of(source.document.view_box));
        }
        let mut depth = 0usize;
        for (index, element) in source.document.elements.iter().enumerate() {
            while depth > element.depth {
                self.pop_layer();
                depth -= 1;
            }
            let ids = self.layer_ids(key, LayerSlot::Svg(index + 1));
            self.push_layer(ids, &element.matrix, false);
            depth += 1;
            if let Some(open) = self.stack.last_mut() {
                open.layer.opacity = f32_of(element.opacity);
                if let Some(clip) = element.clip {
                    open.layer.clip =
                        Some(frame::Clip { rect: frame_rect(clip), radii: frame::Radii::default() });
                    open.clip = Some(Aabb::of(clip));
                }
            }
            if let Some(path) = source.path(element) {
                self.emit_vector(key, &path, Point64::default(), PartSlot::Svg(index));
            }
        }
        while depth > 0 {
            self.pop_layer();
            depth -= 1;
        }
        self.pop_layer();
    }

    fn emit_frame(&mut self, key: u64, content: &super::frames::FrameContent, origin: Point64) {
        let frame = &content.frame;
        if !self.next_id.same(&frame.ids) {
            self.frame_errors.push((key, super::frames::CaptureError::Owner));
            return;
        }
        let references = super::frames::references(&frame.root);
        if let Some(id) = references.iter().find(|id| !frame.resources.contains_key(*id)) {
            self.frame_errors.push((key, super::frames::CaptureError::MissingResource(*id)));
            return;
        }
        for id in references {
            if self.frame_resources.insert(id, self.serial).is_none()
                && let Some(resource) = frame.resources.get(&id)
            {
                self.added.push((*resource.resource).clone());
            }
        }
        let slots = self.frame_slots.entry(key).or_default();
        if slots.viewport.layer == 0 {
            slots.viewport = LayerIds { layer: next(self.next_id), part: next(self.next_id) };
        }
        if slots.root == 0 {
            slots.root = next(self.next_id);
        }
        let (viewport, root_part) = (slots.viewport, slots.root);
        self.push_layer(viewport, &IDENTITY, false);
        let rect = content.rect.offset(origin);
        // The native source canvas and authored host content box both bound
        // the displayed viewport; environment overrides can make them differ.
        let clip = Rect64::new(
            rect.x,
            rect.y,
            rect.width.min(f64::from(frame.size.width) / frame.density),
            rect.height.min(f64::from(frame.size.height) / frame.density),
        );
        self.set_clip(clip, [(0.0, 0.0); 4]);
        let placement = [1.0 / frame.density, 0.0, rect.x, 0.0, 1.0 / frame.density, rect.y, 0.0, 0.0, 1.0];
        let transform = multiply(&placement, &frame.root.transform.map(f64::from));
        self.import_frame_layer(&frame.root, root_part, Some(transform), &frame.resources);
        self.pop_layer();
    }

    fn import_frame_layer(
        &mut self,
        source: &Layer,
        part: u64,
        transform: Option<Matrix>,
        resources: &super::frames::Catalogue,
    ) {
        enum Import<'a> {
            Enter(&'a Layer, u64, Option<Matrix>),
            Leaf(&'a Part),
            Leave,
        }
        let mut steps = vec![Import::Enter(source, part, transform)];
        while let Some(step) = steps.pop() {
            match step {
                Import::Enter(source, part, transform) => {
                    let matrix = transform.unwrap_or_else(|| source.transform.map(f64::from));
                    let matrix = sent_matrix(&matrix);
                    let parent = self.stack.last().map_or(0, |parent| parent.layer.id);
                    let record = self.records.layers.len();
                    self.records.layers.push(LayerRecord { id: source.id, parent, props: None, kept: false });
                    let layer = Layer {
                        id: source.id,
                        transform: frame_matrix(&matrix),
                        opacity: source.opacity,
                        blend: source.blend,
                        blur: source.blur,
                        filters: source.filters.clone(),
                        backdrop: source.backdrop,
                        clip: source.clip,
                        mask: source.mask.clone(),
                        parts: Vec::new(),
                    };
                    let clip = layer.clip.map(|clip| {
                        Aabb::of(Rect64::new(
                            f64::from(clip.rect.x),
                            f64::from(clip.rect.y),
                            f64::from(clip.rect.width),
                            f64::from(clip.rect.height),
                        ))
                    });
                    self.stack.push(Open {
                        layer,
                        part,
                        matrix,
                        snap: None,
                        clip,
                        blur: f64::from(source.blur),
                        record,
                    });
                    if let Some(backdrop) = source.backdrop {
                        let shape = Aabb::of(Rect64::new(
                            f64::from(backdrop.rect.x),
                            f64::from(backdrop.rect.y),
                            f64::from(backdrop.rect.width),
                            f64::from(backdrop.rect.height),
                        ));
                        let bounds = self.device(shape);
                        let reads = self.device(shape.expand(blur_reach(f64::from(backdrop.blur))));
                        self.records.parts.push(PartRecord {
                            id: source.id,
                            layer: source.id,
                            leaf: Leaf::Backdrop(backdrop),
                            bounds,
                            reads,
                        });
                    }
                    steps.push(Import::Leave);
                    steps.extend(source.parts.iter().rev().map(Import::Leaf));
                }
                Import::Leaf(part) => match &part.kind {
                    PartKind::Layer(layer) => steps.push(Import::Enter(layer, part.id, None)),
                    kind => self.emit(part.id, kind.clone(), super::frames::part_bounds(kind, resources)),
                },
                Import::Leave => self.pop_layer(),
            }
        }
    }

    fn emit_image(&mut self, key: u64, image: &super::images::Image, origin: Point64, slot: PartSlot) {
        if !image.dest.has_area() || !image.source.has_area() {
            return;
        }
        let resource = match &image.content {
            super::images::ImageContent::Pixels(pixels) => match self.images.get_mut(&pixels.key) {
                Some((id, used)) => {
                    *used = self.serial;
                    *id
                }
                None => {
                    let id = next(self.next_id);
                    self.added.push(Resource::Image(frame::ImageResource {
                        id,
                        width: pixels.width,
                        height: pixels.height,
                        pixels: pixels.pixels.clone(),
                    }));
                    self.images.insert(pixels.key, (id, self.serial));
                    id
                }
            },
            super::images::ImageContent::Media { id, width, height } => {
                let dimensions = (*width, *height);
                if self.media.get(id).is_none_or(|(previous, _)| *previous != dimensions) {
                    self.added.push(Resource::Media(frame::MediaResource {
                        id: *id,
                        width: *width,
                        height: *height,
                    }));
                }
                self.media.insert(*id, (dimensions, self.serial));
                *id
            }
        };
        let dest = image.dest.offset(origin);
        let id = self.part_id(key, slot);
        self.emit(
            id,
            PartKind::Image(frame::ImagePart {
                image: resource,
                source: frame_rect(image.source),
                dest: frame_rect(dest),
                sampling: image.sampling,
                addressing: image.addressing,
            }),
            Some(Aabb::of(dest)),
        );
    }

    /// The node's border-box origin in the layer it paints into, opening or
    /// closing its scroller parent's scroll layer as needed.
    fn place(&mut self, node: &NodeData) -> Option<Point64> {
        let at = Point64::new(node.rect.x, node.rect.y);
        if node.parent == NONE {
            return Some(at);
        }
        let index = self.open.len().checked_sub(1)?;
        let parent = self.open.get(index)?;
        if parent.node != node.parent {
            return None;
        }
        let origin = parent.origin;
        let scrolled = parent.clip && self.tree.node(node.parent).is_some_and(|p| p.scroll.is_some());
        if !scrolled {
            return Some(at.offset(origin));
        }
        if node.unscrolled {
            self.close_segment(index);
            Some(at.offset(origin))
        } else {
            self.open_segment(index);
            Some(at)
        }
    }

    fn exit(&mut self) {
        let Some(open) = self.open.pop() else { return };
        let node = self.tree.node(open.node);
        if open.segment_open {
            self.pop_layer();
        }
        if let Some(node) = node
            && let Some(bars) = &node.scrollbars
        {
            self.emit_scrollbars(node, bars, open.origin);
        }
        if open.clip {
            self.pop_layer();
        }
        if let (Some(node), BorderPlan::Separate) = (node, open.border) {
            self.emit_border(node, open.origin, open.shape);
        }
        if open.effect {
            self.pop_layer();
        }
    }

    /// Opens the next scroll layer of the scroller `self.open[index]`: world
    /// px → the scroller's layer, `p = origin + (w − offset) × zoom` (S2).
    fn open_segment(&mut self, index: usize) {
        let Some(open) = self.open.get(index) else { return };
        if open.segment_open {
            return;
        }
        let Some(scroll) = self.tree.node(open.node).and_then(|n| n.scroll) else { return };
        let (key, origin, segment) = (open.key, open.origin, open.segments);
        let matrix = scroll_matrix(origin, scroll);
        let ids = self.layer_ids(key, LayerSlot::Scroll(segment));
        self.push_layer(ids, &matrix, false);
        if let Some(open) = self.open.get_mut(index) {
            open.segment_open = true;
            open.segments += 1;
        }
    }

    fn close_segment(&mut self, index: usize) {
        let was_open =
            self.open.get_mut(index).is_some_and(|o| std::mem::replace(&mut o.segment_open, false));
        if was_open {
            self.pop_layer();
        }
    }

    fn part_id(&mut self, key: u64, slot: PartSlot) -> u64 {
        self.slots.entry(key).or_default().part(slot, self.next_id)
    }

    fn layer_ids(&mut self, key: u64, slot: LayerSlot) -> LayerIds {
        self.slots.entry(key).or_default().layer(slot, self.next_id)
    }

    fn push_layer(&mut self, ids: LayerIds, matrix: &Matrix, in_motion: bool) {
        let sent = sent_matrix(matrix);
        let (parent, parent_snap) = match self.stack.last() {
            Some(p) => (p.layer.id, p.snap),
            None => (0, Some(Snap::DEVICE)),
        };
        let snap = layer_snap(parent_snap, &sent, in_motion);
        let mut layer = Layer::plain(ids.layer);
        layer.transform = frame_matrix(matrix);
        let record = self.records.layers.len();
        self.records.layers.push(LayerRecord { id: ids.layer, parent, props: None, kept: false });
        self.stack.push(Open { layer, part: ids.part, matrix: sent, snap, clip: None, blur: 0.0, record });
    }

    /// Closes the top layer into its parent; an empty layer is left out.
    fn pop_layer(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        let Some(open) = self.stack.pop() else { return };
        let kept = !open.layer.parts.is_empty() || open.layer.backdrop.is_some();
        if let Some(record) = self.records.layers.get_mut(open.record) {
            record.props = Some(LayerProps::of(&open.layer));
            record.kept = kept;
        }
        if let (true, Some(parent)) = (kept, self.stack.last_mut()) {
            parent.layer.parts.push(Part { id: open.part, kind: PartKind::Layer(Box::new(open.layer)) });
        }
    }

    fn set_effects(&mut self, node: &NodeData) {
        let filters = self
            .tree
            .filters(node.filters)
            .iter()
            .map(|f| frame::Filter { kind: f.kind, amount: f32_of(f.amount) })
            .collect();
        if let Some(top) = self.stack.last_mut() {
            top.layer.opacity = f32_of(node.opacity);
            top.layer.blend = node.blend;
            top.layer.blur = f32_of(node.blur);
            top.layer.filters = filters;
            top.blur = as_sent(node.blur);
        }
    }

    fn set_clip(&mut self, rect: Rect64, radii: [(f64, f64); 4]) {
        if let Some(top) = self.stack.last_mut() {
            top.layer.clip = Some(Clip { rect: frame_rect(rect), radii: frame_radii(radii) });
            top.clip = Some(Aabb::of(rect));
        }
    }

    /// The backdrop fills the box shape (PA7). It is recorded like a part so
    /// that damage behind it reaches it.
    fn set_backdrop(&mut self, shape: Shape, backdrop: Backdrop) {
        let value = frame::Backdrop {
            rect: frame_rect(shape.rect),
            radii: frame_radii(shape.radii),
            blur: f32_of(backdrop.blur),
            saturation: f32_of(backdrop.saturation),
        };
        let bounds = self.device(Aabb::of(shape.rect));
        let reads = self.device(Aabb::of(shape.rect).expand(blur_reach(backdrop.blur)));
        let Some(top) = self.stack.last_mut() else { return };
        top.layer.backdrop = Some(value);
        let id = top.layer.id;
        self.records.parts.push(PartRecord { id, layer: id, leaf: Leaf::Backdrop(value), bounds, reads });
    }

    /// Device px covered by `local` (top layer space) after every clip, blur
    /// and transform up to the window.
    fn device(&self, local: Aabb) -> Option<IRect> {
        let mut b = local;
        for open in self.stack.iter().rev() {
            if let Some(clip) = open.clip {
                b = b.intersect(clip)?;
            }
            if open.blur > 0.0 {
                b = b.expand(blur_reach(open.blur));
            }
            b = b.transform(&open.matrix);
        }
        IRect::covering(b, self.width, self.height)
    }

    fn emit(&mut self, id: u64, kind: PartKind, local: Option<Aabb>) {
        if self.previewing
            && let Some(mut b) = local
        {
            for (index, open) in self.stack.iter().enumerate().rev() {
                if let Some(clip) = open.clip {
                    let Some(clipped) = b.intersect(clip) else { break };
                    b = clipped;
                }
                if open.blur > 0.0 {
                    b = b.expand(blur_reach(open.blur));
                }
                let matrix = if index == 0 {
                    self.preview_matrix.as_ref().unwrap_or(&open.matrix)
                } else {
                    &open.matrix
                };
                b = b.transform(matrix);
                if index == 0 {
                    *self.preview_bounds = Some(Aabb::union_opt(*self.preview_bounds, b));
                }
            }
        }
        let bounds = local.and_then(|b| self.device(b));
        let Some(top) = self.stack.last_mut() else { return };
        self.records.parts.push(PartRecord {
            id,
            layer: top.layer.id,
            leaf: Leaf::Part(kind.clone()),
            bounds,
            reads: None,
        });
        top.layer.parts.push(Part { id, kind });
    }

    fn snap(&self) -> Option<Snap> {
        self.stack.last().and_then(|o| o.snap)
    }

    fn snap_rect(&self, r: Rect64) -> Rect64 {
        match self.snap() {
            Some(s) => s.rect(r),
            None => r,
        }
    }

    fn baseline(&self, y: f64) -> f64 {
        match self.snap() {
            Some(s) => s.y(y),
            None => y,
        }
    }

    fn shape(&self, node: &NodeData, origin: Point64) -> Shape {
        let rect = shape_rect(node, origin, self.snap());
        Shape { rect, radii: fit_radii(rect.width, rect.height, node.radii.map(|r| (r, r))) }
    }

    fn frame_borders(&self, border: &Border, origin: Point64) -> Borders {
        let paint = frame_paint(&border.paint, origin);
        let snap = self.snap();
        let side = |w: f64| frame::Border {
            width: f32_of(match snap {
                Some(s) => s.width(w),
                None => w,
            }),
            paint: paint.clone(),
            style: border.style,
        };
        let w = border.widths;
        Borders { top: side(w.top), right: side(w.right), bottom: side(w.bottom), left: side(w.left) }
    }

    /// PA9 steps 1 and 3–6: outer shadows, fill colour, gradient, inset
    /// shadows. A rect part paints outer shadows, fill, inset shadows and
    /// borders in that order, so the inset shadows ride on the last fill.
    fn emit_fill(&mut self, node: &NodeData, origin: Point64, shape: Shape, with_border: bool) {
        let tree = self.tree;
        let image = node.fill_image.and_then(|index| tree.image(index));
        let shadows = tree.shadows(node.shadows);
        let gradient = node.fill_gradient.as_ref();
        let color = node.fill_color.filter(|c| c.a > 0);
        let mut first: Vec<frame::Shadow> = shadows.iter().filter(|s| !s.inset).map(frame_shadow).collect();
        let mut inset: Vec<frame::Shadow> = shadows.iter().filter(|s| s.inset).map(frame_shadow).collect();
        let mut local = Aabb::of(shape.rect);
        for s in shadows.iter().filter(|s| !s.inset) {
            local = local.union(outer_shadow_reach(shape.rect, s));
        }
        let paints_inside = shape.rect.has_area();
        let border = node.border.as_ref().filter(|_| with_border);

        let mut first_border = Borders::none();
        let mut first_paints = !first.is_empty();
        if gradient.is_none() && image.is_none() {
            first.extend(inset.iter().copied());
            if let Some(b) = border {
                first_border = self.frame_borders(b, origin);
            }
            first_paints |= paints_inside && (color.is_some() || !inset.is_empty() || border.is_some());
        } else {
            first_paints |= paints_inside && color.is_some();
        }
        if first_paints {
            let id = self.part_id(node.key, PartSlot::Fill);
            let part = RectPart {
                bounds: frame_rect(shape.rect),
                radii: frame_radii(shape.radii),
                fill: color.map(frame::Paint::Solid),
                borders: first_border,
                shadows: first,
            };
            self.emit(id, PartKind::Rect(part), Some(local));
        }
        if let (Some(g), true) = (gradient, paints_inside) {
            let borders = match border.filter(|_| image.is_none()) {
                Some(b) => self.frame_borders(b, origin),
                None => Borders::none(),
            };
            let id = self.part_id(node.key, PartSlot::Gradient);
            let part = RectPart {
                bounds: frame_rect(shape.rect),
                radii: frame_radii(shape.radii),
                fill: Some(frame::Paint::Gradient(frame_gradient(g, origin))),
                borders,
                shadows: if image.is_some() { Vec::new() } else { std::mem::take(&mut inset) },
            };
            self.emit(id, PartKind::Rect(part), Some(Aabb::of(shape.rect)));
        }
        if let (Some(image), true) = (image, paints_inside) {
            let ids = self.layer_ids(node.key, LayerSlot::FillImage);
            self.push_layer(ids, &IDENTITY, false);
            self.set_clip(shape.rect, shape.radii);
            self.emit_image(node.key, image, origin, PartSlot::FillImage);
            self.pop_layer();
            if !inset.is_empty() || border.is_some() {
                let borders = match border {
                    Some(border) => self.frame_borders(border, origin),
                    None => Borders::none(),
                };
                let id = self.part_id(node.key, PartSlot::FillInset);
                self.emit(
                    id,
                    PartKind::Rect(RectPart {
                        bounds: frame_rect(shape.rect),
                        radii: frame_radii(shape.radii),
                        fill: None,
                        borders,
                        shadows: inset,
                    }),
                    Some(Aabb::of(shape.rect)),
                );
            }
        }
    }

    /// PA4: a border band as its own rect part whose bounds are the band's
    /// outer contour (09 §3.3 item 2).
    fn emit_border(&mut self, node: &NodeData, origin: Point64, shape: Shape) {
        let Some(border) = &node.border else { return };
        let (rect, radii) = match border.placement {
            BorderPlacement::Inside => (shape.rect, shape.radii),
            BorderPlacement::Center | BorderPlacement::Outside => {
                let k = if border.placement == BorderPlacement::Center { 0.5 } else { 1.0 };
                let w = border.widths;
                let outer = Rect64::new(
                    origin.x - w.left * k,
                    origin.y - w.top * k,
                    node.rect.width + (w.left + w.right) * k,
                    node.rect.height + (w.top + w.bottom) * k,
                );
                let rect = self.snap_rect(outer);
                // The band follows the shape: rounded corners grow, square ones stay square.
                let grow = |(rx, ry): (f64, f64), horizontal: f64, vertical: f64| {
                    if rx > 0.0 || ry > 0.0 { (rx + horizontal * k, ry + vertical * k) } else { (0.0, 0.0) }
                };
                let [tl, tr, br, bl] = shape.radii;
                let grown = [
                    grow(tl, w.left, w.top),
                    grow(tr, w.right, w.top),
                    grow(br, w.right, w.bottom),
                    grow(bl, w.left, w.bottom),
                ];
                (rect, fit_radii(rect.width, rect.height, grown))
            }
        };
        if !rect.has_area() {
            return;
        }
        let borders = self.frame_borders(border, origin);
        let id = self.part_id(node.key, PartSlot::Border);
        let part = RectPart {
            bounds: frame_rect(rect),
            radii: frame_radii(radii),
            fill: None,
            borders,
            shadows: Vec::new(),
        };
        self.emit(id, PartKind::Rect(part), Some(Aabb::of(rect)));
    }

    /// A solid, snapped rect part: run backgrounds, selection, caret, thumbs.
    fn emit_highlight(
        &mut self,
        key: u64,
        slot: PartSlot,
        rect: Rect64,
        color: Rgba8,
        radii: [(f64, f64); 4],
    ) {
        if color.a == 0 {
            return;
        }
        let rect = self.snap_rect(rect);
        if !rect.has_area() {
            return;
        }
        let radii = fit_radii(rect.width, rect.height, radii);
        let id = self.part_id(key, slot);
        let part = RectPart {
            bounds: frame_rect(rect),
            radii: frame_radii(radii),
            fill: Some(frame::Paint::Solid(color)),
            borders: Borders::none(),
            shadows: Vec::new(),
        };
        self.emit(id, PartKind::Rect(part), Some(Aabb::of(rect)));
    }

    /// PA9 step 7 for text: backgrounds and selection behind the glyphs,
    /// decorations above them (TX7), the caret on top.
    fn emit_text(&mut self, key: u64, text: &TextData, origin: Point64) {
        let tree = self.tree;
        let clipped = match text.clip {
            Some(clip) => {
                let ids = self.layer_ids(key, LayerSlot::TextClip);
                self.push_layer(ids, &IDENTITY, false);
                let rect = self.snap_rect(clip.offset(origin));
                self.set_clip(rect, [(0.0, 0.0); 4]);
                true
            }
            None => false,
        };
        let square = [(0.0, 0.0); 4];
        for (i, h) in tree.highlights(text.backgrounds).iter().enumerate() {
            self.emit_highlight(key, PartSlot::Background(i), h.rect.offset(origin), h.color, square);
        }
        for (i, r) in tree.rects(text.selection).iter().enumerate() {
            self.emit_highlight(key, PartSlot::Selection(i), r.offset(origin), text.selection_color, square);
        }
        let runs = tree.runs(text.runs);
        for (i, run) in runs.iter().enumerate() {
            self.emit_run(key, i, run, origin);
        }
        let mut index = 0;
        for run in runs {
            let baseline = self.baseline(origin.y + run.baseline);
            for decoration in tree.decorations(run.decorations) {
                self.emit_decoration(key, index, decoration, origin.x, baseline);
                index += 1;
            }
        }
        if let Some(caret) = text.caret {
            self.emit_highlight(key, PartSlot::Caret, caret.rect.offset(origin), caret.color, square);
        }
        if clipped {
            self.pop_layer();
        }
        self.queue_touch_handles(key, text.touch_handles, text.touch_carets, origin, text.clip);
    }

    fn queue_touch_handles(
        &mut self,
        key: u64,
        handles: Span,
        carets: Span,
        origin: Point64,
        caret_clip: Option<Rect64>,
    ) {
        if [handles, carets]
            .into_iter()
            .all(|marks| self.tree.highlights(marks).iter().all(|h| h.color.a == 0 || !h.rect.has_area()))
        {
            return;
        }
        let index = self.interaction_count;
        self.interaction_count += 1;
        if self.interactions.len() <= index {
            self.interactions.push(Interaction::default());
        }
        let interaction = &mut self.interactions[index];
        interaction.key = key;
        interaction.handles = handles;
        interaction.carets = carets;
        interaction.origin = origin;
        interaction.caret_clip = caret_clip;
        interaction.scopes.resize_with(self.stack.len().saturating_sub(1), InteractionScope::default);
        for (scope, open) in interaction.scopes.iter_mut().zip(self.stack.iter().skip(1)) {
            scope.matrix = open.matrix;
            scope.snap = open.snap;
            scope.clip = open.clip;
            scope.opacity = open.layer.opacity;
            scope.blend = open.layer.blend;
            scope.blur = open.layer.blur;
            scope.filters.clone_from(&open.layer.filters);
            scope.shape = open.layer.clip;
        }
    }

    fn emit_interactions(&mut self) {
        if self.interaction_count == 0 {
            return;
        }
        if self.interaction.layer == 0 {
            self.interaction.layer = next(self.next_id);
            self.interaction.part = next(self.next_id);
        }
        let tree = self.tree;
        self.push_layer(*self.interaction, &IDENTITY, false);
        for index in 0..self.interaction_count {
            let interaction = &self.interactions[index];
            let (key, handles, carets, origin, caret_clip, depth) = (
                interaction.key,
                interaction.handles,
                interaction.carets,
                interaction.origin,
                interaction.caret_clip,
                interaction.scopes.len(),
            );
            for slot in 0..depth {
                let ids = self.layer_ids(key, LayerSlot::TouchScope(slot));
                let matrix = self.interactions[index].scopes[slot].matrix;
                self.push_layer(ids, &matrix, false);
                let scope = &self.interactions[index].scopes[slot];
                if let Some(top) = self.stack.last_mut() {
                    top.snap = scope.snap;
                    top.clip = scope.clip;
                    top.blur = f64::from(scope.blur);
                    top.layer.opacity = scope.opacity;
                    top.layer.blend = scope.blend;
                    top.layer.blur = scope.blur;
                    top.layer.filters.clone_from(&scope.filters);
                    top.layer.clip = scope.shape;
                }
            }
            if !carets.is_empty() {
                if let Some(clip) = caret_clip {
                    let ids = self.layer_ids(key, LayerSlot::TouchCaretClip);
                    self.push_layer(ids, &IDENTITY, false);
                    let rect = self.snap_rect(clip.offset(origin));
                    self.set_clip(rect, [(0.0, 0.0); 4]);
                }
                for (i, caret) in tree.highlights(carets).iter().enumerate() {
                    self.emit_highlight(
                        key,
                        PartSlot::TouchCaret(i),
                        caret.rect.offset(origin),
                        caret.color,
                        [(0.0, 0.0); 4],
                    );
                }
                if caret_clip.is_some() {
                    self.pop_layer();
                }
            }
            self.emit_touch_handles(key, tree.highlights(handles));
            for _ in 0..depth {
                self.pop_layer();
            }
        }
        self.pop_layer();
    }

    fn emit_touch_handles(&mut self, key: u64, handles: &[super::tree::Highlight]) {
        if handles.iter().all(|h| h.color.a == 0 || !h.rect.has_area()) {
            return;
        }
        let Some(root) = self.stack.first() else { return };
        let (viewport, snap) = (root.matrix, root.snap);
        let local = self.stack.iter().fold(IDENTITY, |m, open| multiply(&m, &open.matrix));
        let Some(into) = inverse(&local) else { return };
        let ids = self.layer_ids(key, LayerSlot::TouchHandles);
        self.push_layer(ids, &multiply(&into, &viewport), false);
        if let Some(top) = self.stack.last_mut() {
            top.snap = snap;
        }
        for (i, handle) in handles.iter().enumerate() {
            let r = handle.rect.width / 2.0;
            self.emit_highlight(key, PartSlot::TouchHandle(i), handle.rect, handle.color, [(r, r); 4]);
        }
        self.pop_layer();
    }

    fn emit_run(&mut self, key: u64, index: usize, run: &RunData, origin: Point64) {
        self.emit_glyph_run(
            key,
            PartSlot::Run(index),
            GlyphRun {
                glyphs: self.tree.glyphs(run.glyphs),
                size: run.size,
                baseline: run.baseline,
                paint: &run.paint,
                stroke: run.stroke.as_ref(),
                paint_origin: origin,
            },
            origin,
        );
    }

    fn emit_glyph_run(&mut self, key: u64, slot: PartSlot, run: GlyphRun<'_>, origin: Point64) {
        let GlyphRun { glyphs, size, baseline: baseline_y, paint, stroke, paint_origin } = run;
        if size <= 0.0 || glyphs.is_empty() {
            return;
        }
        let baseline = self.baseline(origin.y + baseline_y);
        let mut positioned = Vec::with_capacity(glyphs.len());
        let mut local: Option<Aabb> = None;
        for g in glyphs {
            let mut at = Use {
                serial: self.serial,
                next_id: self.next_id,
                source: &mut *self.source,
                added: &mut self.added,
            };
            let (id, em) = self.glyphs.resolve(g.face, g.glyph, g.mirrored, &mut at);
            let x = origin.x + g.x;
            let y = baseline + g.dy;
            positioned.push(PositionedGlyph { glyph: id, x: f32_of(x), y: f32_of(y) });
            if let Some(em) = em {
                let s = size;
                let b = Aabb { x0: x + em.x0 * s, y0: y + em.y0 * s, x1: x + em.x1 * s, y1: y + em.y1 * s };
                local = Some(Aabb::union_opt(local, b));
            }
        }
        let stroke = stroke.filter(|s| s.width > 0.0);
        if let (Some(s), Some(b)) = (stroke, local) {
            // A centred stroke with miter joins (limit 4) reaches 2 × width out.
            local = Some(b.expand(2.0 * s.width));
        }
        let part = TextPart {
            glyphs: positioned,
            size: f32_of(size),
            paint: frame_paint(paint, paint_origin),
            stroke: stroke.map(|s| frame::TextStroke {
                paint: frame_paint(&s.paint, paint_origin),
                width: f32_of(s.width),
            }),
        };
        let id = self.part_id(key, slot);
        self.emit(id, PartKind::Text(part), local);
    }

    /// A decoration is a filled rectangle path (09 §3.3 item 3).
    fn emit_decoration(&mut self, key: u64, index: usize, d: &Decoration, origin_x: f64, baseline: f64) {
        if !(d.width > 0.0 && d.thickness > 0.0) || d.color.a == 0 {
            return;
        }
        let (x0, y0) = (origin_x + d.x, baseline + d.offset);
        let (x1, y1) = (x0 + d.width, y0 + d.thickness);
        let p = |x: f64, y: f64| frame_point(Point64::new(x, y));
        let part = PathPart {
            commands: vec![
                Command::Move(p(x0, y0)),
                Command::Line(p(x1, y0)),
                Command::Line(p(x1, y1)),
                Command::Line(p(x0, y1)),
                Command::Close,
            ],
            fill_rule: FillRule::NonZero,
            fill: Some(frame::Paint::Solid(d.color)),
            stroke: None,
        };
        let id = self.part_id(key, PartSlot::Decoration(index));
        self.emit(id, PartKind::Path(part), Some(Aabb { x0, y0, x1, y1 }));
    }

    /// S12: thumbs with round ends, faded by the runtime's opacity.
    fn emit_scrollbars(&mut self, node: &NodeData, bars: &Scrollbars, origin: Point64) {
        let geometry = scrollbar_geometry(node.rect.width, node.rect.height, bars);
        let axes = [(bars.vertical, PartSlot::VerticalBar), (bars.horizontal, PartSlot::HorizontalBar)];
        let r = bars.thickness / 2.0;
        for (g, (axis, slot)) in geometry.iter().zip(axes) {
            let (Some(g), Some(axis)) = (g, axis) else { continue };
            let alpha = round_half_up(f64::from(bars.color.a) * axis.opacity).clamp(0.0, 255.0) as u8;
            let color = Rgba8 { a: alpha, ..bars.color };
            self.emit_highlight(node.key, slot, g.thumb.offset(origin), color, [(r, r); 4]);
        }
    }
}

/// Shared actual Frame geometry operations, used by the painter and its
/// one-source last-painted-box query. No layout/readout is changed.
fn effect_matrix(node: &NodeData, origin: Point64) -> (Matrix, bool) {
    match node.transform.filter(|m| has_transform(m, node.transform_in_motion)) {
        Some(transform) => (multiply(&translation(origin), &transform), true),
        None => (IDENTITY, false),
    }
}

fn scroll_matrix(origin: Point64, scroll: super::Scroll) -> Matrix {
    let z = scroll.zoom;
    [z, 0.0, origin.x - scroll.offset.x * z, 0.0, z, origin.y - scroll.offset.y * z, 0.0, 0.0, 1.0]
}

fn layer_snap(parent: Option<Snap>, matrix: &Matrix, in_motion: bool) -> Option<Snap> {
    if in_motion { None } else { parent.and_then(|s| s.then(&sent_matrix(matrix))) }
}

fn shape_rect(node: &NodeData, origin: Point64, snap: Option<Snap>) -> Rect64 {
    let rect = Rect64::new(origin.x, origin.y, node.rect.width, node.rect.height);
    match snap {
        Some(snap) => snap.rect(rect),
        None => rect,
    }
}

/// PA10: the thing needs a layer of its own for these (clipping gets a
/// separate clip layer so that it never clips the thing's own shadows and
/// border).
fn needs_own_layer(node: &NodeData) -> bool {
    node.opacity < 1.0
        || node.blur > 0.0
        || node.backdrop.is_some()
        || node.blend != frame::Blend::Normal
        || !node.filters.is_empty()
        || node.transform.is_some_and(|m| has_transform(&m, node.transform_in_motion))
}

/// A transform in motion keeps its layer even while it passes through the
/// identity, so the layer does not come and go during the animation.
fn has_transform(m: &Matrix, in_motion: bool) -> bool {
    *m != IDENTITY || in_motion
}

fn outer_shadow_reach(rect: Rect64, s: &Shadow) -> Aabb {
    let reach = s.spread + if s.blur > 0.0 { blur_reach(s.blur) } else { 0.0 };
    Aabb::of(rect.offset(Point64::new(s.x, s.y))).expand(reach)
}

fn frame_shadow(s: &Shadow) -> frame::Shadow {
    frame::Shadow {
        x: f32_of(s.x),
        y: f32_of(s.y),
        blur: f32_of(s.blur),
        spread: f32_of(s.spread),
        color: s.color,
        inset: s.inset,
    }
}

fn frame_paint(paint: &Paint, origin: Point64) -> frame::Paint {
    match paint {
        Paint::Solid(c) => frame::Paint::Solid(*c),
        Paint::Gradient(g) => frame::Paint::Gradient(frame_gradient(g, origin)),
    }
}

/// Gradient geometry moves from node-local px into the layer (09 §3.2 item 13).
fn frame_gradient(g: &Gradient, origin: Point64) -> frame::Gradient {
    let kind = match g.kind {
        GradientKind::Linear { from, to } => frame::GradientKind::Linear {
            from: frame_point(from.offset(origin)),
            to: frame_point(to.offset(origin)),
        },
        GradientKind::Radial { center, radius } => {
            frame::GradientKind::Radial { center: frame_point(center.offset(origin)), radius: f32_of(radius) }
        }
        GradientKind::Angular { center, start } => {
            frame::GradientKind::Angular { center: frame_point(center.offset(origin)), start: f32_of(start) }
        }
    };
    let stops = g.stops.iter().map(|s| frame::GradientStop { at: f32_of(s.at), color: s.color }).collect();
    frame::Gradient { stops, kind }
}
