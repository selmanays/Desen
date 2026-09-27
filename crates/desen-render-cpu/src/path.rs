//! Turns layer-space paths into clipped device-space edges.
//!
//! Under an affine matrix, control points are mapped first and curves are
//! flattened in device space (Bézier curves are affine invariant). Under a
//! projective matrix, curves are flattened in layer space with a tolerance
//! scaled by the matrix's local stretch; each closed polygon is clipped
//! against the horizon (w > 0) in homogeneous space and then divided.
//! Projective maps keep straight lines straight, so the result is exact up to
//! the flattening tolerance.

use crate::geom::{Mat3, PixelRect};
use crate::raster::Edge;
use desen_frame::Command;

/// Maximum distance between a curve and its polyline, in device pixels.
pub(crate) const TOLERANCE: f64 = 0.05;
/// Bounds the work one curve can cause.
const MAX_SEGMENTS: usize = 1024;
/// Homogeneous `w` below this is treated as behind the viewer.
const MIN_W: f64 = 1e-6;
/// Kappa for a quarter ellipse as one cubic Bézier.
const KAPPA: f64 = 0.552_284_749_830_793_4;

type Pt = [f64; 2];

const EMPTY_EXTENT: [f64; 4] = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

#[derive(Debug)]
pub(crate) struct Flattener {
    pub(crate) edges: Vec<Edge>,
    m: Mat3,
    projective: bool,
    bounds: [f64; 4],
    /// `[x0, y0, x1, y1]` of the path inside `bounds`, including the
    /// parts of edges that were dropped right of it.
    extent: [f64; 4],
    /// Device points (affine) or layer points (projective) of the open contour.
    contour: Vec<Pt>,
    homogeneous: Vec<[f64; 3]>,
    clipped: Vec<[f64; 3]>,
    start: Pt,
    current: Pt,
    open: bool,
}

impl Default for Flattener {
    fn default() -> Self {
        Flattener {
            edges: Vec::new(),
            m: Mat3::IDENTITY,
            projective: false,
            bounds: [0.0; 4],
            extent: EMPTY_EXTENT,
            contour: Vec::new(),
            homogeneous: Vec::new(),
            clipped: Vec::new(),
            start: [0.0; 2],
            current: [0.0; 2],
            open: false,
        }
    }
}

impl Flattener {
    /// Starts a new path mapped by `m` whose edges are clipped to `bounds`:
    /// parts above, below or right of it are dropped and parts left of it
    /// are projected onto its left side, which keeps every covered pixel
    /// inside `bounds` exact.
    pub(crate) fn begin(&mut self, m: &Mat3, bounds: PixelRect) {
        self.edges.clear();
        self.contour.clear();
        self.m = *m;
        self.projective = !m.is_affine();
        self.bounds =
            [f64::from(bounds.x0), f64::from(bounds.y0), f64::from(bounds.x1), f64::from(bounds.y1)];
        self.extent = EMPTY_EXTENT;
        self.start = [0.0; 2];
        self.current = [0.0; 2];
        self.open = false;
    }

    /// The pixels the edges added so far can cover.
    pub(crate) fn extent(&self) -> PixelRect {
        let [x0, y0, x1, y1] = self.extent;
        if x0 > x1 || y0 > y1 {
            return PixelRect::EMPTY;
        }
        PixelRect::outer(x0, y0, x1, y1)
    }

    /// Adds frame path commands. Every contour is closed implicitly.
    pub(crate) fn commands(&mut self, commands: &[Command]) {
        for c in commands {
            match *c {
                Command::Move(p) => self.move_to(pt(p)),
                Command::Line(p) => self.line_to(pt(p)),
                Command::Quad(c, p) => self.quad_to(pt(c), pt(p)),
                Command::Cubic(c1, c2, p) => self.cubic_to(pt(c1), pt(c2), pt(p)),
                Command::Close => self.close(),
            }
        }
        self.close();
    }

    pub(crate) fn move_to(&mut self, p: Pt) {
        self.close();
        self.start = p;
        self.current = p;
    }

    pub(crate) fn line_to(&mut self, p: Pt) {
        self.ensure_open();
        self.push(p);
        self.current = p;
    }

    pub(crate) fn quad_to(&mut self, c: Pt, p: Pt) {
        self.ensure_open();
        let p0 = self.current;
        let pts = [p0, c, p];
        let n = self.segments(&pts, 0.25);
        for i in 1..n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let (a, b, d) = (u * u, 2.0 * u * t, t * t);
            self.push([a * p0[0] + b * c[0] + d * p[0], a * p0[1] + b * c[1] + d * p[1]]);
        }
        self.push(p);
        self.current = p;
    }

    pub(crate) fn cubic_to(&mut self, c1: Pt, c2: Pt, p: Pt) {
        self.ensure_open();
        let p0 = self.current;
        let pts = [p0, c1, c2, p];
        let n = self.segments(&pts, 0.75);
        for i in 1..n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([
                a * p0[0] + b * c1[0] + c * c2[0] + d * p[0],
                a * p0[1] + b * c1[1] + c * c2[1] + d * p[1],
            ]);
        }
        self.push(p);
        self.current = p;
    }

    /// Closes the open contour, if any; the pen returns to its start.
    pub(crate) fn close(&mut self) {
        if self.open {
            self.flush();
            self.open = false;
            self.current = self.start;
        }
    }

    fn ensure_open(&mut self) {
        if !self.open {
            self.open = true;
            self.contour.clear();
            let s = self.start;
            self.push(s);
        }
    }

    fn push(&mut self, p: Pt) {
        let q = if self.projective { p } else { self.m.map(p[0], p[1]) };
        self.contour.push(q);
    }

    /// Wang's formula: segments needed so the polyline stays within the
    /// tolerance; `k` is d(d−1)/8 for degree d.
    fn segments(&self, layer_pts: &[Pt], k: f64) -> usize {
        let mut scale = 1.0;
        let mut dev = [[0.0; 2]; 4];
        if self.projective {
            for p in layer_pts {
                match self.m.local_scale(p[0], p[1]) {
                    Some(s) => scale = f64::max(scale, s),
                    None => return MAX_SEGMENTS,
                }
            }
            for (d, p) in dev.iter_mut().zip(layer_pts) {
                *d = *p;
            }
        } else {
            for (d, p) in dev.iter_mut().zip(layer_pts) {
                *d = self.m.map(p[0], p[1]);
            }
            if self.outside_bounds(&dev[..layer_pts.len()]) {
                return 1;
            }
        }
        let pts = &dev[..layer_pts.len()];
        let mut m = 0.0f64;
        for w in pts.windows(3) {
            let dx = w[0][0] - 2.0 * w[1][0] + w[2][0];
            let dy = w[0][1] - 2.0 * w[1][1] + w[2][1];
            m = m.max((dx * dx + dy * dy).sqrt());
        }
        let tol = TOLERANCE / scale;
        let n = (k * m / tol).sqrt().ceil();
        if n.is_nan() || n < 1.0 {
            1
        } else if n >= MAX_SEGMENTS as f64 {
            MAX_SEGMENTS
        } else {
            n as usize
        }
    }

    /// A curve whose control points all lie above, below, left or right of
    /// the bounds affects pixels only through its end points, so its chord
    /// is exact.
    fn outside_bounds(&self, pts: &[Pt]) -> bool {
        let [bx0, by0, bx1, by1] = self.bounds;
        pts.iter().all(|p| p[1] <= by0)
            || pts.iter().all(|p| p[1] >= by1)
            || pts.iter().all(|p| p[0] <= bx0)
            || pts.iter().all(|p| p[0] >= bx1)
    }

    fn flush(&mut self) {
        if self.contour.len() < 2 {
            self.contour.clear();
            return;
        }
        if self.projective {
            self.flush_projective();
        } else {
            let n = self.contour.len();
            for i in 0..n {
                let a = self.contour[i];
                let b = self.contour[(i + 1) % n];
                self.add_edge(a, b);
            }
        }
        self.contour.clear();
    }

    fn flush_projective(&mut self) {
        self.homogeneous.clear();
        for p in &self.contour {
            self.homogeneous.push(self.m.map_h(p[0], p[1]));
        }
        // Sutherland–Hodgman against w ≥ MIN_W; linear in homogeneous space.
        self.clipped.clear();
        let n = self.homogeneous.len();
        for i in 0..n {
            let a = self.homogeneous[i];
            let b = self.homogeneous[(i + 1) % n];
            let a_in = a[2] >= MIN_W;
            let b_in = b[2] >= MIN_W;
            if a_in {
                self.clipped.push(a);
            }
            if a_in != b_in {
                let t = (MIN_W - a[2]) / (b[2] - a[2]);
                self.clipped.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, MIN_W]);
            }
        }
        let n = self.clipped.len();
        if n < 2 {
            return;
        }
        for i in 0..n {
            let a = self.clipped[i];
            let b = self.clipped[(i + 1) % n];
            self.add_edge([a[0] / a[2], a[1] / a[2]], [b[0] / b[2], b[1] / b[2]]);
        }
    }

    /// Clips one device-space line to the bounds and stores it as edges.
    fn add_edge(&mut self, a: Pt, b: Pt) {
        if a[1] == b[1] || !(a[0].is_finite() && a[1].is_finite() && b[0].is_finite() && b[1].is_finite()) {
            return;
        }
        let [bx0, by0, bx1, by1] = self.bounds;
        let (top, bot, down) = if a[1] < b[1] { (a, b, true) } else { (b, a, false) };
        if bot[1] <= by0 || top[1] >= by1 {
            return;
        }
        let x_at_y = |y: f64| top[0] + (bot[0] - top[0]) * ((y - top[1]) / (bot[1] - top[1]));
        let t0 = if top[1] < by0 { [x_at_y(by0), by0] } else { top };
        let t1 = if bot[1] > by1 { [x_at_y(by1), by1] } else { bot };
        let e = &mut self.extent;
        *e = [
            e[0].min(t0[0].min(t1[0]).clamp(bx0, bx1)),
            e[1].min(t0[1]),
            e[2].max(t0[0].max(t1[0]).clamp(bx0, bx1)),
            e[3].max(t1[1]),
        ];
        // Split where the line crosses the left and right bounds.
        let mut cuts = [0.0f64, 1.0, 1.0, 1.0];
        let mut count = 1;
        let dx = t1[0] - t0[0];
        if dx != 0.0 {
            for bx in [bx0, bx1] {
                let t = (bx - t0[0]) / dx;
                if t > 0.0 && t < 1.0 {
                    cuts[count] = t;
                    count += 1;
                }
            }
        }
        cuts[count] = 1.0;
        count += 1;
        let cuts = &mut cuts[..count];
        if count == 4 && cuts[1] > cuts[2] {
            cuts.swap(1, 2);
        }
        let point = |t: f64| {
            if t <= 0.0 {
                t0
            } else if t >= 1.0 {
                t1
            } else {
                [t0[0] + dx * t, t0[1] + (t1[1] - t0[1]) * t]
            }
        };
        for w in cuts.windows(2) {
            let p = point(w[0]);
            let q = point(w[1]);
            let mid = 0.5 * (p[0] + q[0]);
            if mid >= bx1 {
                continue;
            }
            let (p, q) = if mid <= bx0 { ([bx0, p[1]], [bx0, q[1]]) } else { (p, q) };
            let (p, q) = if down { (p, q) } else { (q, p) };
            let edge = Edge {
                x0: (p[0].clamp(bx0, bx1)) as f32,
                y0: p[1] as f32,
                x1: (q[0].clamp(bx0, bx1)) as f32,
                y1: q[1] as f32,
            };
            if edge.y0 != edge.y1 {
                self.edges.push(edge);
            }
        }
    }
}

/// The box `[x0, y0, x1, y1]` of every point of the commands, which holds
/// the path; `None` when there is no point or one is not finite. A path
/// that draws before its first move starts at the origin.
pub(crate) fn command_bounds(commands: &[Command]) -> Option<[f64; 4]> {
    let mut b = EMPTY_EXTENT;
    let mut add = |p: desen_frame::Point| {
        let [x, y] = pt(p);
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    let first = commands.iter().find(|c| !matches!(c, Command::Close));
    if !matches!(first, Some(Command::Move(_)) | None) {
        add(desen_frame::Point { x: 0.0, y: 0.0 });
    }
    let mut finite = true;
    for c in commands {
        let points: &[desen_frame::Point] = match c {
            Command::Move(p) | Command::Line(p) => std::slice::from_ref(p),
            Command::Quad(c, p) => &[*c, *p],
            Command::Cubic(c1, c2, p) => &[*c1, *c2, *p],
            Command::Close => &[],
        };
        for p in points {
            finite &= p.x.is_finite() && p.y.is_finite();
            add(*p);
        }
    }
    (finite && b[0] <= b[2] && b[1] <= b[3]).then_some(b)
}

fn pt(p: desen_frame::Point) -> Pt {
    [f64::from(p.x), f64::from(p.y)]
}

/// Corner radii `[rx, ry]`: top-left, top-right, bottom-right, bottom-left.
pub(crate) type Radii = [[f64; 2]; 4];

/// Sanitizes radii and scales them down so that adjacent radii fit each
/// side (schema/02 PA1). A corner with a zero radius on either axis is square.
pub(crate) fn normalize_radii(width: f64, height: f64, radii: Radii) -> Radii {
    let mut r = radii;
    for c in &mut r {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !(ok(c[0]) && ok(c[1])) {
            *c = [0.0, 0.0];
        }
    }
    let mut f = 1.0f64;
    let mut fit = |side: f64, a: f64, b: f64| {
        let sum = a + b;
        if sum > side && sum > 0.0 {
            f = f.min(side / sum);
        }
    };
    fit(width, r[0][0], r[1][0]);
    fit(width, r[3][0], r[2][0]);
    fit(height, r[0][1], r[3][1]);
    fit(height, r[1][1], r[2][1]);
    if f < 1.0 {
        for c in &mut r {
            c[0] *= f;
            c[1] *= f;
        }
    }
    r
}

pub(crate) fn radii_are_zero(r: &Radii) -> bool {
    r.iter().all(|c| c[0] == 0.0 || c[1] == 0.0)
}

/// Adds a rounded rectangle contour, clockwise on screen, or counter-clockwise
/// when `reverse`. Radii must be normalized.
pub(crate) fn rounded_rect(fl: &mut Flattener, rect: [f64; 4], r: &Radii, reverse: bool) {
    let [x0, y0, x1, y1] = rect;
    let [tl, tr, br, bl] = *r;
    let k = KAPPA;
    if !reverse {
        fl.move_to([x0 + tl[0], y0]);
        fl.line_to([x1 - tr[0], y0]);
        if tr[0] > 0.0 {
            fl.cubic_to([x1 - tr[0] + k * tr[0], y0], [x1, y0 + tr[1] - k * tr[1]], [x1, y0 + tr[1]]);
        }
        fl.line_to([x1, y1 - br[1]]);
        if br[0] > 0.0 {
            fl.cubic_to([x1, y1 - br[1] + k * br[1]], [x1 - br[0] + k * br[0], y1], [x1 - br[0], y1]);
        }
        fl.line_to([x0 + bl[0], y1]);
        if bl[0] > 0.0 {
            fl.cubic_to([x0 + bl[0] - k * bl[0], y1], [x0, y1 - bl[1] + k * bl[1]], [x0, y1 - bl[1]]);
        }
        fl.line_to([x0, y0 + tl[1]]);
        if tl[0] > 0.0 {
            fl.cubic_to([x0, y0 + tl[1] - k * tl[1]], [x0 + tl[0] - k * tl[0], y0], [x0 + tl[0], y0]);
        }
    } else {
        fl.move_to([x0 + tl[0], y0]);
        if tl[0] > 0.0 {
            fl.cubic_to([x0 + tl[0] - k * tl[0], y0], [x0, y0 + tl[1] - k * tl[1]], [x0, y0 + tl[1]]);
        }
        fl.line_to([x0, y1 - bl[1]]);
        if bl[0] > 0.0 {
            fl.cubic_to([x0, y1 - bl[1] + k * bl[1]], [x0 + bl[0] - k * bl[0], y1], [x0 + bl[0], y1]);
        }
        fl.line_to([x1 - br[0], y1]);
        if br[0] > 0.0 {
            fl.cubic_to([x1 - br[0] + k * br[0], y1], [x1, y1 - br[1] + k * br[1]], [x1, y1 - br[1]]);
        }
        fl.line_to([x1, y0 + tr[1]]);
        if tr[0] > 0.0 {
            fl.cubic_to([x1, y0 + tr[1] - k * tr[1]], [x1 - tr[0] + k * tr[0], y0], [x1 - tr[0], y0]);
        }
        fl.line_to([x0 + tl[0], y0]);
    }
    fl.close();
}

/// Adds a polygon contour.
pub(crate) fn polygon(fl: &mut Flattener, points: &[Pt]) {
    let mut iter = points.iter();
    if let Some(first) = iter.next() {
        fl.move_to(*first);
        for p in iter {
            fl.line_to(*p);
        }
        fl.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Mask, Rasterizer};
    use desen_frame::{FillRule, Point};

    fn frame() -> PixelRect {
        PixelRect::new(0, 0, 64, 64)
    }

    fn area(fl: &Flattener) -> f64 {
        let mut raster = Rasterizer::default();
        let mut mask = Mask::default();
        raster.fill(&fl.edges, fl.extent(), FillRule::NonZero, frame(), &mut mask);
        mask.data.iter().map(|c| f64::from(*c) / 255.0).sum()
    }

    #[test]
    fn circle_area_matches_within_tolerance() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        let r = normalize_radii(40.0, 40.0, [[20.0, 20.0]; 4]);
        rounded_rect(&mut fl, [10.0, 10.0, 50.0, 50.0], &r, false);
        // Chords lie inside the curve: at most the tolerance times the perimeter.
        let expected = std::f64::consts::PI * 400.0;
        let slack = TOLERANCE * std::f64::consts::PI * 40.0;
        let got = area(&fl);
        assert!(got <= expected + 0.05 && got >= expected - slack, "{got}");
    }

    #[test]
    fn quad_and_cubic_curves_flatten_within_tolerance() {
        // A parabola segment y = x²/32 from x = 0 to 32 closed by its chord.
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        fl.commands(&[
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Quad(Point { x: 16.0, y: 0.0 }, Point { x: 32.0, y: 32.0 }),
            Command::Close,
        ]);
        // Area between chord y = x and parabola: ∫ (x − x²/32) dx over 0..32.
        let expected = 32.0 * 32.0 / 2.0 - 32.0f64.powi(3) / 96.0;
        let got = area(&fl);
        assert!((got - expected).abs() < 3.0 * TOLERANCE * 32.0, "{got} vs {expected}");
        for e in &fl.edges {
            assert!(e.x0 >= 0.0 && e.x1 <= 64.0);
        }

        let mut cubic = Flattener::default();
        cubic.begin(&Mat3::IDENTITY, frame());
        cubic.commands(&[
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Cubic(
                Point { x: 16.0 / 3.0 * 2.0, y: 0.0 },
                Point { x: 32.0 - 32.0 / 3.0, y: 32.0 / 3.0 },
                Point { x: 32.0, y: 32.0 },
            ),
            Command::Close,
        ]);
        let got = area(&cubic);
        assert!((got - expected).abs() < 3.0 * TOLERANCE * 32.0, "{got} vs {expected}");
    }

    #[test]
    fn edges_left_of_bounds_project_onto_the_left_side() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, frame());
        polygon(&mut fl, &[[-10.0, 0.0], [10.0, 0.0], [10.0, 10.0], [-10.0, 10.0]]);
        assert!((area(&fl) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn edges_right_of_bounds_are_dropped_without_losing_coverage() {
        let mut fl = Flattener::default();
        fl.begin(&Mat3::IDENTITY, PixelRect::new(0, 0, 8, 8));
        polygon(&mut fl, &[[2.0, 2.0], [8.0, 2.0], [8.0, 6.0], [2.0, 6.0]]);
        assert_eq!(fl.edges.len(), 1);
        assert_eq!(fl.extent(), PixelRect::new(2, 2, 8, 6));
        assert!((area(&fl) - 24.0).abs() < 1e-3);

        fl.begin(&Mat3::IDENTITY, PixelRect::new(0, 0, 8, 8));
        polygon(&mut fl, &[[2.0, 2.0], [20.0, 2.0], [20.0, 6.0], [2.0, 6.0]]);
        assert!((area(&fl) - 24.0).abs() < 1e-3);
    }

    #[test]
    fn projective_contours_are_clipped_at_the_horizon() {
        let mut fl = Flattener::default();
        // w = 1 − x/20: the right half of this square is behind the viewer.
        let m = Mat3([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.05, 0.0, 1.0]);
        fl.begin(&m, frame());
        polygon(&mut fl, &[[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [0.0, 10.0]]);
        assert!(!fl.edges.is_empty());
        assert!(fl.edges.iter().all(|e| e.x0.is_finite() && e.y0.is_finite()));
    }

    #[test]
    fn radii_scale_down_to_fit() {
        let r = normalize_radii(10.0, 100.0, [[10.0, 10.0], [10.0, 10.0], [0.0, 5.0], [-1.0, 3.0]]);
        assert_eq!(r[0], [5.0, 5.0]);
        assert_eq!(r[1], [5.0, 5.0]);
        assert_eq!(r[2], [0.0, 0.0]);
        assert_eq!(r[3], [0.0, 0.0]);
    }
}
