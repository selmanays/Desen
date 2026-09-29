//! Geometry in f64 logical px (L14): points, sizes, rects and 3×3 matrices.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const ZERO: Size = Size { width: 0.0, height: 0.0 };

    pub const fn new(width: f64, height: f64) -> Self {
        Size { width, height }
    }

    pub(crate) fn get(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.width,
            Axis::Y => self.height,
        }
    }

    pub(crate) fn from_axes(main: Axis, main_value: f64, cross_value: f64) -> Self {
        match main {
            Axis::X => Size::new(main_value, cross_value),
            Axis::Y => Size::new(cross_value, main_value),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };

    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }

    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Rect::new(origin.x, origin.y, size.width, size.height)
    }

    pub fn origin(&self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// Whether the two rects share interior points. A zero-size rect strictly
    /// inside the other still intersects it; touching edges do not.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    /// Whether `p` lies in the rect, edges included.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    pub(crate) fn corners(&self) -> [Point; 4] {
        [
            Point::new(self.x, self.y),
            Point::new(self.right(), self.y),
            Point::new(self.right(), self.bottom()),
            Point::new(self.x, self.bottom()),
        ]
    }

    /// The bounding box of the points.
    pub(crate) fn bounding(points: &[Point]) -> Rect {
        let Some(first) = points.first() else { return Rect::ZERO };
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
        for p in points {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// A layout axis: `X` is horizontal, `Y` vertical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn other(self) -> Axis {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
        }
    }
}

/// A row-major 3×3 matrix acting on column vectors (x, y, 1). It is affine
/// for translation, scale, rotation and skew, and projective once a
/// perspective is involved (G12, spec 09 §3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [f64; 9]);

impl Default for Matrix {
    fn default() -> Self {
        Matrix::IDENTITY
    }
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);

    pub const fn translate(x: f64, y: f64) -> Self {
        Matrix([1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0])
    }

    pub const fn scale(x: f64, y: f64) -> Self {
        Matrix([x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 1.0])
    }

    pub fn is_identity(&self) -> bool {
        *self == Matrix::IDENTITY
    }

    /// `self · other`: `other` applies first.
    pub fn then_apply(&self, other: &Matrix) -> Matrix {
        let a = &self.0;
        let b = &other.0;
        let mut out = [0.0; 9];
        for row in 0..3 {
            for col in 0..3 {
                out[row * 3 + col] =
                    a[row * 3] * b[col] + a[row * 3 + 1] * b[3 + col] + a[row * 3 + 2] * b[6 + col];
            }
        }
        Matrix(out)
    }

    /// Maps a point; `None` when the point projects to infinity or the
    /// result is not finite.
    pub fn apply(&self, p: Point) -> Option<Point> {
        let m = &self.0;
        let x = m[0] * p.x + m[1] * p.y + m[2];
        let y = m[3] * p.x + m[4] * p.y + m[5];
        let w = m[6] * p.x + m[7] * p.y + m[8];
        if w == 0.0 {
            return None;
        }
        let out = Point::new(x / w, y / w);
        (out.x.is_finite() && out.y.is_finite()).then_some(out)
    }

    /// The inverse, or `None` when the matrix is singular.
    pub fn inverse(&self) -> Option<Matrix> {
        let m = &self.0;
        let c00 = m[4] * m[8] - m[5] * m[7];
        let c01 = m[5] * m[6] - m[3] * m[8];
        let c02 = m[3] * m[7] - m[4] * m[6];
        let det = m[0] * c00 + m[1] * c01 + m[2] * c02;
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let inv = [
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
        inv.iter().all(|v| v.is_finite()).then_some(Matrix(inv))
    }

    /// The bounding box of the mapped corners of `rect`. A matrix that only
    /// scales and translates maps the origin and scales the size, so a box
    /// that moves keeps its size exactly: subtracting mapped corners would
    /// round its size differently at each place it is mapped to.
    pub fn apply_rect(&self, rect: &Rect) -> Option<Rect> {
        let m = &self.0;
        if m[1] == 0.0 && m[3] == 0.0 && m[6] == 0.0 && m[7] == 0.0 && m[8] == 1.0 {
            let (x, width) = (m[0] * rect.x + m[2], m[0] * rect.width);
            let (y, height) = (m[4] * rect.y + m[5], m[4] * rect.height);
            let out = Rect::new(x.min(x + width), y.min(y + height), width.abs(), height.abs());
            let finite = [out.x, out.y, out.width, out.height].iter().all(|v| v.is_finite());
            return finite.then_some(out);
        }
        let mut out = [Point::ZERO; 4];
        for (slot, corner) in out.iter_mut().zip(rect.corners()) {
            *slot = self.apply(corner)?;
        }
        Some(Rect::bounding(&out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_composition_applies_right_first() {
        let m = Matrix::translate(10.0, 0.0).then_apply(&Matrix::scale(2.0, 2.0));
        assert_eq!(m.apply(Point::new(1.0, 1.0)), Some(Point::new(12.0, 2.0)));
    }

    #[test]
    fn a_translated_box_keeps_its_size() {
        // (0.1 + 0.2) - 0.1 is not 0.2 in binary floating point.
        let rect = Rect::new(0.0, 0.0, 0.2, 29.14);
        for (x, y) in [(0.1, 139.162 - 29.14), (-83.70600529986957, 1e6 + 0.3)] {
            let out = Matrix::translate(x, y).apply_rect(&rect).unwrap();
            assert_eq!(out, Rect::new(x, y, 0.2, 29.14));
        }
        let out =
            Matrix::translate(3.0, 5.0).then_apply(&Matrix::scale(-2.0, 0.5)).apply_rect(&rect).unwrap();
        assert_eq!(out, Rect::new(3.0 - 0.4, 5.0, 0.4, 14.57));
    }

    #[test]
    fn inverse_round_trips() {
        let m = Matrix::translate(5.0, -3.0).then_apply(&Matrix::scale(4.0, 0.5));
        let inv = m.inverse().unwrap();
        let p = Point::new(7.0, 9.0);
        let back = inv.apply(m.apply(p).unwrap()).unwrap();
        assert!((back.x - p.x).abs() < 1e-12 && (back.y - p.y).abs() < 1e-12);
        assert_eq!(Matrix::scale(0.0, 1.0).inverse(), None);
    }

    #[test]
    fn projective_points_at_infinity_fail() {
        let m = Matrix([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(m.apply(Point::new(0.0, 5.0)), None);
    }

    #[test]
    fn rect_intersection_is_strict_but_keeps_inner_zero_rects() {
        let window = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert!(Rect::new(10.0, 10.0, 0.0, 0.0).intersects(&window));
        assert!(!Rect::new(100.0, 0.0, 10.0, 10.0).intersects(&window));
        assert!(Rect::new(-5.0, 99.0, 10.0, 10.0).intersects(&window));
    }
}
