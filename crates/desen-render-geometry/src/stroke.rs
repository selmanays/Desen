//! Resolved path strokes become ordinary closed outlines before rasterization.
use crate::geom::Mat3;
use crate::path::TOLERANCE;
use desen_frame::{Command, LineCap, LineJoin, Point, Stroke};
type P = [f64; 2];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NonFinite,
    InvalidDash,
    Curve,
}
#[derive(Default, Clone)]
struct Contour {
    points: Vec<P>,
    closed: bool,
}
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn norm(a: P) -> Option<P> {
    let d = a[0].hypot(a[1]);
    (d > 0.0 && d.is_finite()).then(|| mul(a, 1.0 / d))
}
fn point(p: P) -> Point {
    Point { x: p[0] as f32, y: p[1] as f32 }
}
fn polygon(out: &mut Vec<Command>, points: &[P]) {
    if points.len() < 3 {
        return;
    }
    let area: f64 =
        points.iter().zip(points.iter().cycle().skip(1)).take(points.len()).map(|(a, b)| cross(*a, *b)).sum();
    let mut p = points.to_vec();
    if area < 0.0 {
        p.reverse();
    }
    out.push(Command::Move(point(p[0])));
    out.extend(p[1..].iter().map(|p| Command::Line(point(*p))));
    out.push(Command::Close);
}
fn circle(out: &mut Vec<Command>, at: P, r: f64) {
    // Quarter-circle cubic geometry; the shared flattener determines device tolerance.
    let k = r * 0.552_284_749_830_793_4;
    out.push(Command::Move(point([at[0] + r, at[1]])));
    for (a, b, c) in [
        ([r, k], [k, r], [0.0, r]),
        ([-k, r], [-r, k], [-r, 0.0]),
        ([-r, -k], [-k, -r], [0.0, -r]),
        ([k, -r], [r, -k], [r, 0.0]),
    ] {
        out.push(Command::Cubic(point(add(at, a)), point(add(at, b)), point(add(at, c))));
    }
    out.push(Command::Close);
}
fn segments(points: &[P], matrix: &Mat3, k: f64) -> usize {
    let mut scale = 1.0f64;
    let mut device = points.to_vec();
    if matrix.is_affine() {
        for p in &mut device {
            *p = matrix.map(p[0], p[1]);
        }
    } else {
        for p in points {
            let Some(s) = matrix.local_scale(p[0], p[1]) else { return 1024 };
            scale = scale.max(s);
        }
    }
    let mut d = 0.0f64;
    for p in device.windows(3) {
        d = d.max((p[0][0] - 2.0 * p[1][0] + p[2][0]).hypot(p[0][1] - 2.0 * p[1][1] + p[2][1]));
    }
    (k * d / (TOLERANCE / scale)).sqrt().ceil().clamp(1.0, 1024.0) as usize
}
fn contours(commands: &[Command], matrix: &Mat3) -> Result<Vec<Contour>, Error> {
    let mut result = Vec::new();
    let mut contour = Contour::default();
    let mut current = [0.0; 2];
    for command in commands {
        let p = |p: Point| [f64::from(p.x), f64::from(p.y)];
        match *command {
            Command::Move(v) => {
                if !contour.points.is_empty() {
                    result.push(contour);
                    contour = Contour::default();
                }
                current = p(v);
                contour.points.push(current);
            }
            Command::Line(v) => {
                if contour.points.is_empty() {
                    contour.points.push(current);
                }
                current = p(v);
                contour.points.push(current);
            }
            Command::Quad(c, v) => {
                let (a, c, b) = (current, p(c), p(v));
                if contour.points.is_empty() {
                    contour.points.push(a);
                }
                let n = segments(&[a, c, b], matrix, 0.25);
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let u = 1.0 - t;
                    contour.points.push(add(add(mul(a, u * u), mul(c, 2.0 * u * t)), mul(b, t * t)));
                }
                current = b;
            }
            Command::Conic(c, v, weight) => {
                let (a, c, b) = (current, p(c), p(v));
                if contour.points.is_empty() {
                    contour.points.push(a);
                }
                crate::conic::flatten(a, c, b, f64::from(weight), matrix, |point| contour.points.push(point))
                    .map_err(|_| Error::Curve)?;
                current = b;
            }
            Command::Cubic(c, d, v) => {
                let (a, c, d, b) = (current, p(c), p(d), p(v));
                if contour.points.is_empty() {
                    contour.points.push(a);
                }
                let n = segments(&[a, c, d, b], matrix, 0.75);
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let u = 1.0 - t;
                    contour.points.push(add(
                        add(mul(a, u * u * u), mul(c, 3.0 * u * u * t)),
                        add(mul(d, 3.0 * u * t * t), mul(b, t * t * t)),
                    ));
                }
                current = b;
            }
            Command::Close => {
                contour.closed = true;
                if let Some(first) = contour.points.first().copied() {
                    current = first;
                }
                if !contour.points.is_empty() {
                    result.push(contour);
                    contour = Contour::default();
                }
            }
        }
    }
    if !contour.points.is_empty() {
        result.push(contour);
    }
    for c in &mut result {
        if c.points.iter().flatten().any(|p| !p.is_finite()) {
            return Err(Error::NonFinite);
        }
        c.points.dedup();
        if c.closed && c.points.first() == c.points.last() {
            c.points.pop();
        }
    }
    Ok(result)
}
fn validate(stroke: &Stroke, matrix: &Mat3) -> Result<(), Error> {
    if !matrix.is_finite() || ![stroke.width, stroke.miter, stroke.offset].iter().all(|x| x.is_finite()) {
        return Err(Error::NonFinite);
    }
    if stroke.dash.iter().any(|n| !n.is_finite() || *n < 0.0) {
        return Err(Error::InvalidDash);
    }
    Ok(())
}
/// Geometry remains in layer units; device-space flattening follows afterwards.
pub fn outline(commands: &[Command], stroke: &Stroke, matrix: &Mat3) -> Result<Vec<Command>, Error> {
    validate(stroke, matrix)?;
    outlined(contours(commands, matrix)?, stroke)
}
/// Scale an em centerline into glyph-local layer space in f64 before stroking.
/// Translation is kept in the caller's geometry matrix, so even subnormal
/// em sizes retain a finite, actual layer-pixel stroke width.
pub fn outline_scaled(
    commands: &[Command],
    stroke: &Stroke,
    scale: f64,
    matrix: &Mat3,
) -> Result<Vec<Command>, Error> {
    validate(stroke, matrix)?;
    if !scale.is_finite() || scale < 0.0 {
        return Err(Error::NonFinite);
    }
    let curve_matrix = matrix.mul(&Mat3::scale_translate(scale, scale, 0.0, 0.0));
    let mut source = contours(commands, &curve_matrix)?;
    for contour in &mut source {
        for p in &mut contour.points {
            p[0] *= scale;
            p[1] *= scale;
        }
    }
    outlined(source, stroke)
}
fn outlined(source: Vec<Contour>, stroke: &Stroke) -> Result<Vec<Command>, Error> {
    if stroke.width <= 0.0 {
        return Ok(Vec::new());
    }
    let h = f64::from(stroke.width) / 2.0;
    let mut out = Vec::new();
    for c in source {
        let p = &c.points;
        let count = p.len().saturating_sub(1) + usize::from(c.closed && p.len() > 1);
        if count == 0 {
            if let Some(at) = p.first() {
                match stroke.cap {
                    LineCap::Round => circle(&mut out, *at, h),
                    LineCap::Square => polygon(
                        &mut out,
                        &[
                            [at[0] - h, at[1] - h],
                            [at[0] + h, at[1] - h],
                            [at[0] + h, at[1] + h],
                            [at[0] - h, at[1] + h],
                        ],
                    ),
                    LineCap::Butt => {}
                }
            }
            continue;
        }
        let mut directions = Vec::with_capacity(count);
        for i in 0..count {
            directions.push(norm(sub(p[(i + 1) % p.len()], p[i])).unwrap_or([0.0; 2]));
        }
        for i in 0..count {
            let d = directions[i];
            let n = [-d[1] * h, d[0] * h];
            let (mut a, mut b) = (p[i], p[(i + 1) % p.len()]);
            if !c.closed && stroke.cap == LineCap::Square {
                if i == 0 {
                    a = sub(a, mul(d, h));
                }
                if i + 1 == count {
                    b = add(b, mul(d, h));
                }
            }
            polygon(&mut out, &[add(a, n), add(b, n), sub(b, n), sub(a, n)]);
        }
        for i in 0..p.len() {
            if !c.closed && (i == 0 || i + 1 == p.len()) {
                if stroke.cap == LineCap::Round {
                    circle(&mut out, p[i], h);
                }
                continue;
            }
            let (prev, next) = (directions[(i + count - 1) % count], directions[i % count]);
            let turn = cross(prev, next);
            if turn == 0.0 {
                if stroke.join == LineJoin::Round && prev[0] * next[0] + prev[1] * next[1] < 0.0 {
                    circle(&mut out, p[i], h);
                }
                continue;
            }
            if stroke.join == LineJoin::Round {
                circle(&mut out, p[i], h);
                continue;
            }
            let side = -turn.signum();
            let a = add(p[i], [-prev[1] * h * side, prev[0] * h * side]);
            let b = add(p[i], [-next[1] * h * side, next[0] * h * side]);
            if stroke.join == LineJoin::Miter {
                let t = cross(sub(b, a), next) / turn;
                let m = add(a, mul(prev, t));
                if sub(m, p[i])[0].hypot(sub(m, p[i])[1]) <= f64::from(stroke.miter.max(1.0)) * h {
                    polygon(&mut out, &[p[i], a, m, b]);
                    continue;
                }
            }
            polygon(&mut out, &[p[i], a, b]);
        }
    }
    if out.iter().any(|c| match c {
        Command::Move(p) | Command::Line(p) => !p.x.is_finite() || !p.y.is_finite(),
        Command::Quad(a, b) => [a, b].iter().any(|p| !p.x.is_finite() || !p.y.is_finite()),
        Command::Conic(a, b, w) => {
            !w.is_finite() || *w <= 0.0 || [a, b].iter().any(|p| !p.x.is_finite() || !p.y.is_finite())
        }
        Command::Cubic(a, b, c) => [a, b, c].iter().any(|p| !p.x.is_finite() || !p.y.is_finite()),
        Command::Close => false,
    }) {
        return Err(Error::NonFinite);
    }
    Ok(out)
}

/// Dash work depends on actual visible samples and path complexity, never
/// on the number of repetitions of a subpixel period.
pub struct Dash {
    contours: Vec<Contour>,
    footprints: Vec<Vec<[f64; 4]>>,
    lengths: Vec<f64>,
    period: f64,
    offset: f64,
    width: f64,
    cap: LineCap,
    inverse: Mat3,
}
fn contains(edges: &[[f64; 4]], p: P) -> bool {
    let mut winding = 0i32;
    for [x0, y0, x1, y1] in edges {
        let up = *y0 <= p[1] && *y1 > p[1];
        let down = *y1 <= p[1] && *y0 > p[1];
        if (up || down) && x0 + (p[1] - y0) * (x1 - x0) / (y1 - y0) < p[0] {
            winding += if up { 1 } else { -1 };
        }
    }
    winding != 0
}
impl Dash {
    pub fn new(commands: &[Command], stroke: &Stroke, matrix: &Mat3) -> Result<Option<Self>, Error> {
        validate(stroke, matrix)?;
        if stroke.dash.is_empty() {
            return Ok(None);
        }
        let mut lengths: Vec<f64> = stroke.dash.iter().map(|v| f64::from(*v)).collect();
        if lengths.iter().sum::<f64>() == 0.0 {
            return Ok(None);
        }
        if lengths.len() % 2 == 1 {
            lengths.extend(lengths.clone());
        }
        let period = lengths.iter().sum();
        let inverse = matrix.inverse().ok_or(Error::NonFinite)?;
        let source = contours(commands, matrix)?;
        let mut footprints = Vec::with_capacity(source.len());
        // A phase can contribute only where its own actual continuous contour
        // stroke covers the sample, including the same cap/join geometry.
        for c in &source {
            let shape = outlined(vec![c.clone()], stroke)?;
            let mut edges = Vec::new();
            for shape in contours(&shape, matrix)? {
                for (a, b) in
                    shape.points.iter().zip(shape.points.iter().cycle().skip(1)).take(shape.points.len())
                {
                    if a[1] != b[1] {
                        edges.push([a[0], a[1], b[0], b[1]]);
                    }
                }
            }
            footprints.push(edges);
        }
        Ok(Some(Self {
            contours: source,
            footprints,
            lengths,
            period,
            offset: f64::from(stroke.offset),
            width: f64::from(stroke.width),
            cap: stroke.cap,
            inverse,
        }))
    }
    fn fraction(&self, along: f64, span: f64, normal: f64) -> f64 {
        let h = self.width / 2.0;
        let extension = match self.cap {
            LineCap::Butt => 0.0,
            LineCap::Square => h,
            LineCap::Round => {
                if h > 0.0 {
                    h * (1.0 - (normal / h).powi(2)).max(0.0).sqrt()
                } else {
                    0.0
                }
            }
        };
        let period = self.period;
        let partial = |phase: f64| {
            let (mut at, mut covered) = (0.0, 0.0);
            for (i, length) in self.lengths.iter().enumerate() {
                if i % 2 == 1 && extension < length / 2.0 {
                    let lo = at + extension;
                    let hi = at + length - extension;
                    covered += (phase - lo).clamp(0.0, hi - lo);
                }
                at += length;
            }
            covered
        };
        let arc = |start: f64, length: f64| {
            let end = start + length;
            partial(end.min(period)) - partial(start) + partial((end - period).max(0.0))
        };
        // Reduce offset and distance independently before adding. Neither a
        // huge absolute phase nor a huge absolute integral is formed.
        let phase = (along.rem_euclid(period) + self.offset.rem_euclid(period)).rem_euclid(period);
        if span > 0.0 {
            let start = (phase - (span / 2.0).rem_euclid(period)).rem_euclid(period);
            let off = if span < period {
                arc(start, span) / span
            } else {
                let residual = span.rem_euclid(period);
                partial(period) / period * (1.0 - residual / span) + arc(start, residual) / span
            };
            return (1.0 - off).clamp(0.0, 1.0);
        }
        let mut at = 0.0;
        for (i, length) in self.lengths.iter().enumerate() {
            if i % 2 == 1 && phase >= at + extension && phase < at + length - extension {
                return 0.0;
            }
            at += length;
        }
        1.0
    }
    pub fn covers(&self, device: [f64; 2]) -> bool {
        let [x, y, w] = self.inverse.map_h(device[0], device[1]);
        w > 0.0
            && [x, y, w].iter().all(|v| v.is_finite())
            && self.footprints.iter().any(|shape| contains(shape, [x / w, y / w]))
    }
    pub fn coverage(&self, device: [f64; 2], cell: f64) -> f64 {
        let project = |at: [f64; 2]| {
            let [x, y, w] = self.inverse.map_h(at[0], at[1]);
            (w > 0.0 && [x, y, w].iter().all(|v| v.is_finite())).then_some([x / w, y / w])
        };
        let Some(p) = project(device) else {
            return 0.0;
        };
        let Some(dx) = project([device[0] + cell, device[1]]) else {
            return 0.0;
        };
        let Some(dy) = project([device[0], device[1] + cell]) else {
            return 0.0;
        };
        let mut result = 0.0f64;
        for (c, footprint) in self.contours.iter().zip(&self.footprints) {
            if !contains(footprint, p) {
                continue;
            }
            let count = c.points.len().saturating_sub(1) + usize::from(c.closed && c.points.len() > 1);
            let (mut prefix, mut closest, mut value) = (0.0, f64::INFINITY, 0.0);
            for i in 0..count {
                let a = c.points[i];
                let b = c.points[(i + 1) % c.points.len()];
                let v = sub(b, a);
                let length = v[0].hypot(v[1]);
                if length == 0.0 {
                    continue;
                }
                let d = mul(v, 1.0 / length);
                let along = (sub(p, a)[0] * d[0] + sub(p, a)[1] * d[1]).clamp(0.0, length);
                let q = add(a, mul(d, along));
                let distance = sub(p, q)[0].powi(2) + sub(p, q)[1].powi(2);
                if distance < closest {
                    closest = distance;
                    let normal = cross(sub(p, a), d).abs();
                    let span = (sub(dx, p)[0] * d[0] + sub(dx, p)[1] * d[1]).abs()
                        + (sub(dy, p)[0] * d[0] + sub(dy, p)[1] * d[1]).abs();
                    value = self.fraction(prefix + along.rem_euclid(self.period), span, normal);
                }
                prefix = (prefix + length.rem_euclid(self.period)).rem_euclid(self.period);
            }
            if count == 0
                && let Some(at) = c.points.first()
            {
                value = self.fraction(0.0, 0.0, (p[0] - at[0]).hypot(p[1] - at[1]));
            }
            result = result.max(value);
        }
        result
    }
    /// Float4 wire data uses normalized lengths and a normal mantissa plus
    /// binary exponent. The shader never divides an absolute phase by a tiny
    /// period; contour footprint edges retain their actual layer coordinates.
    pub fn buffer(&self) -> Result<Vec<[f32; 4]>, Error> {
        let period = self.period;
        let mut exponent = period.log2().floor() as i32;
        let mut mantissa = (period / 2.0f64.powi(exponent)) as f32;
        if mantissa >= 2.0 {
            mantissa *= 0.5;
            exponent += 1;
        }
        let mut contour_rows = Vec::new();
        let mut segments = Vec::new();
        let mut footprints = Vec::new();
        for (c, shape) in self.contours.iter().zip(&self.footprints) {
            let start = segments.len() / 2;
            let count = c.points.len().saturating_sub(1) + usize::from(c.closed && c.points.len() > 1);
            let mut prefix = 0.0f64;
            for i in 0..count {
                let a = c.points[i];
                let b = c.points[(i + 1) % c.points.len()];
                let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                if length == 0.0 {
                    continue;
                }
                segments.push([a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]);
                segments.push([(prefix / period) as f32, length as f32, 0.0, 0.0]);
                prefix = (prefix + length.rem_euclid(period)).rem_euclid(period);
            }
            let bits = |n: usize| u32::try_from(n).map(f32::from_bits).map_err(|_| Error::NonFinite);
            contour_rows.push([
                bits(start)?,
                bits(segments.len() / 2 - start)?,
                bits(footprints.len())?,
                bits(shape.len())?,
            ]);
            contour_rows.push([
                c.points.first().map_or(0.0, |p| p[0]) as f32,
                c.points.first().map_or(0.0, |p| p[1]) as f32,
                0.0,
                0.0,
            ]);
            footprints.extend(shape.iter().map(|edge| edge.map(|v| v as f32)));
        }
        if segments.iter().flatten().chain(footprints.iter().flatten()).any(|v| !v.is_finite())
            || contour_rows.chunks_exact(2).any(|rows| rows[1].iter().any(|v| !v.is_finite()))
        {
            return Err(Error::NonFinite);
        }
        let bits = |n: usize| u32::try_from(n).map(f32::from_bits).map_err(|_| Error::NonFinite);
        let cap = match self.cap {
            LineCap::Butt => 0,
            LineCap::Round => 1,
            LineCap::Square => 2,
        };
        let mut out = vec![
            [
                bits(self.contours.len())?,
                bits(segments.len() / 2)?,
                bits(self.lengths.len())?,
                f32::from_bits(cap),
            ],
            [
                self.width as f32,
                mantissa,
                (self.offset.rem_euclid(period) / period) as f32,
                f32::from_bits(exponent as u32),
            ],
            [bits(footprints.len())?, 0.0, 0.0, 0.0],
        ];
        out.extend(contour_rows);
        out.extend(segments);
        out.extend(footprints);
        out.extend(self.lengths.iter().map(|v| [(*v / period) as f32, 0.0, 0.0, 0.0]));
        Ok(out)
    }
}
