//! Immutable native path geometry, shared by ordinary and retained exit paint.
use std::rc::Rc;
mod arc;
use super::{Paint, Point64, Rect64};
use desen_frame::{FillRule, LineCap, LineJoin};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PathCommand {
    Move(Point64),
    Line(Point64),
    Quad(Point64, Point64),
    Conic(Point64, Point64, f64),
    Cubic(Point64, Point64, Point64),
    // Retain the exact source parameters beside the generated exact conics;
    // this marker itself emits no second native segment.
    Arc { from: Point64, values: [f64; 7], relative: bool },
    Close,
}
#[derive(Debug, PartialEq)]
pub(crate) struct Geometry {
    source: Option<Rc<str>>,
    pub commands: Vec<PathCommand>,
    pub bounds: Option<Rect64>,
    pub valid: bool,
}
impl Geometry {
    pub(crate) fn from_commands(mut commands: Vec<PathCommand>) -> Rc<Self> {
        let point = |point: Point64| point.x.is_finite() && point.y.is_finite();
        let valid = commands.iter().all(|command| match *command {
            PathCommand::Move(p) | PathCommand::Line(p) => point(p),
            PathCommand::Quad(c, p) => point(c) && point(p),
            PathCommand::Conic(c, p, w) => point(c) && point(p) && w.is_finite() && w > 0.0,
            PathCommand::Cubic(c, d, p) => point(c) && point(d) && point(p),
            PathCommand::Arc { from, values, .. } => point(from) && values.iter().all(|v| v.is_finite()),
            PathCommand::Close => true,
        });
        let bounds = valid.then(|| bounds(&commands)).flatten();
        if !valid {
            commands.clear();
        }
        Rc::new(Self { source: None, commands, bounds, valid })
    }

    pub(crate) fn read(source: Rc<str>, previous: Option<&Rc<Self>>) -> Rc<Self> {
        if let Some(previous) = previous
            && previous
                .source
                .as_ref()
                .is_some_and(|previous| Rc::ptr_eq(previous, &source) || *previous == source)
        {
            return previous.clone();
        }
        let mut commands = Vec::new();
        let mut at = Point64::default();
        let mut start = at;
        let mut cubic = None::<Point64>;
        let mut quad = None::<Point64>;
        let mut finite = true;
        let result = crate::syntax::svg_path::scan(&source, |command, first, raw| {
            let mut v = [0.0; 7];
            for (slot, raw) in v.iter_mut().zip(raw) {
                match raw.parse::<f64>() {
                    Ok(value) if value.is_finite() => *slot = value,
                    _ => {
                        finite = false;
                        return;
                    }
                }
            }
            let relative = command.is_ascii_lowercase();
            let point =
                |i| Point64::new(v[i], v[i + 1]).offset(if relative { at } else { Point64::default() });
            let mut next_cubic = None;
            let mut next_quad = None;
            let next = match command.to_ascii_uppercase() {
                b'M' => {
                    let p = point(0);
                    if first {
                        start = p;
                        PathCommand::Move(p)
                    } else {
                        PathCommand::Line(p)
                    }
                }
                b'L' => PathCommand::Line(point(0)),
                b'H' => PathCommand::Line(Point64::new(if relative { at.x + v[0] } else { v[0] }, at.y)),
                b'V' => PathCommand::Line(Point64::new(at.x, if relative { at.y + v[0] } else { v[0] })),
                b'C' => {
                    let control = point(2);
                    next_cubic = Some(control);
                    PathCommand::Cubic(point(0), control, point(4))
                }
                b'S' => {
                    let control = point(0);
                    next_cubic = Some(control);
                    let reflected = cubic.map_or(at, |p| Point64::new(2.0 * at.x - p.x, 2.0 * at.y - p.y));
                    PathCommand::Cubic(reflected, control, point(2))
                }
                b'Q' => {
                    let control = point(0);
                    next_quad = Some(control);
                    PathCommand::Quad(control, point(2))
                }
                b'T' => {
                    let reflected = quad.map_or(at, |p| Point64::new(2.0 * at.x - p.x, 2.0 * at.y - p.y));
                    next_quad = Some(reflected);
                    PathCommand::Quad(reflected, point(0))
                }
                b'A' => PathCommand::Arc { from: at, values: v, relative },
                b'Z' => PathCommand::Close,
                _ => {
                    finite = false;
                    return;
                }
            };
            at = match &next {
                PathCommand::Move(p)
                | PathCommand::Line(p)
                | PathCommand::Quad(_, p)
                | PathCommand::Conic(_, p, _)
                | PathCommand::Cubic(_, _, p) => *p,
                PathCommand::Arc { .. } => point(5),
                PathCommand::Close => start,
            };
            finite &= at.x.is_finite() && at.y.is_finite();
            cubic = next_cubic;
            quad = next_quad;
            commands.push(next);
            if let PathCommand::Arc { from, values, relative } = next {
                finite &= arc::append(from, values, relative, &mut commands);
            }
        });
        let coordinate = |p: Point64| p.x.is_finite() && p.y.is_finite();
        finite &= commands.iter().all(|command| match *command {
            PathCommand::Move(p) | PathCommand::Line(p) => coordinate(p),
            PathCommand::Quad(c, p) | PathCommand::Conic(c, p, _) => coordinate(c) && coordinate(p),
            PathCommand::Cubic(c, d, p) => coordinate(c) && coordinate(d) && coordinate(p),
            PathCommand::Arc { .. } | PathCommand::Close => true,
        });
        let valid = result.is_ok() && finite;
        let bounds = valid.then(|| bounds(&commands)).flatten();
        if !valid {
            commands.clear();
        }
        Rc::new(Self { source: Some(source), commands, bounds, valid })
    }
    pub(crate) fn owned_bytes(&self) -> usize {
        2 * std::mem::size_of::<usize>()
            + std::mem::size_of::<Self>()
            + self.commands.capacity() * std::mem::size_of::<PathCommand>()
            + self.source.as_ref().map_or(0, |source| crate::base::bytes::text(source.len()))
    }
    #[cfg(test)]
    pub(crate) fn shared_heap(
        value: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let Some(header) = count.shared(
            Rc::as_ptr(value) as usize,
            Rc::strong_count(value),
            2 * size_of::<usize>() + size_of::<Self>(),
            seen,
        ) else {
            return 0;
        };
        header
            + value.commands.capacity() * size_of::<PathCommand>()
            + value.source.as_ref().map_or(0, |source| count.text(source, seen))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    pub paint: Paint,
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub dash: Vec<f64>,
    pub miter: f64,
    pub offset: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Vector {
    pub(crate) geometry: Rc<Geometry>,
    pub(crate) origin: Point64,
    pub(crate) fill: Option<Paint>,
    pub(crate) stroke: Option<Stroke>,
    pub(crate) winding: FillRule,
}
impl Vector {
    #[cfg(test)]
    pub(crate) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        fn paint(p: &Paint) -> usize {
            match p {
                Paint::Solid(_) => 0,
                Paint::Gradient(g) => {
                    std::mem::size_of_val(&**g)
                        + g.stops.capacity() * std::mem::size_of::<super::GradientStop>()
                }
            }
        }
        Geometry::shared_heap(&self.geometry, count, seen)
            + self.fill.as_ref().map_or(0, paint)
            + self
                .stroke
                .as_ref()
                .map_or(0, |s| paint(&s.paint) + s.dash.capacity() * std::mem::size_of::<f64>())
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    if a.is_sign_negative() == b.is_sign_negative() { a + (b - a) * t } else { a * (1.0 - t) + b * t }
}
fn between(a: Point64, b: Point64, t: f64) -> Point64 {
    Point64::new(mix(a.x, b.x, t), mix(a.y, b.y, t))
}
// Exact polynomial extrema, rather than a guessed intrinsic/control-point box.
fn bounds(commands: &[PathCommand]) -> Option<Rect64> {
    let mut min = Point64::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point64::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |p: Point64| {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    };
    let mut at = Point64::default();
    let mut start = at;
    for command in commands {
        match *command {
            PathCommand::Move(p) => {
                at = p;
                start = p;
            }
            PathCommand::Line(p) => {
                add(at);
                add(p);
                at = p;
            }
            PathCommand::Close => {
                add(at);
                add(start);
                at = start;
            }
            PathCommand::Quad(c, p) => {
                add(at);
                add(p);
                for axis in [true, false] {
                    let get = |p: Point64| if axis { p.x } else { p.y };
                    let scale = get(at).abs().max(get(c).abs()).max(get(p).abs());
                    let (a, b, c0) = (get(at) / scale, get(c) / scale, get(p) / scale);
                    let t = (a - b) / (a - 2.0 * b + c0);
                    if t > 0.0 && t < 1.0 {
                        add(between(between(at, c, t), between(c, p, t), t));
                    }
                }
                at = p;
            }
            PathCommand::Conic(c, p, weight) => {
                add(at);
                add(p);
                let d1 = 2.0 * (weight - 1.0);
                let d2 = -d1;
                for axis in [true, false] {
                    let get = |p: Point64| if axis { p.x } else { p.y };
                    let scale = get(at).abs().max(get(c).abs()).max(get(p).abs());
                    let (x0, x1, x2) = (get(at) / scale, get(c) / scale, get(p) / scale);
                    let n1 = 2.0 * (weight * x1 - x0);
                    let n2 = x0 - 2.0 * weight * x1 + x2;
                    let a = n2 * d1 - n1 * d2;
                    let b = 2.0 * (n2 - x0 * d2);
                    let c0 = n1 - x0 * d1;
                    let roots = if a == 0.0 {
                        [-c0 / b, f64::NAN]
                    } else {
                        let delta = b * b - 4.0 * a * c0;
                        if delta < 0.0 {
                            [f64::NAN; 2]
                        } else {
                            let q = -0.5 * (b + delta.sqrt().copysign(b));
                            [q / a, if q == 0.0 { -b / (2.0 * a) } else { c0 / q }]
                        }
                    };
                    for t in roots {
                        if t > 0.0 && t < 1.0 {
                            let u = 1.0 - t;
                            let a = u * u;
                            let b = 2.0 * weight * u * t;
                            let d = t * t;
                            let total = a + b + d;
                            add(Point64::new(
                                (a * at.x + b * c.x + d * p.x) / total,
                                (a * at.y + b * c.y + d * p.y) / total,
                            ));
                        }
                    }
                }
                at = p;
            }
            PathCommand::Cubic(c, d, p) => {
                add(at);
                add(p);
                for axis in [true, false] {
                    let get = |p: Point64| if axis { p.x } else { p.y };
                    let scale = get(at).abs().max(get(c).abs()).max(get(d).abs()).max(get(p).abs());
                    let (a0, a1, a2, a3) = (get(at) / scale, get(c) / scale, get(d) / scale, get(p) / scale);
                    let a = -a0 + 3.0 * a1 - 3.0 * a2 + a3;
                    let b = 2.0 * (a0 - 2.0 * a1 + a2);
                    let c0 = a1 - a0;
                    let roots = if a == 0.0 {
                        [-c0 / b, f64::NAN]
                    } else {
                        let d0 = b * b - 4.0 * a * c0;
                        if d0 < 0.0 {
                            [f64::NAN; 2]
                        } else {
                            let q = -0.5 * (b + d0.sqrt().copysign(b));
                            [q / a, if q == 0.0 { -b / (2.0 * a) } else { c0 / q }]
                        }
                    };
                    for t in roots {
                        if t > 0.0 && t < 1.0 {
                            let a = between(at, c, t);
                            let b = between(c, d, t);
                            let c = between(d, p, t);
                            add(between(between(a, b, t), between(b, c, t), t));
                        }
                    }
                }
                at = p;
            }
            PathCommand::Arc { .. } => {}
        }
    }
    let rect = Rect64::new(min.x, min.y, max.x - min.x, max.y - min.y);
    (min.x.is_finite() && min.y.is_finite() && rect.width.is_finite() && rect.height.is_finite())
        .then_some(rect)
}
