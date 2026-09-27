//! Damage: the device pixels a frame repaints (09 §3.2 item 6).

use crate::geom::PixelRect;
use desen_frame::Rect;

/// Above this many disjoint rectangles the bounding box is repainted
/// instead; repainting extra pixels gives the same result.
const MAX_RECTS: usize = 32;

/// Converts damage rectangles to disjoint pixel rectangles inside `frame`,
/// ordered top to bottom, then left to right. Non-finite damage repaints the
/// whole frame.
pub(crate) fn damage_region(damage: &[Rect], frame: PixelRect, out: &mut Vec<PixelRect>) {
    out.clear();
    let mut rects = Vec::with_capacity(damage.len());
    for r in damage {
        let (x0, y0) = (f64::from(r.x), f64::from(r.y));
        let (x1, y1) = (x0 + f64::from(r.width), y0 + f64::from(r.height));
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            out.push(frame);
            return;
        }
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let p = PixelRect::outer(x0, y0, x1, y1).intersect(&frame);
        if !p.is_empty() {
            rects.push(p);
        }
    }
    if rects.is_empty() {
        return;
    }
    let mut ys: Vec<i32> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    ys.sort_unstable();
    ys.dedup();
    let mut spans: Vec<(i32, i32)> = Vec::new();
    // Indices in `out` of rectangles ending at the current band's top.
    let mut open: Vec<usize> = Vec::new();
    let mut next_open: Vec<usize> = Vec::new();
    for band in ys.windows(2) {
        let (ya, yb) = (band[0], band[1]);
        spans.clear();
        spans.extend(rects.iter().filter(|r| r.y0 <= ya && r.y1 >= yb).map(|r| (r.x0, r.x1)));
        spans.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::with_capacity(spans.len());
        for &(a, b) in &spans {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        next_open.clear();
        for (a, b) in merged {
            let extend = open
                .iter()
                .copied()
                .find(|&i| out.get(i).is_some_and(|r: &PixelRect| r.x0 == a && r.x1 == b && r.y1 == ya));
            match extend.and_then(|i| out.get_mut(i).map(|r| (i, r))) {
                Some((i, r)) => {
                    r.y1 = yb;
                    next_open.push(i);
                }
                None => {
                    next_open.push(out.len());
                    out.push(PixelRect::new(a, ya, b, yb));
                }
            }
        }
        std::mem::swap(&mut open, &mut next_open);
    }
    if out.len() > MAX_RECTS {
        let bounds = out.iter().fold(PixelRect::EMPTY, |acc, r| acc.union(r));
        out.clear();
        out.push(bounds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(damage: &[Rect]) -> Vec<PixelRect> {
        let mut out = Vec::new();
        damage_region(damage, PixelRect::new(0, 0, 100, 100), &mut out);
        out
    }

    #[test]
    fn overlapping_rects_become_disjoint() {
        let out = region(&[Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(5.0, 5.0, 10.0, 10.0)]);
        assert_eq!(
            out,
            vec![PixelRect::new(0, 0, 10, 5), PixelRect::new(0, 5, 15, 10), PixelRect::new(5, 10, 15, 15)]
        );
        let area: usize = out.iter().map(|r| r.area()).sum();
        assert_eq!(area, 175);
    }

    #[test]
    fn fractional_rects_grow_to_pixels_and_clip_to_the_frame() {
        let out = region(&[Rect::new(-3.5, 98.2, 10.1, 5.0)]);
        assert_eq!(out, vec![PixelRect::new(0, 98, 7, 100)]);
    }

    #[test]
    fn stacked_rects_merge_vertically() {
        let out = region(&[Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(0.0, 10.0, 10.0, 10.0)]);
        assert_eq!(out, vec![PixelRect::new(0, 0, 10, 20)]);
    }

    #[test]
    fn non_finite_damage_repaints_everything() {
        let out = region(&[Rect::new(f32::NAN, 0.0, 1.0, 1.0)]);
        assert_eq!(out, vec![PixelRect::new(0, 0, 100, 100)]);
    }
}
