//! `logic.functions.color` (spec 05 §15.5). Every color result rounds each
//! channel half away from zero and clamps it to 0..255 (05 §2.1).

use std::rc::Rc;

use super::{Args, kind_error};
use crate::base::math::{floored_mod, fmod, pow, round_half_away};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::ops::not_finite;
use crate::value::{Color, Record, Value};

fn channel(x: f64) -> u8 {
    round_half_away(x).clamp(0.0, 255.0) as u8
}

fn unit(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

fn color_arg(a: &Args<'_, '_>, i: usize) -> EvalResult<Color> {
    match a.value(i)? {
        Value::Color(color) => Ok(*color),
        other => Err(kind_error(a.name, "a color", other)),
    }
}

fn number_or(a: &Args<'_, '_>, i: usize, default: f64) -> EvalResult<f64> {
    if a.len() > i { a.number(i) } else { Ok(default) }
}

/// Linear interpolation that is exact at both ends.
fn lerp(x: f64, y: f64, t: f64) -> f64 {
    x + (y - x) * t
}

/// `mix`: premultiplied sRGB channels interpolate linearly, then the
/// result is un-premultiplied (05 §15.5).
pub(crate) fn mix(a: Color, b: Color, t: f64) -> Color {
    let t = unit(t);
    let alpha = lerp(f64::from(a.a), f64::from(b.a), t);
    if channel(alpha) == 0 {
        return Color { r: 0, g: 0, b: 0, a: 0 };
    }
    let premultiplied =
        |x: u8, y: u8| lerp(f64::from(x) * f64::from(a.a), f64::from(y) * f64::from(b.a), t) / alpha;
    Color {
        r: channel(premultiplied(a.r, b.r)),
        g: channel(premultiplied(a.g, b.g)),
        b: channel(premultiplied(a.b, b.b)),
        a: channel(alpha),
    }
}

/// CSS Color 4 HSL to sRGB, channels in 0..1.
fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> (f64, f64, f64) {
    let f = |n: f64| {
        let k = fmod(n + hue / 30.0, 12.0);
        let amount = saturation * lightness.min(1.0 - lightness);
        lightness - amount * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    (f(0.0), f(8.0), f(4.0))
}

/// CSS Color 4 sRGB to HSL: hue in [0, 360), saturation and lightness in
/// 0..1; an achromatic color has hue 0 and saturation 0.
fn rgb_to_hsl(color: Color) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(color.r) / 255.0, f64::from(color.g) / 255.0, f64::from(color.b) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (min + max) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let mut saturation = if lightness == 0.0 || lightness == 1.0 {
        0.0
    } else {
        (max - lightness) / lightness.min(1.0 - lightness)
    };
    let mut hue = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    if saturation < 0.0 {
        hue += 180.0;
        saturation = saturation.abs();
    }
    if hue >= 360.0 {
        hue -= 360.0;
    }
    (hue, saturation, lightness)
}

/// WCAG 2.2 relative luminance.
fn luminance(color: Color) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { pow((c + 0.055) / 1.055, 2.4) }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn number(x: f64) -> EvalResult<Value> {
    Value::number(x).ok_or_else(not_finite)
}

pub(super) fn call(a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "mix" => {
            a.arity(3, 3)?;
            Ok(Value::Color(mix(color_arg(a, 0)?, color_arg(a, 1)?, a.number(2)?)))
        }
        "alpha" => {
            a.arity(2, 2)?;
            let color = color_arg(a, 0)?;
            Ok(Value::Color(Color { a: channel(unit(a.number(1)?) * 255.0), ..color }))
        }
        "rgb" => {
            a.arity(3, 4)?;
            Ok(Value::Color(Color {
                r: channel(a.number(0)?),
                g: channel(a.number(1)?),
                b: channel(a.number(2)?),
                a: channel(unit(number_or(a, 3, 1.0)?) * 255.0),
            }))
        }
        "hsl" => {
            a.arity(3, 4)?;
            let hue = match a.value(0)? {
                Value::Angle(x) | Value::Number(x) => floored_mod(*x, 360.0),
                other => return Err(kind_error(a.name, "an angle", other)),
            };
            let (r, g, b) = hsl_to_rgb(hue, unit(a.number(1)?), unit(a.number(2)?));
            Ok(Value::Color(Color {
                r: channel(r * 255.0),
                g: channel(g * 255.0),
                b: channel(b * 255.0),
                a: channel(unit(number_or(a, 3, 1.0)?) * 255.0),
            }))
        }
        "rgb-parts" => {
            a.arity(1, 1)?;
            let color = color_arg(a, 0)?;
            Ok(Value::record(Record::from_iter([
                (Rc::from("r"), Value::Number(f64::from(color.r))),
                (Rc::from("g"), Value::Number(f64::from(color.g))),
                (Rc::from("b"), Value::Number(f64::from(color.b))),
                (Rc::from("a"), number(f64::from(color.a) / 255.0)?),
            ])))
        }
        "hsl-parts" => {
            a.arity(1, 1)?;
            let color = color_arg(a, 0)?;
            let (h, s, l) = rgb_to_hsl(color);
            Ok(Value::record(Record::from_iter([
                (Rc::from("h"), Value::angle(h).ok_or_else(not_finite)?),
                (Rc::from("s"), number(s)?),
                (Rc::from("l"), number(l)?),
                (Rc::from("a"), number(f64::from(color.a) / 255.0)?),
            ])))
        }
        "contrast" => {
            a.arity(2, 2)?;
            let (x, y) = (luminance(color_arg(a, 0)?), luminance(color_arg(a, 1)?));
            let (light, dark) = if x >= y { (x, y) } else { (y, x) };
            number((light + 0.05) / (dark + 0.05))
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}
