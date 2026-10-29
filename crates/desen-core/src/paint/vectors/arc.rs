//! SVG endpoint arcs become exact positive-weight rational quadratics.
use super::{PathCommand, Point64};
use crate::base::math;
use std::f64::consts::{FRAC_PI_2, TAU};

fn hypot(a: f64, b: f64) -> f64 {
    let m = a.abs().max(b.abs());
    if m == 0.0 {
        0.0
    } else {
        let a = a / m;
        let b = b / m;
        m * (a * a + b * b).sqrt()
    }
}
fn parts(value: f64) -> (f64, i32) {
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    if exponent == 0 {
        let (m, e) = parts(value * 4_503_599_627_370_496.0);
        return (m, e - 52);
    }
    (f64::from_bits((bits & 0x800f_ffff_ffff_ffff) | (1023_u64 << 52)), exponent - 1023)
}
// Rearranging rx*sqrt((x/rx)^2+(y/ry)^2) avoids overflowing x/rx
// when a perfectly ordinary corrected radius starts from a subnormal rx.
fn product_ratio(a: f64, b: f64, c: f64) -> f64 {
    if a == 0.0 || b == 0.0 {
        return 0.0;
    }
    let (a, ae) = parts(a);
    let (b, be) = parts(b);
    let (c, ce) = parts(c);
    math::scalbn(a * b / c, ae + be - ce)
}
fn point_finite(p: Point64) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

pub(super) fn append(from: Point64, values: [f64; 7], relative: bool, out: &mut Vec<PathCommand>) -> bool {
    let to = Point64::new(values[5], values[6]).offset(if relative { from } else { Point64::default() });
    if !point_finite(to) || (values[3] != 0.0 && values[3] != 1.0) || (values[4] != 0.0 && values[4] != 1.0) {
        return false;
    }
    // These are SVG's defined degeneracies, not a fallback for an arc.
    if from == to {
        return true;
    }
    let (mut rx, mut ry) = (values[0].abs(), values[1].abs());
    if rx == 0.0 || ry == 0.0 {
        out.push(PathCommand::Line(to));
        return true;
    }
    let angle = values[2].rem_euclid(360.0);
    let (sin, cos) = (math::sin_degrees(angle), math::cos_degrees(angle));
    let (dx, dy) = (from.x * 0.5 - to.x * 0.5, from.y * 0.5 - to.y * 0.5);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let grow_x = hypot(x, product_ratio(y, rx, ry));
    let grow_y = hypot(product_ratio(x, ry, rx), y);
    if grow_x > rx || grow_y > ry {
        rx = grow_x;
        ry = grow_y;
    }
    if ![rx, ry, x, y].iter().all(|v| v.is_finite()) {
        return false;
    }
    let (u, v) = (x / rx, y / ry);
    let norm = hypot(u, v);
    if norm == 0.0 || !norm.is_finite() {
        return false;
    }
    let sign = if values[3] == values[4] { -1.0 } else { 1.0 };
    let distance = (1.0 - norm * norm).max(0.0).sqrt();
    let (cx, cy) = (sign * rx * (v / norm) * distance, -sign * ry * (u / norm) * distance);
    let center = Point64::new(
        from.x * 0.5 + to.x * 0.5 + cos * cx - sin * cy,
        from.y * 0.5 + to.y * 0.5 + sin * cx + cos * cy,
    );
    if !point_finite(center) {
        return false;
    }
    let a = [(x - cx) / rx, (y - cy) / ry];
    let b = [(-x - cx) / rx, (-y - cy) / ry];
    let start = math::atan2(a[1], a[0]);
    let mut sweep = math::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
    if values[4] == 1.0 && sweep < 0.0 {
        sweep += TAU;
    }
    if values[4] == 0.0 && sweep > 0.0 {
        sweep -= TAU;
    }
    // A quarter turn is an exact rational conic, not a polygon/cubic
    // approximation. Its positive weight also keeps the shared hull bound.
    let count = (sweep.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep / count as f64;
    let weight = math::cos(step * 0.5);
    if !weight.is_finite() || weight <= 0.0 {
        return false;
    }
    let mut previous = from;
    for i in 1..=count {
        let advance = step * i as f64;
        let end = if i == count {
            to
        } else {
            let half = advance * 0.5;
            let chord = 2.0 * math::sin(half);
            let local_x = -rx * math::sin(start + half) * chord;
            let local_y = ry * math::cos(start + half) * chord;
            Point64::new(from.x + cos * local_x - sin * local_y, from.y + sin * local_x + cos * local_y)
        };
        let middle = Point64::new(previous.x * 0.5 + end.x * 0.5, previous.y * 0.5 + end.y * 0.5);
        let ratio = (1.0 - weight * weight) / (weight * weight);
        let control =
            Point64::new(middle.x + ratio * (middle.x - center.x), middle.y + ratio * (middle.y - center.y));
        if !point_finite(control) || !point_finite(end) {
            return false;
        }
        out.push(PathCommand::Conic(control, end, weight));
        previous = end;
    }
    true
}
