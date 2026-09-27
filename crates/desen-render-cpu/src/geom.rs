//! Matrices and integer pixel rectangles.

/// A row-major 3×3 matrix in `f64` that maps column vectors `[x, y, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mat3(pub(crate) [f64; 9]);

impl Mat3 {
    pub(crate) const IDENTITY: Mat3 = Mat3([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);

    pub(crate) fn from_frame(t: &[f32; 9]) -> Mat3 {
        Mat3(t.map(f64::from)).normalized()
    }

    /// `[sx 0 tx; 0 sy ty; 0 0 1]`.
    pub(crate) fn scale_translate(sx: f64, sy: f64, tx: f64, ty: f64) -> Mat3 {
        Mat3([sx, 0.0, tx, 0.0, sy, ty, 0.0, 0.0, 1.0])
    }

    /// `self · other`: applies `other` first.
    pub(crate) fn mul(&self, other: &Mat3) -> Mat3 {
        let a = &self.0;
        let b = &other.0;
        let mut r = [0.0; 9];
        for row in 0..3 {
            for col in 0..3 {
                r[row * 3 + col] =
                    a[row * 3] * b[col] + a[row * 3 + 1] * b[3 + col] + a[row * 3 + 2] * b[6 + col];
            }
        }
        Mat3(r).normalized()
    }

    /// Divides an affine matrix by its last entry so affine tests stay exact.
    fn normalized(self) -> Mat3 {
        let m = self.0;
        if m[6] == 0.0 && m[7] == 0.0 && m[8] != 0.0 && m[8] != 1.0 {
            let k = m[8];
            Mat3([m[0] / k, m[1] / k, m[2] / k, m[3] / k, m[4] / k, m[5] / k, 0.0, 0.0, 1.0])
        } else {
            self
        }
    }

    pub(crate) fn is_finite(&self) -> bool {
        self.0.iter().all(|v| v.is_finite())
    }

    pub(crate) fn is_affine(&self) -> bool {
        self.0[6] == 0.0 && self.0[7] == 0.0 && self.0[8] == 1.0
    }

    /// Affine without rotation or skew: rectangles stay rectangles.
    pub(crate) fn is_axis_aligned(&self) -> bool {
        self.is_affine() && self.0[1] == 0.0 && self.0[3] == 0.0
    }

    /// The scale of a translation combined with a positive uniform scale.
    pub(crate) fn uniform_scale(&self) -> Option<f64> {
        let m = &self.0;
        (self.is_axis_aligned() && m[0] == m[4] && m[0] > 0.0).then_some(m[0])
    }

    /// Maps a point through an affine matrix (the last row is ignored).
    pub(crate) fn map(&self, x: f64, y: f64) -> [f64; 2] {
        let m = &self.0;
        [m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]]
    }

    /// Maps a point to homogeneous coordinates `[X, Y, W]`.
    pub(crate) fn map_h(&self, x: f64, y: f64) -> [f64; 3] {
        let m = &self.0;
        [m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5], m[6] * x + m[7] * y + m[8]]
    }

    /// The device pixels that can hold the image of the layer-space box
    /// `[x0, y0, x1, y1]`, or `None` when part of the box is at or behind
    /// the projective horizon. `w` is linear, so it is positive over the
    /// whole box when it is at the corners, and the image is then the
    /// convex hull of the mapped corners.
    pub(crate) fn box_bounds(&self, r: [f64; 4]) -> Option<PixelRect> {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for (x, y) in [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])] {
            let [px, py, w] = self.map_h(x, y);
            if w.is_nan() || w <= 0.0 {
                return None;
            }
            let (px, py) = (px / w, py / w);
            b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)];
        }
        b.iter().all(|v| v.is_finite()).then(|| PixelRect::outer(b[0], b[1], b[2], b[3]))
    }

    pub(crate) fn determinant(&self) -> f64 {
        let m = &self.0;
        m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
            + m[2] * (m[3] * m[7] - m[4] * m[6])
    }

    pub(crate) fn inverse(&self) -> Option<Mat3> {
        let m = &self.0;
        let det = self.determinant();
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let inv = [
            (m[4] * m[8] - m[5] * m[7]) / det,
            (m[2] * m[7] - m[1] * m[8]) / det,
            (m[1] * m[5] - m[2] * m[4]) / det,
            (m[5] * m[6] - m[3] * m[8]) / det,
            (m[0] * m[8] - m[2] * m[6]) / det,
            (m[2] * m[3] - m[0] * m[5]) / det,
            (m[3] * m[7] - m[4] * m[6]) / det,
            (m[1] * m[6] - m[0] * m[7]) / det,
            (m[0] * m[4] - m[1] * m[3]) / det,
        ];
        let inv = Mat3(inv).normalized();
        inv.is_finite().then_some(inv)
    }

    /// An upper bound of how much the matrix stretches lengths around a
    /// layer-space point (Frobenius norm of the Jacobian), or `None` when
    /// the point is at or behind the projective horizon.
    pub(crate) fn local_scale(&self, x: f64, y: f64) -> Option<f64> {
        let m = &self.0;
        let [px, py, w] = self.map_h(x, y);
        if w <= 0.0 {
            return None;
        }
        let w2 = w * w;
        let j00 = (m[0] * w - px * m[6]) / w2;
        let j01 = (m[1] * w - px * m[7]) / w2;
        let j10 = (m[3] * w - py * m[6]) / w2;
        let j11 = (m[4] * w - py * m[7]) / w2;
        let s = (j00 * j00 + j01 * j01 + j10 * j10 + j11 * j11).sqrt();
        s.is_finite().then_some(s)
    }
}

/// A half-open rectangle of device pixels: `x0 ≤ x < x1`, `y0 ≤ y < y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PixelRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl PixelRect {
    pub const EMPTY: PixelRect = PixelRect { x0: 0, y0: 0, x1: 0, y1: 0 };

    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> PixelRect {
        PixelRect { x0, y0, x1, y1 }
    }

    pub fn width(&self) -> i32 {
        self.x1.saturating_sub(self.x0).max(0)
    }

    pub fn height(&self) -> i32 {
        self.y1.saturating_sub(self.y0).max(0)
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    /// Pixel count (zero for an empty rectangle), saturating where `usize`
    /// is narrow.
    pub fn area(&self) -> usize {
        (self.width() as usize).saturating_mul(self.height() as usize)
    }

    /// Grows every side by `d` pixels.
    pub(crate) fn outset(&self, d: i32) -> PixelRect {
        PixelRect {
            x0: self.x0.saturating_sub(d),
            y0: self.y0.saturating_sub(d),
            x1: self.x1.saturating_add(d),
            y1: self.y1.saturating_add(d),
        }
    }

    pub(crate) fn intersects(&self, other: &PixelRect) -> bool {
        !self.intersect(other).is_empty()
    }

    pub fn intersect(&self, other: &PixelRect) -> PixelRect {
        PixelRect {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    pub fn union(&self, other: &PixelRect) -> PixelRect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        PixelRect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub fn contains_rect(&self, other: &PixelRect) -> bool {
        other.is_empty()
            || (other.x0 >= self.x0 && other.y0 >= self.y0 && other.x1 <= self.x1 && other.y1 <= self.y1)
    }

    /// The smallest pixel rectangle that contains the given real rectangle.
    /// Non-finite input gives an empty rectangle.
    pub(crate) fn outer(x0: f64, y0: f64, x1: f64, y1: f64) -> PixelRect {
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            return PixelRect::EMPTY;
        }
        PixelRect {
            x0: to_i32(x0.floor()),
            y0: to_i32(y0.floor()),
            x1: to_i32(x1.ceil()),
            y1: to_i32(y1.ceil()),
        }
    }
}

/// Converts a whole number to `i32`, saturating far outside any frame.
pub(crate) fn to_i32(v: f64) -> i32 {
    const LIMIT: f64 = (1 << 30) as f64;
    v.clamp(-LIMIT, LIMIT) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplication_applies_right_operand_first() {
        let scale = Mat3::scale_translate(2.0, 2.0, 0.0, 0.0);
        let translate = Mat3::scale_translate(1.0, 1.0, 10.0, 0.0);
        assert_eq!(scale.mul(&translate).map(1.0, 1.0), [22.0, 2.0]);
        assert_eq!(translate.mul(&scale).map(1.0, 1.0), [12.0, 2.0]);
    }

    #[test]
    fn inverse_round_trips_projective_matrices() {
        let m = Mat3([1.0, 0.2, 3.0, -0.1, 0.9, 4.0, 0.001, 0.002, 1.0]);
        let inv = m.inverse().unwrap_or(Mat3::IDENTITY);
        let p = m.map_h(5.0, 7.0);
        let q = inv.map_h(p[0] / p[2], p[1] / p[2]);
        assert!((q[0] / q[2] - 5.0).abs() < 1e-9);
        assert!((q[1] / q[2] - 7.0).abs() < 1e-9);
        assert!(Mat3([0.0; 9]).inverse().is_none());
    }

    #[test]
    fn affine_matrices_are_normalized() {
        let m = Mat3::from_frame(&[2.0, 0.0, 4.0, 0.0, 2.0, 6.0, 0.0, 0.0, 2.0]);
        assert!(m.is_affine());
        assert_eq!(m.uniform_scale(), Some(1.0));
        assert_eq!(m.map(1.0, 1.0), [3.0, 4.0]);
    }

    #[test]
    fn outer_rect_covers_fractions() {
        assert_eq!(PixelRect::outer(0.5, 1.0, 2.25, 3.0), PixelRect::new(0, 1, 3, 3));
        assert!(PixelRect::outer(f64::NAN, 0.0, 1.0, 1.0).is_empty());
    }
}
