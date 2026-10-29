//! W3C Filter Effects 1 §9.6, §13.1, in premultiplied sRGB.

use crate::composite::Surface;
use desen_frame::{Filter, FilterKind};

type Matrix = [[f64; 4]; 3];

fn matrix(filter: Filter) -> Option<Matrix> {
    if !filter.amount.is_finite() {
        return None;
    }
    let a = f64::from(filter.amount);
    let diagonal =
        |s: f64, offset: f64| [[s, 0.0, 0.0, offset], [0.0, s, 0.0, offset], [0.0, 0.0, s, offset]];
    let mix = |target: [[f64; 3]; 3], t: f64| {
        std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                if c == 3 { 0.0 } else { target[r][c] * t + if r == c { 1.0 - t } else { 0.0 } }
            })
        })
    };
    Some(match filter.kind {
        FilterKind::Brightness => diagonal(a.max(0.0), 0.0),
        FilterKind::Contrast => {
            let a = a.max(0.0);
            diagonal(a, (1.0 - a) / 2.0)
        }
        FilterKind::Invert => {
            let a = a.clamp(0.0, 1.0);
            diagonal(1.0 - 2.0 * a, a)
        }
        FilterKind::Grayscale => mix([[0.2126, 0.7152, 0.0722]; 3], a.clamp(0.0, 1.0)),
        FilterKind::Sepia => {
            mix([[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]], a.clamp(0.0, 1.0))
        }
        FilterKind::Saturate => {
            let a = a.max(0.0);
            [
                [0.213 + 0.787 * a, 0.715 - 0.715 * a, 0.072 - 0.072 * a, 0.0],
                [0.213 - 0.213 * a, 0.715 + 0.285 * a, 0.072 - 0.072 * a, 0.0],
                [0.213 - 0.213 * a, 0.715 - 0.715 * a, 0.072 + 0.928 * a, 0.0],
            ]
        }
        FilterKind::HueRotate => {
            let (s, c) = a.rem_euclid(360.0).to_radians().sin_cos();
            [
                [
                    0.213 + 0.787 * c - 0.213 * s,
                    0.715 - 0.715 * c - 0.715 * s,
                    0.072 - 0.072 * c + 0.928 * s,
                    0.0,
                ],
                [
                    0.213 - 0.213 * c + 0.143 * s,
                    0.715 + 0.285 * c + 0.140 * s,
                    0.072 - 0.072 * c - 0.283 * s,
                    0.0,
                ],
                [
                    0.213 - 0.213 * c - 0.787 * s,
                    0.715 - 0.715 * c + 0.715 * s,
                    0.072 + 0.928 * c + 0.072 * s,
                    0.0,
                ],
            ]
        }
    })
}

/// Returns false if a non-finite filter was skipped. Unpremultiply once,
/// clamp after each filter, then premultiply once; transparent RGB stays zero.
pub(crate) fn apply(surface: &mut Surface<'_>, filters: &[Filter]) -> bool {
    let matrices: Vec<_> = filters.iter().filter_map(|filter| matrix(*filter)).collect();
    for pixel in surface.data.chunks_exact_mut(4) {
        let alpha = f64::from(pixel[3]);
        if alpha == 0.0 {
            pixel.fill(0);
            continue;
        }
        let mut rgb = [f64::from(pixel[0]) / alpha, f64::from(pixel[1]) / alpha, f64::from(pixel[2]) / alpha];
        for m in &matrices {
            rgb = std::array::from_fn(|r| {
                (m[r][0] * rgb[0] + m[r][1] * rgb[1] + m[r][2] * rgb[2] + m[r][3]).clamp(0.0, 1.0)
            });
        }
        for c in 0..3 {
            pixel[c] = (rgb[c] * alpha).round().clamp(0.0, alpha) as u8;
        }
    }
    matrices.len() == filters.len()
}
