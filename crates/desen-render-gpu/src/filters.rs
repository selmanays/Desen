//! Parameters for ordered point filters and premultiplied-sRGB blending.
use desen_frame::{Blend, Filter, FilterKind};
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy)]
pub struct FilterMatrix {
    pub rows: [[f32; 4]; 3],
}
#[derive(Debug, Clone, Copy)]
pub enum FilterError {
    NonFinite,
    Allocation,
}
/// Each matrix is applied in order to straight RGB, clamping after each;
/// native execution unpremultiplies and premultiplies only once per chain.
pub fn filter_matrices(filters: &[Filter]) -> Result<Vec<FilterMatrix>, FilterError> {
    let mut out = Vec::new();
    out.try_reserve_exact(filters.len()).map_err(|_| FilterError::Allocation)?;
    for filter in filters {
        if !filter.amount.is_finite() {
            return Err(FilterError::NonFinite);
        }
        let a = f64::from(filter.amount);
        let diagonal = |scale: f64, offset: f64| {
            [[scale, 0.0, 0.0, offset], [0.0, scale, 0.0, offset], [0.0, 0.0, scale, offset]]
        };
        let mix = |matrix: [[f64; 3]; 3], t: f64| {
            std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    if c == 3 { 0.0 } else { matrix[r][c] * t + if r == c { 1.0 - t } else { 0.0 } }
                })
            })
        };
        let rows = match filter.kind {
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
        };
        out.push(FilterMatrix { rows: rows.map(|row| row.map(|v| v as f32)) });
    }
    Ok(out)
}
/// Explicit bridge/shader code; no assumption about Rust enum layout.
pub fn blend_code(blend: Blend) -> u32 {
    match blend {
        Blend::Normal => 0,
        Blend::Multiply => 1,
        Blend::Screen => 2,
        Blend::Overlay => 3,
        Blend::Darken => 4,
        Blend::Lighten => 5,
        Blend::ColorDodge => 6,
        Blend::ColorBurn => 7,
        Blend::HardLight => 8,
        Blend::SoftLight => 9,
        Blend::Difference => 10,
        Blend::Exclusion => 11,
        Blend::Hue => 12,
        Blend::Saturation => 13,
        Blend::HueSaturation => 14,
        Blend::Luminosity => 15,
    }
}
