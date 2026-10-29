//! One device-tolerance boundary owner for ordered vector set operations.
//!
//! Source paths and their real matrices remain independent until the existing
//! path flattener maps them to device contours. The arrangement retains only
//! edges separating inside from outside; strokes therefore see the result's
//! boundary, including holes, rather than the input children's outlines.
use crate::geom::Mat3;
use desen_frame::{Command, FillRule};
use std::collections::BTreeSet;

type Point = [f64; 2];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Union,
    Subtract,
    Intersect,
    Exclude,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Path { commands: Vec<Command>, winding: FillRule },
    Boolean { operation: Operation, children: Vec<Shape> },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub matrix: Mat3,
    pub kind: Kind,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Boundary {
    pub contours: Vec<Vec<Point>>,
    pub bounds: Option<[f64; 4]>,
}
struct Leaf {
    edges: Vec<Segment>,
    winding: FillRule,
}
enum Expression {
    Leaf(usize),
    Boolean(Operation, Vec<Expression>),
}
#[derive(Clone, Copy)]
struct Segment {
    a: Point,
    b: Point,
}
#[derive(Clone, Copy)]
struct Cut {
    t: f64,
    point: Point,
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Point, b: Point) -> f64 {
    let p = a[0] * b[1];
    let q = a[1] * b[0];
    let h = p - q;
    let virtual_q = p - h;
    let tail = (p - (h + virtual_q)) + (virtual_q - q);
    h + (tail + a[0].mul_add(b[1], -p) - a[1].mul_add(b[0], -q))
}
fn interpolate(a: Point, b: Point, t: f64) -> Point {
    if t == 0.0 {
        return a;
    }
    if t == 1.0 {
        return b;
    }
    let mix = |a: f64, b: f64| {
        if a.is_sign_negative() == b.is_sign_negative() { a + (b - a) * t } else { a * (1.0 - t) + b * t }
    };
    [mix(a[0], b[0]), mix(a[1], b[1])]
}
fn sign(a: f64) -> i32 {
    if a > 0.0 {
        1
    } else if a < 0.0 {
        -1
    } else {
        0
    }
}
fn lex_sign(value: f64, direction: f64) -> i32 {
    let value = sign(value);
    if value == 0 { sign(direction) } else { value }
}
fn parallel(a: Segment, b: Segment) -> bool {
    cross(sub(a.b, a.a), sub(b.b, b.a)) == 0.0 && cross(sub(a.b, a.a), sub(b.a, a.a)) == 0.0
}
fn parameter(s: Segment, p: Point) -> f64 {
    let d = sub(s.b, s.a);
    if d[0].abs() >= d[1].abs() { (p[0] - s.a[0]) / d[0] } else { (p[1] - s.a[1]) / d[1] }
}
fn pair(a: Segment, b: Segment, ac: &mut Vec<Cut>, bc: &mut Vec<Cut>) {
    let (r, s, delta) = (sub(a.b, a.a), sub(b.b, b.a), sub(b.a, a.a));
    let denominator = cross(r, s);
    if denominator == 0.0 {
        if cross(r, delta) != 0.0 {
            return;
        }
        for point in [a.a, a.b] {
            let t = parameter(b, point);
            if (0.0..=1.0).contains(&t) {
                bc.push(Cut { t, point });
            }
        }
        for point in [b.a, b.b] {
            let t = parameter(a, point);
            if (0.0..=1.0).contains(&t) {
                ac.push(Cut { t, point });
            }
        }
        return;
    }
    let (ta, tb) = (cross(delta, s) / denominator, cross(delta, r) / denominator);
    if !(0.0..=1.0).contains(&ta) || !(0.0..=1.0).contains(&tb) {
        return;
    }
    // Both participants retain the same intersection value, including an
    // authored endpoint; independently rounded intersections do not make gaps.
    let point = if ta == 0.0 {
        a.a
    } else if ta == 1.0 {
        a.b
    } else if tb == 0.0 {
        b.a
    } else if tb == 1.0 {
        b.b
    } else {
        interpolate(a.a, a.b, ta)
    };
    ac.push(Cut { t: ta, point });
    bc.push(Cut { t: tb, point });
}
fn membership(leaf: &Leaf, point: Point, normal: Point, source: Segment, side: f64) -> bool {
    let n = [normal[0] * side, normal[1] * side];
    let mut winding = 0i64;
    for edge in &leaf.edges {
        let a = lex_sign(edge.a[1] - point[1], -n[1]);
        let b = lex_sign(edge.b[1] - point[1], -n[1]);
        let orientation =
            if parallel(*edge, source) { 0.0 } else { cross(sub(edge.b, edge.a), sub(point, edge.a)) };
        let orientation = lex_sign(orientation, cross(sub(edge.b, edge.a), n));
        if a <= 0 && b > 0 && orientation > 0 {
            winding += 1;
        }
        if a > 0 && b <= 0 && orientation < 0 {
            winding -= 1;
        }
    }
    match leaf.winding {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}
fn evaluate(expression: &Expression, values: &[bool]) -> bool {
    match expression {
        Expression::Leaf(index) => values[*index],
        Expression::Boolean(operation, children) => {
            let mut values = children.iter().map(|child| evaluate(child, values));
            let Some(first) = values.next() else {
                return false;
            };
            match operation {
                Operation::Union => first || values.any(|value| value),
                Operation::Subtract => first && !values.any(|value| value),
                Operation::Intersect => first && values.all(|value| value),
                Operation::Exclude => values.fold(first, |value, next| value != next),
            }
        }
    }
}
fn collect(shape: &Shape, matrix: &Mat3, leaves: &mut Vec<Leaf>) -> Result<Expression, String> {
    let matrix = matrix.mul(&shape.matrix);
    if !matrix.is_finite() {
        return Err("Non-finite vector operand matrix".into());
    }
    match &shape.kind {
        Kind::Path { commands, winding } => {
            let contours = crate::path::contours(commands, &matrix)?;
            let mut edges = Vec::new();
            for contour in contours {
                for i in 0..contour.len() {
                    let edge = Segment { a: contour[i], b: contour[(i + 1) % contour.len()] };
                    if edge.a != edge.b {
                        edges.push(edge);
                    }
                }
            }
            let index = leaves.len();
            leaves.push(Leaf { edges, winding: *winding });
            Ok(Expression::Leaf(index))
        }
        Kind::Boolean { operation, children } => {
            let children =
                children.iter().map(|child| collect(child, &matrix, leaves)).collect::<Result<_, _>>()?;
            Ok(Expression::Boolean(*operation, children))
        }
    }
}
fn bits(point: Point) -> [u64; 2] {
    point.map(|value| if value == 0.0 { 0 } else { value.to_bits() })
}
fn stitch(edges: &[Segment]) -> Result<Vec<Vec<Point>>, String> {
    let mut used = vec![false; edges.len()];
    let mut contours = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        let first = edges[start].a;
        let mut index = start;
        let mut contour = Vec::new();
        loop {
            if used[index] {
                return Err("Vector boolean boundary did not close".into());
            }
            used[index] = true;
            let edge = edges[index];
            contour.push(edge.a);
            if bits(edge.b) == bits(first) {
                break;
            }
            let reverse = sub(edge.a, edge.b);
            let reverse_angle = reverse[1].atan2(reverse[0]);
            index = edges
                .iter()
                .enumerate()
                .filter(|(i, next)| !used[*i] && bits(next.a) == bits(edge.b))
                .min_by(|(_, a), (_, b)| {
                    let angle = |next: &Segment| {
                        let d = sub(next.b, next.a);
                        (reverse_angle - d[1].atan2(d[0])).rem_euclid(std::f64::consts::TAU)
                    };
                    angle(a).total_cmp(&angle(b))
                })
                .map(|(index, _)| index)
                .ok_or_else(|| "Vector boolean boundary has an open vertex".to_string())?;
        }
        if contour.len() >= 3 {
            contours.push(contour);
        }
    }
    Ok(contours)
}
/// Composes only the operands of one changed vector owner. There is no
/// raster/grid approximation, bounding-box substitution or epsilon offset.
/// The existing device-space path tolerance is the sole curve approximation.
pub fn boundary(shape: &Shape, device: &Mat3) -> Result<Boundary, String> {
    let mut leaves = Vec::new();
    let expression = collect(shape, device, &mut leaves)?;
    let segments: Vec<_> = leaves.iter().flat_map(|leaf| leaf.edges.iter().copied()).collect();
    let mut cuts: Vec<_> = segments
        .iter()
        .map(|edge| vec![Cut { t: 0.0, point: edge.a }, Cut { t: 1.0, point: edge.b }])
        .collect();
    for i in 0..segments.len() {
        for j in i + 1..segments.len() {
            let (left, right) = cuts.split_at_mut(j);
            pair(segments[i], segments[j], &mut left[i], &mut right[0]);
        }
    }
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let mut left = vec![false; leaves.len()];
    let mut right = left.clone();
    for (source, cuts) in segments.iter().zip(&mut cuts) {
        cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        cuts.dedup_by(|a, b| a.t == b.t);
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0].point, pair[1].point);
            if a == b {
                continue;
            }
            let middle = interpolate(a, b, 0.5);
            let d = sub(b, a);
            let scale = d[0].abs().max(d[1].abs());
            let normal = [-d[1] / scale, d[0] / scale];
            for (i, leaf) in leaves.iter().enumerate() {
                left[i] = membership(leaf, middle, normal, *source, 1.0);
                right[i] = membership(leaf, middle, normal, *source, -1.0);
            }
            let (inside_left, inside_right) = (evaluate(&expression, &left), evaluate(&expression, &right));
            if inside_left == inside_right {
                continue;
            }
            let edge = if inside_left { Segment { a, b } } else { Segment { a: b, b: a } };
            let key = (bits(edge.a), bits(edge.b));
            if seen.insert(key) {
                result.push(edge);
            }
        }
    }
    let contours = stitch(&result)?;
    let bounds = result.iter().flat_map(|edge| [edge.a, edge.b]).fold(None::<[f64; 4]>, |bounds, p| {
        Some(match bounds {
            None => [p[0], p[1], p[0], p[1]],
            Some([x0, y0, x1, y1]) => [x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1])],
        })
    });
    Ok(Boundary { contours, bounds })
}
