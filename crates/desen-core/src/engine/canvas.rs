//! CA1 native canvas: the ordinary geometry, paragraph and raster owners.
use super::style::Leaves;
use crate::eval::{EvalError, EvalResult};
use crate::layout::{Content, Direction};
use crate::paint::canvas::{Drawing, Kind, Label, Shape};
use crate::paint::vectors::{Geometry, PathCommand as C, Stroke};
use crate::paint::{Point64, Rect64, Vector};
use crate::text::{FontRegistry, Overflow, Paragraph, ParagraphKind, TextAlign, TextStyle, Wrapping};
use crate::value::{Record, Value};
use desen_frame::{FillRule, LineCap, LineJoin, Rgba8, Sampling};
use std::rc::Rc;

#[derive(Debug)]
pub(super) struct Prepared {
    value: Value,
    origin: Point64,
    direction: Direction,
    density: f64,
    pub(super) drawing: Rc<Drawing>,
}
impl Prepared {
    #[cfg(test)]
    pub(super) fn shared_heap(
        value: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                Rc::as_ptr(value) as usize,
                Rc::strong_count(value),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| {
                header + value.value.bytes(seen, count) + Drawing::shared_heap(&value.drawing, count, seen)
            })
    }
}
fn error(message: &str) -> EvalError {
    EvalError::new("R7004", message)
}
fn sym(value: &Value) -> Option<&str> {
    if let Value::Symbol(s) = value { Some(s) } else { None }
}
fn field<'a>(record: &'a Record, key: &str) -> Option<&'a Value> {
    record.get(key).filter(|value| !value.is_none())
}
fn number(record: &Record, key: &str, default: f64) -> EvalResult<f64> {
    match field(record, key) {
        None => Ok(default),
        Some(Value::Number(n)) if n.is_finite() => Ok(*n),
        Some(Value::Length { px, pct }) if px.is_finite() && *pct == 0.0 => Ok(*px),
        _ => Err(error("A canvas coordinate must be a finite px length.")),
    }
}
fn text(record: &Record, key: &str) -> EvalResult<Rc<str>> {
    match field(record, key) {
        None => Ok(Rc::from("")),
        Some(Value::Text(s)) => Ok(s.clone()),
        _ => Err(EvalError::new("R7006", "The canvas text field is not text.")),
    }
}
fn paint(record: &Record, key: &str, width: f64, height: f64) -> EvalResult<Option<crate::paint::Paint>> {
    field(record, key)
        .map(|value| {
            crate::paint::resolve_paint(value, width, height)
                .ok_or_else(|| EvalError::new("R7006", "The canvas paint is not a valid Paint."))
        })
        .transpose()
}
fn point(x: f64, y: f64) -> Point64 {
    Point64::new(x, y)
}
fn box_path(width: f64, height: f64, radius: f64, ellipse: bool) -> Rc<Geometry> {
    // Exact rational quarter conics share the ordinary path renderer.
    let (rx, ry) = if ellipse {
        (width / 2.0, height / 2.0)
    } else {
        let r = radius.max(0.0).min(width / 2.0).min(height / 2.0);
        (r, r)
    };
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let commands = if rx == 0.0 || ry == 0.0 {
        vec![
            C::Move(point(0.0, 0.0)),
            C::Line(point(width, 0.0)),
            C::Line(point(width, height)),
            C::Line(point(0.0, height)),
            C::Close,
        ]
    } else {
        vec![
            C::Move(point(rx, 0.0)),
            C::Line(point(width - rx, 0.0)),
            C::Conic(point(width, 0.0), point(width, ry), w),
            C::Line(point(width, height - ry)),
            C::Conic(point(width, height), point(width - rx, height), w),
            C::Line(point(rx, height)),
            C::Conic(point(0.0, height), point(0.0, height - ry), w),
            C::Line(point(0.0, ry)),
            C::Conic(point(0.0, 0.0), point(rx, 0.0), w),
            C::Close,
        ]
    };
    Geometry::from_commands(commands)
}
fn bounds_union(bounds: &mut Rect64, next: Rect64) {
    let x = bounds.x.min(next.x);
    let y = bounds.y.min(next.y);
    *bounds = Rect64::new(x, y, bounds.right().max(next.right()) - x, bounds.bottom().max(next.bottom()) - y);
}

/// Fit union includes the real label metrics but never decodes a picture.
pub(super) fn intrinsic(
    leaves: &mut dyn Leaves,
    fonts: Option<&FontRegistry>,
    direction: Direction,
) -> EvalResult<Option<Content>> {
    let value = leaves.leaf(crate::leaf!("content.canvas"));
    let (_, bounds, any) = resolve(leaves, &value, fonts, direction, 1.0, point(0.0, 0.0), false)?;
    Ok(any.then_some(Content::Fixed { width: bounds.width, height: bounds.height }))
}
pub(super) fn read(
    leaves: &mut dyn Leaves,
    fonts: Option<&FontRegistry>,
    direction: Direction,
    density: f64,
    content: Rect64,
    previous: Option<&Rc<Prepared>>,
) -> EvalResult<Option<Rc<Prepared>>> {
    let value = leaves.leaf(crate::leaf!("content.canvas"));
    if value.is_none() || matches!(&value,Value::List(list) if list.is_empty()) {
        return Ok(None);
    }
    let origin = point(content.x, content.y);
    if let Some(previous) = previous
        && previous.value == value
        && previous.origin == origin
        && previous.direction == direction
        && previous.density == density
    {
        return Ok(Some(previous.clone()));
    }
    let (shapes, _, _) = resolve(leaves, &value, fonts, direction, density, origin, true)?;
    Ok(Some(Rc::new(Prepared { value, origin, direction, density, drawing: Rc::new(Drawing { shapes }) })))
}
fn resolve(
    leaves: &mut dyn Leaves,
    value: &Value,
    fonts: Option<&FontRegistry>,
    direction: Direction,
    density: f64,
    origin: Point64,
    painted: bool,
) -> EvalResult<(Vec<Shape>, Rect64, bool)> {
    let mut out = Vec::new();
    let mut bounds = Rect64::default();
    let mut any = false;
    let list = match value {
        Value::None => return Ok((out, bounds, false)),
        Value::List(list) => list,
        _ => return Err(EvalError::new("R7006", "The canvas must be a list of Shape records.")),
    };
    for raw in list.iter() {
        let Value::Record(record) = raw else {
            return Err(EvalError::new("R7006", "The canvas entry is not a Shape record."));
        };
        let kind =
            record.get("kind").and_then(sym).ok_or_else(|| error("The canvas shape kind is unavailable."))?;
        let (x, y) = (number(record, "x", 0.0)?, number(record, "y", 0.0)?);
        let (width, height) =
            (number(record, "width", 0.0)?.max(0.0), number(record, "height", 0.0)?.max(0.0));
        let opacity = number(record, "opacity", 1.0)?.clamp(0.0, 1.0);
        let stroke_width = number(record, "stroke-width", 1.0)?.max(0.0);
        let at = point(origin.x + x, origin.y + y);
        if !at.x.is_finite() || !at.y.is_finite() {
            return Err(error("Canvas position arithmetic is not finite."));
        }
        let (draw, rect) = match kind {
            "label" => {
                let fonts = fonts.ok_or_else(|| error("The actual canvas font registry is unavailable."))?;
                let (family, package_family) =
                    super::text::resolve_font(fonts, field(record, "font").unwrap_or(&Value::None))?;
                let size = number(record, "size", 14.0)?.max(0.0);
                let style = TextStyle {
                    family,
                    package_family,
                    size,
                    weight: number(record, "weight", 400.0)?,
                    direction,
                    alignment: TextAlign::Start,
                    wrapping: Wrapping::Off,
                    max_lines: Some(1),
                    overflow: Overflow::Clip,
                    ..TextStyle::default()
                }
                .sanitized();
                let label = text(record, "label")?;
                let mut paragraph = Paragraph::new(fonts, &label, &style, ParagraphKind::Text);
                if painted && let Err(error) = paragraph.admit(crate::text::TextBox::default()) {
                    leaves.shaping_error(error);
                    continue;
                }
                if let Some(error) = paragraph.error() {
                    leaves.shaping_error(error.clone());
                    continue;
                }
                let metrics = paragraph.metrics();
                let rect = Rect64::new(x, y, metrics.width, metrics.height);
                let mut glyphs = Vec::new();
                let mut lines = Vec::new();
                if painted {
                    paragraph.write_glyphs(at, &mut glyphs, &mut lines)
                }
                let ink = paint(record, "fill", rect.width, rect.height)?
                    .unwrap_or(crate::paint::Paint::Solid(Rgba8::new(0, 0, 0, 255)));
                let stroke = paint(record, "stroke", rect.width, rect.height)?
                    .filter(|_| stroke_width > 0.0)
                    .map(|paint| crate::paint::TextStroke { paint, width: stroke_width });
                (
                    Some(Kind::Label(Label {
                        glyphs,
                        size,
                        baseline: at.y + metrics.baseline,
                        paint_origin: at,
                        paint: ink,
                        stroke,
                    })),
                    rect,
                )
            }
            "picture" => {
                let rect = Rect64::new(x, y, width, height);
                let draw = if painted {
                    match field(record, "picture") {
                        None => None,
                        Some(source) => leaves
                            .canvas_picture(source, density)?
                            .and_then(|image| {
                                image.place(
                                    Rect64::new(at.x, at.y, width, height),
                                    None,
                                    crate::paint::images::Fit::Stretch,
                                    [0.0, 0.0],
                                    Sampling::Smooth,
                                )
                            })
                            .map(Kind::Picture),
                    }
                } else {
                    None
                };
                (draw, rect)
            }
            "rect" | "ellipse" | "line" | "curve" => {
                let geometry = match kind {
                    "rect" | "ellipse" => {
                        box_path(width, height, number(record, "radius", 0.0)?, kind == "ellipse")
                    }
                    "line" => Geometry::from_commands(vec![
                        C::Move(point(0.0, 0.0)),
                        C::Line(point(number(record, "x2", 0.0)? - x, number(record, "y2", 0.0)? - y)),
                    ]),
                    _ => Geometry::read(text(record, "data")?, None),
                };
                if !geometry.valid {
                    return Err(error("The canvas curve path is invalid."));
                }
                let b = geometry.bounds.unwrap_or_default();
                let rect = Rect64::new(x + b.x, y + b.y, b.width, b.height);
                let fill = if kind == "line" { None } else { paint(record, "fill", b.width, b.height)? };
                let stroke =
                    paint(record, "stroke", b.width, b.height)?.filter(|_| stroke_width > 0.0).map(|paint| {
                        Stroke {
                            paint,
                            width: stroke_width,
                            cap: LineCap::Butt,
                            join: LineJoin::Miter,
                            miter: 4.0,
                            dash: Vec::new(),
                            offset: 0.0,
                        }
                    });
                (
                    Some(Kind::Path(Vector {
                        geometry,
                        origin: at,
                        fill,
                        stroke,
                        winding: FillRule::NonZero,
                    })),
                    rect,
                )
            }
            _ => return Err(EvalError::new("R7006", "The canvas shape kind is unknown.")),
        };
        if ![rect.x, rect.y, rect.width, rect.height, rect.right(), rect.bottom()]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(error("Canvas bounds arithmetic is not finite."));
        }
        any = true;
        bounds_union(&mut bounds, rect);
        if !bounds.width.is_finite() || !bounds.height.is_finite() {
            return Err(error("Canvas union arithmetic is not finite."));
        }
        if painted {
            out.push(Shape { opacity, kind: draw })
        }
    }
    Ok((out, bounds, any))
}
