//! M8 value interpolation. Noninterpolable composites switch as a whole.
use crate::eval::{EvalError, EvalResult};
use crate::value::{Color, Record, Value};

fn finite(value: f64) -> EvalResult<f64> {
    if value.is_finite() {
        Ok(if value == 0.0 { 0.0 } else { value })
    } else {
        Err(EvalError::new("R7004", "Motion interpolation produced a non-finite number."))
    }
}
fn mix(a: f64, b: f64, t: f64) -> EvalResult<f64> {
    if t == 0.0 {
        return Ok(a);
    }
    if t == 1.0 {
        return Ok(b);
    }
    finite(a + (b - a) * t)
}
fn length(px: f64, pct: f64) -> EvalResult<Value> {
    Value::length(px, pct)
        .ok_or_else(|| EvalError::new("R7004", "Motion interpolation produced a non-finite length."))
}
fn color(a: Color, b: Color, t: f64) -> EvalResult<Color> {
    let (aa, ba) = (f64::from(a.a) / 255.0, f64::from(b.a) / 255.0);
    let alpha = mix(aa, ba, t)?.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> EvalResult<u8> {
        let premult = mix(f64::from(a) / 255.0 * aa, f64::from(b) / 255.0 * ba, t)?;
        Ok(if alpha == 0.0 { 0 } else { ((premult / alpha).clamp(0.0, 1.0) * 255.0).round() as u8 })
    };
    Ok(Color {
        r: channel(a.r, b.r)?,
        g: channel(a.g, b.g)?,
        b: channel(a.b, b.b)?,
        a: (alpha * 255.0).round() as u8,
    })
}
fn gradient(value: &Value) -> Option<(u8, usize)> {
    let Value::Record(record) = value else {
        return None;
    };
    let kind = record.get("kind")?;
    let Value::Symbol(name) = kind else {
        return None;
    };
    if !matches!(&**name, "linear" | "radial") {
        return None;
    }
    let Value::List(stops) = record.get("stops")? else {
        return None;
    };
    Some((if &**name == "linear" { 0 } else { 1 }, stops.len()))
}
fn colored_gradient(template: &Value, color: Color) -> Value {
    let Value::Record(record) = template else {
        return template.clone();
    };
    Value::record(
        record
            .iter()
            .map(|(key, value)| {
                let value = if &**key == "stops" {
                    match value {
                        Value::List(stops) => Value::list(
                            stops
                                .iter()
                                .map(|stop| match stop {
                                    Value::Record(fields) => Value::record(
                                        fields
                                            .iter()
                                            .map(|(key, value)| {
                                                (
                                                    key.clone(),
                                                    if &**key == "color" {
                                                        Value::Color(color)
                                                    } else {
                                                        value.clone()
                                                    },
                                                )
                                            })
                                            .collect(),
                                    ),
                                    _ => stop.clone(),
                                })
                                .collect(),
                        ),
                        _ => value.clone(),
                    }
                } else {
                    value.clone()
                };
                (key.clone(), value)
            })
            .collect(),
    )
}
fn transparent_shadow(shadow: &Value) -> Value {
    let Value::Record(fields) = shadow else {
        return shadow.clone();
    };
    Value::record(
        fields
            .iter()
            .map(|(key, value)| {
                let value = if &**key == "color" {
                    match value {
                        Value::Color(color) => Value::Color(Color { a: 0, ..*color }),
                        _ => Value::None,
                    }
                } else {
                    value.clone()
                };
                (key.clone(), value)
            })
            .collect(),
    )
}
fn blend(a: &Value, b: &Value, t: f64, shadows: bool) -> EvalResult<Option<Value>> {
    if a == b {
        return Ok(Some(a.clone()));
    }
    let value = match (a, b) {
        (Value::Number(a), Value::Number(b)) => Value::Number(mix(*a, *b, t)?),
        (Value::Duration(a), Value::Duration(b)) => Value::Duration(mix(*a, *b, t)?),
        (Value::Angle(a), Value::Angle(b)) => Value::Angle(mix(*a, *b, t)?),
        (Value::Number(a), Value::Length { px, pct }) => length(mix(*a, *px, t)?, mix(0.0, *pct, t)?)?,
        (Value::Length { px, pct }, Value::Number(b)) => length(mix(*px, *b, t)?, mix(*pct, 0.0, t)?)?,
        (Value::Length { px: a, pct: ap }, Value::Length { px: b, pct: bp }) => {
            length(mix(*a, *b, t)?, mix(*ap, *bp, t)?)?
        }
        (Value::Color(a), Value::Color(b)) => Value::Color(color(*a, *b, t)?),
        (Value::None, Value::Color(b)) => Value::Color(color(Color { a: 0, ..*b }, *b, t)?),
        (Value::Color(a), Value::None) => Value::Color(color(*a, Color { a: 0, ..*a }, t)?),
        (Value::Color(color), _) if gradient(b).is_some() => {
            return blend(&colored_gradient(b, *color), b, t, false);
        }
        (_, Value::Color(color)) if gradient(a).is_some() => {
            return blend(a, &colored_gradient(a, *color), t, false);
        }
        (Value::Record(a), Value::Record(b)) => {
            if a.len() != b.len() {
                return Ok(None);
            }
            if let (Some(a), Some(b)) =
                (gradient(&Value::Record(a.clone())), gradient(&Value::Record(b.clone())))
                && a != b
            {
                return Ok(None);
            }
            let mut result = Record::with_capacity(a.len());
            for (key, left) in a.iter() {
                let Some(right) = b.get(key) else {
                    return Ok(None);
                };
                let Some(value) = blend(left, right, t, false)? else {
                    return Ok(None);
                };
                result.insert(key.clone(), value);
            }
            Value::record(result)
        }
        (Value::List(a), Value::List(b)) => {
            if a.len() != b.len() && !shadows {
                return Ok(None);
            }
            let mut result = Vec::with_capacity(a.len().max(b.len()));
            for i in 0..a.len().max(b.len()) {
                let left;
                let right;
                let av = match a.get(i) {
                    Some(value) => value,
                    None => {
                        left = transparent_shadow(&b[i]);
                        &left
                    }
                };
                let bv = match b.get(i) {
                    Some(value) => value,
                    None => {
                        right = transparent_shadow(&a[i]);
                        &right
                    }
                };
                let Some(value) = blend(av, bv, t, false)? else {
                    return Ok(None);
                };
                result.push(value);
            }
            Value::list(result)
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}
pub(crate) fn interpolate(a: &Value, b: &Value, t: f64, switch_to: bool, shadows: bool) -> EvalResult<Value> {
    if t == 0.0 && a == b {
        return Ok(a.clone());
    }
    Ok(blend(a, b, t, shadows)?.unwrap_or_else(|| if switch_to { b.clone() } else { a.clone() }))
}

/// Structural M8 proof only: source preparation never interpolates at a
/// fabricated time or reports a numeric failure before an actual sample.
pub(crate) fn can_interpolate(a: &Value, b: &Value, shadows: bool) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::Number(_), Value::Number(_))
        | (Value::Duration(_), Value::Duration(_))
        | (Value::Angle(_), Value::Angle(_))
        | (Value::Length { .. }, Value::Length { .. })
        | (Value::Number(_), Value::Length { .. })
        | (Value::Length { .. }, Value::Number(_))
        | (Value::Color(_), Value::Color(_))
        | (Value::None, Value::Color(_))
        | (Value::Color(_), Value::None) => true,
        (Value::Color(_), _) if gradient(b).is_some() => true,
        (_, Value::Color(_)) if gradient(a).is_some() => true,
        (Value::Record(left), Value::Record(right)) => {
            if let (Some(a), Some(b)) = (gradient(a), gradient(b))
                && a != b
            {
                return false;
            }
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right.get(key).is_some_and(|other| can_interpolate(value, other, false))
                })
        }
        (Value::List(left), Value::List(right)) => {
            (shadows || left.len() == right.len())
                && left.iter().zip(right.iter()).all(|(a, b)| can_interpolate(a, b, false))
        }
        _ => false,
    }
}

/// M7's largest absolute component delta, with color channels normalized
/// to0..1. Discrete values have no continuous velocity to transfer.
pub(crate) fn delta(a: &Value, b: &Value) -> EvalResult<f64> {
    if a == b {
        return Ok(0.0);
    }
    let difference = |a: f64, b: f64| finite((a - b).abs());
    Ok(match (a, b) {
        (Value::Number(a), Value::Number(b))
        | (Value::Duration(a), Value::Duration(b))
        | (Value::Angle(a), Value::Angle(b)) => difference(*a, *b)?,
        (Value::Length { px: a, pct: ap }, Value::Length { px: b, pct: bp }) => {
            difference(*a, *b)?.max(difference(*ap, *bp)?)
        }
        (Value::Number(a), Value::Length { px, pct }) => difference(*a, *px)?.max(pct.abs()),
        (Value::Length { px, pct }, Value::Number(b)) => difference(*px, *b)?.max(pct.abs()),
        (Value::Color(a), Value::Color(b)) => [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
            .iter()
            .map(|(a, b)| (f64::from(*a) - f64::from(*b)).abs() / 255.0)
            .fold(0.0, f64::max),
        (Value::None, Value::Color(b)) => f64::from(b.a) / 255.0,
        (Value::Color(a), Value::None) => f64::from(a.a) / 255.0,
        (Value::Color(color), _) if gradient(b).is_some() => return delta(&colored_gradient(b, *color), b),
        (_, Value::Color(color)) if gradient(a).is_some() => return delta(a, &colored_gradient(a, *color)),
        (Value::Record(a), Value::Record(b)) => {
            let mut maximum: f64 = 0.0;
            for (key, value) in a.iter() {
                if let Some(other) = b.get(key) {
                    maximum = maximum.max(delta(value, other)?);
                }
            }
            maximum
        }
        (Value::List(a), Value::List(b)) => {
            let mut maximum: f64 = 0.0;
            for i in 0..a.len().max(b.len()) {
                let left;
                let right;
                let av = match a.get(i) {
                    Some(value) => value,
                    None => {
                        left = transparent_shadow(&b[i]);
                        &left
                    }
                };
                let bv = match b.get(i) {
                    Some(value) => value,
                    None => {
                        right = transparent_shadow(&a[i]);
                        &right
                    }
                };
                maximum = maximum.max(delta(av, bv)?);
            }
            maximum
        }
        _ => 0.0,
    })
}
