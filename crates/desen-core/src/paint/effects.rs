//! Resolved language values to paint geometry (schema/02 PA5, PA7, PA11–12).

use super::{Filter, Gradient, GradientKind, GradientStop, Paint, Point64, Shadow};
use crate::value::Value;
use desen_frame::{Blend, FilterKind, Rgba8};

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Record(record) => record.get(key),
        _ => None,
    }
}

fn number(value: Option<&Value>, default: f64) -> f64 {
    match value {
        Some(Value::Number(n)) if n.is_finite() => *n,
        _ => default,
    }
}

fn symbol(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::Symbol(s)) => Some(s),
        _ => None,
    }
}

fn color(value: &Value) -> Option<Rgba8> {
    match value {
        Value::Color(c) => Some(Rgba8::new(c.r, c.g, c.b, c.a)),
        _ => None,
    }
}

fn length(value: Option<&Value>, extent: f64, default: f64) -> f64 {
    match value {
        Some(Value::Number(n)) if n.is_finite() => *n,
        Some(Value::Length { px, pct }) if px.is_finite() && pct.is_finite() => px + pct * extent / 100.0,
        _ => default,
    }
}

/// The paint box is local to its consumer; `%` never uses a window size.
pub fn resolve_paint(value: &Value, width: f64, height: f64) -> Option<Paint> {
    if let Some(color) = color(value) {
        return Some(Paint::Solid(color));
    }
    let kind = symbol(field(value, "kind"))?;
    let Value::List(raw) = field(value, "stops")? else { return None };
    let offset = number(field(value, "offset"), 0.0);
    let mut stops = Vec::with_capacity(raw.len());
    for stop in raw.iter() {
        let at = number(field(stop, "at"), 0.0) + offset;
        stops.push(GradientStop {
            at: if kind == "angular" { at.rem_euclid(1.0) } else { at },
            color: color(field(stop, "color")?)?,
        });
    }
    stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    let angle = match field(value, "angle") {
        Some(Value::Angle(a)) if a.is_finite() => *a,
        _ => 180.0,
    };
    let center = field(value, "center");
    let center = Point64::new(
        length(center.and_then(|c| field(c, "x")), width, width / 2.0),
        length(center.and_then(|c| field(c, "y")), height, height / 2.0),
    );
    let kind = match kind {
        "linear" => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let distance = width * sin.abs() + height * cos.abs();
            let (dx, dy) = (sin * distance / 2.0, -cos * distance / 2.0);
            GradientKind::Linear {
                from: Point64::new(width / 2.0 - dx, height / 2.0 - dy),
                to: Point64::new(width / 2.0 + dx, height / 2.0 + dy),
            }
        }
        "radial" => {
            let dx = center.x.abs().max((width - center.x).abs());
            let dy = center.y.abs().max((height - center.y).abs());
            let farthest = dx.hypot(dy);
            GradientKind::Radial {
                center,
                radius: length(field(value, "radius"), farthest, farthest).max(0.0),
            }
        }
        "angular" => GradientKind::Angular { center, start: angle },
        _ => return None,
    };
    Some(Paint::Gradient(Box::new(Gradient { kind, stops })))
}

pub fn resolve_shadows(value: &Value) -> Vec<Shadow> {
    let Value::List(items) = value else { return Vec::new() };
    items
        .iter()
        .filter_map(|v| {
            Some(Shadow {
                color: color(field(v, "color")?)?,
                x: length(field(v, "x"), 0.0, 0.0),
                y: length(field(v, "y"), 0.0, 0.0),
                blur: length(field(v, "blur"), 0.0, 0.0).max(0.0),
                spread: length(field(v, "spread"), 0.0, 0.0),
                inset: matches!(field(v, "inset"), Some(Value::Boolean(true))),
            })
        })
        .collect()
}

pub fn resolve_filters(value: &Value) -> Vec<Filter> {
    let Value::List(items) = value else { return Vec::new() };
    items
        .iter()
        .filter_map(|v| {
            let kind = match symbol(field(v, "kind"))? {
                "brightness" => FilterKind::Brightness,
                "contrast" => FilterKind::Contrast,
                "grayscale" => FilterKind::Grayscale,
                "hue-rotate" => FilterKind::HueRotate,
                "invert" => FilterKind::Invert,
                "saturate" => FilterKind::Saturate,
                "sepia" => FilterKind::Sepia,
                _ => return None,
            };
            Some(Filter { kind, amount: number(field(v, "amount"), 0.0) })
        })
        .collect()
}

pub fn resolve_blend(value: &Value) -> Blend {
    match symbol(Some(value)) {
        Some("multiply") => Blend::Multiply,
        Some("screen") => Blend::Screen,
        Some("overlay") => Blend::Overlay,
        Some("darken") => Blend::Darken,
        Some("lighten") => Blend::Lighten,
        Some("color-dodge") => Blend::ColorDodge,
        Some("color-burn") => Blend::ColorBurn,
        Some("hard-light") => Blend::HardLight,
        Some("soft-light") => Blend::SoftLight,
        Some("difference") => Blend::Difference,
        Some("exclusion") => Blend::Exclusion,
        Some("hue") => Blend::Hue,
        Some("saturation") => Blend::Saturation,
        Some("hue-saturation") => Blend::HueSaturation,
        Some("luminosity") => Blend::Luminosity,
        _ => Blend::Normal,
    }
}
