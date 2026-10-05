//! Premultiplied sRGB compositing into RGBA8 surfaces (09 §3.2 item 12).

use crate::geom::PixelRect;
use crate::paint::{Px, Shader, div255};
use crate::raster::{Mask, unit_to_u8};
use desen_frame::Blend;

#[cfg(test)]
thread_local! {
    static BLEND_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Premultiplied RGBA8 pixels covering `rect` in device space, row-major.
pub(crate) struct Surface<'a> {
    pub(crate) data: &'a mut [u8],
    pub(crate) rect: PixelRect,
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

    pub(crate) fn clear(&mut self, rect: PixelRect) {
        let rect = rect.intersect(&self.rect);
        for y in rect.y0..rect.y1 {
            self.row_mut(y, rect.x0, rect.x1).fill(0);
        }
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
    let s = if cov == 255 {
        src
    } else {
        let c = u32::from(cov);
        [
            div255(u32::from(src[0]) * c) as u8,
            div255(u32::from(src[1]) * c) as u8,
            div255(u32::from(src[2]) * c) as u8,
            div255(u32::from(src[3]) * c) as u8,
        ]
    };
    if s[3] == 255 {
        dst.copy_from_slice(&s);
        return;
    }
    let inv = 255 - u32::from(s[3]);
    for (d, s) in dst.iter_mut().zip(s) {
        *d = (u32::from(s) + div255(u32::from(*d) * inv)) as u8;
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
    for y in area.y0..area.y1 {
        let oy = overlap(y, y0, y1);
        let cov: &[u8] = if oy == 1.0 {
            full
        } else {
            for (c, ox) in partial.iter_mut().zip(columns.iter()) {
                *c = unit_to_u8((ox * oy) as f32);
            }
            partial
        };
        paint_row(dst, y, area.x0, area.x1, cov, shader, colors);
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
                        for d in span.chunks_exact_mut(4) {
                            over(d, *px, c);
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

/// Finds a coverage span a word at a time, then its exact last column.
fn constant_prefix(cov: &[u8], value: u8) -> usize {
    let word = u64::from(value) * 0x0101_0101_0101_0101;
    let mut at = 0;
    while let Some(bytes) = cov.get(at..at + 8) {
        let Ok(bytes) = bytes.try_into() else { break };
        if u64::from_le_bytes(bytes) != word {
            break;
        }
        at += 8;
    }
    at + cov[at..].iter().position(|next| *next != value).unwrap_or(cov.len() - at)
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
    for y in area.y0..area.y1 {
        let s_row = src.row(y, area.x0, area.x1);
        let cov = coverage.map(|m| m.row(y, area.x0, area.x1));
        let d_row = dst.row_mut(y, area.x0, area.x1);
        for (i, (d, s)) in d_row.chunks_exact_mut(4).zip(s_row.chunks_exact(4)).enumerate() {
            let c = match cov {
                Some(c) => match c.get(i) {
                    Some(c) => div255(u32::from(*c) * u32::from(opacity)) as u8,
                    None => 0,
                },
                None => opacity,
            };
            let s = [s[0], s[1], s[2], s[3]];
            if blend == Blend::Normal {
                over(d, s, c);
            } else {
                crate::blend::blend(d, s, c, blend);
            }
        }
    }
}

/// Multiplies every pixel of `surface` by the alpha of the same pixel of
/// `mask`; pixels the mask does not cover become transparent.
pub(crate) fn apply_alpha_mask(surface: &mut Surface<'_>, mask: &Surface<'_>) {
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
                &mut Surface { data: &mut actual, rect: PixelRect::new(0, 0, 2048, 1) },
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
