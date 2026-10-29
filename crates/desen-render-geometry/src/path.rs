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
pub const TOLERANCE: f64 = 0.05;
/// Bounds the work one curve can cause.
pub(crate) const MAX_SEGMENTS: usize = 1024;
/// Homogeneous `w` below this is treated as behind the viewer.
pub(crate) const MIN_W: f64 = 1e-6;
/// Kappa for a quarter ellipse as one cubic Bézier.
const KAPPA: f64 = 0.552_284_749_830_793_4;

type Pt = [f64; 2];

const EMPTY_EXTENT: [f64; 4] = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

#[derive(Debug)]
pub struct Flattener {
    pub edges: Vec<Edge>,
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
    failed: bool,
    capture: Option<Vec<Vec<Pt>>>,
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
            failed: false,
            capture: None,
        }
    }
}

impl Flattener {
    /// Starts a new path mapped by `m` whose edges are clipped to `bounds`:
    /// parts above, below or right of it are dropped and parts left of it
    /// are projected onto its left side, which keeps every covered pixel
    /// inside `bounds` exact.
    pub fn begin(&mut self, m: &Mat3, bounds: PixelRect) {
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
        self.failed = false;
    }

    /// The pixels the edges added so far can cover.
    pub fn extent(&self) -> PixelRect {
        let [x0, y0, x1, y1] = self.extent;
        if x0 > x1 || y0 > y1 {
            return PixelRect::EMPTY;
        }
        PixelRect::outer(x0, y0, x1, y1)
    }

    /// Adds frame path commands. Every contour is closed implicitly.
    pub fn commands(&mut self, commands: &[Command]) {
        for c in commands {
            match *c {
                Command::Move(p) => self.move_to(pt(p)),
                Command::Line(p) => self.line_to(pt(p)),
                Command::Quad(c, p) => self.quad_to(pt(c), pt(p)),
                Command::Conic(c, p, w) => self.conic_to(pt(c), pt(p), f64::from(w)),
                Command::Cubic(c1, c2, p) => self.cubic_to(pt(c1), pt(c2), pt(p)),
                Command::Close => self.close(),
            }
            if self.failed {
                self.edges.clear();
                self.contour.clear();
                self.open = false;
                self.extent = EMPTY_EXTENT;
                return;
            }
        }
        self.close();
    }
    /// A rational curve was invalid or exceeded the existing tolerance/work bound.
    pub fn failed(&self) -> bool {
        self.failed
    }

    fn conic_to(&mut self, c: Pt, p: Pt, weight: f64) {
        self.ensure_open();
        let matrix = self.m;
        let result = crate::conic::flatten(self.current, c, p, weight, &matrix, |point| self.push(point));
        if result.is_err() {
            self.failed = true;
        }
        self.current = p;
    }

    pub fn move_to(&mut self, p: Pt) {
        self.close();
        self.start = p;
        self.current = p;
    }

    pub fn line_to(&mut self, p: Pt) {
        self.ensure_open();
        self.push(p);
        self.current = p;
    }

    pub fn quad_to(&mut self, c: Pt, p: Pt) {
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

    pub fn cubic_to(&mut self, c1: Pt, c2: Pt, p: Pt) {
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
    pub fn close(&mut self) {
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
            if self.capture.is_none() && self.outside_bounds(&dev[..layer_pts.len()]) {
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
        } else if let Some(capture) = self.capture.as_mut() {
            capture.push(self.contour.clone());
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
        if let Some(capture) = self.capture.as_mut() {
            capture.push(self.clipped.iter().map(|p| [p[0] / p[2], p[1] / p[2]]).collect());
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
pub fn command_bounds(commands: &[Command]) -> Option<[f64; 4]> {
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
            Command::Conic(c, p, w) => {
                finite &= w.is_finite() && *w > 0.0;
                &[*c, *p]
            }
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

/// Closed directed device-space contours for geometry composition. The last
/// vertex connects to the first; horizontal segments and winding are retained.
/// This shares native curves and horizon clipping, but performs no viewport
/// clipping, dropped raster edges, or projection onto the viewport's left side.
pub fn contours(commands: &[Command], matrix: &Mat3) -> Result<Vec<Vec<[f64; 2]>>, String> {
    if !matrix.is_finite() {
        return Err("The native contour matrix is not finite.".into());
    }
    if command_bounds(commands).is_none() && commands.iter().any(|c| !matches!(c, Command::Close)) {
        return Err("The native contour geometry is invalid.".into());
    }
    let mut native = Flattener::default();
    native.begin(matrix, PixelRect::EMPTY);
    native.capture = Some(Vec::new());
    native.commands(commands);
    if native.failed() {
        return Err("The native contour exceeds its curve tolerance/work bound.".into());
    }
    let result = native.capture.take().unwrap_or_default();
    if result.iter().flatten().flatten().any(|v| !v.is_finite()) {
        return Err("The native projected contour is not finite.".into());
    }
    Ok(result)
}

fn pt(p: desen_frame::Point) -> Pt {
    [f64::from(p.x), f64::from(p.y)]
}

/// Corner radii `[rx, ry]`: top-left, top-right, bottom-right, bottom-left.
pub type Radii = [[f64; 2]; 4];

/// Sanitizes radii and scales them down so that adjacent radii fit each
/// side (schema/02 PA1). A corner with a zero radius on either axis is square.
pub fn normalize_radii(width: f64, height: f64, radii: Radii) -> Radii {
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

pub fn radii_are_zero(r: &Radii) -> bool {
    r.iter().all(|c| c[0] == 0.0 || c[1] == 0.0)
}

/// Adds a rounded rectangle contour, clockwise on screen, or counter-clockwise
/// when `reverse`. Radii must be normalized.
pub fn rounded_rect(fl: &mut Flattener, rect: [f64; 4], r: &Radii, reverse: bool) {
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
pub fn polygon(fl: &mut Flattener, points: &[Pt]) {
    let mut iter = points.iter();
    if let Some(first) = iter.next() {
        fl.move_to(*first);
        for p in iter {
            fl.line_to(*p);
        }
        fl.close();
    }
}
