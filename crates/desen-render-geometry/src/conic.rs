//! One exact rational-quadratic subdivision owner for native fill and stroke.
use crate::geom::Mat3;
use crate::path::{MAX_SEGMENTS, TOLERANCE};
type H = [f64; 3];
type Curve = [H; 3];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Invalid,
    Limit,
}
fn middle(a: H, b: H) -> H {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5]
}
fn device(p: H, m: &Mat3) -> H {
    let a = m.0;
    [
        a[0] * p[0] + a[1] * p[1] + a[2] * p[2],
        a[3] * p[0] + a[4] * p[1] + a[5] * p[2],
        a[6] * p[0] + a[7] * p[1] + a[8] * p[2],
    ]
}
fn flat(curve: Curve, m: &Mat3) -> Result<bool, Error> {
    let q = curve.map(|p| device(p, m));
    if q.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Invalid);
    }
    let front = std::array::from_fn::<_, 3, _>(|i| q[i][2] >= crate::path::MIN_W * curve[i][2]);
    if front.iter().all(|v| !*v) {
        return Ok(true);
    }
    if !front.iter().all(|v| *v) {
        return Ok(false);
    }
    let p = q.map(|v| [v[0] / v[2], v[1] / v[2]]);
    let dx = p[2][0] - p[0][0];
    let dy = p[2][1] - p[0][1];
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 { 0.0 } else { ((p[1][0] - p[0][0]) * dx + (p[1][1] - p[0][1]) * dy) / length }
        .clamp(0.0, 1.0);
    let x = p[1][0] - (p[0][0] + t * dx);
    let y = p[1][1] - (p[0][1] + t * dy);
    Ok(x * x + y * y <= TOLERANCE * TOLERANCE)
}
/// Emits layer-space endpoints. Positive homogeneous weights make the
/// transformed control hull a real error bound, including nonuniform scale.
pub(crate) fn flatten(
    from: [f64; 2],
    control: [f64; 2],
    to: [f64; 2],
    weight: f64,
    matrix: &Mat3,
    mut emit: impl FnMut([f64; 2]),
) -> Result<(), Error> {
    if !weight.is_finite()
        || weight <= 0.0
        || !matrix.is_finite()
        || [from, control, to].iter().flatten().any(|p| !p.is_finite())
    {
        return Err(Error::Invalid);
    }
    let mut curve =
        [[from[0], from[1], 1.0], [control[0] * weight, control[1] * weight, weight], [to[0], to[1], 1.0]];
    // DFS storage is bounded by binary64 parameter precision, not a user or
    // component setting. The existing native curve work limit is unchanged.
    let mut stack = [[[0.0; 3]; 3]; f64::MANTISSA_DIGITS as usize + 1];
    let mut top = 0;
    let mut leaves = 0;
    loop {
        if flat(curve, matrix)? {
            leaves += 1;
            if leaves > MAX_SEGMENTS {
                return Err(Error::Limit);
            }
            emit([curve[2][0] / curve[2][2], curve[2][1] / curve[2][2]]);
            if top == 0 {
                break;
            }
            top -= 1;
            curve = stack[top];
        } else {
            if top == stack.len() {
                return Err(Error::Limit);
            }
            let a = middle(curve[0], curve[1]);
            let b = middle(curve[1], curve[2]);
            let c = middle(a, b);
            stack[top] = [c, b, curve[2]];
            top += 1;
            curve = [curve[0], a, c];
        }
    }
    Ok(())
}
