//! Paint evaluation: solid colours and gradients as premultiplied RGBA8.

use crate::geom::Mat3;
use desen_frame::{Gradient, GradientKind, GradientStop, Paint, Rgba8};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// A premultiplied RGBA8 pixel.
pub(crate) type Px = [u8; 4];

/// Exact `round(v / 255)` for `v ≤ 255 · 255`.
#[inline]
pub(crate) fn div255(v: u32) -> u32 {
    let v = v + 128;
    (v + (v >> 8)) >> 8
}

pub(crate) fn premultiply(c: Rgba8) -> Px {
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
pub(crate) enum Shader<'a> {
    Solid(Px),
    Gradient(GradientShader<'a>),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GradientShader<'a> {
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
    pub(crate) fn new(paint: &'a Paint, m: &Mat3) -> Option<Shader<'a>> {
        match paint {
            Paint::Solid(c) => Some(Shader::Solid(premultiply(*c))),
            Paint::Gradient(g) => gradient(g, m),
        }
    }

    pub(crate) fn is_transparent(&self) -> bool {
        matches!(self, Shader::Solid(px) if px[3] == 0)
    }

    /// The colour at the centre of device pixel `(x, y)`.
    pub(crate) fn at(&self, x: i32, y: i32) -> Px {
        match self {
            Shader::Solid(px) => *px,
            Shader::Gradient(g) => g.at(x, y),
        }
    }

    /// Fills `out` with the colours of row `y` from column `x0` on.
    pub(crate) fn row(&self, y: i32, x0: i32, out: &mut [Px]) {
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
pub(crate) fn turns_from_top(dx: f64, dy: f64) -> f64 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use desen_frame::Point;

    #[test]
    fn div255_rounds_exactly() {
        for v in 0..=(255 * 255) {
            let expected = ((f64::from(v) / 255.0) + 0.5).floor() as u32;
            assert_eq!(div255(v), expected, "{v}");
        }
    }

    fn stops() -> Vec<GradientStop> {
        vec![
            GradientStop { at: 0.0, color: Rgba8::new(255, 0, 0, 255) },
            GradientStop { at: 1.0, color: Rgba8::new(0, 0, 255, 255) },
        ]
    }

    #[test]
    fn linear_gradient_interpolates_and_extends() {
        let paint = Paint::Gradient(Gradient {
            stops: stops(),
            kind: GradientKind::Linear { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 10.0, y: 0.0 } },
        });
        let shader = Shader::new(&paint, &Mat3::IDENTITY).unwrap();
        assert_eq!(shader.at(-5, 0), [255, 0, 0, 255]);
        assert_eq!(shader.at(20, 3), [0, 0, 255, 255]);
        // Pixel 4's centre is t = 0.45.
        assert_eq!(shader.at(4, 0), [140, 0, 115, 255]);
    }

    #[test]
    fn radial_gradient_follows_distance() {
        let paint = Paint::Gradient(Gradient {
            stops: stops(),
            kind: GradientKind::Radial { center: Point { x: 0.5, y: 0.5 }, radius: 10.0 },
        });
        let shader = Shader::new(&paint, &Mat3::IDENTITY).unwrap();
        assert_eq!(shader.at(0, 0), [255, 0, 0, 255]);
        assert_eq!(shader.at(5, 0), [128, 0, 128, 255]);
        assert_eq!(shader.at(0, 12), [0, 0, 255, 255]);
    }

    #[test]
    fn turns_run_clockwise_from_the_top() {
        assert_eq!(turns_from_top(0.0, -1.0), 0.0);
        assert_eq!(turns_from_top(1.0, 0.0), 0.25);
        assert_eq!(turns_from_top(0.0, 1.0), 0.5);
        assert_eq!(turns_from_top(-1.0, 0.0), 0.75);
        assert_eq!(turns_from_top(0.0, 0.0), 0.0);
        for i in 0..720 {
            let a = f64::from(i) * 0.5 + 0.25;
            let (dx, dy) = ((a.to_radians()).sin() * 3.0, -(a.to_radians()).cos() * 3.0);
            let t = turns_from_top(dx, dy);
            assert!((t - a / 360.0).abs() < 1e-12, "{a}: {t}");
        }
    }

    #[test]
    fn angular_gradient_starts_at_its_start_angle() {
        let paint = |start| {
            Paint::Gradient(Gradient {
                stops: stops(),
                kind: GradientKind::Angular { center: Point { x: 10.0, y: 10.0 }, start },
            })
        };
        let (from_top, from_right) = (paint(0.0), paint(450.0));
        let top = Shader::new(&from_top, &Mat3::IDENTITY).unwrap();
        // Just right of the top is near t = 0, just left of it near t = 1.
        assert!(top.at(10, 0)[0] > 250);
        assert!(top.at(9, 0)[2] > 250);
        // The two pixels either side of straight down sit symmetrically
        // around halfway.
        let (a, b) = (top.at(9, 19), top.at(10, 19));
        assert!(a[0] < b[0] && (i32::from(a[0]) + i32::from(b[0]) - 255).abs() <= 1, "{a:?} {b:?}");
        let right = Shader::new(&from_right, &Mat3::IDENTITY).unwrap();
        assert!(right.at(19, 10)[0] > 250);
        assert!(right.at(19, 9)[2] > 250);
    }

    #[test]
    fn interpolation_is_premultiplied() {
        let paint = Paint::Gradient(Gradient {
            stops: vec![
                GradientStop { at: 0.0, color: Rgba8::new(255, 255, 255, 255) },
                GradientStop { at: 1.0, color: Rgba8::new(0, 0, 0, 0) },
            ],
            kind: GradientKind::Linear { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 1.0, y: 0.0 } },
        });
        let shader = Shader::new(&paint, &Mat3::scale_translate(10.0, 10.0, 0.0, 0.0)).unwrap();
        // Halfway: premultiplied white at half alpha, not grey.
        assert_eq!(shader.at(4, 0)[3], shader.at(4, 0)[0]);
    }
}
