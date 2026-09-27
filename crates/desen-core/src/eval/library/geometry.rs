//! `logic.functions.geometry` (spec 05 §15.2). All values are px.

use std::rc::Rc;

use super::{Args, kind_error};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::ops::not_finite;
use crate::value::{Record, Value};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    /// A negative width moves `x` by the width and flips its sign; the
    /// same for the height (05 §15.2).
    fn normalized(self) -> Rect {
        let (x, width) =
            if self.width < 0.0 { (self.x + self.width, -self.width) } else { (self.x, self.width) };
        let (y, height) =
            if self.height < 0.0 { (self.y + self.height, -self.height) } else { (self.y, self.height) };
        Rect { x, y, width, height }
    }

    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn value(self) -> EvalResult<Value> {
        record(&[("x", self.x), ("y", self.y), ("width", self.width), ("height", self.height)])
    }
}

fn record(fields: &[(&str, f64)]) -> EvalResult<Value> {
    let mut out = Record::new();
    for (name, x) in fields {
        out.insert(Rc::from(*name), Value::number(*x).ok_or_else(not_finite)?);
    }
    Ok(Value::record(out))
}

fn field(record: &Record, name: &str) -> Option<f64> {
    match record.get(name) {
        Some(Value::Number(x)) => Some(*x),
        _ => None,
    }
}

fn point_of(value: &Value) -> Option<(f64, f64)> {
    match value {
        Value::Record(r) => Some((field(r, "x")?, field(r, "y")?)),
        _ => None,
    }
}

fn rect_of(value: &Value) -> Option<Rect> {
    match value {
        Value::Record(r) => Some(Rect {
            x: field(r, "x")?,
            y: field(r, "y")?,
            width: field(r, "width")?,
            height: field(r, "height")?,
        }),
        _ => None,
    }
}

/// A `desen::Rect?` argument; `none` gives `None`.
fn optional_rect(a: &Args<'_, '_>, i: usize) -> EvalResult<Option<Rect>> {
    match a.value(i)? {
        Value::None => Ok(None),
        value => rect_of(value)
            .map(|r| Some(r.normalized()))
            .ok_or_else(|| kind_error(a.name, "a desen::Rect", value)),
    }
}

fn point_arg(a: &Args<'_, '_>, i: usize) -> EvalResult<(f64, f64)> {
    let value = a.value(i)?;
    point_of(value).ok_or_else(|| kind_error(a.name, "a desen::Point", value))
}

fn rect_arg(a: &Args<'_, '_>, i: usize) -> EvalResult<Rect> {
    let value = a.value(i)?;
    rect_of(value).map(Rect::normalized).ok_or_else(|| kind_error(a.name, "a desen::Rect", value))
}

fn union_of(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect { x, y, width: a.right().max(b.right()) - x, height: a.bottom().max(b.bottom()) - y }
}

pub(super) fn call(a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "point" => {
            a.arity(2, 2)?;
            record(&[("x", a.number(0)?), ("y", a.number(1)?)])
        }
        "rect" => match a.form(|| usize::from(a.len() == 2)) {
            1 => {
                a.arity(2, 2)?;
                let ((ax, ay), (bx, by)) = (point_arg(a, 0)?, point_arg(a, 1)?);
                let (x, y) = (ax.min(bx), ay.min(by));
                Rect { x, y, width: ax.max(bx) - x, height: ay.max(by) - y }.value()
            }
            _ => {
                a.arity(4, 4)?;
                Rect { x: a.number(0)?, y: a.number(1)?, width: a.number(2)?, height: a.number(3)? }
                    .normalized()
                    .value()
            }
        },
        "intersects" => {
            a.arity(2, 2)?;
            Ok(Value::Boolean(match (optional_rect(a, 0)?, optional_rect(a, 1)?) {
                (Some(p), Some(r)) => {
                    p.x <= r.right() && r.x <= p.right() && p.y <= r.bottom() && r.y <= p.bottom()
                }
                _ => false,
            }))
        }
        "inside" => {
            a.arity(2, 2)?;
            // The Rect form comes first, so a `p` that is a desen::Rect
            // is tested whole (05 §15.2); a desen::Point takes the second.
            let inside = match a.form(|| usize::from(a.value(0).ok().and_then(rect_of).is_none())) {
                0 => match (optional_rect(a, 0)?, optional_rect(a, 1)?) {
                    (Some(p), Some(r)) => {
                        p.x >= r.x && p.right() <= r.right() && p.y >= r.y && p.bottom() <= r.bottom()
                    }
                    _ => false,
                },
                _ => {
                    let p = match a.value(0)? {
                        Value::None => None,
                        _ => Some(point_arg(a, 0)?),
                    };
                    match (p, optional_rect(a, 1)?) {
                        (Some((x, y)), Some(r)) => x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom(),
                        _ => false,
                    }
                }
            };
            Ok(Value::Boolean(inside))
        }
        "intersection" => {
            a.arity(2, 2)?;
            let (Some(p), Some(r)) = (optional_rect(a, 0)?, optional_rect(a, 1)?) else {
                return Ok(Value::None);
            };
            let x = p.x.max(r.x);
            let y = p.y.max(r.y);
            let right = p.right().min(r.right());
            let bottom = p.bottom().min(r.bottom());
            if right < x || bottom < y {
                return Ok(Value::None);
            }
            Rect { x, y, width: right - x, height: bottom - y }.value()
        }
        "union" => match a.form(|| usize::from(a.len() == 1)) {
            1 => {
                a.arity(1, 1)?;
                let mut rects = Vec::new();
                for item in a.list(0)? {
                    rects.push(
                        rect_of(item)
                            .map(Rect::normalized)
                            .ok_or_else(|| kind_error(a.name, "desen::Rect items", item))?,
                    );
                }
                match rects.split_first() {
                    None => Ok(Value::None),
                    Some((first, rest)) => rest.iter().fold(*first, |acc, r| union_of(acc, *r)).value(),
                }
            }
            _ => {
                a.arity(2, 2)?;
                union_of(rect_arg(a, 0)?, rect_arg(a, 1)?).value()
            }
        },
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}
