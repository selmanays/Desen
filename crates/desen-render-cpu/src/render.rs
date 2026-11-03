//! Frame traversal: layers, parts and damage.
//!
//! The layer tree is walked without recursion, so a frame of any depth is
//! painted whole (09 §3.2 item 6) on any stack.

use crate::blur::{self, BlurScratch};

#[path = "effects.rs"]
mod effects;
use crate::border::Pattern;
use crate::composite::{Opaque, Surface, apply_alpha_mask, composite_layer, fill_box, fill_mask};
use crate::geom::{Mat3, PixelRect};
use crate::glyph::{self, Entry, Glyph, GlyphCache, GlyphKey, Outline, Shape};
use crate::paint::{Px, Shader, premultiply};
use crate::path::{self, Flattener, Radii};
use crate::raster::{Mask, Rasterizer, unit_to_u8};
use crate::region::{RegionScratch, damage_region};
use crate::{MAX_SIDE, RenderError, RenderReport, Skipped};
use desen_frame::{
    Blend, BorderStyle, Clip, Command, FillRule, Frame, ImagePart, ImageResource, Layer, LayerColor, Paint,
    PartKind, PathPart, RectPart, Resource, Sampling, Shadow, Size, TextPart,
};
use std::collections::BTreeMap;

#[path = "image_area.rs"]
mod image_area;

#[path = "media.rs"]
mod media;
pub use media::MediaError;

#[path = "capture.rs"]
mod capture;
pub use capture::LayerSnapshot;

#[cfg(test)]
thread_local! {
    static PART_DISPATCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_part_dispatches() -> usize {
    PART_DISPATCHES.with(|count| count.replace(0))
}

/// Bounds and accumulated transforms belong to this frame, independent of
/// its damage regions. A bound is known only when culling cannot suppress
/// diagnostics; every uncertain part keeps the complete painting path.
#[derive(Default)]
struct Preparation {
    layers: Vec<PreparedLayer>,
    parts: Vec<PreparedPart>,
}

struct PreparedLayer {
    m: Mat3,
    first: usize,
    len: usize,
    mask: Option<usize>,
    bounds: Option<PixelRect>,
}

struct PreparedPart {
    child: Option<usize>,
    bounds: Option<PixelRect>,
}

enum Attach {
    Root,
    Part(usize),
    Mask(usize),
}

impl Preparation {
    fn new(root: &Layer, glyphs: &BTreeMap<u64, Glyph>) -> Self {
        let mut result = Self::default();
        let mut pending = vec![(root, Mat3::IDENTITY, Attach::Root)];
        while let Some((layer, parent, attach)) = pending.pop() {
            let index = result.layers.len();
            match attach {
                Attach::Root => {}
                Attach::Part(part) => result.parts[part].child = Some(index),
                Attach::Mask(parent) => result.layers[parent].mask = Some(index),
            }
            let m = parent.mul(&Mat3::from_frame(&layer.transform));
            let first = result.parts.len();
            result.parts.extend(
                layer
                    .parts
                    .iter()
                    .map(|part| PreparedPart { child: None, bounds: part_bounds(&part.kind, &m, glyphs) }),
            );
            // Effects and clips retain their original opening, diagnostic
            // and compositing steps; only a plain subtree can be skipped.
            let plain = m.is_finite()
                && layer.opacity == 1.0
                && layer.blend == Blend::Normal
                && layer.blur == 0.0
                && layer.filters.is_empty()
                && layer.backdrop.is_none()
                && layer.clip.is_none()
                && layer.mask.is_none();
            result.layers.push(PreparedLayer {
                m,
                first,
                len: layer.parts.len(),
                mask: None,
                bounds: plain.then_some(PixelRect::EMPTY),
            });
            if let Some(mask) = layer.mask.as_deref() {
                pending.push((mask, m, Attach::Mask(index)));
            }
            for (offset, part) in layer.parts.iter().enumerate().rev() {
                if let PartKind::Layer(child) = &part.kind {
                    pending.push((child, m, Attach::Part(first + offset)));
                }
            }
        }
        // Every child was appended after its parent. Reverse order merges
        // whole plain subtrees without recursion, including very deep trees.
        for index in (0..result.layers.len()).rev() {
            let layer = &result.layers[index];
            if layer.bounds.is_none() {
                continue;
            }
            let bounds = result.parts[layer.first..layer.first + layer.len].iter().try_fold(
                PixelRect::EMPTY,
                |bounds, part| {
                    let next = match part.child {
                        Some(child) => result.layers[child].bounds,
                        None => part.bounds,
                    };
                    next.map(|next| bounds.union(&next))
                },
            );
            result.layers[index].bounds = bounds;
        }
        result
    }
}

fn part_bounds(kind: &PartKind, m: &Mat3, glyphs: &BTreeMap<u64, Glyph>) -> Option<PixelRect> {
    if !m.is_finite() {
        return None;
    }
    match kind {
        PartKind::Rect(rect) if rect.shadows.is_empty() => {
            // Invalid geometry still reaches the painter's diagnostics.
            let bounds = finite_rect(&rect.bounds)?;
            if rect.radii.iter().any(|r| !r.x.is_finite() || !r.y.is_finite()) {
                return None;
            }
            m.box_bounds(bounds).map(|bounds| bounds.outset(1))
        }
        PartKind::Path(path) if path.stroke.is_none() => {
            m.box_bounds(path::command_bounds(&path.commands)?).map(|bounds| bounds.outset(1))
        }
        PartKind::Text(text) if text.stroke.is_none() && text.size.is_finite() && text.size > 0.0 => {
            let size = f64::from(text.size);
            let mut bounds = PixelRect::EMPTY;
            for placed in &text.glyphs {
                if !placed.x.is_finite() || !placed.y.is_finite() {
                    return None;
                }
                let glyph = glyphs.get(&placed.glyph)?;
                let shapes = match glyph.resource.color_layers.as_deref() {
                    Some(layers) if !layers.is_empty() => glyph.layers.as_slice(),
                    _ => std::slice::from_ref(&glyph.outline),
                };
                for shape in shapes {
                    let em = match shape {
                        Shape::Empty => continue,
                        Shape::NonFinite => return None,
                        Shape::Box(em) => em,
                    };
                    let (x, y) = (f64::from(placed.x), f64::from(placed.y));
                    let device = m.box_bounds([
                        x + em[0] * size,
                        y + em[1] * size,
                        x + em[2] * size,
                        y + em[3] * size,
                    ])?;
                    // Match the glyph cache's existing rounding allowance.
                    bounds = bounds.union(&device.outset(1));
                }
            }
            Some(bounds)
        }
        _ => None,
    }
}

/// Paints frames into premultiplied RGBA8 buffers.
///
/// The renderer assumes the buffer passed to [`Renderer::render`] still holds
/// the previous frame it painted, and repaints only the frame's damage. The
/// first frame, a frame whose size changed and the first frame after
/// [`Renderer::invalidate`] or an error repaint everything. Repainted pixels
/// start transparent.
#[derive(Debug, Default)]
pub struct Renderer {
    glyphs: BTreeMap<u64, Glyph>,
    images: BTreeMap<u64, ImageResource>,
    media: BTreeMap<u64, Size>,
    cache: GlyphCache,
    last_size: Option<Size>,
    frame_rect: PixelRect,
    sample_rect: PixelRect,
    effects: effects::Scratch,
    flattener: Flattener,
    raster: Rasterizer,
    masks: Vec<Mask>,
    surfaces: Vec<Vec<u8>>,
    colors: Vec<Px>,
    damage: Vec<PixelRect>,
    /// Disjoint proved regions clipped to `frame_rect`, from the last repaint.
    opaque: Vec<PixelRect>,
    columns: Vec<f64>,
    coverage: Vec<u8>,
    region: RegionScratch,
    blur: BlurScratch,
    skipped: Skipped,
    capture: Option<Box<capture::Request>>,
    #[cfg(test)]
    unprepared: bool,
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer::default()
    }

    #[cfg(test)]
    pub(crate) fn without_preparation() -> Renderer {
        Renderer { unprepared: true, ..Renderer::default() }
    }

    /// Makes the next frame repaint everything, for example after the
    /// caller's buffer lost its content.
    pub fn invalidate(&mut self) {
        self.last_size = None;
        self.opaque.clear();
    }

    /// Whether every pixel in a region repainted by the last render is known fully opaque.
    pub fn pixels_opaque(&self, rect: PixelRect) -> bool {
        if rect.is_empty() || !self.frame_rect.contains_rect(&rect) {
            return false;
        }
        // The proved rectangles are disjoint, so intersections count each
        // queried pixel at most once. Frame bounds keep the exact area in
        // range even on 32-bit targets.
        self.opaque.iter().map(|opaque| opaque.intersect(&rect).area()).sum::<usize>() == rect.area()
    }

    /// Glyph resources currently held.
    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// Applies the frame's resources and paints its damage into `pixels`
    /// (premultiplied RGBA8, row-major, `frame.size`).
    pub fn render(&mut self, frame: &Frame, pixels: &mut [u8]) -> Result<RenderReport, RenderError> {
        self.skipped = Skipped::NONE;
        self.opaque.clear();
        for resource in &frame.resources.add {
            media::register(self, resource);
            self.add_resource(resource);
        }
        let result = self.paint_frame(frame, pixels);
        let result = if result.is_err() && self.capture.is_some() {
            // Failure of an optional expanded capture surface must not lose
            // an otherwise drawable window. Reuse this same painter before
            // retiring resources; additions/removals are consumed only once.
            if let Some(request) = self.capture.take()
                && let Some(previous) = request.sample
            {
                self.sample_rect = previous;
            }
            self.last_size = None;
            self.skipped = Skipped::NONE;
            self.opaque.clear();
            self.paint_frame(frame, pixels)
        } else {
            result
        };
        for id in &frame.resources.remove {
            self.images.remove(id);
            self.media.remove(id);
            self.glyphs.remove(id);
            self.cache.remove_glyph(*id);
        }
        if result.is_err() {
            self.last_size = None;
        }
        result
    }

    fn add_resource(&mut self, resource: &Resource) {
        match resource {
            Resource::Glyph(g) => {
                self.cache.remove_glyph(g.id);
                self.glyphs.insert(g.id, Glyph::new(g.clone()));
            }
            Resource::Image(image) => {
                let expected =
                    (image.width as usize).checked_mul(image.height as usize).and_then(|n| n.checked_mul(4));
                if image.width > 0 && image.height > 0 && expected == Some(image.pixels.len()) {
                    self.images.insert(image.id, image.clone());
                } else {
                    self.images.remove(&image.id);
                    self.skipped.insert(Skipped::IMAGE);
                }
            }
            Resource::Media(_) => {}
        }
    }

    fn paint_frame(&mut self, frame: &Frame, pixels: &mut [u8]) -> Result<RenderReport, RenderError> {
        self.paint_frame_damage(frame, pixels, &frame.damage)
    }

    fn paint_frame_damage(
        &mut self,
        frame: &Frame,
        pixels: &mut [u8],
        damage: &[desen_frame::Rect],
    ) -> Result<RenderReport, RenderError> {
        let Size { width, height } = frame.size;
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(RenderError::TooLarge);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(RenderError::TooLarge)?;
        if pixels.len() != expected {
            return Err(RenderError::BufferSize { expected, actual: pixels.len() });
        }
        let full = PixelRect::new(0, 0, width as i32, height as i32);
        self.frame_rect = full;
        self.sample_rect = full;
        let mut rects = std::mem::take(&mut self.damage);
        if self.last_size == Some(frame.size) {
            damage_region(damage, full, &mut rects, &mut self.region);
        } else {
            rects.clear();
            rects.push(full);
        }
        self.last_size = Some(frame.size);
        let prepare = rects.len() > 1;
        #[cfg(test)]
        let prepare = prepare && !self.unprepared;
        let prepared = prepare.then(|| Preparation::new(&frame.root, &self.glyphs));
        let mut opaque = Opaque { rect: PixelRect::EMPTY, full: false };
        let mut targets = Targets {
            frame: Surface { data: pixels, rect: full, opaque: Some(&mut opaque), excess: None },
            layers: Vec::new(),
        };
        let mut open = Vec::new();
        let mut painted = PixelRect::EMPTY;
        for rect in &rects {
            if rect.is_empty() {
                continue;
            }
            if let Some(opaque) = &mut targets.frame.opaque {
                opaque.rect = *rect;
                opaque.full = false;
            }
            if let Some(domain) = effects::domain(&frame.root, *rect).map_err(|()| RenderError::TooLarge)? {
                let mut data = self.take_surface(domain)?;
                let mut working = Targets {
                    frame: Surface { data: &mut data, rect: domain, opaque: None, excess: None },
                    layers: Vec::new(),
                };
                self.sample_rect = domain;
                self.paint_tree(&frame.root, domain, &mut working, &mut open, prepared.as_ref())?;
                self.sample_rect = full;
                let mut all_opaque = true;
                for y in rect.y0..rect.y1 {
                    for x in rect.x0..rect.x1 {
                        let from = ((y - domain.y0) as usize * domain.width() as usize
                            + (x - domain.x0) as usize)
                            * 4;
                        let pixel = &data[from..from + 4];
                        all_opaque &= pixel[3] == 255;
                        if let Some(destination) = targets.frame.pixel_mut(x, y) {
                            destination.copy_from_slice(pixel);
                        }
                    }
                }
                if let Some(opaque) = &mut targets.frame.opaque {
                    opaque.full = all_opaque;
                }
                self.surfaces.push(data);
            } else {
                if !first_paint_covers(&frame.root, *rect) {
                    targets.frame.clear(*rect);
                }
                self.paint_tree(&frame.root, *rect, &mut targets, &mut open, prepared.as_ref())?;
            }
            if targets.frame.opaque.as_ref().is_some_and(|opaque| opaque.full) {
                self.opaque.push(*rect);
            }
            painted = painted.union(rect);
        }
        debug_assert!(self.opaque.iter().enumerate().all(|(i, rect)| {
            full.contains_rect(rect) && self.opaque[..i].iter().all(|other| !rect.intersects(other))
        }));
        self.damage = rects;
        Ok(RenderReport { painted, skipped: self.skipped })
    }

    fn take_mask(&mut self) -> Mask {
        self.masks.pop().unwrap_or_default()
    }

    fn take_surface(&mut self, rect: PixelRect) -> Result<Vec<u8>, RenderError> {
        let length = effects::surface_len(rect).map_err(|()| RenderError::TooLarge)?;
        let mut data = self.surfaces.pop().unwrap_or_default();
        data.try_reserve_exact(length.saturating_sub(data.len())).map_err(|_| RenderError::TooLarge)?;
        data.clear();
        data.resize(length, 0);
        Ok(data)
    }

    /// Paints the layer tree of `root`, whose parent space is device px,
    /// onto the frame buffer inside `clip`. `open` holds the layers being
    /// painted, innermost last; the top one paints its next part, opens a
    /// child layer or its mask layer, or is finished.
    fn paint_tree<'f>(
        &mut self,
        root: &'f Layer,
        clip: PixelRect,
        targets: &mut Targets<'_>,
        open: &mut Vec<Open<'f>>,
        prepared: Option<&Preparation>,
    ) -> Result<(), RenderError> {
        open.clear();
        let mut pending = Some((root, Mat3::IDENTITY, FRAME, clip, prepared.map(|_| 0)));
        loop {
            if let Some((layer, parent, target, clip, index)) = pending.take() {
                let entry = prepared.and_then(|prepared| index.map(|index| &prepared.layers[index]));
                if entry.is_some_and(|entry| entry.bounds.is_some_and(|bounds| !bounds.intersects(&clip))) {
                    continue;
                }
                let m =
                    entry.map_or_else(|| parent.mul(&Mat3::from_frame(&layer.transform)), |entry| entry.m);
                if self.open_layer(layer, &m, target, clip, targets, open)?
                    && let Some(top) = open.last_mut()
                {
                    top.prepared = index;
                }
            }
            let Some(top) = open.last_mut() else { break };
            let layer = top.layer;
            if let Some(part) = layer.parts.get(top.next) {
                let entry = prepared.and_then(|prepared| {
                    top.prepared.map(|index| &prepared.parts[prepared.layers[index].first + top.next])
                });
                top.next += 1;
                let (m, clip, target) = (top.m, top.clip, top.target);
                if let PartKind::Layer(child) = &part.kind {
                    pending = Some((child, m, target, clip, entry.and_then(|entry| entry.child)));
                } else if entry
                    .is_some_and(|entry| entry.bounds.is_some_and(|bounds| !bounds.intersects(&clip)))
                {
                    continue;
                } else if let Some(mut dst) = targets.get(target) {
                    self.paint_part(&part.kind, &m, &mut dst, clip);
                }
            } else if let Some(mask) = top.start_mask() {
                // The mask layer paints in the layer's space into a surface
                // of its own (09 §3.2 item 11 step 5).
                let (m, clip) =
                    (top.m, top.isolation.as_ref().map_or(top.clip, |isolation| isolation.composite));
                let clip = if self
                    .capture
                    .as_ref()
                    .is_some_and(|request| request.layer == top.layer.id && request.sample.is_some())
                {
                    // Only the actual expanded capture owner paints its mask
                    // over the full source; ordinary rendering uses the exact
                    // original composite clip above.
                    targets.get(top.target).map_or(clip, |source| source.rect)
                } else {
                    clip
                };
                let data = self.take_surface(clip)?;
                let target = targets.push(data, clip);
                let index =
                    prepared.and_then(|prepared| top.prepared.and_then(|index| prepared.layers[index].mask));
                pending = Some((mask, m, target, clip, index));
            } else if let Some(done) = open.pop() {
                self.close_layer(done, targets)?;
            }
        }
        Ok(())
    }

    /// Starts `layer`, whose space maps to device px by `m`, on
    /// target `dst` inside `clip` (which lies inside `dst`). Nothing is
    /// opened when nothing of the layer can show. An isolated layer paints
    /// into a surface of its own, composited when it is closed.
    fn open_layer<'f>(
        &mut self,
        layer: &'f Layer,
        m: &Mat3,
        dst: usize,
        clip: PixelRect,
        targets: &mut Targets<'_>,
        open: &mut Vec<Open<'f>>,
    ) -> Result<bool, RenderError> {
        let m = *m;
        if !m.is_finite() {
            self.skipped.insert(Skipped::NON_FINITE);
            return Ok(false);
        }
        let opacity = unit_to_u8(layer.opacity);
        if opacity == 0 || clip.is_empty() {
            return Ok(false);
        }
        let blur = if layer.blur == 0.0 {
            None
        } else {
            match effects::Axes::new(layer.blur, m) {
                Ok(axes) => Some(axes),
                Err(effects::AxesError::Invalid) => {
                    self.skipped.insert(Skipped::LAYER_BLUR);
                    None
                }
                Err(effects::AxesError::Resource) => return Err(RenderError::TooLarge),
            }
        };
        let parent_clip = clip;
        // Only an already-isolated capture owner may extend its actual
        // source surface. The normal parent/window clip stays untouched.
        let isolated_capture = blur.is_some()
            || layer.backdrop.is_some()
            || opacity < 255
            || layer.mask.is_some()
            || layer.blend != Blend::Normal
            || !layer.filters.is_empty()
            || layer
                .clip
                .as_ref()
                .is_some_and(|clip| clip.radii.iter().any(|radius| radius.x > 0.0 || radius.y > 0.0));
        if self.capture.as_ref().is_some_and(|request| request.projection && request.layer == layer.id)
            && !isolated_capture
        {
            // A detached plain root must never draw into the real window.
            return Ok(false);
        }
        let clip = if let Some(request) = self.capture.as_mut()
            && request.layer == layer.id
            && !request.visited
            && isolated_capture
        {
            request.sample = Some(self.sample_rect);
            self.sample_rect = self.sample_rect.union(&request.bounds);
            request.bounds
        } else {
            clip
        };
        let output = clip;
        let mut clip = clip;
        let mut clip_mask = None;
        if let Some(c) = &layer.clip {
            match self.layer_clip(c, &m, clip) {
                LayerClip::Pixels(r) => clip = r,
                LayerClip::Smooth(mask) => {
                    clip = mask.rect;
                    clip_mask = Some(mask);
                }
            }
            if clip.is_empty() {
                self.finish_capture_layer(layer.id);
                if let Some(mask) = clip_mask {
                    self.masks.push(mask);
                }
                return Ok(false);
            }
        }

        let isolated = blur.is_some()
            || layer.backdrop.is_some()
            || opacity < 255
            || clip_mask.is_some()
            || layer.mask.is_some()
            || layer.blend != Blend::Normal
            || !layer.filters.is_empty();
        let (target, isolation) = if isolated {
            let rect = if blur.is_some() { output } else { clip };
            let data = self.take_surface(rect)?;
            let target = targets.push(data, rect);
            if layer.backdrop.is_some() {
                targets.ensure_excess(target).map_err(|()| RenderError::TooLarge)?;
                self.paint_backdrop(layer, m, dst, target, rect, targets)?;
            }
            let mask = match layer.mask.as_deref() {
                Some(mask) => MaskStep::Pending(mask),
                None => MaskStep::None,
            };
            (
                target,
                Some(Isolation {
                    dst,
                    opacity,
                    blend: layer.blend,
                    clip_mask,
                    mask,
                    composite: if self
                        .capture
                        .as_ref()
                        .is_some_and(|request| request.layer == layer.id && request.sample.is_some())
                    {
                        rect.intersect(&parent_clip)
                    } else {
                        rect
                    },
                }),
            )
        } else {
            (dst, None)
        };
        open.push(Open { layer, m, clip, target, next: 0, isolation, prepared: None, blur });
        Ok(true)
    }

    /// Finishes a layer whose parts, child layers and mask layer are
    /// painted: an isolated layer's surface is masked, then composited onto
    /// the target below it.
    fn close_layer(&mut self, done: Open<'_>, targets: &mut Targets<'_>) -> Result<(), RenderError> {
        let Some(mut isolation) = done.isolation else {
            self.finish_capture_layer(done.layer.id);
            return Ok(());
        };
        if done.blur.is_some()
            && let Some(mask) = isolation.clip_mask.take()
        {
            if let Some(mut surface) = targets.get(done.target) {
                surface.clip_to(&mask);
            }
            self.masks.push(mask);
        }
        if !done.layer.filters.is_empty()
            && let Some(mut source) = targets.get(done.target)
            && !crate::filters::apply(&mut source, &done.layer.filters)
        {
            self.skipped.insert(Skipped::FILTER);
        }
        if let Some(axes) = done.blur
            && let Some(mut surface) = targets.get(done.target)
        {
            effects::blur_surface(&mut surface, axes, &mut self.effects)
                .map_err(|()| RenderError::TooLarge)?;
        }
        if let MaskStep::Painted = isolation.mask
            && let Some((mut mask_data, rect, _)) = targets.pop()
        {
            if let Some(mut surface) = targets.get(done.target) {
                apply_alpha_mask(
                    &mut surface,
                    &Surface { data: &mut mask_data, rect, opaque: None, excess: None },
                );
            }
            self.surfaces.push(mask_data);
        }
        if let Some((mut data, rect, mut excess)) = targets.pop() {
            if let Some(request) = self.capture.as_mut()
                && request.layer == done.layer.id
                && !request.visited
            {
                request.visited = true;
                let source = Surface { data: &mut data, rect, opaque: None, excess: excess.as_deref_mut() };
                request.snapshot = capture::snapshot(
                    done.layer.id,
                    capture::Source {
                        surface: source,
                        area: rect,
                        clip: isolation.clip_mask.as_ref(),
                        opacity: isolation.opacity,
                    },
                );
            }
            let projection_only = self
                .capture
                .as_ref()
                .is_some_and(|request| request.projection && request.layer == done.layer.id);
            if !projection_only {
                if excess.is_some() {
                    targets.ensure_excess(isolation.dst).map_err(|()| RenderError::TooLarge)?;
                }
                if let Some(mut dst) = targets.get(isolation.dst) {
                    let src = Surface { data: &mut data, rect, opaque: None, excess: excess.as_deref_mut() };
                    composite_layer(
                        &mut dst,
                        &src,
                        isolation.composite,
                        isolation.clip_mask.as_ref(),
                        isolation.opacity,
                        isolation.blend,
                    );
                }
            }
            self.surfaces.push(data);
        }
        if let Some(mask) = isolation.clip_mask {
            self.masks.push(mask);
        }
        self.finish_capture_layer(done.layer.id);
        Ok(())
    }

    /// Paints a part other than a layer, which the traversal opens.
    fn paint_part(&mut self, kind: &PartKind, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        #[cfg(test)]
        PART_DISPATCHES.with(|count| count.set(count.get() + 1));
        match kind {
            PartKind::Rect(r) => self.paint_rect(r, m, dst, clip),
            PartKind::Text(t) => self.paint_text(t, m, dst, clip),
            PartKind::Path(p) => self.paint_path(p, m, dst, clip),
            PartKind::Image(image) => self.paint_image(image, m, dst, clip),
            PartKind::Layer(_) => {}
        }
    }

    fn paint_image(&mut self, part: &ImagePart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        let (Some(source), Some(dest)) = (finite_rect(&part.source), finite_rect(&part.dest)) else {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        };
        if source[2] <= source[0] || source[3] <= source[1] || dest[2] <= dest[0] || dest[3] <= dest[1] {
            return;
        }
        let Some(image) = self.images.get(&part.image) else {
            self.skipped.insert(Skipped::IMAGE);
            return;
        };
        let Some(inverse) = m.inverse() else { return };
        if outside(m, Some(dest), clip) {
            return;
        }
        // The same coverage machinery as paths clips projective horizons
        // and preserves damage-independent edge antialiasing.
        let mut mask = self.masks.pop().unwrap_or_default();
        self.flattener.begin(m, self.sample_rect);
        path::rounded_rect(&mut self.flattener, dest, &[[0.0; 2]; 4], false);
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), FillRule::NonZero, clip, &mut mask);
        let area = mask.rect.intersect(&clip).intersect(&dst.rect);
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let coverage = mask.at(x, y);
                if coverage == 0 {
                    continue;
                }
                let [lx, ly, w] = inverse.map_h(f64::from(x) + 0.5, f64::from(y) + 0.5);
                if w == 0.0 || !w.is_finite() {
                    continue;
                }
                let (lx, ly) = (lx / w, ly / w);
                if !lx.is_finite() || !ly.is_finite() || m.map_h(lx, ly)[2] <= 0.0 {
                    continue;
                }
                // At a partially covered edge the pixel centre may lie
                // just outside the quad; sample its nearest image edge.
                let u = ((lx - dest[0]) / (dest[2] - dest[0])).clamp(0.0, 1.0);
                let v = ((ly - dest[1]) / (dest[3] - dest[1])).clamp(0.0, 1.0);
                let (sx, sy) = if part.addressing == desen_frame::ImageAddress::Repeat {
                    (
                        source[0]
                            + (lx.clamp(dest[0], dest[2]) - dest[0])
                                * ((source[2] - source[0]) / (dest[2] - dest[0])),
                        source[1]
                            + (ly.clamp(dest[1], dest[3]) - dest[1])
                                * ((source[3] - source[1]) / (dest[3] - dest[1])),
                    )
                } else {
                    (source[0] + u * (source[2] - source[0]), source[1] + v * (source[3] - source[1]))
                };
                let color = if part.sampling == Sampling::Smooth {
                    image_area::sample(image, part, m, &inverse, x, y).unwrap_or_else(|| {
                        sample_image(image, source, sx, sy, part.sampling, part.addressing)
                    })
                } else {
                    sample_image(image, source, sx, sy, part.sampling, part.addressing)
                };
                dst.over_pixel(x, y, color, coverage);
            }
        }
        self.masks.push(mask);
    }

    /// A layer clip in its own space. Pixel-aligned rectangles clip exactly;
    /// every other shape becomes an anti-aliased coverage mask.
    fn layer_clip(&mut self, c: &Clip, m: &Mat3, clip: PixelRect) -> LayerClip {
        let Some(rect) = finite_rect(&c.rect) else {
            self.skipped.insert(Skipped::NON_FINITE);
            return LayerClip::Pixels(PixelRect::EMPTY);
        };
        let radii = path::normalize_radii(rect[2] - rect[0], rect[3] - rect[1], radii(&c.radii));
        if rect[2] <= rect[0] || rect[3] <= rect[1] {
            return LayerClip::Pixels(PixelRect::EMPTY);
        }
        if path::radii_are_zero(&radii) && m.is_axis_aligned() {
            let [ax, ay] = m.map(rect[0], rect[1]);
            let [bx, by] = m.map(rect[2], rect[3]);
            let (x0, x1) = (ax.min(bx), ax.max(bx));
            let (y0, y1) = (ay.min(by), ay.max(by));
            if [x0, y0, x1, y1].iter().all(|v| v.fract() == 0.0) {
                return LayerClip::Pixels(PixelRect::outer(x0, y0, x1, y1).intersect(&clip));
            }
        }
        let mut mask = self.take_mask();
        self.flattener.begin(m, self.sample_rect);
        path::rounded_rect(&mut self.flattener, rect, &radii, false);
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), FillRule::NonZero, clip, &mut mask);
        LayerClip::Smooth(mask)
    }

    /// The shader of a paint that shows something.
    fn shader<'p>(&mut self, paint: &'p Paint, m: &Mat3) -> Option<Shader<'p>> {
        Shader::new(paint, m).filter(|s| !s.is_transparent())
    }

    /// Rasterizes the edges now in the flattener and paints them.
    fn fill_edges(&mut self, rule: FillRule, shader: &Shader<'_>, dst: &mut Surface<'_>, clip: PixelRect) {
        if self.flattener.failed() {
            self.skipped.insert(Skipped::CURVE);
            return;
        }
        let mut mask = self.take_mask();
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), rule, clip, &mut mask);
        fill_mask(dst, &mask, (0, 0), clip, shader, &mut self.colors);
        self.masks.push(mask);
    }

    fn paint_path(&mut self, p: &PathPart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        if let Some(fill) = &p.fill
            && !outside(m, path::command_bounds(&p.commands), clip)
            && let Some(shader) = self.shader(fill, m)
        {
            self.flattener.begin(m, self.sample_rect);
            self.flattener.commands(&p.commands);
            self.fill_edges(p.fill_rule, &shader, dst, clip);
        }
        if let Some(stroke) = &p.stroke {
            self.paint_stroke(&p.commands, stroke, (m, 1.0), m, dst, clip);
        }
    }

    fn paint_stroke(
        &mut self,
        commands: &[Command],
        stroke: &desen_frame::Stroke,
        geometry: (&Mat3, f64),
        paint: &Mat3,
        dst: &mut Surface<'_>,
        clip: PixelRect,
    ) {
        let (geometry, scale) = geometry;
        let outline = match desen_render_geometry::stroke::outline_scaled(commands, stroke, scale, geometry) {
            Ok(outline) => outline,
            Err(error) => {
                self.skipped.insert(if error == desen_render_geometry::stroke::Error::Curve {
                    Skipped::CURVE
                } else {
                    Skipped::NON_FINITE
                });
                return;
            }
        };
        let Some(shader) = self.shader(&stroke.paint, paint) else {
            return;
        };
        self.flattener.begin(geometry, self.frame_rect);
        self.flattener.commands(&outline);
        let dash = match desen_render_geometry::stroke::Dash::new(commands, stroke, geometry) {
            Ok(dash) => dash,
            Err(error) => {
                self.skipped.insert(if error == desen_render_geometry::stroke::Error::Curve {
                    Skipped::CURVE
                } else {
                    Skipped::NON_FINITE
                });
                return;
            }
        };
        if let Some(dash) = dash {
            let mut mask = self.take_mask();
            self.raster.fill(
                &self.flattener.edges,
                self.flattener.extent(),
                FillRule::NonZero,
                clip,
                &mut mask,
            );
            for y in mask.rect.y0..mask.rect.y1 {
                for x in mask.rect.x0..mask.rect.x1 {
                    let (mut coverage, mut samples) = (0.0, 0u32);
                    for dy in 0..4 {
                        for dx in 0..4 {
                            let point = [
                                f64::from(x) + (f64::from(dx) + 0.5) / 4.0,
                                f64::from(y) + (f64::from(dy) + 0.5) / 4.0,
                            ];
                            if dash.covers(point) {
                                samples += 1;
                                coverage += dash.coverage(point, 0.25);
                            }
                        }
                    }
                    let at = (y - mask.rect.y0) as usize * mask.rect.width() as usize
                        + (x - mask.rect.x0) as usize;
                    // The exact-area mask already owns edge AA. Only the dash's
                    // conditional phase fraction attenuates it, not a second edge.
                    let fraction = if samples == 0 { 0.0 } else { coverage / f64::from(samples) };
                    mask.data[at] = (f64::from(mask.data[at]) * fraction).round().clamp(0.0, 255.0) as u8;
                }
            }
            fill_mask(dst, &mask, (0, 0), clip, &shader, &mut self.colors);
            self.masks.push(mask);
        } else {
            self.fill_edges(FillRule::NonZero, &shader, dst, clip);
        }
    }

    /// Outer shadows, fill, inset shadows, borders (schema/02 PA3–PA5).
    fn paint_rect(&mut self, r: &RectPart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        let Some(rect) = finite_rect(&r.bounds) else {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        };
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let radii = path::normalize_radii(w, h, radii(&r.radii));
        // The first shadow paints on top.
        for shadow in r.shadows.iter().rev().filter(|s| !s.inset) {
            self.paint_shadow(shadow, rect, &radii, m, dst, clip);
        }
        if outside(m, Some(rect), clip) {
            return;
        }
        self.paint_fill(r, rect, &radii, m, dst, clip);
        for shadow in r.shadows.iter().rev().filter(|s| s.inset) {
            self.paint_shadow(shadow, rect, &radii, m, dst, clip);
        }
        self.paint_borders(r, rect, &radii, m, dst, clip);
    }

    /// One shadow of the box shape `rect` with `radii` (schema/02 PA5): the
    /// shape offset, grown by `spread` (shrunk for inset shadows) and
    /// blurred with σ = blur ÷ 2; an outer shadow paints only outside the
    /// box shape, an inset one only inside it.
    fn paint_shadow(
        &mut self,
        s: &Shadow,
        rect: [f64; 4],
        radii: &Radii,
        m: &Mat3,
        dst: &mut Surface<'_>,
        clip: PixelRect,
    ) {
        let color = premultiply(s.color);
        if color[3] == 0 {
            return;
        }
        let [dx, dy, blur, spread] = [s.x, s.y, s.blur, s.spread].map(f64::from);
        if ![dx, dy, blur, spread].iter().all(|v| v.is_finite()) {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        }
        let sigma = 0.5 * blur * m.uniform_scale().unwrap_or(1.0);
        let transformed = blur > 0.0 && (m.uniform_scale().is_none() || sigma > blur::MAX_SIGMA);
        let axes = if transformed {
            match effects::Axes::new(s.blur, *m) {
                Ok(axes) => Some(axes),
                Err(_) => {
                    self.skipped.insert(Skipped::SHADOW);
                    return;
                }
            }
        } else {
            None
        };
        let reach = if sigma > 0.0 && axes.is_none() { blur::radius(sigma) } else { 0 };
        let grow = if s.inset { -spread } else { spread };
        let shape = [rect[0] + dx - grow, rect[1] + dy - grow, rect[2] + dx + grow, rect[3] + dy + grow];
        let has_shape = shape[0] < shape[2] && shape[1] < shape[3];
        let area = if axes.is_some() {
            clip
        } else if s.inset {
            m.box_bounds(rect).map_or(clip, |b| b.intersect(&clip))
        } else {
            if !has_shape {
                return;
            }
            m.box_bounds(shape).map_or(clip, |b| b.outset(reach).intersect(&clip))
        };
        if area.is_empty() {
            return;
        }
        // Coverage outside the frame matters within the blur's reach; the
        // bounds do not depend on the damage, so neither do the values.
        let bounds = if let Some(axes) = axes {
            match axes.domain(area) {
                Ok(bounds) => bounds,
                Err(()) => {
                    self.skipped.insert(Skipped::SHADOW);
                    return;
                }
            }
        } else {
            self.sample_rect.outset(reach)
        };
        let mut shape_mask = self.take_mask();
        if has_shape {
            let square = |c: [f64; 2]| c[0] == 0.0 || c[1] == 0.0;
            let grown =
                radii.map(|c| if square(c) { c } else { [(c[0] + grow).max(0.0), (c[1] + grow).max(0.0)] });
            let grown = path::normalize_radii(shape[2] - shape[0], shape[3] - shape[1], grown);
            self.flattener.begin(m, bounds);
            path::rounded_rect(&mut self.flattener, shape, &grown, false);
            let extent = self.flattener.extent();
            self.raster.fill(
                &self.flattener.edges,
                extent,
                FillRule::NonZero,
                if axes.is_some() { bounds } else { area.outset(reach) },
                &mut shape_mask,
            );
        } else {
            shape_mask.reset(PixelRect::EMPTY);
        }
        let mut box_mask = self.take_mask();
        self.flattener.begin(m, self.sample_rect);
        path::rounded_rect(&mut self.flattener, rect, radii, false);
        self.raster.fill(
            &self.flattener.edges,
            self.flattener.extent(),
            FillRule::NonZero,
            area,
            &mut box_mask,
        );

        if let Some(axes) = axes {
            if effects::blur_mask(&shape_mask, axes, area, &mut self.effects).is_err() {
                self.skipped.insert(Skipped::SHADOW);
                self.masks.push(shape_mask);
                self.masks.push(box_mask);
                return;
            }
        } else if sigma > 0.0 {
            blur::blur(&shape_mask, sigma, area, &mut self.blur);
        } else {
            let out = &mut self.blur.out;
            out.clear();
            for y in area.y0..area.y1 {
                out.extend((area.x0..area.x1).map(|x| f32::from(shape_mask.at(x, y)) / 255.0));
            }
        }
        let width = area.width() as usize;
        let values = if axes.is_some() { &self.effects.mask } else { &self.blur.out };
        for (y, row) in (area.y0..area.y1).zip(values.chunks_exact(width)) {
            for (x, v) in (area.x0..area.x1).zip(row) {
                let inside = f32::from(box_mask.at(x, y)) / 255.0;
                let cov = if s.inset { inside * (1.0 - v) } else { v * (1.0 - inside) };
                dst.over_pixel(x, y, color, unit_to_u8(cov));
            }
        }
        self.masks.push(shape_mask);
        self.masks.push(box_mask);
    }

    fn paint_fill(
        &mut self,
        r: &RectPart,
        rect: [f64; 4],
        radii: &Radii,
        m: &Mat3,
        dst: &mut Surface<'_>,
        clip: PixelRect,
    ) {
        if let Some(fill) = &r.fill
            && let Some(shader) = self.shader(fill, m)
        {
            if path::radii_are_zero(radii) && m.is_axis_aligned() {
                let [ax, ay] = m.map(rect[0], rect[1]);
                let [bx, by] = m.map(rect[2], rect[3]);
                fill_box(
                    dst,
                    [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)],
                    clip,
                    &shader,
                    &mut self.columns,
                    &mut self.coverage,
                    &mut self.colors,
                );
            } else {
                self.flattener.begin(m, self.sample_rect);
                path::rounded_rect(&mut self.flattener, rect, radii, false);
                self.fill_edges(FillRule::NonZero, &shader, dst, clip);
            }
        }
    }

    /// Inside borders (schema/02 PA4): the band between the box shape and
    /// the shape inset by each side's width, with inner radii reduced by the
    /// adjacent widths. Sides of different paints meet on the line where the
    /// width-normalized distances to both sides are equal, which runs from
    /// the outer corner through the inner corner, as in CSS.
    fn paint_borders(
        &mut self,
        r: &RectPart,
        rect: [f64; 4],
        radii: &Radii,
        m: &Mat3,
        dst: &mut Surface<'_>,
        clip: PixelRect,
    ) {
        let sides = [&r.borders.top, &r.borders.right, &r.borders.bottom, &r.borders.left];
        let widths = sides.map(|s| {
            let w = f64::from(s.width);
            if w.is_finite() && w > 0.0 { w } else { 0.0 }
        });
        if widths.iter().all(|w| *w == 0.0) {
            return;
        }
        let mut shaders: [Option<Shader<'_>>; 4] = [None; 4];
        for (i, side) in sides.iter().enumerate() {
            if widths[i] == 0.0 {
                continue;
            }
            shaders[i] = self.shader(&side.paint, m);
        }
        if shaders.iter().all(Option::is_none) {
            return;
        }
        let [x0, y0, x1, y1] = rect;
        let [wt, wr, wb, wl] = widths;
        let inner = [x0 + wl, y0 + wt, x1 - wr, y1 - wb];
        self.flattener.begin(m, self.sample_rect);
        path::rounded_rect(&mut self.flattener, rect, radii, false);
        if inner[0] < inner[2] && inner[1] < inner[3] {
            let [tl, tr, br, bl] = *radii;
            let shrink = |c: [f64; 2], wx: f64, wy: f64| [(c[0] - wx).max(0.0), (c[1] - wy).max(0.0)];
            let inner_radii = path::normalize_radii(
                inner[2] - inner[0],
                inner[3] - inner[1],
                [shrink(tl, wl, wt), shrink(tr, wr, wt), shrink(br, wr, wb), shrink(bl, wl, wb)],
            );
            path::rounded_rect(&mut self.flattener, inner, &inner_radii, true);
        }

        // One paint for every side with a width: a single band fill.
        let first = sides.iter().zip(&widths).find(|(_, w)| **w > 0.0).map(|(s, _)| (&s.paint, s.style));
        let uniform = sides.iter().zip(&widths).all(|(s, w)| *w == 0.0 || Some((&s.paint, s.style)) == first);
        if uniform && first.is_some_and(|(_, style)| style == BorderStyle::Solid) {
            if let Some(shader) = shaders.iter().flatten().next().copied() {
                self.fill_edges(FillRule::NonZero, &shader, dst, clip);
            }
            return;
        }

        let mut band = self.take_mask();
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), FillRule::NonZero, clip, &mut band);
        if band.rect.is_empty() {
            self.masks.push(band);
            return;
        }
        let mut wedges: [Option<Mask>; 4] = [None, None, None, None];
        let margin = (x1 - x0).max(y1 - y0);
        for i in 0..4 {
            if widths[i] == 0.0 {
                continue;
            }
            let polygon = wedge(i, rect, widths, margin);
            let mut mask = self.take_mask();
            self.flattener.begin(m, self.sample_rect);
            path::polygon(&mut self.flattener, polygon.points());
            self.raster.fill(
                &self.flattener.edges,
                self.flattener.extent(),
                FillRule::NonZero,
                band.rect,
                &mut mask,
            );
            wedges[i] = Some(mask);
        }
        let patterns = std::array::from_fn(|i| Pattern::new(sides[i].style, i, rect, radii, widths, m));
        mix_sides(dst, &band, &wedges, &shaders, &patterns, clip);
        self.masks.push(band);
        for mask in wedges.into_iter().flatten() {
            self.masks.push(mask);
        }
    }

    fn paint_text(&mut self, t: &TextPart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        let size = f64::from(t.size);
        if !size.is_finite() {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        }
        if size <= 0.0 {
            return;
        }
        // Transparent paints stay: colour glyph layers have their own colours.
        let paint = Shader::new(&t.paint, m);
        let glyphs = std::mem::take(&mut self.glyphs);
        for g in &t.glyphs {
            let Some(glyph) = glyphs.get(&g.glyph) else {
                self.skipped.insert(Skipped::MISSING_GLYPH);
                continue;
            };
            let at = (f64::from(g.x), f64::from(g.y));
            if !(at.0.is_finite() && at.1.is_finite()) {
                self.skipped.insert(Skipped::NON_FINITE);
                continue;
            }
            let resource = &glyph.resource;
            match resource.color_layers.as_deref() {
                Some(layers) if !layers.is_empty() => {
                    for (i, (layer, shape)) in layers.iter().zip(&glyph.layers).enumerate() {
                        let shader = match layer.color {
                            LayerColor::Foreground => paint,
                            LayerColor::Rgba(c) => Some(Shader::Solid(crate::paint::premultiply(c))),
                        };
                        let Some(shader) = shader else {
                            continue;
                        };
                        let Ok(index) = u32::try_from(i + 1) else { break };
                        if !shader.is_transparent() {
                            let placed = Placed {
                                commands: &layer.commands,
                                shape: *shape,
                                glyph: resource.id,
                                layer: index,
                                size,
                                at,
                            };
                            self.draw_glyph(&placed, m, &shader, dst, clip);
                        }
                    }
                }
                _ => {
                    if let Some(paint) = paint
                        && !paint.is_transparent()
                    {
                        let placed = Placed {
                            commands: &resource.commands,
                            shape: glyph.outline,
                            glyph: resource.id,
                            layer: 0,
                            size,
                            at,
                        };
                        self.draw_glyph(&placed, m, &paint, dst, clip);
                    }
                }
            }
        }
        if let Some(text_stroke) = &t.stroke {
            let stroke = desen_frame::Stroke {
                paint: text_stroke.paint.clone(),
                width: text_stroke.width,
                cap: desen_frame::LineCap::Butt,
                join: desen_frame::LineJoin::Miter,
                miter: 4.0,
                dash: Vec::new(),
                offset: 0.0,
            };
            for g in &t.glyphs {
                let Some(glyph) = glyphs.get(&g.glyph) else {
                    continue;
                };
                if glyph.resource.color_layers.as_ref().is_some_and(|layers| !layers.is_empty()) {
                    continue;
                }
                let geometry = m.mul(&Mat3::scale_translate(1.0, 1.0, f64::from(g.x), f64::from(g.y)));
                if !glyph.resource.commands.is_empty() {
                    self.paint_stroke(&glyph.resource.commands, &stroke, (&geometry, size), m, dst, clip);
                } else if let Some(layers) = &glyph.resource.color_layers {
                    for layer in layers {
                        self.paint_stroke(&layer.commands, &stroke, (&geometry, size), m, dst, clip);
                    }
                }
            }
        }
        self.glyphs = glyphs;
    }

    /// Draws one glyph outline (em units, y down) scaled by its size with its
    /// origin at its position in layer space. Under a translation with a
    /// positive uniform scale the coverage comes from the cache, rasterized
    /// at the exact device origin; otherwise the outline is filled as a path.
    fn draw_glyph(
        &mut self,
        g: &Placed<'_>,
        m: &Mat3,
        shader: &Shader<'_>,
        dst: &mut Surface<'_>,
        clip: PixelRect,
    ) {
        let em = match g.shape {
            Shape::Empty => return,
            Shape::NonFinite => {
                self.skipped.insert(Skipped::NON_FINITE);
                return;
            }
            Shape::Box(em) => em,
        };
        let (x, y, s) = (g.at.0, g.at.1, g.size);
        let layer_box = [x + em[0] * s, y + em[1] * s, x + em[2] * s, y + em[3] * s];
        // The cached mask's box comes from the device origin, so it can
        // differ from this one by rounding.
        if let Some(b) = m.box_bounds(layer_box)
            && !b.outset(1).intersects(&clip)
        {
            return;
        }
        if let Some(scale) = m.uniform_scale() {
            let ppem = s * scale;
            let [ox, oy] = m.map(x, y);
            let Some(place) = glyph::place(ox, oy) else { return };
            let key = GlyphKey::new(g.glyph, g.layer, ppem, place);
            let outline = Outline { commands: g.commands, em };
            let entry = self.cache.get_or_insert(key, &outline, &mut self.flattener, &mut self.raster);
            if let Entry::Mask(mask) = entry {
                fill_mask(dst, mask, (place.x, place.y), clip, shader, &mut self.colors);
                return;
            }
        }
        let gm = m.mul(&Mat3::scale_translate(s, s, x, y));
        self.flattener.begin(&gm, self.sample_rect);
        self.flattener.commands(g.commands);
        self.fill_edges(FillRule::NonZero, shader, dst, clip);
    }
}

/// The target of the frame buffer.
const FRAME: usize = 0;

/// The surfaces a layer tree paints into: target [`FRAME`] is the frame
/// buffer, and target `i > 0` the own surface of the `i`-th open isolated
/// layer or mask layer. Surfaces are pushed and popped in the order layers
/// open and close.
struct Targets<'p> {
    frame: Surface<'p>,
    layers: Vec<(Vec<u8>, PixelRect, Option<Vec<f32>>)>,
}

impl Targets<'_> {
    fn get(&mut self, target: usize) -> Option<Surface<'_>> {
        match target.checked_sub(1) {
            None => Some(Surface {
                data: &mut *self.frame.data,
                rect: self.frame.rect,
                opaque: self.frame.opaque.as_deref_mut(),
                excess: None,
            }),
            Some(i) => self.layers.get_mut(i).map(|(data, rect, excess)| Surface {
                data: data.as_mut_slice(),
                rect: *rect,
                opaque: None,
                excess: excess.as_deref_mut(),
            }),
        }
    }

    /// Pushes a surface covering `rect` and returns its target.
    fn push(&mut self, data: Vec<u8>, rect: PixelRect) -> usize {
        self.layers.push((data, rect, None));
        self.layers.len()
    }

    fn ensure_excess(&mut self, target: usize) -> Result<(), ()> {
        let Some(index) = target.checked_sub(1) else {
            return Ok(());
        };
        let (_, rect, excess) = self.layers.get_mut(index).ok_or(())?;
        effects::surface_len(*rect)?;
        if excess.is_none() {
            let mut values = Vec::new();
            values.try_reserve_exact(rect.area()).map_err(|_| ())?;
            values.resize(rect.area(), 0.0);
            *excess = Some(values);
        }
        Ok(())
    }

    fn pop(&mut self) -> Option<(Vec<u8>, PixelRect, Option<Vec<f32>>)> {
        self.layers.pop()
    }
}

/// A layer being painted.
struct Open<'f> {
    layer: &'f Layer,
    /// Maps the layer's space to device px.
    m: Mat3,
    clip: PixelRect,
    /// Where the parts paint: the target below, or the layer's own surface.
    target: usize,
    /// The next part to paint.
    next: usize,
    isolation: Option<Isolation<'f>>,
    prepared: Option<usize>,
    blur: Option<effects::Axes>,
}

impl<'f> Open<'f> {
    /// The mask layer, once the parts are painted and the mask is not yet.
    fn start_mask(&mut self) -> Option<&'f Layer> {
        let isolation = self.isolation.as_mut()?;
        let MaskStep::Pending(mask) = isolation.mask else { return None };
        isolation.mask = MaskStep::Painted;
        Some(mask)
    }
}

/// How an isolated layer's surface joins the target below it
/// (09 §3.2 item 11).
struct Isolation<'f> {
    dst: usize,
    opacity: u8,
    blend: Blend,
    /// The coverage of a clip that is not pixel-aligned.
    clip_mask: Option<Mask>,
    mask: MaskStep<'f>,
    composite: PixelRect,
}

enum MaskStep<'f> {
    None,
    /// The mask layer, painted after the parts.
    Pending(&'f Layer),
    /// The mask layer is painted, on the target above the layer's own.
    Painted,
}

/// One glyph outline or colour layer at a position.
struct Placed<'a> {
    commands: &'a [Command],
    shape: Shape,
    glyph: u64,
    /// 0 for the outline, `i + 1` for colour layer `i`.
    layer: u32,
    size: f64,
    at: (f64, f64),
}

/// Whether the layer-space box certainly maps outside `clip`.
fn outside(m: &Mat3, b: Option<[f64; 4]>, clip: PixelRect) -> bool {
    match b.and_then(|b| m.box_bounds(b)) {
        Some(device) => !device.intersects(&clip),
        None => false,
    }
}

enum LayerClip {
    Pixels(PixelRect),
    Smooth(Mask),
}

fn finite_rect(r: &desen_frame::Rect) -> Option<[f64; 4]> {
    let x0 = f64::from(r.x);
    let y0 = f64::from(r.y);
    let x1 = x0 + f64::from(r.width);
    let y1 = y0 + f64::from(r.height);
    [x0, y0, x1, y1].iter().all(|v| v.is_finite()).then_some([x0, y0, x1, y1])
}

fn radii(r: &desen_frame::Radii) -> Radii {
    r.map(|p| [f64::from(p.x), f64::from(p.y)])
}

/// The region of border side `side` (top, right, bottom, left): points whose
/// width-normalized distance to that side is not larger than to any other
/// side with a width.
fn wedge(side: usize, rect: [f64; 4], widths: [f64; 4], margin: f64) -> Poly {
    let [x0, y0, x1, y1] = rect;
    // Signed distance to each side as `a·x + b·y + c`, positive inside.
    let dist = [[0.0, 1.0, -y0], [-1.0, 0.0, x1], [0.0, -1.0, y1], [1.0, 0.0, -x0]];
    let mut poly = Poly::default();
    for p in [
        [x0 - margin, y0 - margin],
        [x1 + margin, y0 - margin],
        [x1 + margin, y1 + margin],
        [x0 - margin, y1 + margin],
    ] {
        poly.push(p);
    }
    let (Some(di), Some(&wi)) = (dist.get(side), widths.get(side)) else { return Poly::default() };
    for (dj, &wj) in dist.iter().zip(&widths).enumerate().filter(|(j, _)| *j != side).map(|(_, v)| v) {
        if wj == 0.0 {
            continue;
        }
        // Keep d_i / w_i ≤ d_j / w_j, i.e. f(p) = w_j·d_i − w_i·d_j ≤ 0.
        let f = [wj * di[0] - wi * dj[0], wj * di[1] - wi * dj[1], wj * di[2] - wi * dj[2]];
        poly = poly.clip(f);
    }
    poly
}

/// A convex polygon: a quadrilateral clipped by at most three half-planes,
/// each adding at most one point.
#[derive(Debug, Clone, Copy, Default)]
struct Poly {
    pts: [[f64; 2]; 8],
    len: usize,
}

impl Poly {
    fn points(&self) -> &[[f64; 2]] {
        self.pts.get(..self.len).unwrap_or(&[])
    }

    fn push(&mut self, p: [f64; 2]) {
        if let Some(slot) = self.pts.get_mut(self.len) {
            *slot = p;
            self.len += 1;
        }
    }

    /// The part where `f[0]·x + f[1]·y + f[2] ≤ 0`.
    fn clip(&self, f: [f64; 3]) -> Poly {
        let eval = |p: &[f64; 2]| f[0] * p[0] + f[1] * p[1] + f[2];
        let pts = self.points();
        let mut out = Poly::default();
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            let (fa, fb) = (eval(a), eval(b));
            if fa <= 0.0 {
                out.push(*a);
            }
            if (fa <= 0.0) != (fb <= 0.0) {
                let t = fa / (fa - fb);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        out
    }
}

/// Paints the border band with each pixel's colour mixed from the sides by
/// their wedge coverage, so differently painted sides meet without seams.
fn mix_sides(
    dst: &mut Surface<'_>,
    band: &Mask,
    wedges: &[Option<Mask>; 4],
    shaders: &[Option<Shader<'_>>; 4],
    patterns: &[Option<Pattern>; 4],
    clip: PixelRect,
) {
    let area = band.rect.intersect(&clip).intersect(&dst.rect);
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let cov = band.at(x, y);
            if cov == 0 {
                continue;
            }
            let mut sum = 0u32;
            let mut acc = [0u32; 4];
            for ((wedge, shader), pattern) in wedges.iter().zip(shaders).zip(patterns) {
                let Some(wedge) = wedge else { continue };
                let w = u32::from(wedge.at(x, y));
                if w == 0 {
                    continue;
                }
                sum += w;
                if let Some(shader) = shader {
                    let coverage = pattern.as_ref().map_or(255, |p| p.coverage(x, y));
                    for (a, c) in acc.iter_mut().zip(shader.at(x, y)) {
                        *a += w * ((u32::from(c) * u32::from(coverage) + 127) / 255);
                    }
                }
            }
            if sum == 0 {
                continue;
            }
            let color = acc.map(|a| ((a + sum / 2) / sum) as u8);
            dst.over_pixel(x, y, color, cov);
        }
    }
}

/// The first paint must overwrite every damaged pixel before reading it.
/// Only plain layers and exact axis-aligned solid boxes are considered.
fn first_paint_covers(mut layer: &Layer, damage: PixelRect) -> bool {
    let mut m = Mat3::IDENTITY;
    loop {
        if layer.opacity != 1.0
            || layer.blend != Blend::Normal
            || layer.blur != 0.0
            || !layer.filters.is_empty()
            || layer.backdrop.is_some()
            || layer.clip.is_some()
            || layer.mask.is_some()
        {
            return false;
        }
        m = m.mul(&Mat3::from_frame(&layer.transform));
        if !m.is_finite() || !m.is_axis_aligned() {
            return false;
        }
        match layer.parts.first().map(|part| &part.kind) {
            Some(PartKind::Layer(child)) => layer = child,
            Some(PartKind::Rect(rect)) => {
                if !rect.shadows.is_empty()
                    || rect.radii.iter().any(|p| p.x != 0.0 || p.y != 0.0)
                    || !matches!(&rect.fill, Some(Paint::Solid(color)) if color.a == 255)
                {
                    return false;
                }
                let Some([x0, y0, x1, y1]) = finite_rect(&rect.bounds) else {
                    return false;
                };
                if x0 >= x1 || y0 >= y1 {
                    return false;
                }
                let [ax, ay] = m.map(x0, y0);
                let [bx, by] = m.map(x1, y1);
                return [ax, ay, bx, by].iter().all(|v| v.is_finite())
                    && ax.min(bx) <= f64::from(damage.x0)
                    && ay.min(by) <= f64::from(damage.y0)
                    && ax.max(bx) >= f64::from(damage.x1)
                    && ay.max(by) >= f64::from(damage.y1);
            }
            _ => return false,
        }
    }
}

/// Interpolate premultiplied channels directly, including alpha. Crop
/// edges clamp to their own texels so an adjacent atlas entry cannot bleed.
fn sample_image(
    image: &ImageResource,
    source: [f64; 4],
    x: f64,
    y: f64,
    sampling: Sampling,
    addressing: desen_frame::ImageAddress,
) -> Px {
    let repeat = addressing == desen_frame::ImageAddress::Repeat;
    let (x, y) = if repeat {
        (x.rem_euclid(f64::from(image.width)), y.rem_euclid(f64::from(image.height)))
    } else {
        (x, y)
    };
    let extent = |lo: f64, hi: f64, side: u32| {
        let last = i64::from(side) - 1;
        let first = (lo.floor() as i64).clamp(0, last);
        let end = ((hi.ceil() as i64).saturating_sub(1)).clamp(first, last);
        (first, end)
    };
    let (x0, x1) = extent(source[0], source[2], image.width);
    let (y0, y1) = extent(source[1], source[3], image.height);
    let texel = |x: i64, y: i64| -> Px {
        let x = if repeat { x.rem_euclid(i64::from(image.width)) } else { x.clamp(x0, x1) } as usize;
        let y = if repeat { y.rem_euclid(i64::from(image.height)) } else { y.clamp(y0, y1) } as usize;
        let i = (y * image.width as usize + x) * 4;
        image.pixels[i..i + 4].try_into().unwrap_or([0; 4])
    };
    if sampling == Sampling::Pixelated {
        return texel(x.floor() as i64, y.floor() as i64);
    }
    let (x, y) = (x - 0.5, y - 0.5);
    let (ix, iy) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let pixels = [
        texel(ix, iy),
        texel(ix.saturating_add(1), iy),
        texel(ix, iy.saturating_add(1)),
        texel(ix.saturating_add(1), iy.saturating_add(1)),
    ];
    let weights = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
    std::array::from_fn(|channel| {
        pixels.iter().zip(weights).map(|(p, w)| f64::from(p[channel]) * w).sum::<f64>().round() as u8
    })
}
