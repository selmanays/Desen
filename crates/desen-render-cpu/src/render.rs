//! Frame traversal: layers, parts and damage.

use crate::blur::{self, BlurScratch};
use crate::composite::{Surface, apply_alpha_mask, composite_layer, fill_box, fill_mask, over};
use crate::geom::{Mat3, PixelRect};
use crate::glyph::{self, Entry, Glyph, GlyphCache, GlyphKey, Outline, Shape};
use crate::paint::{Px, Shader, Unpaintable, premultiply};
use crate::path::{self, Flattener, Radii};
use crate::raster::{Mask, Rasterizer, unit_to_u8};
use crate::region::{RegionScratch, damage_region};
use crate::{MAX_SIDE, RenderError, RenderReport, Skipped};
use desen_frame::{
    Blend, BorderStyle, Clip, Command, FillRule, Frame, Layer, LayerColor, Paint, Part, PartKind, PathPart,
    RectPart, Resource, Shadow, Size, TextPart,
};
use std::collections::BTreeMap;

/// Nested layers deeper than this are not painted.
const MAX_DEPTH: u32 = 128;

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
    cache: GlyphCache,
    last_size: Option<Size>,
    frame_rect: PixelRect,
    flattener: Flattener,
    raster: Rasterizer,
    masks: Vec<Mask>,
    surfaces: Vec<Vec<u8>>,
    colors: Vec<Px>,
    damage: Vec<PixelRect>,
    columns: Vec<f64>,
    coverage: Vec<u8>,
    region: RegionScratch,
    blur: BlurScratch,
    skipped: Skipped,
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer::default()
    }

    /// Makes the next frame repaint everything, for example after the
    /// caller's buffer lost its content.
    pub fn invalidate(&mut self) {
        self.last_size = None;
    }

    /// Glyph resources currently held.
    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// Applies the frame's resources and paints its damage into `pixels`
    /// (premultiplied RGBA8, row-major, `frame.size`).
    pub fn render(&mut self, frame: &Frame, pixels: &mut [u8]) -> Result<RenderReport, RenderError> {
        self.skipped = Skipped::NONE;
        for resource in &frame.resources.add {
            self.add_resource(resource);
        }
        let result = self.paint_frame(frame, pixels);
        for id in &frame.resources.remove {
            self.glyphs.remove(id);
            self.cache.remove_glyph(*id);
        }
        if result.is_err() {
            self.last_size = None;
        }
        result
    }

    fn add_resource(&mut self, resource: &Resource) {
        if let Resource::Glyph(g) = resource {
            self.cache.remove_glyph(g.id);
            self.glyphs.insert(g.id, Glyph::new(g.clone()));
        }
    }

    fn paint_frame(&mut self, frame: &Frame, pixels: &mut [u8]) -> Result<RenderReport, RenderError> {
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
        let mut rects = std::mem::take(&mut self.damage);
        if self.last_size == Some(frame.size) {
            damage_region(&frame.damage, full, &mut rects, &mut self.region);
        } else {
            rects.clear();
            rects.push(full);
        }
        self.last_size = Some(frame.size);
        let mut target = Surface { data: pixels, rect: full };
        let mut painted = PixelRect::EMPTY;
        for rect in &rects {
            if rect.is_empty() {
                continue;
            }
            target.clear(*rect);
            self.paint_layer(&frame.root, &Mat3::IDENTITY, &mut target, *rect, 0);
            painted = painted.union(rect);
        }
        self.damage = rects;
        Ok(RenderReport { painted, skipped: self.skipped })
    }

    fn take_mask(&mut self) -> Mask {
        self.masks.pop().unwrap_or_default()
    }

    fn take_surface(&mut self, rect: PixelRect) -> Vec<u8> {
        let mut data = self.surfaces.pop().unwrap_or_default();
        data.clear();
        data.resize(rect.area() * 4, 0);
        data
    }

    /// Paints `layer`, whose parent space maps to device px by `parent`,
    /// onto `dst` inside `clip` (which lies inside `dst`).
    fn paint_layer(
        &mut self,
        layer: &Layer,
        parent: &Mat3,
        dst: &mut Surface<'_>,
        clip: PixelRect,
        depth: u32,
    ) {
        if depth > MAX_DEPTH {
            self.skipped.insert(Skipped::TOO_DEEP);
            return;
        }
        let m = parent.mul(&Mat3::from_frame(&layer.transform));
        if !m.is_finite() {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        }
        let opacity = unit_to_u8(layer.opacity);
        if opacity == 0 || clip.is_empty() {
            return;
        }
        if layer.blur > 0.0 {
            self.skipped.insert(Skipped::LAYER_BLUR);
        }
        if !layer.filters.is_empty() {
            self.skipped.insert(Skipped::FILTER);
        }
        if layer.backdrop.is_some() {
            self.skipped.insert(Skipped::BACKDROP);
        }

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
                if let Some(mask) = clip_mask {
                    self.masks.push(mask);
                }
                return;
            }
        }

        let isolated =
            opacity < 255 || clip_mask.is_some() || layer.mask.is_some() || layer.blend != Blend::Normal;
        if !isolated {
            self.paint_parts(&layer.parts, &m, dst, clip, depth);
            return;
        }

        let mut data = self.take_surface(clip);
        let mut surface = Surface { data: &mut data, rect: clip };
        self.paint_parts(&layer.parts, &m, &mut surface, clip, depth);
        if let Some(mask_layer) = &layer.mask {
            let mut mask_data = self.take_surface(clip);
            let mut mask_surface = Surface { data: &mut mask_data, rect: clip };
            self.paint_layer(mask_layer, &m, &mut mask_surface, clip, depth + 1);
            apply_alpha_mask(&mut surface, &mask_surface);
            self.surfaces.push(mask_data);
        }
        composite_layer(dst, &surface, clip, clip_mask.as_ref(), opacity, layer.blend);
        self.surfaces.push(data);
        if let Some(mask) = clip_mask {
            self.masks.push(mask);
        }
    }

    fn paint_parts(&mut self, parts: &[Part], m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect, depth: u32) {
        for part in parts {
            match &part.kind {
                PartKind::Rect(r) => self.paint_rect(r, m, dst, clip),
                PartKind::Text(t) => self.paint_text(t, m, dst, clip),
                PartKind::Path(p) => self.paint_path(p, m, dst, clip),
                PartKind::Image(_) => self.skipped.insert(Skipped::IMAGE),
                PartKind::Layer(l) => self.paint_layer(l, m, dst, clip, depth + 1),
            }
        }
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
        self.flattener.begin(m, self.frame_rect);
        path::rounded_rect(&mut self.flattener, rect, &radii, false);
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), FillRule::NonZero, clip, &mut mask);
        LayerClip::Smooth(mask)
    }

    fn shader<'p>(&mut self, paint: &'p Paint, m: &Mat3) -> Option<Shader<'p>> {
        match Shader::new(paint, m) {
            Ok(s) if !s.is_transparent() => Some(s),
            Ok(_) | Err(Unpaintable::Invisible) => None,
            Err(Unpaintable::Angular) => {
                self.skipped.insert(Skipped::ANGULAR_GRADIENT);
                None
            }
        }
    }

    /// Rasterizes the edges now in the flattener and paints them.
    fn fill_edges(&mut self, rule: FillRule, shader: &Shader<'_>, dst: &mut Surface<'_>, clip: PixelRect) {
        let mut mask = self.take_mask();
        self.raster.fill(&self.flattener.edges, self.flattener.extent(), rule, clip, &mut mask);
        fill_mask(dst, &mask, (0, 0), clip, shader, &mut self.colors);
        self.masks.push(mask);
    }

    fn paint_path(&mut self, p: &PathPart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        if p.stroke.is_some() {
            self.skipped.insert(Skipped::STROKE);
        }
        let Some(fill) = &p.fill else { return };
        if outside(m, path::command_bounds(&p.commands), clip) {
            return;
        }
        let Some(shader) = self.shader(fill, m) else { return };
        self.flattener.begin(m, self.frame_rect);
        self.flattener.commands(&p.commands);
        self.fill_edges(p.fill_rule, &shader, dst, clip);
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
        let sigma = if blur > 0.0 {
            // Blurs are isotropic in device space: exact under similarity
            // transforms.
            if !m.is_affine() {
                self.skipped.insert(Skipped::SHADOW);
                return;
            }
            let t = &m.0;
            0.5 * blur * (t[0] * t[4] - t[1] * t[3]).abs().sqrt()
        } else {
            0.0
        };
        if sigma > blur::MAX_SIGMA || sigma.is_nan() {
            self.skipped.insert(Skipped::SHADOW);
            return;
        }
        let reach = if sigma > 0.0 { blur::radius(sigma) } else { 0 };
        let grow = if s.inset { -spread } else { spread };
        let shape = [rect[0] + dx - grow, rect[1] + dy - grow, rect[2] + dx + grow, rect[3] + dy + grow];
        let has_shape = shape[0] < shape[2] && shape[1] < shape[3];
        let area = if s.inset {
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
        let bounds = self.frame_rect.outset(reach);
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
                area.outset(reach),
                &mut shape_mask,
            );
        } else {
            shape_mask.reset(PixelRect::EMPTY);
        }
        let mut box_mask = self.take_mask();
        self.flattener.begin(m, self.frame_rect);
        path::rounded_rect(&mut self.flattener, rect, radii, false);
        self.raster.fill(
            &self.flattener.edges,
            self.flattener.extent(),
            FillRule::NonZero,
            area,
            &mut box_mask,
        );

        if sigma > 0.0 {
            blur::blur(&shape_mask, sigma, area, &mut self.blur);
        } else {
            let out = &mut self.blur.out;
            out.clear();
            for y in area.y0..area.y1 {
                out.extend((area.x0..area.x1).map(|x| f32::from(shape_mask.at(x, y)) / 255.0));
            }
        }
        let width = area.width() as usize;
        for (y, row) in (area.y0..area.y1).zip(self.blur.out.chunks_exact(width)) {
            for (x, v) in (area.x0..area.x1).zip(row) {
                let inside = f32::from(box_mask.at(x, y)) / 255.0;
                let cov = if s.inset { inside * (1.0 - v) } else { v * (1.0 - inside) };
                if let Some(px) = dst.pixel_mut(x, y) {
                    over(px, color, unit_to_u8(cov));
                }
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
                self.flattener.begin(m, self.frame_rect);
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
            if side.style != BorderStyle::Solid {
                self.skipped.insert(Skipped::BORDER_STYLE);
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
        self.flattener.begin(m, self.frame_rect);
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
        if uniform {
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
            self.flattener.begin(m, self.frame_rect);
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
        mix_sides(dst, &band, &wedges, &shaders, clip);
        self.masks.push(band);
        for mask in wedges.into_iter().flatten() {
            self.masks.push(mask);
        }
    }

    fn paint_text(&mut self, t: &TextPart, m: &Mat3, dst: &mut Surface<'_>, clip: PixelRect) {
        if t.stroke.is_some() {
            self.skipped.insert(Skipped::STROKE);
        }
        let size = f64::from(t.size);
        if !size.is_finite() {
            self.skipped.insert(Skipped::NON_FINITE);
            return;
        }
        if size <= 0.0 {
            return;
        }
        let Some(paint) = self.shader_any(&t.paint, m) else { return };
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
                            LayerColor::Rgba(c) => Shader::Solid(crate::paint::premultiply(c)),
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
                    if !paint.is_transparent() {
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
        self.glyphs = glyphs;
    }

    /// Like `shader`, but keeps transparent solid paints (colour glyph
    /// layers have their own colours).
    fn shader_any<'p>(&mut self, paint: &'p Paint, m: &Mat3) -> Option<Shader<'p>> {
        match Shader::new(paint, m) {
            Ok(s) => Some(s),
            Err(Unpaintable::Invisible) => None,
            Err(Unpaintable::Angular) => {
                self.skipped.insert(Skipped::ANGULAR_GRADIENT);
                None
            }
        }
    }

    /// Draws one glyph outline (em units, y down) scaled by its size with its
    /// origin at its position in layer space. Under a translation with a
    /// positive uniform scale the coverage comes from the cache, placed at
    /// the nearest quarter pixel; otherwise the outline is filled as a path.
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
        // Quantized placement moves a glyph by up to 1/8 px.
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
        self.flattener.begin(&gm, self.frame_rect);
        self.flattener.commands(g.commands);
        self.fill_edges(FillRule::NonZero, shader, dst, clip);
    }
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
            for (wedge, shader) in wedges.iter().zip(shaders) {
                let Some(wedge) = wedge else { continue };
                let w = u32::from(wedge.at(x, y));
                sum += w;
                if let Some(shader) = shader {
                    for (a, c) in acc.iter_mut().zip(shader.at(x, y)) {
                        *a += w * u32::from(c);
                    }
                }
            }
            if sum == 0 {
                continue;
            }
            let color = acc.map(|a| ((a + sum / 2) / sum) as u8);
            if let Some(px) = dst.pixel_mut(x, y) {
                over(px, color, cov);
            }
        }
    }
}
