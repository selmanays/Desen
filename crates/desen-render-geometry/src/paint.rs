//! Paint evaluation: solid colours and gradients as premultiplied RGBA8.

use crate::geom::Mat3;
use desen_frame::{Gradient, GradientKind, GradientStop, Paint, Rgba8};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// A premultiplied RGBA8 pixel.
pub type Px = [u8; 4];

/// Exact `round(v / 255)` for `v ≤ 255 · 255`.
#[inline]
pub fn div255(v: u32) -> u32 {
    let v = v + 128;
    (v + (v >> 8)) >> 8
}

pub fn premultiply(c: Rgba8) -> Px {
    let a = u32::from(c.a);
    [
        div255(u32::from(c.r) * a) as u8,
        div255(u32::from(c.g) * a) as u8,
        div255(u32::from(c.b) * a) as u8,
        c.a,
    ]
}

/// A paint ready to evaluate at device pixels.
#[derive(Debug, Clone, Copy)]
pub enum Shader<'a> {
    Solid(Px),
    Gradient(GradientShader<'a>),
}

#[derive(Debug, Clone, Copy)]
pub struct GradientShader<'a> {
    stops: &'a [GradientStop],
    /// Device → layer.
    inverse: Mat3,
    geometry: Geometry,
}

#[derive(Debug, Clone, Copy)]
enum Geometry {
    /// `t = (p − from) · dir`, with `dir` scaled by 1 / |to − from|².
    Linear {
        from: [f64; 2],
        dir: [f64; 2],
    },
    Radial {
        center: [f64; 2],
        inv_radius: f64,
    },
    /// `t` is the angle clockwise from the top in turns, minus `start`,
    /// wrapped to `[0, 1)`.
    Angular {
        center: [f64; 2],
        start: f64,
    },
}

impl<'a> Shader<'a> {
    /// Prepares `paint`, whose geometry is in the space `m` maps to device
    /// px; `None` when nothing is visible (no stops, or a singular matrix).
    pub fn new(paint: &'a Paint, m: &Mat3) -> Option<Shader<'a>> {
        match paint {
            Paint::Solid(c) => Some(Shader::Solid(premultiply(*c))),
            Paint::Gradient(g) => gradient(g, m),
        }
    }

    pub fn is_transparent(&self) -> bool {
        matches!(self, Shader::Solid(px) if px[3] == 0)
    }

    /// The colour at the centre of device pixel `(x, y)`.
    pub fn at(&self, x: i32, y: i32) -> Px {
        match self {
            Shader::Solid(px) => *px,
            Shader::Gradient(g) => g.at(x, y),
        }
    }

    /// Fills `out` with the colours of row `y` from column `x0` on.
    pub fn row(&self, y: i32, x0: i32, out: &mut [Px]) {
        match self {
            Shader::Solid(px) => out.fill(*px),
            Shader::Gradient(g) => {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = g.at(x0 + i as i32, y);
                }
            }
        }
    }
}

fn gradient<'a>(g: &'a Gradient, m: &Mat3) -> Option<Shader<'a>> {
    let (first, last) = (g.stops.first()?, g.stops.last()?);
    if g.stops.len() == 1 {
        return Some(Shader::Solid(premultiply(first.color)));
    }
    let geometry = match g.kind {
        GradientKind::Linear { from, to } => {
            let from = [f64::from(from.x), f64::from(from.y)];
            let d = [f64::from(to.x) - from[0], f64::from(to.y) - from[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            // SVG: a zero-length gradient paints its last stop.
            if len2 == 0.0 || !len2.is_finite() {
                return Some(Shader::Solid(premultiply(last.color)));
            }
            Geometry::Linear { from, dir: [d[0] / len2, d[1] / len2] }
        }
        GradientKind::Radial { center, radius } => {
            let radius = f64::from(radius);
            if radius <= 0.0 || !radius.is_finite() {
                return Some(Shader::Solid(premultiply(last.color)));
            }
            Geometry::Radial { center: [f64::from(center.x), f64::from(center.y)], inv_radius: 1.0 / radius }
        }
        GradientKind::Angular { center, start } => {
            let start = f64::from(start) / 360.0;
            Geometry::Angular {
                center: [f64::from(center.x), f64::from(center.y)],
                start: if start.is_finite() { start - start.floor() } else { 0.0 },
            }
        }
    };
    let inverse = m.inverse()?;
    Some(Shader::Gradient(GradientShader { stops: &g.stops, inverse, geometry }))
}

/// `atan z` for `0 ≤ z ≤ 1` from `+ − × ÷` alone, so every platform gets
/// the same bits: above tan(π/8), `atan z = π/4 + atan((z − 1)/(z + 1))`;
/// then a Taylor series on `|z| ≤ tan(π/8)`, accurate to about 1e-13.
fn atan_unit(z: f64) -> f64 {
    const TAN_PI_8: f64 = 0.414_213_562_373_095_1;
    let (base, z) = if z > TAN_PI_8 { (FRAC_PI_4, (z - 1.0) / (z + 1.0)) } else { (0.0, z) };
    let z2 = z * z;
    let mut power = z;
    let mut sum = z;
    for k in 1..=15 {
        power *= -z2;
        sum += power / f64::from(2 * k + 1);
    }
    base + sum
}

/// The angle of `(dx, dy)` (y down) clockwise from the top, in turns in
/// `[0, 1)`.
pub fn turns_from_top(dx: f64, dy: f64) -> f64 {
    // Clockwise from the top on a y-down screen is atan2(dx, −dy).
    let (y, x) = (dx, -dy);
    let (ax, ay) = (x.abs(), y.abs());
    if !(ax > 0.0 || ay > 0.0) {
        return 0.0;
    }
    let a = if ay <= ax { atan_unit(ay / ax) } else { FRAC_PI_2 - atan_unit(ax / ay) };
    let a = if x < 0.0 { PI - a } else { a };
    let a = if y < 0.0 { 2.0 * PI - a } else { a };
    let t = a / (2.0 * PI);
    if t >= 1.0 { 0.0 } else { t }
}

impl GradientShader<'_> {
    fn at(&self, x: i32, y: i32) -> Px {
        let [px, py, w] = self.inverse.map_h(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let (lx, ly) = if w != 0.0 { (px / w, py / w) } else { (px, py) };
        let t = match self.geometry {
            Geometry::Linear { from, dir } => (lx - from[0]) * dir[0] + (ly - from[1]) * dir[1],
            Geometry::Radial { center, inv_radius } => {
                let dx = lx - center[0];
                let dy = ly - center[1];
                (dx * dx + dy * dy).sqrt() * inv_radius
            }
            Geometry::Angular { center, start } => {
                let t = turns_from_top(lx - center[0], ly - center[1]) - start;
                if t < 0.0 { t + 1.0 } else { t }
            }
        };
        self.color(t as f32)
    }

    /// Stop positions are made non-decreasing; outside the stops the end
    /// colours extend (09 §3.2 item 13); between stops premultiplied colours
    /// interpolate linearly (item 12).
    fn color(&self, t: f32) -> Px {
        let mut prev = match self.stops.first() {
            Some(s) => s,
            None => return [0; 4],
        };
        let mut prev_at = prev.at;
        if t <= prev_at || t.is_nan() {
            return premultiply(prev.color);
        }
        for stop in self.stops.iter().skip(1) {
            let at = stop.at.max(prev_at);
            if t < at {
                let f = (t - prev_at) / (at - prev_at);
                return lerp(premul_f(prev.color), premul_f(stop.color), f);
            }
            prev = stop;
            prev_at = at;
        }
        premultiply(prev.color)
    }
}

fn premul_f(c: Rgba8) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [f32::from(c.r) * a, f32::from(c.g) * a, f32::from(c.b) * a, f32::from(c.a)]
}

fn lerp(a: [f32; 4], b: [f32; 4], f: f32) -> Px {
    let mut out = [0u8; 4];
    for i in 0..4 {
        let v = a[i] + (b[i] - a[i]) * f;
        out[i] = (v + 0.5).clamp(0.0, 255.0) as u8;
    }
    // Rounding must not break the premultiplied invariant.
    let alpha = out[3];
    for c in &mut out[..3] {
        *c = (*c).min(alpha);
    }
    out
}
