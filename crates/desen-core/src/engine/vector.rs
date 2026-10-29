//! The one typed native vector/path resolver, used before and after unmount.
use super::style::Leaves;
use crate::eval::{EvalError, EvalResult};
use crate::paint::vectors::{Geometry, Stroke};
use crate::paint::{Point64, Rect64, Vector};
use crate::value::Value;
use desen_frame::{FillRule, LineCap, LineJoin};
use std::rc::Rc;

pub(super) const INPUTS: [crate::schema::Leaf; 10] = [
    crate::leaf!("content.vector.source"),
    crate::leaf!("content.vector.path"),
    crate::leaf!("content.vector.fill"),
    crate::leaf!("content.vector.stroke.color"),
    crate::leaf!("content.vector.stroke.width"),
    crate::leaf!("content.vector.stroke.cap"),
    crate::leaf!("content.vector.stroke.join"),
    crate::leaf!("content.vector.stroke.dash"),
    crate::leaf!("content.vector.boolean"),
    crate::leaf!("content.vector.winding"),
];
fn symbol(value: &Value) -> Option<&str> {
    if let Value::Symbol(v) = value { Some(v) } else { None }
}
fn px(value: &Value) -> Option<f64> {
    match value {
        Value::Number(v) if v.is_finite() && *v >= 0.0 => Some(*v),
        Value::Length { px, pct } if px.is_finite() && *px >= 0.0 && *pct == 0.0 => Some(*px),
        _ => None,
    }
}
pub(super) struct Resolved {
    pub geometry: Option<Rc<Geometry>>,
    pub paint: Option<Vector>,
    pub svg: Option<crate::paint::svg::SourcePaint>,
    pub boolean: Option<crate::paint::booleans::BooleanPaint>,
}
pub(super) fn read(
    leaves: &mut dyn Leaves,
    content: Rect64,
    previous: Option<&Rc<Geometry>>,
) -> EvalResult<Resolved> {
    for leaf in INPUTS {
        leaves.consumes(leaf);
    }
    let source = leaves.leaf(crate::leaf!("content.vector.source"));
    let boolean = leaves.leaf(crate::leaf!("content.vector.boolean"));
    if !boolean.is_none() {
        return read_boolean(leaves, &boolean);
    }
    if !source.is_none() {
        let document = leaves
            .vector_document(&source)?
            .ok_or_else(|| EvalError::new("R7403", "The actual SVG asset payload is unavailable."))?;
        let current = crate::paint::resolve_paint(
            &leaves.leaf(crate::leaf!("content.vector.fill")),
            document.view_box.width,
            document.view_box.height,
        )
        .unwrap_or(crate::paint::Paint::Solid(desen_frame::Rgba8::new(0, 0, 0, 255)));
        let width = leaves.leaf(crate::leaf!("content.vector.stroke.width"));
        let stroke_width = if width.is_none() {
            None
        } else {
            Some(px(&width).ok_or_else(|| {
                EvalError::new("R7004", "The SVG stroke-width override is not a nonnegative px length.")
            })?)
        };
        return Ok(Resolved {
            geometry: None,
            paint: None,
            boolean: None,
            svg: Some(crate::paint::svg::SourcePaint { document, content, current, stroke_width }),
        });
    }
    let Value::Text(path) = leaves.leaf(crate::leaf!("content.vector.path")) else {
        return Ok(Resolved { geometry: None, paint: None, boolean: None, svg: None });
    };
    let geometry = Geometry::read(path, previous);
    let origin = Point64::new(content.x, content.y);
    let retain_without_paint = |geometry: Rc<Geometry>| Resolved {
        geometry: Some(geometry.clone()),
        paint: Some(Vector { geometry, origin, fill: None, stroke: None, winding: FillRule::NonZero }),
        boolean: None,
        svg: None,
    };
    if !geometry.valid {
        return Ok(retain_without_paint(geometry));
    }
    let Some(bounds) = geometry.bounds else {
        return Ok(retain_without_paint(geometry));
    };
    // PA2: gradients span the actual vector drawing bounds, not its parent
    // viewport, lexical source, control polygon, or arbitrary fit rectangle.
    let fill = crate::paint::resolve_paint(
        &leaves.leaf(crate::leaf!("content.vector.fill")),
        bounds.width,
        bounds.height,
    );
    let stroke_color = leaves.leaf(crate::leaf!("content.vector.stroke.color"));
    let width = leaves.leaf(crate::leaf!("content.vector.stroke.width"));
    let width = if matches!(width, Value::None) { Some(1.0) } else { px(&width) };
    let cap = match symbol(&leaves.leaf(crate::leaf!("content.vector.stroke.cap"))) {
        Some("round") => LineCap::Round,
        Some("square") => LineCap::Square,
        _ => LineCap::Butt,
    };
    let join = match symbol(&leaves.leaf(crate::leaf!("content.vector.stroke.join"))) {
        Some("round") => LineJoin::Round,
        Some("bevel") => LineJoin::Bevel,
        _ => LineJoin::Miter,
    };
    let raw_dash = leaves.leaf(crate::leaf!("content.vector.stroke.dash"));
    let dash = match &raw_dash {
        Value::List(list) => list.iter().map(px).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let stroke = crate::paint::resolve_paint(&stroke_color, bounds.width, bounds.height)
        .zip(width)
        .zip(dash)
        .and_then(|((paint, width), dash)| {
            (width > 0.0).then_some(Stroke { paint, width, cap, join, dash, miter: 4.0, offset: 0.0 })
        });
    let winding = match symbol(&leaves.leaf(crate::leaf!("content.vector.winding"))) {
        Some("evenodd") => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    };
    // Keep the lexical geometry even when its paint is empty. Retained exits
    // then reuse invalid/empty path parsing exactly as ordinary drawings do.
    let paint = Some(Vector { geometry: geometry.clone(), origin, fill, stroke, winding });
    Ok(Resolved { geometry: Some(geometry), paint, boolean: None, svg: None })
}

/// L4/L6: the actual viewBox/path extent is an unscaled fit contribution.
pub(super) fn intrinsic(leaves: &mut dyn Leaves) -> EvalResult<Option<crate::layout::Content>> {
    let source = leaves.leaf(crate::leaf!("content.vector.source"));
    if !source.is_none() {
        return Ok(leaves.vector_document(&source)?.map(|doc| crate::layout::Content::Fixed {
            width: doc.view_box.width,
            height: doc.view_box.height,
        }));
    }
    let Value::Text(path) = leaves.leaf(crate::leaf!("content.vector.path")) else { return Ok(None) };
    let geometry = Geometry::read(path, None);
    Ok(geometry.bounds.map(|b| crate::layout::Content::Fixed { width: b.width, height: b.height }))
}

fn read_boolean(leaves: &mut dyn Leaves, value: &Value) -> EvalResult<Resolved> {
    use crate::paint::booleans::{BooleanPaint, Operation, Style};
    let operation = match symbol(value) {
        Some("union") => Operation::Union,
        Some("subtract") => Operation::Subtract,
        Some("intersect") => Operation::Intersect,
        Some("exclude") => Operation::Exclude,
        _ => return Err(EvalError::new("R7403", "Invalid vector boolean operation")),
    };
    let width = leaves.leaf(crate::leaf!("content.vector.stroke.width"));
    let width = if width.is_none() {
        1.0
    } else {
        px(&width).ok_or_else(|| EvalError::new("R7403", "Invalid vector boolean stroke width"))?
    };
    let raw = leaves.leaf(crate::leaf!("content.vector.stroke.dash"));
    let dash = match raw {
        Value::List(values) => values.iter().map(px).collect::<Option<Vec<_>>>(),
        _ => None,
    }
    .ok_or_else(|| EvalError::new("R7403", "Invalid vector boolean dash"))?;
    let style = Style {
        fill: leaves.leaf(crate::leaf!("content.vector.fill")),
        stroke: leaves.leaf(crate::leaf!("content.vector.stroke.color")),
        width,
        cap: match symbol(&leaves.leaf(crate::leaf!("content.vector.stroke.cap"))) {
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            _ => LineCap::Butt,
        },
        join: match symbol(&leaves.leaf(crate::leaf!("content.vector.stroke.join"))) {
            Some("round") => LineJoin::Round,
            Some("bevel") => LineJoin::Bevel,
            _ => LineJoin::Miter,
        },
        dash,
        winding: match symbol(&leaves.leaf(crate::leaf!("content.vector.winding"))) {
            Some("evenodd") => FillRule::EvenOdd,
            _ => FillRule::NonZero,
        },
    };
    Ok(Resolved {
        geometry: None,
        paint: None,
        svg: None,
        boolean: Some(BooleanPaint { operation, style, shape: None }),
    })
}
