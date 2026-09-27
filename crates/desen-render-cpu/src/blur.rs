//! Gaussian blur of coverage masks, for shadows (schema/02 PA5).
//!
//! The kernel is computed with only IEEE-exact operations, and each output
//! pixel depends only on the mask around it, so a blur limited to damage
//! equals a full one.

use crate::geom::PixelRect;
use crate::raster::Mask;

/// `e^(−x)` for `0 ≤ x ≤ 64` from `+ − × ÷` alone: a Taylor series on
/// `x / 2^n < 1/2`, squared back `n` times.
pub(crate) fn exp_neg(x: f64) -> f64 {
    if !(0.0..=64.0).contains(&x) {
        return if x > 64.0 { 0.0 } else { 1.0 };
    }
    let mut r = x;
    let mut n = 0;
    while r >= 0.5 {
        r *= 0.5;
        n += 1;
    }
    let mut term = 1.0f64;
    let mut sum = 1.0f64;
    for k in 1..=20 {
        term *= -r / f64::from(k);
        sum += term;
    }
    for _ in 0..n {
        sum *= sum;
    }
    sum
}

/// Larger device σ are not blurred (the work grows with σ).
pub(crate) const MAX_SIGMA: f64 = 64.0;

/// How far a blur of `sigma` (at most [`MAX_SIGMA`]) reaches, in pixels.
pub(crate) fn radius(sigma: f64) -> i32 {
    (3.0 * sigma.clamp(0.0, MAX_SIGMA)).ceil().max(1.0) as i32
}

/// Fills `kernel` with the normalized weights of a Gaussian with standard
/// deviation `sigma` (device px) over `−radius..=radius` and returns the
/// radius, `⌈3σ⌉`.
pub(crate) fn kernel(sigma: f64, kernel: &mut Vec<f32>) -> i32 {
    let radius = radius(sigma);
    let two_s2 = 2.0 * sigma * sigma;
    kernel.clear();
    let mut total = 0.0f64;
    for i in -radius..=radius {
        let d = f64::from(i);
        let w = exp_neg(d * d / two_s2);
        total += w;
        kernel.push(w as f32);
    }
    let inv = (1.0 / total) as f32;
    for w in kernel.iter_mut() {
        *w *= inv;
    }
    radius
}

/// Scratch buffers kept between frames.
#[derive(Debug, Default)]
pub(crate) struct BlurScratch {
    kernel: Vec<f32>,
    rows: Vec<f32>,
    pub(crate) out: Vec<f32>,
}

/// Blurs `mask` (coverage outside it is zero) with a Gaussian of `sigma`
/// device px and leaves the values, `0..=1`, for the pixels of `area` in
/// `scratch.out`, row-major. `mask` must hold every covered pixel within
/// the kernel radius of `area`.
pub(crate) fn blur(mask: &Mask, sigma: f64, area: PixelRect, scratch: &mut BlurScratch) {
    let BlurScratch { kernel: k, rows, out } = scratch;
    let radius = kernel(sigma, k);
    let width = area.width() as usize;
    let height = area.height() as usize;
    out.clear();
    out.resize(width * height, 0.0);
    if area.is_empty() {
        return;
    }
    // Horizontal pass over the rows the vertical pass reads.
    let y0 = area.y0 - radius;
    let row_count = height + 2 * radius as usize;
    rows.clear();
    rows.resize(width * row_count, 0.0);
    for (r, line) in rows.chunks_exact_mut(width).enumerate() {
        let y = y0 + r as i32;
        if y < mask.rect.y0 || y >= mask.rect.y1 {
            continue;
        }
        for (i, v) in line.iter_mut().enumerate() {
            let x = area.x0 + i as i32;
            let lo = (x - radius).max(mask.rect.x0);
            let hi = (x + radius + 1).min(mask.rect.x1);
            let mut sum = 0.0f32;
            if lo < hi {
                let cov = mask.row(y, lo, hi);
                let first = (lo - (x - radius)) as usize;
                for (c, w) in cov.iter().zip(k.iter().skip(first)) {
                    sum += f32::from(*c) * w;
                }
            }
            *v = sum / 255.0;
        }
    }
    // Vertical pass.
    for (j, line) in out.chunks_exact_mut(width).enumerate() {
        for (i, v) in line.iter_mut().enumerate() {
            let mut sum = 0.0f32;
            for (t, w) in k.iter().enumerate() {
                if let Some(h) = rows.get((j + t) * width + i) {
                    sum += h * w;
                }
            }
            *v = sum.clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_matches_known_values() {
        let cases = [
            (0.0, 1.0),
            (0.5, 0.606_530_659_712_633_4),
            (1.0, 0.367_879_441_171_442_3),
            (4.5, 0.011_108_996_538_242_3),
        ];
        for (x, expected) in cases {
            let got = exp_neg(x);
            assert!((got - expected).abs() < 1e-14 * expected.max(1e-3) * 100.0, "{x}: {got}");
        }
        assert_eq!(exp_neg(100.0), 0.0);
        assert_eq!(exp_neg(f64::NAN), 1.0);
    }

    #[test]
    fn kernel_is_normalized_and_symmetric() {
        let mut k = Vec::new();
        let radius = kernel(2.5, &mut k);
        assert_eq!(radius, 8);
        assert_eq!(k.len(), 17);
        let total: f32 = k.iter().sum();
        assert!((total - 1.0).abs() < 1e-5);
        for i in 0..k.len() / 2 {
            assert_eq!(k[i], k[k.len() - 1 - i]);
        }
    }

    #[test]
    fn blurred_half_plane_is_one_half_at_the_edge() {
        let mut mask = Mask::default();
        mask.reset(PixelRect::new(0, 0, 40, 4));
        for row in mask.data.chunks_exact_mut(40) {
            row[..20].fill(255);
        }
        let mut scratch = BlurScratch::default();
        let area = PixelRect::new(0, 2, 40, 3);
        blur(&mask, 3.0, area, &mut scratch);
        // The rows above and below the mask are empty, so the vertical pass
        // loses weight; compare a column deep inside with the two at the edge.
        let inside = scratch.out[10];
        let left = scratch.out[19];
        let right = scratch.out[20];
        assert!((left + right - inside).abs() < 1e-5, "{left} + {right} vs {inside}");
        assert!(scratch.out[39] < 1e-3);
    }
}
