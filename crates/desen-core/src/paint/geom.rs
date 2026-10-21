//! Geometry in f64 logical px, pixel snapping (spec 09 §3.4) and the
//! conversions to the Frame's f32 values (spec 09 §3.2 item 1).

/// A point in f64 px.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point64 {
    pub x: f64,
    pub y: f64,
}

impl Point64 {
    pub const fn new(x: f64, y: f64) -> Self {
        Point64 { x, y }
    }

    pub(crate) fn offset(self, by: Point64) -> Point64 {
        Point64 { x: self.x + by.x, y: self.y + by.y }
    }
}

/// A rectangle in f64 px: top-left corner and size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect64 {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect64 {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect64 { x, y, width, height }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub(crate) fn offset(self, by: Point64) -> Rect64 {
        Rect64 { x: self.x + by.x, y: self.y + by.y, ..self }
    }

    pub(crate) fn has_area(&self) -> bool {
        self.width > 0.0 && self.height > 0.0
    }
}

/// A row-major 3×3 matrix; the last row is `0 0 1` unless it is projective.
pub type Matrix = [f64; 9];

pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

pub(crate) fn translation(by: Point64) -> Matrix {
    [1.0, 0.0, by.x, 0.0, 1.0, by.y, 0.0, 0.0, 1.0]
}

pub(crate) fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [0.0; 9];
    for row in 0..3 {
        for col in 0..3 {
            m[row * 3 + col] =
                a[row * 3] * b[col] + a[row * 3 + 1] * b[3 + col] + a[row * 3 + 2] * b[6 + col];
        }
    }
    m
}

pub(crate) fn inverse(m: &Matrix) -> Option<Matrix> {
    let c00 = m[4] * m[8] - m[5] * m[7];
    let c01 = m[5] * m[6] - m[3] * m[8];
    let c02 = m[3] * m[7] - m[4] * m[6];
    let det = m[0] * c00 + m[1] * c01 + m[2] * c02;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let out = [
        c00 / det,
        (m[2] * m[7] - m[1] * m[8]) / det,
        (m[1] * m[5] - m[2] * m[4]) / det,
        c01 / det,
        (m[0] * m[8] - m[2] * m[6]) / det,
        (m[2] * m[3] - m[0] * m[5]) / det,
        c02 / det,
        (m[1] * m[6] - m[0] * m[7]) / det,
        (m[0] * m[4] - m[1] * m[3]) / det,
    ];
    out.iter().all(|x| x.is_finite()).then_some(out)
}

/// f64 → f32, round to nearest, ties to even (Rust's `as` conversion). NaN
/// becomes 0 and values beyond the f32 range saturate, so a Frame never
/// carries a non-finite number.
pub(crate) fn f32_of(v: f64) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(-(f32::MAX as f64), f32::MAX as f64) as f32 }
}

/// The value the renderer will see after the f32 conversion.
pub(crate) fn as_sent(v: f64) -> f64 {
    f32_of(v) as f64
}

pub(crate) fn frame_matrix(m: &Matrix) -> [f32; 9] {
    m.map(f32_of)
}

pub(crate) fn sent_matrix(m: &Matrix) -> Matrix {
    m.map(as_sent)
}

pub(crate) fn frame_rect(r: Rect64) -> desen_frame::Rect {
    desen_frame::Rect::new(f32_of(r.x), f32_of(r.y), f32_of(r.width), f32_of(r.height))
}

pub(crate) fn frame_point(p: Point64) -> desen_frame::Point {
    desen_frame::Point { x: f32_of(p.x), y: f32_of(p.y) }
}

/// Rounds to an integer with halves toward +∞ (spec 09 §3.4 item 2).
pub(crate) fn round_half_up(v: f64) -> f64 {
    let floor = v.floor();
    if v - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// A layer's accumulated transform to window device px when it is a
/// translation plus a positive uniform scale, the only case that snaps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Snap {
    pub scale: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Snap {
    pub const DEVICE: Snap = Snap { scale: 1.0, tx: 0.0, ty: 0.0 };

    /// The snap of a child layer whose transform (as sent) is `m`, or `None`
    /// when `m` rotates, skews, mirrors, scales non-uniformly or is projective.
    pub fn then(self, m: &Matrix) -> Option<Snap> {
        let [a, b, c, d, e, f, g, h, i] = *m;
        let plain = b == 0.0 && d == 0.0 && g == 0.0 && h == 0.0 && i == 1.0 && a == e && a > 0.0;
        plain.then_some(Snap {
            scale: self.scale * a,
            tx: self.scale * c + self.tx,
            ty: self.scale * f + self.ty,
        })
    }

    /// Rect edges rounded to whole device px, back in layer space.
    pub fn rect(self, r: Rect64) -> Rect64 {
        let x0 = self.x(r.x);
        let y0 = self.y(r.y);
        let x1 = self.x(r.x + r.width);
        let y1 = self.y(r.y + r.height);
        Rect64::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn x(self, x: f64) -> f64 {
        (round_half_up(x * self.scale + self.tx) - self.tx) / self.scale
    }

    pub fn y(self, y: f64) -> f64 {
        (round_half_up(y * self.scale + self.ty) - self.ty) / self.scale
    }

    /// A border width: whole device px, at least 1 when it is above 0.
    pub fn width(self, w: f64) -> f64 {
        if w > 0.0 { round_half_up(w * self.scale).max(1.0) / self.scale } else { 0.0 }
    }
}

/// An axis-aligned box used for damage bounds. An unbounded box has
/// infinite edges and stays unbounded through transforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aabb {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Aabb {
    pub const UNBOUNDED: Aabb =
        Aabb { x0: f64::NEG_INFINITY, y0: f64::NEG_INFINITY, x1: f64::INFINITY, y1: f64::INFINITY };

    pub fn of(r: Rect64) -> Aabb {
        Aabb { x0: r.x, y0: r.y, x1: r.x + r.width, y1: r.y + r.height }
    }

    pub fn union(self, o: Aabb) -> Aabb {
        Aabb { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    pub fn union_opt(a: Option<Aabb>, b: Aabb) -> Aabb {
        match a {
            Some(a) => a.union(b),
            None => b,
        }
    }

    pub fn intersect(self, o: Aabb) -> Option<Aabb> {
        let r = Aabb {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
    }

    pub fn expand(self, d: f64) -> Aabb {
        Aabb { x0: self.x0 - d, y0: self.y0 - d, x1: self.x1 + d, y1: self.y1 + d }
    }

    /// The bounding box of the transformed corners.
    pub fn transform(self, m: &Matrix) -> Aabb {
        if !(self.x0.is_finite() && self.y0.is_finite() && self.x1.is_finite() && self.y1.is_finite()) {
            return Aabb::UNBOUNDED;
        }
        let mut out: Option<Aabb> = None;
        for (x, y) in [(self.x0, self.y0), (self.x1, self.y0), (self.x1, self.y1), (self.x0, self.y1)] {
            let w = m[6] * x + m[7] * y + m[8];
            // A corner at or behind the viewer's plane has no finite image.
            if w.is_nan() || w <= 1e-9 {
                return Aabb::UNBOUNDED;
            }
            let px = (m[0] * x + m[1] * y + m[2]) / w;
            let py = (m[3] * x + m[4] * y + m[5]) / w;
            let point = Aabb { x0: px, y0: py, x1: px, y1: py };
            out = Some(Aabb::union_opt(out, point));
        }
        out.unwrap_or(Aabb::UNBOUNDED)
    }
}

/// PA1: when two neighbouring radii on a side are longer than the side, all
/// four shrink by the smallest `side ÷ sum` factor. Radii are `(x, y)` per
/// corner: top-left, top-right, bottom-right, bottom-left.
pub(crate) fn fit_radii(width: f64, height: f64, radii: [(f64, f64); 4]) -> [(f64, f64); 4] {
    let [tl, tr, br, bl] = radii;
    let sides = [(width, tl.0 + tr.0), (height, tr.1 + br.1), (width, br.0 + bl.0), (height, bl.1 + tl.1)];
    let mut factor: f64 = 1.0;
    for (side, sum) in sides {
        if sum > side && sum > 0.0 {
            factor = factor.min(side.max(0.0) / sum);
        }
    }
    if factor < 1.0 { radii.map(|(x, y)| (x * factor, y * factor)) } else { radii }
}

pub(crate) fn frame_radii(radii: [(f64, f64); 4]) -> desen_frame::Radii {
    radii.map(|(x, y)| desen_frame::Point { x: f32_of(x), y: f32_of(y) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_round_toward_positive_infinity() {
        assert_eq!(round_half_up(2.5), 3.0);
        assert_eq!(round_half_up(-2.5), -2.0);
        assert_eq!(round_half_up(2.4999), 2.0);
        assert_eq!(round_half_up(-0.5), 0.0);
        assert_eq!(round_half_up(0.49999999999999994), 0.0);
    }

    #[test]
    fn f32_conversion_rounds_to_nearest_even() {
        // 1 + 2^-24 lies exactly between 1 and the next f32; the tie goes to 1 (even).
        let ulp_half = 1.0 / 16_777_216.0;
        assert_eq!(f32_of(1.0 + ulp_half), 1.0);
        // 1 + 3·2^-24 lies between 1 + 2^-23 and 1 + 2^-22; the tie goes to the even one.
        assert_eq!(f32_of(1.0 + 3.0 * ulp_half), 1.0 + 2.0 * f32::EPSILON);
        assert_eq!(f32_of(0.1), 0.1f32);
        assert_eq!(f32_of(f64::NAN), 0.0);
        assert_eq!(f32_of(1e300), f32::MAX);
    }

    #[test]
    fn snap_composes_only_translate_and_uniform_scale() {
        let s = Snap { scale: 2.0, tx: 0.0, ty: 0.0 };
        let child = s.then(&[1.5, 0.0, 10.0, 0.0, 1.5, -4.0, 0.0, 0.0, 1.0]).unwrap();
        assert_eq!(child, Snap { scale: 3.0, tx: 20.0, ty: -8.0 });
        assert!(s.then(&[1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]).is_none());
        assert!(s.then(&[0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]).is_none());
        assert!(s.then(&[-1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 1.0]).is_none());
        assert!(s.then(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.001, 0.0, 1.0]).is_none());
    }

    #[test]
    fn snapped_rect_edges_land_on_device_pixels() {
        let s = Snap { scale: 2.0, tx: 0.0, ty: 0.0 };
        // Edges at 10.3 and 20.8 logical px are 20.6 and 41.6 device px.
        let r = s.rect(Rect64::new(10.3, 0.25, 10.5, 0.5));
        assert_eq!(r, Rect64::new(10.5, 0.5, 10.5, 0.5));
    }

    #[test]
    fn border_widths_are_at_least_one_device_pixel() {
        let s = Snap { scale: 2.0, tx: 0.0, ty: 0.0 };
        assert_eq!(s.width(0.1), 0.5);
        assert_eq!(s.width(1.3), 1.5);
        assert_eq!(s.width(0.0), 0.0);
    }

    #[test]
    fn radii_shrink_by_the_smallest_side_factor() {
        let fitted = fit_radii(100.0, 40.0, [(30.0, 30.0); 4]);
        // Height 40 over 60 is the smallest factor.
        let expected = 30.0 * (40.0 / 60.0);
        assert_eq!(fitted, [(expected, expected); 4]);
        assert_eq!(fit_radii(100.0, 100.0, [(10.0, 10.0); 4]), [(10.0, 10.0); 4]);
    }

    #[test]
    fn transformed_boxes_become_bounding_boxes() {
        let rotate = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let b = Aabb::of(Rect64::new(0.0, 0.0, 10.0, 20.0)).transform(&rotate);
        assert_eq!(b, Aabb { x0: -20.0, y0: 0.0, x1: 0.0, y1: 10.0 });
        let behind = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 1.0];
        assert_eq!(Aabb::of(Rect64::new(0.0, 0.0, 10.0, 20.0)).transform(&behind), Aabb::UNBOUNDED);
    }
}
