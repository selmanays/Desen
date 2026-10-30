//! Premultiplied sRGB compositing into RGBA8 surfaces (09 §3.2 item 12).

use crate::geom::PixelRect;
use crate::paint::{Px, Shader, div255};
use crate::raster::{Mask, unit_to_u8};
use desen_frame::Blend;

#[cfg(test)]
thread_local! {
    static CLEARED_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static BLEND_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COVERAGE_INSPECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LAYER_SCALAR_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SOURCE_COVERAGE_SCALINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_cleared_bytes() -> u64 {
    CLEARED_BYTES.with(|bytes| bytes.replace(0))
}

/// Premultiplied RGBA8 pixels covering `rect` in device space, row-major.
pub(crate) struct Surface<'a> {
    pub(crate) data: &'a mut [u8],
    pub(crate) rect: PixelRect,
    pub(crate) opaque: Option<&'a mut Opaque>,
    /// Replacement coverage above stored alpha, only for real backdrops.
    pub(crate) excess: Option<&'a mut [f32]>,
}

pub(crate) struct Opaque {
    pub(crate) rect: PixelRect,
    pub(crate) full: bool,
}

impl Surface<'_> {
    /// Bytes of row `y` for columns `x0..x1`, which must lie in the surface.
    fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u8] {
        let r = self.rect;
        if y < r.y0 || y >= r.y1 || x0 < r.x0 || x1 > r.x1 || x1 <= x0 {
            return &mut [];
        }
        let start = ((y - r.y0) as usize * r.width() as usize + (x0 - r.x0) as usize) * 4;
        let end = start + (x1 - x0) as usize * 4;
        self.data.get_mut(start..end).unwrap_or(&mut [])
    }

    fn row(&self, y: i32, x0: i32, x1: i32) -> &[u8] {
        let r = self.rect;
        if y < r.y0 || y >= r.y1 || x0 < r.x0 || x1 > r.x1 || x1 <= x0 {
            return &[];
        }
        let start = ((y - r.y0) as usize * r.width() as usize + (x0 - r.x0) as usize) * 4;
        let end = start + (x1 - x0) as usize * 4;
        self.data.get(start..end).unwrap_or(&[])
    }

    pub(crate) fn pixel_mut(&mut self, x: i32, y: i32) -> Option<&mut [u8]> {
        let row = self.row_mut(y, x, x + 1);
        (row.len() == 4).then_some(row)
    }

    pub(crate) fn excess_at(&self, x: i32, y: i32) -> f32 {
        if x < self.rect.x0 || x >= self.rect.x1 || y < self.rect.y0 || y >= self.rect.y1 {
            return 0.0;
        }
        let i = (y - self.rect.y0) as usize * self.rect.width() as usize + (x - self.rect.x0) as usize;
        self.excess.as_deref().and_then(|values| values.get(i)).copied().unwrap_or(0.0)
    }

    pub(crate) fn over_pixel(&mut self, x: i32, y: i32, source: Px, coverage: u8) {
        if x < self.rect.x0 || x >= self.rect.x1 || y < self.rect.y0 || y >= self.rect.y1 {
            return;
        }
        let i = (y - self.rect.y0) as usize * self.rect.width() as usize + (x - self.rect.x0) as usize;
        if let Some(pixel) = self.pixel_mut(x, y) {
            over(pixel, source, coverage);
        } else {
            return;
        }
        if let Some(excess) = self.excess.as_deref_mut().and_then(|values| values.get_mut(i)) {
            *excess *= 1.0 - f32::from(covered_source(source, coverage)[3]) / 255.0;
        }
    }

    pub(crate) fn clip_to(&mut self, mask: &Mask) {
        for y in self.rect.y0..self.rect.y1 {
            for x in self.rect.x0..self.rect.x1 {
                let i =
                    (y - self.rect.y0) as usize * self.rect.width() as usize + (x - self.rect.x0) as usize;
                let coverage = u32::from(mask.at(x, y));
                for value in &mut self.data[i * 4..i * 4 + 4] {
                    *value = div255(u32::from(*value) * coverage) as u8;
                }
                if let Some(excess) = self.excess.as_deref_mut() {
                    excess[i] *= coverage as f32 / 255.0;
                }
            }
        }
    }

    /// Copies a fully overwritten row span without re-evaluating its coverage.
    fn copy_row_span(&mut self, from_y: i32, to_y: i32, x0: i32, x1: i32) -> bool {
        let length = self.row(from_y, x0, x1).len();
        if length == 0 || self.row(to_y, x0, x1).len() != length {
            return false;
        }
        let r = self.rect;
        let offset = |y: i32| ((y - r.y0) as usize * r.width() as usize + (x0 - r.x0) as usize) * 4;
        let from = offset(from_y);
        self.data.copy_within(from..from + length, offset(to_y));
        if let Some(excess) = self.excess.as_deref_mut() {
            let from = from / 4;
            let to = offset(to_y) / 4;
            excess.copy_within(from..from + length / 4, to);
        }
        true
    }

    pub(crate) fn clear(&mut self, rect: PixelRect) {
        if let Some(opaque) = &mut self.opaque {
            opaque.full = false;
        }
        let rect = rect.intersect(&self.rect);
        #[cfg(test)]
        let mut cleared_bytes = 0;
        for y in rect.y0..rect.y1 {
            let row = self.row_mut(y, rect.x0, rect.x1);
            #[cfg(test)]
            {
                cleared_bytes += row.len();
            }
            row.fill(0);
            if let Some(excess) = self.excess.as_deref_mut() {
                let start = (y - self.rect.y0) as usize * self.rect.width() as usize
                    + (rect.x0 - self.rect.x0) as usize;
                excess[start..start + rect.width() as usize].fill(0.0);
            }
        }
        #[cfg(test)]
        CLEARED_BYTES.with(|bytes| bytes.set(bytes.get() + cleared_bytes as u64));
    }
}

/// Source-over of `src` scaled by coverage `cov` onto `dst`.
#[inline]
pub(crate) fn over(dst: &mut [u8], src: Px, cov: u8) {
    #[cfg(test)]
    BLEND_CALLS.with(|n| n.set(n.get() + 1));
    if cov == 0 || src[3] == 0 {
        return;
    }
    let s = covered_source(src, cov);
    if s[3] == 255 {
        dst.copy_from_slice(&s);
        return;
    }
    let inv = 255 - u32::from(s[3]);
    for (d, s) in dst.iter_mut().zip(s) {
        *d = (u32::from(s) + div255(u32::from(*d) * inv)) as u8;
    }
}

/// The source colour and alpha are constant throughout one coverage span.
#[inline]
fn covered_source(src: Px, cov: u8) -> Px {
    if cov == 0 || src[3] == 0 {
        return [0; 4];
    }
    #[cfg(test)]
    SOURCE_COVERAGE_SCALINGS.with(|n| n.set(n.get() + 1));
    if cov == 255 {
        src
    } else {
        let c = u32::from(cov);
        [
            div255(u32::from(src[0]) * c) as u8,
            div255(u32::from(src[1]) * c) as u8,
            div255(u32::from(src[2]) * c) as u8,
            div255(u32::from(src[3]) * c) as u8,
        ]
    }
}

/// Paints `shader` through `mask`, whose pixel `(x, y)` lands on device pixel
/// `(x + dx, y + dy)`, inside `clip`.
pub(crate) fn fill_mask(
    dst: &mut Surface<'_>,
    mask: &Mask,
    offset: (i32, i32),
    clip: PixelRect,
    shader: &Shader<'_>,
    colors: &mut Vec<Px>,
) {
    let (dx, dy) = offset;
    let placed = PixelRect::new(
        mask.rect.x0.saturating_add(dx),
        mask.rect.y0.saturating_add(dy),
        mask.rect.x1.saturating_add(dx),
        mask.rect.y1.saturating_add(dy),
    );
    let area = placed.intersect(&clip).intersect(&dst.rect);
    if area.is_empty() || shader.is_transparent() {
        return;
    }
    for y in area.y0..area.y1 {
        let cov = mask.row(y - dy, area.x0 - dx, area.x1 - dx);
        paint_row(dst, y, area.x0, area.x1, cov, shader, colors);
    }
}

/// Paints `shader` over the exact coverage of the device-space box
/// `[x0, y0, x1, y1]` inside `clip`. `columns` and `coverage` are scratch.
pub(crate) fn fill_box(
    dst: &mut Surface<'_>,
    r: [f64; 4],
    clip: PixelRect,
    shader: &Shader<'_>,
    columns: &mut Vec<f64>,
    coverage: &mut Vec<u8>,
    colors: &mut Vec<Px>,
) {
    let [x0, y0, x1, y1] = r;
    let area = PixelRect::outer(x0, y0, x1, y1).intersect(&clip).intersect(&dst.rect);
    if area.is_empty() || shader.is_transparent() {
        return;
    }
    let overlap = |p: i32, lo: f64, hi: f64| {
        let p = f64::from(p);
        (hi.min(p + 1.0) - lo.max(p)).clamp(0.0, 1.0)
    };
    columns.clear();
    columns.extend((area.x0..area.x1).map(|x| overlap(x, x0, x1)));
    let width = columns.len();
    coverage.clear();
    coverage.extend(columns.iter().map(|ox| unit_to_u8(*ox as f32)));
    coverage.resize(2 * width, 0);
    // Rows the box covers from top to bottom share one coverage row.
    let (full, partial) = coverage.split_at_mut(width);
    // Only full coverage of an opaque solid paint overwrites the old pixels.
    let opaque_span = if matches!(shader, Shader::Solid(px) if px[3] == 255) {
        let mut is_full = |value: &u8| {
            #[cfg(test)]
            COVERAGE_INSPECTIONS.with(|n| n.set(n.get() + 1));
            *value == 255
        };
        full.iter().position(&mut is_full).zip(full.iter().rposition(&mut is_full))
    } else {
        None
    };
    let mut first_full_row = None;
    for y in area.y0..area.y1 {
        let oy = overlap(y, y0, y1);
        if oy == 1.0
            && let Some((a, last)) = opaque_span
            && let Some(from_y) = first_full_row
            && dst.copy_row_span(from_y, y, area.x0 + a as i32, area.x0 + last as i32 + 1)
        {
            let b = last + 1;
            if a > 0 {
                paint_row(dst, y, area.x0, area.x0 + a as i32, &full[..a], shader, colors);
            }
            if b < width {
                paint_row(dst, y, area.x0 + b as i32, area.x1, &full[b..], shader, colors);
            }
            continue;
        }
        let cov: &[u8] = if oy == 1.0 {
            full
        } else {
            for (c, ox) in partial.iter_mut().zip(columns.iter()) {
                *c = unit_to_u8((ox * oy) as f32);
            }
            partial
        };
        paint_row(dst, y, area.x0, area.x1, cov, shader, colors);
        if oy == 1.0 {
            first_full_row = Some(y);
        }
    }
    if let Some(opaque) = &mut dst.opaque
        && matches!(shader, Shader::Solid(px) if px[3] == 255)
        && clip.contains_rect(&opaque.rect)
        && x0 <= f64::from(opaque.rect.x0)
        && y0 <= f64::from(opaque.rect.y0)
        && x1 >= f64::from(opaque.rect.x1)
        && y1 >= f64::from(opaque.rect.y1)
    {
        opaque.full = true;
    }
}

/// Paints `shader` scaled by `cov` over row `y`, columns `x0..x1`.
fn paint_row(
    dst: &mut Surface<'_>,
    y: i32,
    x0: i32,
    x1: i32,
    cov: &[u8],
    shader: &Shader<'_>,
    colors: &mut Vec<Px>,
) {
    if dst.excess.is_some() {
        colors.resize(cov.len(), [0; 4]);
        shader.row(y, x0, colors);
        for (i, (color, coverage)) in colors.iter().zip(cov).enumerate() {
            dst.over_pixel(x0 + i as i32, y, *color, *coverage);
        }
        return;
    }
    let row = dst.row_mut(y, x0, x1);
    match shader {
        Shader::Solid(px) => {
            let cov = &cov[..cov.len().min(row.len() / 4)];
            let mut at = 0;
            while at < cov.len() {
                let c = cov[at];
                let end = at + constant_prefix(&cov[at..], c);
                if c != 0 {
                    let span = &mut row[at * 4..end * 4];
                    if c == 255 && px[3] == 255 {
                        span[..4].copy_from_slice(px);
                        let mut filled = 4;
                        while filled < span.len() {
                            let count = filled.min(span.len() - filled);
                            span.copy_within(..count, filled);
                            filled += count;
                        }
                    } else {
                        let source = covered_source(*px, c);
                        let inverse = 255 - u32::from(source[3]);
                        for d in span.chunks_exact_mut(4) {
                            #[cfg(test)]
                            BLEND_CALLS.with(|n| n.set(n.get() + 1));
                            for (d, s) in d.iter_mut().zip(source) {
                                *d = (u32::from(s) + div255(u32::from(*d) * inverse)) as u8;
                            }
                        }
                    }
                }
                at = end;
            }
        }
        Shader::Gradient(_) => {
            colors.resize(cov.len(), [0; 4]);
            shader.row(y, x0, colors);
            for ((d, c), s) in row.chunks_exact_mut(4).zip(cov).zip(colors.iter()) {
                over(d, *s, *c);
            }
        }
    }
}

#[cfg(test)]
#[path = "composite_span_tests.rs"]
mod span_tests;

/// Finds a coverage span a word at a time, then its exact last column.
fn constant_prefix(cov: &[u8], value: u8) -> usize {
    let word = u64::from(value) * 0x0101_0101_0101_0101;
    let mut at = 0;
    while let Some(bytes) = cov.get(at..at + 8) {
        let Ok(bytes) = bytes.try_into() else { break };
        #[cfg(test)]
        COVERAGE_INSPECTIONS.with(|n| n.set(n.get() + 8));
        if u64::from_le_bytes(bytes) != word {
            break;
        }
        at += 8;
    }
    at + cov[at..]
        .iter()
        .position(|next| {
            #[cfg(test)]
            COVERAGE_INSPECTIONS.with(|n| n.set(n.get() + 1));
            *next != value
        })
        .unwrap_or(cov.len() - at)
}

/// Composites an isolated layer (`src`, covering `src_rect`) onto `dst`
/// inside `area`, scaled by the optional coverage mask and by `opacity`.
pub(crate) fn composite_layer(
    dst: &mut Surface<'_>,
    src: &Surface<'_>,
    area: PixelRect,
    coverage: Option<&Mask>,
    opacity: u8,
    blend: Blend,
) {
    let area = area.intersect(&dst.rect).intersect(&src.rect);
    if src.excess.is_some() || dst.excess.is_some() {
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let at = (y - src.rect.y0) as usize * src.rect.width() as usize + (x - src.rect.x0) as usize;
                let source: Px = std::array::from_fn(|c| src.data[at * 4 + c]);
                let coverage = coverage
                    .map_or(opacity, |mask| div255(u32::from(mask.at(x, y)) * u32::from(opacity)) as u8);
                let c = f32::from(coverage) / 255.0;
                let alpha = f32::from(source[3]) / 255.0 * c;
                let replacement = (alpha + src.excess_at(x, y) * c).clamp(alpha, 1.0);
                let excess = replacement - alpha + dst.excess_at(x, y) * (1.0 - replacement);
                if let Some(pixel) = dst.pixel_mut(x, y) {
                    crate::blend::replacement(pixel, source, coverage, blend, replacement);
                }
                let i = (y - dst.rect.y0) as usize * dst.rect.width() as usize + (x - dst.rect.x0) as usize;
                if let Some(values) = dst.excess.as_deref_mut() {
                    values[i] = excess.max(0.0);
                }
            }
        }
        return;
    }
    for y in area.y0..area.y1 {
        let s_row = src.row(y, area.x0, area.x1);
        let cov = coverage.map(|m| m.row(y, area.x0, area.x1));
        let d_row = dst.row_mut(y, area.x0, area.x1);
        if blend == Blend::Normal {
            composite_normal_row(d_row, s_row, cov, opacity);
            continue;
        }
        for (i, (d, s)) in d_row.chunks_exact_mut(4).zip(s_row.chunks_exact(4)).enumerate() {
            let c = match cov {
                Some(c) => match c.get(i) {
                    Some(c) => div255(u32::from(*c) * u32::from(opacity)) as u8,
                    None => 0,
                },
                None => opacity,
            };
            let s = [s[0], s[1], s[2], s[3]];
            #[cfg(test)]
            LAYER_SCALAR_CALLS.with(|n| n.set(n.get() + 1));
            crate::blend::blend(d, s, c, blend);
        }
    }
}

fn composite_normal_row(dst: &mut [u8], src: &[u8], coverage: Option<&[u8]>, opacity: u8) {
    if opacity == 255 {
        let pixels = (dst.len() / 4).min(src.len() / 4);
        match coverage {
            None => over_full_row(&mut dst[..pixels * 4], &src[..pixels * 4]),
            Some(cov) => {
                let cov = &cov[..cov.len().min(pixels)];
                let mut at = 0;
                while at < cov.len() {
                    let c = cov[at];
                    let end = at + constant_prefix(&cov[at..], c);
                    if c == 255 {
                        over_full_row(&mut dst[at * 4..end * 4], &src[at * 4..end * 4]);
                    } else if c != 0 {
                        for (d, s) in
                            dst[at * 4..end * 4].chunks_exact_mut(4).zip(src[at * 4..end * 4].chunks_exact(4))
                        {
                            layer_over(d, [s[0], s[1], s[2], s[3]], c);
                        }
                    }
                    at = end;
                }
            }
        }
        return;
    }
    for (i, (d, s)) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)).enumerate() {
        let c = match coverage {
            Some(cov) => cov.get(i).map_or(0, |c| div255(u32::from(*c) * u32::from(opacity)) as u8),
            None => opacity,
        };
        layer_over(d, [s[0], s[1], s[2], s[3]], c);
    }
}

/// Source-over with full coverage: opaque runs overwrite and transparent runs leave the destination.
fn over_full_row(dst: &mut [u8], src: &[u8]) {
    let mut at = 0;
    while at < src.len() {
        let alpha = src[at + 3];
        if alpha == 0 || alpha == 255 {
            let end = at + alpha_prefix(&src[at..], alpha);
            if alpha == 255 {
                dst[at..end].copy_from_slice(&src[at..end]);
            }
            at = end;
        } else {
            layer_over(&mut dst[at..at + 4], [src[at], src[at + 1], src[at + 2], alpha], 255);
            at += 4;
        }
    }
}

fn alpha_prefix(src: &[u8], alpha: u8) -> usize {
    const ALPHA: u64 = 0xff00_0000_ff00_0000;
    let word = (u64::from(alpha) << 24) | (u64::from(alpha) << 56);
    let mut at = 0;
    while let Some(bytes) = src.get(at..at + 8) {
        let Ok(bytes) = bytes.try_into() else { break };
        if u64::from_le_bytes(bytes) & ALPHA != word {
            break;
        }
        at += 8;
    }
    while let Some(pixel) = src.get(at..at + 4) {
        if pixel[3] != alpha {
            break;
        }
        at += 4;
    }
    at
}

#[inline]
fn layer_over(dst: &mut [u8], src: Px, coverage: u8) {
    #[cfg(test)]
    LAYER_SCALAR_CALLS.with(|n| n.set(n.get() + 1));
    over(dst, src, coverage);
}

/// Multiplies every pixel of `surface` by the alpha of the same pixel of
/// `mask`; pixels the mask does not cover become transparent.
pub(crate) fn apply_alpha_mask(surface: &mut Surface<'_>, mask: &Surface<'_>) {
    if let Some(opaque) = &mut surface.opaque {
        opaque.full = false;
    }
    let r = surface.rect;
    for y in r.y0..r.y1 {
        let inside = r.intersect(&PixelRect::new(mask.rect.x0, y, mask.rect.x1, y + 1));
        let row = surface.row_mut(y, r.x0, r.x1);
        if inside.is_empty() || y < mask.rect.y0 || y >= mask.rect.y1 {
            row.fill(0);
            continue;
        }
        let m_row = mask.row(y, inside.x0, inside.x1);
        let skip = (inside.x0 - r.x0) as usize * 4;
        let (before, rest) = row.split_at_mut(skip.min(row.len()));
        before.fill(0);
        let len = (inside.width() as usize * 4).min(rest.len());
        let (masked, after) = rest.split_at_mut(len);
        after.fill(0);
        for (d, m) in masked.chunks_exact_mut(4).zip(m_row.chunks_exact(4)) {
            let a = u32::from(m[3]);
            for c in d.iter_mut() {
                *c = div255(u32::from(*c) * a) as u8;
            }
        }
    }
    if let Some(excess) = surface.excess.as_deref_mut() {
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let i = (y - r.y0) as usize * r.width() as usize + (x - r.x0) as usize;
                excess[i] *=
                    mask.row(y, x, x + 1).get(3).copied().map_or(0.0, |alpha| f32::from(alpha) / 255.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_spans_keep_pixels() {
        fn oracle(
            dst: &mut Surface<'_>,
            src: &Surface<'_>,
            area: PixelRect,
            coverage: Option<&Mask>,
            opacity: u8,
            blend: Blend,
        ) -> usize {
            let area = area.intersect(&dst.rect).intersect(&src.rect);
            let mut calls = 0;
            for y in area.y0..area.y1 {
                let source = src.row(y, area.x0, area.x1);
                let cov = coverage.map(|m| m.row(y, area.x0, area.x1));
                let row = dst.row_mut(y, area.x0, area.x1);
                for (i, (d, s)) in row.chunks_exact_mut(4).zip(source.chunks_exact(4)).enumerate() {
                    let c = match cov {
                        Some(c) => c.get(i).map_or(0, |c| div255(u32::from(*c) * u32::from(opacity)) as u8),
                        None => opacity,
                    };
                    let s = [s[0], s[1], s[2], s[3]];
                    if blend == Blend::Normal {
                        over(d, s, c);
                    } else {
                        crate::blend::blend(d, s, c, blend);
                    }
                    calls += 1;
                }
            }
            calls
        }

        let source_rect = PixelRect::new(-3, 2, 253, 8);
        let destination_rect = PixelRect::new(-5, 1, 255, 9);
        let mut source = Vec::new();
        for i in 0..source_rect.area() {
            let alpha = [0u8, 255, 128, 1][(i % 256) / 64];
            let limit = usize::from(alpha) + 1;
            source.extend([(i * 7 % limit) as u8, (i * 13 % limit) as u8, (i * 29 % limit) as u8, alpha]);
        }
        let mut initial = Vec::new();
        for i in 0..destination_rect.area() {
            let alpha = [0u8, 1, 93, 255, 127][i % 5];
            let limit = usize::from(alpha) + 1;
            initial.extend([(i * 11 % limit) as u8, (i * 17 % limit) as u8, (i * 31 % limit) as u8, alpha]);
        }
        let full = Mask { rect: source_rect, data: vec![255; source_rect.area()] };
        let mixed =
            Mask { rect: source_rect, data: (0..source_rect.area()).map(|i| (i % 256) as u8).collect() };
        let short_rect = PixelRect::new(1, 3, 8, 5);
        let short = Mask { rect: short_rect, data: vec![128; short_rect.area()] };
        let clipped = PixelRect::new(13, 4, 180, 7);
        let blends = [
            Blend::Normal,
            Blend::Multiply,
            Blend::Screen,
            Blend::Overlay,
            Blend::Darken,
            Blend::Lighten,
            Blend::ColorDodge,
            Blend::ColorBurn,
            Blend::HardLight,
            Blend::SoftLight,
            Blend::Difference,
            Blend::Exclusion,
            Blend::Hue,
            Blend::Saturation,
            Blend::HueSaturation,
            Blend::Luminosity,
        ];
        let mut work = Vec::new();
        for blend in blends {
            for opacity in [0, 1, 63, 127, 254, 255] {
                for (mask_index, coverage) in
                    [None, Some(&full), Some(&mixed), Some(&short)].into_iter().enumerate()
                {
                    for area in
                        [destination_rect, clipped, PixelRect::EMPTY, PixelRect::new(800, 800, 900, 900)]
                    {
                        let mut actual = initial.clone();
                        let mut expected = initial.clone();
                        let src =
                            Surface { data: &mut source, rect: source_rect, opaque: None, excess: None };
                        let original = oracle(
                            &mut Surface {
                                data: &mut expected,
                                rect: destination_rect,
                                opaque: None,
                                excess: None,
                            },
                            &src,
                            area,
                            coverage,
                            opacity,
                            blend,
                        );
                        LAYER_SCALAR_CALLS.with(|n| n.set(0));
                        composite_layer(
                            &mut Surface {
                                data: &mut actual,
                                rect: destination_rect,
                                opaque: None,
                                excess: None,
                            },
                            &src,
                            area,
                            coverage,
                            opacity,
                            blend,
                        );
                        let calls = LAYER_SCALAR_CALLS.with(std::cell::Cell::get);
                        assert_eq!(
                            actual, expected,
                            "{blend:?}, opacity {opacity}, mask {mask_index}, {area:?}"
                        );
                        assert!(actual.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
                        if blend == Blend::Normal
                            && opacity == 255
                            && mask_index < 2
                            && !area.is_empty()
                            && original > 0
                        {
                            work.push((calls, original));
                        }
                    }
                }
            }
        }
        // Exact output oracles for every blend/opacity/clip precede the actual work assertion.
        assert!(!work.is_empty());
        for (calls, original) in work {
            assert!(calls < original, "layer spans made {calls} scalar calls for {original} source pixels");
        }
    }

    #[test]
    fn solid_spans_preserve_exact_pixels_without_repeated_opaque_blends() {
        let mut coverage = vec![0; 2048];
        coverage[1..4].fill(128);
        coverage[4..2047].fill(255);
        for source in [[60, 40, 20, 255], [60, 40, 20, 128]] {
            let mut expected = [90, 60, 30, 120].repeat(2048);
            let mut actual = expected.clone();
            for (d, c) in expected.chunks_exact_mut(4).zip(&coverage) {
                over(d, source, *c);
            }
            BLEND_CALLS.with(|n| n.set(0));
            paint_row(
                &mut Surface {
                    data: &mut actual,
                    rect: PixelRect::new(0, 0, 2048, 1),
                    opaque: None,
                    excess: None,
                },
                0,
                0,
                2048,
                &coverage,
                &Shader::Solid(source),
                &mut Vec::new(),
            );
            let calls = BLEND_CALLS.with(std::cell::Cell::get);
            assert_eq!(actual, expected);
            if source[3] == 255 {
                assert!(calls < 8, "opaque spans blended {calls} pixels");
            }
        }
    }

    #[test]
    fn opaque_box_rows_keep_exact_pixels_without_repeated_coverage_scans() {
        fn oracle(data: &mut [u8], bounds: PixelRect, clip: PixelRect, r: [f64; 4], color: Px) {
            let area = PixelRect::outer(r[0], r[1], r[2], r[3]).intersect(&clip).intersect(&bounds);
            for y in area.y0..area.y1 {
                let oy = (r[3].min(f64::from(y) + 1.0) - r[1].max(f64::from(y))).clamp(0.0, 1.0);
                for x in area.x0..area.x1 {
                    let ox = (r[2].min(f64::from(x) + 1.0) - r[0].max(f64::from(x))).clamp(0.0, 1.0);
                    let coverage = unit_to_u8((ox * oy) as f32);
                    let at =
                        ((y - bounds.y0) as usize * bounds.width() as usize + (x - bounds.x0) as usize) * 4;
                    over(&mut data[at..at + 4], color, coverage);
                }
            }
        }
        fn draw(data: &mut [u8], bounds: PixelRect, clip: PixelRect, r: [f64; 4], color: Px) {
            fill_box(
                &mut Surface { data, rect: bounds, opaque: None, excess: None },
                r,
                clip,
                &Shader::Solid(color),
                &mut Vec::new(),
                &mut Vec::new(),
                &mut Vec::new(),
            );
        }
        let bounds = PixelRect::new(-3, -2, 61, 45);
        let before: Vec<u8> = (0..bounds.area())
            .flat_map(|i| {
                let a = ((i * 17) % 256) as u8;
                [a / 2, a / 3, a / 7, a]
            })
            .collect();
        for r in [
            [1.0, 2.0, 58.0, 42.0],
            [1.5, 2.25, 58.75, 42.375],
            [1.000001, 2.000001, 58.99999, 42.9999],
            [-9.75, -7.4, 69.5, 52.125],
            [2.25, 3.5, 2.75, 4.0],
            [2.25, 3.5, 22.75, 4.0],
        ] {
            for clip in [
                bounds,
                PixelRect::new(-1, 0, 52, 30),
                PixelRect::new(5, 4, 6, 36),
                PixelRect::new(5, 4, 58, 5),
                PixelRect::new(100, 100, 105, 105),
            ] {
                for color in [[61, 29, 13, 255], [61, 29, 13, 128]] {
                    let mut expected = before.clone();
                    oracle(&mut expected, bounds, clip, r, color);
                    let mut actual = before.clone();
                    draw(&mut actual, bounds, clip, r, color);
                    assert_eq!(actual, expected, "box {r:?}, damage {clip:?}, color {color:?}");
                }
            }
        }
        let bounds = PixelRect::new(0, 0, 1026, 100);
        let r = [0.25, 0.25, 1024.75, 98.75];
        let color = [61, 29, 13, 255];
        let mut expected = [90, 60, 30, 120].repeat(bounds.area());
        oracle(&mut expected, bounds, bounds, r, color);
        let mut actual = [90, 60, 30, 120].repeat(bounds.area());
        COVERAGE_INSPECTIONS.with(|n| n.set(0));
        draw(&mut actual, bounds, bounds, r, color);
        let inspected = COVERAGE_INSPECTIONS.with(std::cell::Cell::get);
        assert_eq!(actual, expected, "large fractional box remains pixel-exact");
        assert!(inspected < 6 * bounds.width() as usize, "inspected {inspected} coverage bytes");
    }

    #[test]
    fn over_is_exact_for_opaque_and_transparent_sources() {
        let mut d = [10, 20, 30, 255];
        over(&mut d, [0, 0, 0, 0], 255);
        assert_eq!(d, [10, 20, 30, 255]);
        over(&mut d, [200, 100, 0, 255], 255);
        assert_eq!(d, [200, 100, 0, 255]);
        over(&mut d, [0, 0, 255, 255], 128);
        assert_eq!(d, [100, 50, 128, 255]);
    }

    #[test]
    fn over_keeps_premultiplied_invariant() {
        for sa in [1u8, 77, 128, 254] {
            for cov in [1u8, 100, 255] {
                let mut d = [90, 60, 30, 120];
                over(&mut d, [sa, sa / 2, 0, sa], cov);
                assert!(d[0] <= d[3] && d[1] <= d[3] && d[2] <= d[3], "{d:?}");
            }
        }
    }
}
