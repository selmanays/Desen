//! M6–M7 use deterministic engine math, never a platform animation clock/libm.
use crate::base::math;
use crate::value::Value;

pub(crate) fn sample(curve: &Value, u: f64, bounce: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if u == 0.0 {
        return 0.0;
    }
    if u == 1.0 {
        return 1.0;
    }
    let points = match curve {
        Value::Symbol(name) => match &**name {
            "linear" => return u,
            "step-start" => return 1.0,
            "step-end" => return 0.0,
            // For a zero-velocity animation segment, w*t = 2π*u.
            // Duration cancels; progress has no fabricated wall-clock duration.
            "spring" => {
                let z = 1.0 - bounce.clamp(0.0, 0.95);
                let w = std::f64::consts::TAU;
                let x = if z == 1.0 {
                    (1.0 + w * u) * math::exp(-w * u)
                } else {
                    let wd = w * (1.0 - z * z).sqrt();
                    math::exp(-z * w * u) * (math::cos(wd * u) + (z * w / wd) * math::sin(wd * u))
                };
                return 1.0 - x;
            }
            "ease-in" => [0.42, 0.0, 1.0, 1.0],
            "ease-out" => [0.0, 0.0, 0.58, 1.0],
            "ease-in-out" => [0.42, 0.0, 0.58, 1.0],
            _ => [0.25, 0.1, 0.25, 1.0],
        },
        Value::Record(record) => {
            let field = |name| match record.get(name) {
                Some(Value::Number(value)) => *value,
                _ => 0.0,
            };
            [field("x1").clamp(0.0, 1.0), field("y1"), field("x2").clamp(0.0, 1.0), field("y2")]
        }
        _ => [0.25, 0.1, 0.25, 1.0],
    };
    let bezier = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if bezier(middle, points[0], points[2]) < u {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier((low + high) / 2.0, points[1], points[3])
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SpringSample {
    pub position: f64,
    pub velocity: f64,
    pub settled: bool,
}

pub(crate) fn spring(seconds: f64, duration: f64, bounce: f64, initial_velocity: f64) -> SpringSample {
    if duration <= 0.0 {
        return SpringSample { position: 1.0, velocity: 0.0, settled: true };
    }
    let t = seconds.max(0.0);
    let z = 1.0 - bounce.clamp(0.0, 0.95);
    let w = std::f64::consts::TAU / duration;
    let decay = math::exp(-z * w * t);
    let (x, dx) = if z == 1.0 {
        let a = w - initial_velocity;
        (decay * (1.0 + a * t), decay * (a - w * (1.0 + a * t)))
    } else {
        let wd = w * (1.0 - z * z).sqrt();
        let a = (z * w - initial_velocity) / wd;
        let (sin, cos) = (math::sin(wd * t), math::cos(wd * t));
        let q = cos + a * sin;
        (decay * q, decay * (wd * (-sin + a * cos) - z * w * q))
    };
    SpringSample { position: 1.0 - x, velocity: -dx, settled: x.abs() <= 0.001 && dx.abs() <= 0.001 * w }
}

/// Exact normalized easing velocity per second for a running non-spring
/// transition. Cubic inversion uses the same thirty bisection steps.
pub(crate) fn velocity(curve: &Value, u: f64, seconds: f64) -> f64 {
    if seconds <= 0.0 || u >= 1.0 {
        return 0.0;
    }
    cubic_slope(curve, u) / seconds
}
fn cubic_slope(curve: &Value, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let points = match curve {
        Value::Symbol(name) => match &**name {
            "linear" => return 1.0,
            "step-start" | "step-end" => return 0.0,
            "ease-in" => [0.42, 0.0, 1.0, 1.0],
            "ease-out" => [0.0, 0.0, 0.58, 1.0],
            "ease-in-out" => [0.42, 0.0, 0.58, 1.0],
            _ => [0.25, 0.1, 0.25, 1.0],
        },
        Value::Record(record) => {
            let field = |name| match record.get(name) {
                Some(Value::Number(value)) => *value,
                _ => 0.0,
            };
            [field("x1").clamp(0.0, 1.0), field("y1"), field("x2").clamp(0.0, 1.0), field("y2")]
        }
        _ => [0.25, 0.1, 0.25, 1.0],
    };
    let bezier = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if bezier(middle, points[0], points[2]) < u {
            low = middle;
        } else {
            high = middle;
        }
    }
    let t = if u == 0.0 {
        0.0
    } else if u == 1.0 {
        1.0
    } else {
        (low + high) / 2.0
    };
    let derivative = |a: f64, b: f64| {
        3.0 * (1.0 - t) * (1.0 - t) * a + 6.0 * (1.0 - t) * t * (b - a) + 3.0 * t * t * (1.0 - b)
    };
    let (dx, dy) = (derivative(points[0], points[2]), derivative(points[1], points[3]));
    if dx != 0.0 || dy != 0.0 {
        dy / dx
    } else {
        let second = |a: f64, b: f64| 6.0 * ((1.0 - t) * (b - 2.0 * a) + t * (1.0 - 2.0 * b + a));
        let (ddx, ddy) = (second(points[0], points[2]), second(points[1], points[3]));
        if ddx != 0.0 || ddy != 0.0 {
            ddy / ddx
        } else {
            (1.0 - 3.0 * points[3] + 3.0 * points[1]) / (1.0 - 3.0 * points[2] + 3.0 * points[0])
        }
    }
}

/// Derivative in normalized segment position. Spring duration cancels here,
/// as in its position formula; no invented sampling interval is introduced.
pub(crate) fn slope(curve: &Value, u: f64, bounce: f64) -> f64 {
    if !matches!(curve,Value::Symbol(name) if &**name=="spring") {
        return cubic_slope(curve, u);
    }
    if u >= 1.0 {
        return 0.0;
    }
    let u = u.max(0.0);
    let z = 1.0 - bounce.clamp(0.0, 0.95);
    let w = std::f64::consts::TAU;
    let decay = math::exp(-z * w * u);
    if z == 1.0 {
        return decay * w * w * u;
    }
    let wd = w * (1.0 - z * z).sqrt();
    let a = z * w / wd;
    let (sin, cos) = (math::sin(wd * u), math::cos(wd * u));
    let q = cos + a * sin;
    -decay * (wd * (-sin + a * cos) - z * w * q)
}
