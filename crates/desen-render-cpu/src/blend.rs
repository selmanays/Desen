//! W3C Compositing Level 1 blend modes, composited source-over in
//! premultiplied sRGB. Only IEEE-exact operations are used (+, −, ×, ÷,
//! sqrt), so results are identical on every platform.

use crate::paint::Px;
use desen_frame::Blend;

/// Blends `src` scaled by coverage `cov` onto `dst` with `mode`.
pub(crate) fn blend(dst: &mut [u8], src: Px, cov: u8, mode: Blend) {
    if cov == 0 || src[3] == 0 || dst.len() < 4 {
        return;
    }
    let c = f32::from(cov) / 255.0;
    let a_s = f32::from(src[3]) / 255.0 * c;
    let a_b = f32::from(dst[3]) / 255.0;
    let mut cs = [0.0f32; 3];
    let mut cb = [0.0f32; 3];
    let mut us = [0.0f32; 3];
    let mut ub = [0.0f32; 3];
    for i in 0..3 {
        cs[i] = f32::from(src[i]) / 255.0 * c;
        cb[i] = f32::from(dst[i]) / 255.0;
        us[i] = if a_s > 0.0 { (cs[i] / a_s).min(1.0) } else { 0.0 };
        ub[i] = if a_b > 0.0 { (cb[i] / a_b).min(1.0) } else { 0.0 };
    }
    let mixed = mix(ub, us, mode);
    let a_o = a_s + a_b * (1.0 - a_s);
    let alpha = (a_o * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    for i in 0..3 {
        let co = cs[i] * (1.0 - a_b) + cb[i] * (1.0 - a_s) + a_s * a_b * mixed[i];
        dst[i] = ((co * 255.0 + 0.5).clamp(0.0, 255.0) as u8).min(alpha);
    }
    dst[3] = alpha;
}

/// Source-over with real backdrop replacement coverage, never inferred from colour alpha.
pub(crate) fn replacement(dst: &mut [u8], src: Px, cov: u8, mode: Blend, replacement: f32) {
    let c = f32::from(cov) / 255.0;
    let a_s = f32::from(src[3]) / 255.0 * c;
    let a_b = f32::from(dst[3]) / 255.0;
    let cs = [src[0], src[1], src[2]].map(|value| f32::from(value) / 255.0 * c);
    let cb = [dst[0], dst[1], dst[2]].map(|value| f32::from(value) / 255.0);
    let mixed = mix(
        cb.map(|value| if a_b > 0.0 { (value / a_b).min(1.0) } else { 0.0 }),
        cs.map(|value| if a_s > 0.0 { (value / a_s).min(1.0) } else { 0.0 }),
        mode,
    );
    let alpha = a_s + a_b * (1.0 - replacement);
    for i in 0..3 {
        let color = if mode == Blend::Normal {
            cs[i] + cb[i] * (1.0 - replacement)
        } else {
            cs[i] * (1.0 - a_b) + cb[i] * (1.0 - replacement) + a_s * a_b * mixed[i]
        };
        dst[i] = (color.clamp(0.0, alpha) * 255.0).round() as u8;
    }
    dst[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// `B(Cb, Cs)` on unpremultiplied colours.
fn mix(b: [f32; 3], s: [f32; 3], mode: Blend) -> [f32; 3] {
    let sep = |f: fn(f32, f32) -> f32| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])];
    match mode {
        Blend::Normal => s,
        Blend::Multiply => sep(|b, s| b * s),
        Blend::Screen => sep(screen),
        Blend::Overlay => sep(|b, s| hard_light(s, b)),
        Blend::Darken => sep(f32::min),
        Blend::Lighten => sep(f32::max),
        Blend::ColorDodge => sep(|b, s| {
            if b == 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }),
        Blend::ColorBurn => sep(|b, s| {
            if b >= 1.0 {
                1.0
            } else if s == 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }),
        Blend::HardLight => sep(hard_light),
        Blend::SoftLight => sep(|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        Blend::Difference => sep(|b, s| (b - s).abs()),
        Blend::Exclusion => sep(|b, s| b + s - 2.0 * b * s),
        Blend::Hue => set_lum(set_sat(s, sat(b)), lum(b)),
        Blend::Saturation => set_lum(set_sat(b, sat(s)), lum(b)),
        Blend::HueSaturation => set_lum(s, lum(b)),
        Blend::Luminosity => set_lum(b, lum(s)),
    }
}

fn screen(b: f32, s: f32) -> f32 {
    b + s - b * s
}

fn hard_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 { b * 2.0 * s } else { screen(b, 2.0 * s - 1.0) }
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn clip_color(c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    let mut out = c;
    if n < 0.0 && l - n != 0.0 {
        for v in &mut out {
            *v = l + (*v - l) * l / (l - n);
        }
    }
    if x > 1.0 && x - l != 0.0 {
        for v in &mut out {
            *v = l + (*v - l) * (1.0 - l) / (x - l);
        }
    }
    out
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color([c[0] + d, c[1] + d, c[2] + d])
}

fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    // Indices of the smallest, middle and largest component; ties keep order.
    let mut idx = [0usize, 1, 2];
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    if c[idx[1]] > c[idx[2]] {
        idx.swap(1, 2);
    }
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    let [lo, mid, hi] = idx;
    let mut out = [0.0f32; 3];
    if c[hi] > c[lo] {
        out[mid] = (c[mid] - c[lo]) * s / (c[hi] - c[lo]);
        out[hi] = s;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiply_and_screen_on_opaque_pixels() {
        let mut d = [128, 255, 0, 255];
        blend(&mut d, [128, 128, 128, 255], 255, Blend::Multiply);
        assert_eq!(d, [64, 128, 0, 255]);
        let mut d = [128, 255, 0, 255];
        blend(&mut d, [128, 128, 128, 255], 255, Blend::Screen);
        assert_eq!(d, [192, 255, 128, 255]);
    }

    #[test]
    fn blending_onto_transparent_is_normal() {
        for mode in [Blend::Multiply, Blend::Difference, Blend::Hue, Blend::Luminosity] {
            let mut d = [0, 0, 0, 0];
            blend(&mut d, [40, 80, 120, 200], 255, mode);
            assert_eq!(d, [40, 80, 120, 200], "{mode:?}");
        }
    }

    #[test]
    fn luminosity_keeps_backdrop_hue() {
        let mut d = [255, 0, 0, 255];
        blend(&mut d, [255, 255, 255, 255], 255, Blend::Luminosity);
        assert_eq!(d, [255, 255, 255, 255]);
        let mut d = [0, 0, 0, 255];
        blend(&mut d, [255, 0, 0, 255], 255, Blend::HueSaturation);
        assert_eq!(d, [0, 0, 0, 255]);
    }
}
