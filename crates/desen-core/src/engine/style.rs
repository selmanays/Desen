//! Resolved property values to the layout and paint input models.
//!
//! The runtime resolves every leaf (precedence, spread, defaults, effective
//! inheritance); this module only maps those values to the layout `Style`
//! (schema/01 GEOMETRY, LAYOUT; schema/03 SCROLL) and to paint visuals
//! (schema/02 APPEARANCE). A leaf is read through `Leaves`, which returns
//! the resolved value, the schema default when nothing sets it.

use desen_frame::Rgba8;

use crate::layout::{
    Align, Alignment, Content, Direction, Distribution, Flow, HAlign, Justification, Length, LineAlignment,
    Matrix, Padding, PanBounds, PositionMode, Scroll, ScrollAxis, SizeValue, Style, Track, Transform, VAlign,
};
use crate::leaf;
use crate::paint::{Border, BorderPlacement, Paint, Sides};
use crate::schema::Leaf;
use crate::value::Value;

/// Reads a thing's resolved leaves.
pub trait Leaves {
    /// A failed label is local to that label, while its owner reports the fault.
    fn shaping_error(&mut self, _error: crate::text::FontError) {}

    fn canvas_picture(
        &mut self,
        source: &Value,
        _density: f64,
    ) -> crate::eval::EvalResult<Option<crate::raster::Resolved>> {
        if source.is_none() {
            Ok(None)
        } else {
            Err(crate::eval::EvalError::not_implemented("Native canvas image ownership"))
        }
    }

    fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<std::rc::Rc<crate::paint::svg::Document>>> {
        if source.is_none() {
            Ok(None)
        } else {
            Err(crate::eval::EvalError::not_implemented("Native SVG source ownership"))
        }
    }

    fn leaf(&mut self, leaf: Leaf) -> Value;
    /// Native selected readout; a pure leaf resolver owns no selection state.
    fn selected(&mut self) -> bool {
        false
    }
    fn text_selection_range(&mut self) -> Option<crate::text::selection::PaintRange> {
        None
    }
    /// Declares a conditional native field without evaluating its value.
    fn consumes(&mut self, _leaf: Leaf) {}

    fn bind_source(&mut self, _leaf: Leaf) -> crate::runtime::BindSource {
        crate::runtime::BindSource::Uncontrolled
    }

    fn thing_id(&self, _thing: crate::value::ThingRef) -> Option<super::scene::ThingId> {
        None
    }
}

impl<F: FnMut(Leaf) -> Value> Leaves for F {
    fn leaf(&mut self, leaf: Leaf) -> Value {
        self(leaf)
    }
}

fn symbol(value: &Value) -> Option<&str> {
    match value {
        Value::Symbol(name) => Some(name),
        _ => None,
    }
}

fn boolean(value: &Value, default: bool) -> bool {
    match value {
        Value::Boolean(b) => *b,
        _ => default,
    }
}

fn number(value: &Value, default: f64) -> f64 {
    match value {
        Value::Number(x) if x.is_finite() => *x,
        _ => default,
    }
}

/// A `length` value (05 §2.2): a number is px.
pub fn length(value: &Value) -> Option<Length> {
    match value {
        Value::Number(px) => Some(Length::px(*px)),
        Value::Length { px, pct } => Some(Length { px: *px, percent: *pct }),
        _ => None,
    }
}

fn size(value: &Value) -> SizeValue {
    match value {
        Value::Symbol(name) if &**name == "fill" => SizeValue::Fill,
        Value::Symbol(name) if &**name == "fit" => SizeValue::Fit,
        other => length(other).map_or(SizeValue::Fit, SizeValue::Length),
    }
}

/// A `desen::Align` symbol (schema/01 G5).
pub fn align(name: &str) -> Option<Align> {
    Some(match name {
        "top-start" => Align::TopStart,
        "top" => Align::Top,
        "top-end" => Align::TopEnd,
        "top-left" => Align::TopLeft,
        "top-right" => Align::TopRight,
        "start" => Align::Start,
        "center" => Align::Center,
        "end" => Align::End,
        "left" => Align::Left,
        "right" => Align::Right,
        "bottom-start" => Align::BottomStart,
        "bottom" => Align::Bottom,
        "bottom-end" => Align::BottomEnd,
        "bottom-left" => Align::BottomLeft,
        "bottom-right" => Align::BottomRight,
        _ => return None,
    })
}

fn track(value: &Value) -> Option<Track> {
    match value {
        Value::Symbol(name) if &**name == "fit" => Some(Track::Fit),
        Value::Flex(fr) => Some(Track::Fr(*fr)),
        other => length(other).map(Track::Length),
    }
}

fn tracks(value: &Value) -> Vec<Track> {
    match value {
        // A number n is n `1fr` tracks (schema/01 L).
        Value::Number(n) => {
            let count = if n.is_finite() && *n >= 1.0 { n.floor().min(1000.0) as usize } else { 1 };
            vec![Track::Fr(1.0); count]
        }
        Value::List(items) => items.iter().filter_map(track).collect(),
        _ => Vec::new(),
    }
}

fn flow(leaves: &mut dyn Leaves) -> Flow {
    match symbol(&leaves.leaf(leaf!("layout.flow"))) {
        Some("horizontal") => Flow::Horizontal,
        Some("wrap") => Flow::Wrap {
            line_gap: length(&leaves.leaf(leaf!("layout.flow.wrap.line-gap"))).map(|l| l.px),
            line_alignment: match symbol(&leaves.leaf(leaf!("layout.flow.wrap.line-alignment"))) {
                Some("center") => LineAlignment::Center,
                Some("end") => LineAlignment::End,
                _ => LineAlignment::Start,
            },
        },
        Some("grid") => Flow::Grid {
            columns: tracks(&leaves.leaf(leaf!("layout.flow.grid.columns"))),
            rows: tracks(&leaves.leaf(leaf!("layout.flow.grid.rows"))),
            row_gap: length(&leaves.leaf(leaf!("layout.flow.grid.row-gap"))).map(|l| l.px),
        },
        Some("overlay") => Flow::Overlay,
        Some("free") => Flow::Free,
        _ => Flow::Vertical,
    }
}

fn direction(value: &Value) -> Option<Direction> {
    match symbol(value) {
        Some("ltr") => Some(Direction::Ltr),
        Some("rtl") => Some(Direction::Rtl),
        _ => None,
    }
}

/// The engine-held scroll state a scroller lays out with (S4, S6): the
/// offset and zoom the engine applies before layout's clamps.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollState {
    pub offset: Option<crate::layout::Point>,
    pub zoom: Option<f64>,
}

/// Actual input fields of the existing native transform owner. A potential
/// exit capture declares these bindings without evaluating unused live paint.
pub(crate) const TRANSFORM_INPUTS: [Leaf; 12] = [
    leaf!("geometry.transform.rotate.z"),
    leaf!("geometry.transform.skew.x"),
    leaf!("geometry.transform.skew.y"),
    leaf!("geometry.transform.scale.x"),
    leaf!("geometry.transform.scale.y"),
    leaf!("geometry.transform.translate.x"),
    leaf!("geometry.transform.translate.y"),
    leaf!("geometry.transform.origin.x"),
    leaf!("geometry.transform.origin.y"),
    leaf!("geometry.transform.rotate.x"),
    leaf!("geometry.transform.rotate.y"),
    leaf!("geometry.transform.perspective"),
];
/// The typed G12 plane homography; layout, readouts and frozen paint share it.
pub(crate) fn transform(leaves: &mut dyn Leaves) -> Option<Transform> {
    let angle = |value: Value| match value {
        Value::Angle(a) | Value::Number(a) => a,
        _ => 0.0,
    };
    use crate::base::math;
    let rotation = angle(leaves.leaf(leaf!("geometry.transform.rotate.z")));
    let (sin, cos) = (math::sin_degrees(rotation), math::cos_degrees(rotation));
    let rotate = Matrix([cos, -sin, 0.0, sin, cos, 0.0, 0.0, 0.0, 1.0]);
    let rx = angle(leaves.leaf(leaf!("geometry.transform.rotate.x")));
    let ry = angle(leaves.leaf(leaf!("geometry.transform.rotate.y")));
    let (sx, cx) = (math::sin_degrees(rx), math::cos_degrees(rx));
    let (sy, cy) = (math::sin_degrees(ry), math::cos_degrees(ry));
    let distance = length(&leaves.leaf(leaf!("geometry.transform.perspective"))).map(|value| value.px);
    // On z=0, P·Rx·Ry sends (u,v) to
    // (cy*u, sx*sy*u+cx*v) / (1+(cx*sy*u-sx*v)/d).
    // This positive homogeneous normalization bounds all camera coefficients;
    // it changes no point, clamps no distance and keeps d=0 singular.
    let tilt = match distance {
        None => Matrix([cy, 0.0, 0.0, sx * sy, cx, 0.0, 0.0, 0.0, 1.0]),
        Some(d) if sx == 0.0 && sy == 0.0 && d != 0.0 => Matrix([cy, 0.0, 0.0, 0.0, cx, 0.0, 0.0, 0.0, 1.0]),
        Some(d) => {
            let divisor = d.abs().max(1.0);
            let focal = d.abs() / divisor;
            let projection = if d.is_sign_negative() { -1.0 / divisor } else { 1.0 / divisor };
            Matrix([
                focal * cy,
                0.0,
                0.0,
                focal * sx * sy,
                focal * cx,
                0.0,
                projection * cx * sy,
                -projection * sx,
                focal,
            ])
        }
    };
    let skew_x = math::tan(angle(leaves.leaf(leaf!("geometry.transform.skew.x"))).to_radians());
    let skew_y = math::tan(angle(leaves.leaf(leaf!("geometry.transform.skew.y"))).to_radians());
    let skew = Matrix([1.0, skew_x, 0.0, skew_y, 1.0, 0.0, 0.0, 0.0, 1.0]);
    let scale = Matrix::scale(
        number(&leaves.leaf(leaf!("geometry.transform.scale.x")), 1.0),
        number(&leaves.leaf(leaf!("geometry.transform.scale.y")), 1.0),
    );
    let translate = [
        length(&leaves.leaf(leaf!("geometry.transform.translate.x"))).unwrap_or(Length::ZERO),
        length(&leaves.leaf(leaf!("geometry.transform.translate.y"))).unwrap_or(Length::ZERO),
    ];
    let origin = [
        length(&leaves.leaf(leaf!("geometry.transform.origin.x"))).unwrap_or(Length::percent(50.0)),
        length(&leaves.leaf(leaf!("geometry.transform.origin.y"))).unwrap_or(Length::percent(50.0)),
    ];
    let matrix = tilt.then_apply(&rotate).then_apply(&skew).then_apply(&scale);
    if !matrix.is_identity() || translate != [Length::ZERO; 2] || origin != [Length::percent(50.0); 2] {
        return Some(Transform { translate, origin, matrix });
    }
    None
}
pub(crate) fn z(leaves: &mut dyn Leaves) -> f64 {
    number(&leaves.leaf(leaf!("geometry.position.z")), 0.0)
}

/// The layout input of one thing. `text` says whether the thing shows text
/// (its `content.text.value` or a text input), which layout measures.
pub fn layout_style(leaves: &mut dyn Leaves, scroll_state: ScrollState, text: bool) -> Style {
    let mut style = Style::DEFAULT;
    style.visible = boolean(&leaves.leaf(leaf!("existence.visible")), true);
    style.position = match symbol(&leaves.leaf(leaf!("geometry.position"))) {
        Some("absolute") => PositionMode::Absolute,
        Some("fixed") => PositionMode::Fixed,
        Some("sticky") => PositionMode::Sticky,
        _ => PositionMode::Relative,
    };
    style.x = length(&leaves.leaf(leaf!("geometry.position.x"))).unwrap_or(Length::ZERO);
    style.y = length(&leaves.leaf(leaf!("geometry.position.y"))).unwrap_or(Length::ZERO);
    style.transform = transform(leaves);
    style.alignment = symbol(&leaves.leaf(leaf!("geometry.position.alignment"))).and_then(align);
    style.width = size(&leaves.leaf(leaf!("geometry.size.width")));
    style.height = size(&leaves.leaf(leaf!("geometry.size.height")));
    style.min_width = length(&leaves.leaf(leaf!("geometry.size.min.width")));
    style.min_height = length(&leaves.leaf(leaf!("geometry.size.min.height")));
    style.max_width = length(&leaves.leaf(leaf!("geometry.size.max.width")));
    style.max_height = length(&leaves.leaf(leaf!("geometry.size.max.height")));
    style.aspect_ratio = match leaves.leaf(leaf!("geometry.size.aspect-ratio")) {
        Value::Number(ratio) if ratio.is_finite() && ratio > 0.0 => Some(ratio),
        _ => None,
    };
    style.flow = flow(leaves);
    style.direction = direction(&leaves.leaf(leaf!("layout.direction")));
    let pad = |leaves: &mut dyn Leaves, edge: Leaf| length(&leaves.leaf(edge)).map_or(0.0, |l| l.px);
    style.padding = Padding {
        top: pad(leaves, leaf!("layout.distribution.padding.top")),
        end: pad(leaves, leaf!("layout.distribution.padding.end")),
        bottom: pad(leaves, leaf!("layout.distribution.padding.bottom")),
        start: pad(leaves, leaf!("layout.distribution.padding.start")),
    };
    style.gap = length(&leaves.leaf(leaf!("layout.distribution.gap"))).map_or(0.0, |l| l.px);
    style.align_children = match symbol(&leaves.leaf(leaf!("layout.distribution.alignment"))) {
        Some("start") => Alignment::Start,
        Some("center") => Alignment::Center,
        Some("end") => Alignment::End,
        Some("baseline") => Alignment::Baseline,
        _ => Alignment::Stretch,
    };
    style.justification = match symbol(&leaves.leaf(leaf!("layout.distribution.justification"))) {
        Some("center") => Justification::Center,
        Some("end") => Justification::End,
        _ => Justification::Start,
    };
    style.distribution = match symbol(&leaves.leaf(leaf!("layout.distribution.distribution"))) {
        Some("space-between") => Distribution::SpaceBetween,
        Some("space-around") => Distribution::SpaceAround,
        Some("space-evenly") => Distribution::SpaceEvenly,
        _ => Distribution::Packed,
    };
    style.grow = number(&leaves.leaf(leaf!("layout.child.grow")), 0.0);
    style.shrink = number(&leaves.leaf(leaf!("layout.child.shrink")), 1.0);
    style.basis = length(&leaves.leaf(leaf!("layout.child.basis")));
    style.span_columns =
        number(&leaves.leaf(leaf!("layout.child.span.columns")), 1.0).clamp(1.0, 1000.0) as u32;
    style.span_rows = number(&leaves.leaf(leaf!("layout.child.span.rows")), 1.0).clamp(1.0, 1000.0) as u32;
    style.order = number(&leaves.leaf(leaf!("layout.child.order")), 0.0);
    let scrollable = boolean(&leaves.leaf(leaf!("scroll.scrollable")), false);
    // A scroller always clips (S5).
    style.clipping = scrollable || boolean(&leaves.leaf(leaf!("appearance.clipping")), false);
    if scrollable {
        let zoom_min = number(&leaves.leaf(leaf!("scroll.zoom.min")), 1.0);
        let zoom_max = number(&leaves.leaf(leaf!("scroll.zoom.max")), 1.0);
        style.scroll = Some(Scroll {
            axis: match symbol(&leaves.leaf(leaf!("scroll.axis"))) {
                Some("horizontal") => ScrollAxis::Horizontal,
                Some("both") => ScrollAxis::Both,
                _ => ScrollAxis::Vertical,
            },
            offset: scroll_state.offset,
            zoom: scroll_state.zoom.unwrap_or_else(|| number(&leaves.leaf(leaf!("scroll.zoom.value")), 1.0)),
            zoom_min,
            zoom_max,
            pan_bounds: match symbol(&leaves.leaf(leaf!("scroll.pan.bounds"))) {
                Some("unbounded") => PanBounds::Unbounded,
                _ => PanBounds::Content,
            },
            // Culling follows every scroller; legacy authored opt-in cannot
            // disable the engine's general visible-work policy.
            virtualization: true,
        });
    }
    style.text_input = matches!(symbol(&leaves.leaf(leaf!("input.type"))), Some("line" | "multiline"));
    style.content = if text || style.text_input { Content::Text } else { Content::None };
    style
}

/// An RGBA8 from a `color` value.
pub fn color(value: &Value) -> Option<Rgba8> {
    match value {
        Value::Color(c) => Some(Rgba8 { r: c.r, g: c.g, b: c.b, a: c.a }),
        _ => None,
    }
}

/// A solid paint from a `Paint` value; gradients are left to the caller.
pub fn solid_paint(value: &Value) -> Option<Paint> {
    color(value).map(Paint::Solid)
}

/// The box visuals of a thing (schema/02 PA1, PA3, PA4) in physical terms.
pub use crate::paint::VisualStyle as Visuals;

/// Maps the appearance leaves; `rtl` is the effective direction (logical
/// edges and corners mirror in `rtl`, schema/00 §7.6) and `width`,
/// `height` the laid-out border box (`%` radii use its shorter side, PA1).
pub fn visuals(leaves: &mut dyn Leaves, rtl: bool, width: f64, height: f64) -> Visuals {
    // The typed owner declares conditional fields even while their channel
    // is absent. This does not pull or diagnose an unused live expression.
    leaves.consumes(leaf!("appearance.border.color"));
    leaves.consumes(leaf!("appearance.border.style"));
    leaves.consumes(leaf!("appearance.border.alignment"));
    leaves.consumes(leaf!("appearance.effect.backdrop-blur"));
    leaves.consumes(leaf!("scroll.scrollable"));

    let shorter = width.min(height).max(0.0);
    let radius = |leaves: &mut dyn Leaves, corner: Leaf| {
        length(&leaves.leaf(corner)).map_or(0.0, |l| (l.px + l.percent / 100.0 * shorter).max(0.0))
    };
    let top_start = radius(leaves, leaf!("appearance.border.radius.top-start"));
    let top_end = radius(leaves, leaf!("appearance.border.radius.top-end"));
    let bottom_end = radius(leaves, leaf!("appearance.border.radius.bottom-end"));
    let bottom_start = radius(leaves, leaf!("appearance.border.radius.bottom-start"));
    let radii = if rtl {
        [top_end, top_start, bottom_start, bottom_end]
    } else {
        [top_start, top_end, bottom_end, bottom_start]
    };
    let width_of =
        |leaves: &mut dyn Leaves, edge: Leaf| length(&leaves.leaf(edge)).map_or(0.0, |l| l.px.max(0.0));
    let top = width_of(leaves, leaf!("appearance.border.width.top"));
    let end = width_of(leaves, leaf!("appearance.border.width.end"));
    let bottom = width_of(leaves, leaf!("appearance.border.width.bottom"));
    let start = width_of(leaves, leaf!("appearance.border.width.start"));
    let widths = if rtl {
        Sides { top, right: start, bottom, left: end }
    } else {
        Sides { top, right: end, bottom, left: start }
    };
    let border = if widths.top > 0.0 || widths.right > 0.0 || widths.bottom > 0.0 || widths.left > 0.0 {
        crate::paint::resolve_paint(&leaves.leaf(leaf!("appearance.border.color")), width, height).map(
            |paint| Border {
                widths,
                paint,
                style: match symbol(&leaves.leaf(leaf!("appearance.border.style"))) {
                    Some("dashed") => desen_frame::BorderStyle::Dashed,
                    Some("dotted") => desen_frame::BorderStyle::Dotted,
                    _ => desen_frame::BorderStyle::Solid,
                },
                placement: match symbol(&leaves.leaf(leaf!("appearance.border.alignment"))) {
                    Some("center") => BorderPlacement::Center,
                    Some("outside") => BorderPlacement::Outside,
                    _ => BorderPlacement::Inside,
                },
            },
        )
    } else {
        None
    };
    Visuals {
        fill_color: color(&leaves.leaf(leaf!("appearance.fill.color"))),
        fill_gradient: match crate::paint::resolve_paint(
            &leaves.leaf(leaf!("appearance.fill.gradient")),
            width,
            height,
        ) {
            Some(Paint::Gradient(g)) => Some(*g),
            _ => None,
        },
        shadows: crate::paint::resolve_shadows(&leaves.leaf(leaf!("appearance.effect.shadow"))),
        filters: crate::paint::resolve_filters(&leaves.leaf(leaf!("appearance.effect.filter"))),
        blend: crate::paint::resolve_blend(&leaves.leaf(leaf!("appearance.effect.blend"))),
        blur: length(&leaves.leaf(leaf!("appearance.effect.blur"))).map_or(0.0, |l| l.px.max(0.0)),
        backdrop: {
            let material = leaves.leaf(leaf!("appearance.fill.material"));
            let material = match symbol(&material) {
                Some("thin") => Some(10.0),
                Some("regular") => Some(20.0),
                Some("thick") => Some(30.0),
                _ => None,
            };
            match material {
                Some(blur) => Some(crate::paint::Backdrop { blur, saturation: 1.8 }),
                None => length(&leaves.leaf(leaf!("appearance.effect.backdrop-blur")))
                    .filter(|l| l.px > 0.0)
                    .map(|l| crate::paint::Backdrop { blur: l.px, saturation: 1.0 }),
            }
        },
        radii,
        border,
        clipping: boolean(&leaves.leaf(leaf!("appearance.clipping")), false)
            || boolean(&leaves.leaf(leaf!("scroll.scrollable")), false),
        opacity: number(&leaves.leaf(leaf!("existence.opacity")), 1.0).clamp(0.0, 1.0),
    }
}

/// Inputs of the two actual native raster placement channels. Conditional
/// inputs stay captured even when today's source is empty or not ready.
pub(crate) const IMAGE_INPUTS: [Leaf; 8] = [
    leaf!("content.image.source"),
    leaf!("content.image.crop"),
    leaf!("content.image.fit"),
    leaf!("content.image.alignment"),
    leaf!("content.image.sampling"),
    leaf!("appearance.fill.image.source"),
    leaf!("appearance.fill.image.fit"),
    leaf!("appearance.fill.image.alignment"),
];
pub(crate) const VIDEO_INPUTS: [Leaf; 3] =
    [leaf!("content.video.source"), leaf!("content.video.fit"), leaf!("content.video.alignment")];
fn image_alignment(leaves: &mut dyn Leaves, leaf: Leaf, rtl: bool) -> [f64; 2] {
    let value = leaves.leaf(leaf);
    let alignment = symbol(&value).and_then(align).unwrap_or(Align::Center);
    let x = match alignment.horizontal() {
        HAlign::Left => 0.0,
        HAlign::Right => 1.0,
        HAlign::Start => {
            if rtl {
                1.0
            } else {
                0.0
            }
        }
        HAlign::End => {
            if rtl {
                0.0
            } else {
                1.0
            }
        }
        HAlign::Center => 0.5,
    };
    let y = match alignment.vertical() {
        VAlign::Top => 0.0,
        VAlign::Bottom => 1.0,
        VAlign::Center => 0.5,
    };
    [x, y]
}
pub(crate) fn content_image(
    leaves: &mut dyn Leaves,
    image: &crate::raster::Resolved,
    content: crate::paint::Rect64,
    rtl: bool,
) -> Option<crate::paint::images::Image> {
    let crop = crate::paint::images::crop(&leaves.leaf(leaf!("content.image.crop")));
    let fit = match symbol(&leaves.leaf(leaf!("content.image.fit"))) {
        Some("contain") => crate::paint::images::Fit::Contain,
        Some("stretch") => crate::paint::images::Fit::Stretch,
        Some("natural") => crate::paint::images::Fit::Natural,
        _ => crate::paint::images::Fit::Cover,
    };
    let alignment = image_alignment(leaves, leaf!("content.image.alignment"), rtl);
    let sampling = if symbol(&leaves.leaf(leaf!("content.image.sampling"))) == Some("pixelated") {
        desen_frame::Sampling::Pixelated
    } else {
        desen_frame::Sampling::Smooth
    };
    image.place(content, crop, fit, alignment, sampling)
}
pub(crate) fn content_video(
    leaves: &mut dyn Leaves,
    media: (u64, u32, u32),
    content: crate::paint::Rect64,
    rtl: bool,
) -> Option<crate::paint::images::Image> {
    let fit = match symbol(&leaves.leaf(leaf!("content.video.fit"))) {
        Some("cover") => crate::paint::images::Fit::Cover,
        Some("stretch") => crate::paint::images::Fit::Stretch,
        Some("natural") => crate::paint::images::Fit::Natural,
        _ => crate::paint::images::Fit::Contain,
    };
    let alignment = image_alignment(leaves, leaf!("content.video.alignment"), rtl);
    crate::paint::images::Image::media(media.0, media.1, media.2, content, fit, alignment)
}

pub(crate) fn fill_image(
    leaves: &mut dyn Leaves,
    image: &crate::raster::Resolved,
    frame: crate::paint::Rect64,
    rtl: bool,
) -> crate::eval::EvalResult<Option<crate::paint::images::Image>> {
    let fit = match symbol(&leaves.leaf(leaf!("appearance.fill.image.fit"))) {
        Some("contain") => crate::paint::images::Fit::Contain,
        Some("stretch") => crate::paint::images::Fit::Stretch,
        Some("tile") => crate::paint::images::Fit::Tile,
        _ => crate::paint::images::Fit::Cover,
    };
    let alignment = image_alignment(leaves, leaf!("appearance.fill.image.alignment"), rtl);
    Ok(image.place(
        crate::paint::Rect64::new(0.0, 0.0, frame.width, frame.height),
        None,
        fit,
        alignment,
        desen_frame::Sampling::Smooth,
    ))
}

pub(crate) const CONTROL_INPUTS: [Leaf; 5] = [
    leaf!("scroll.scrollbar.color"),
    leaf!("scroll.scrollbar.thickness"),
    leaf!("input.placeholder-fill"),
    leaf!("input.caret.color"),
    leaf!("input.caret.width"),
];
pub(super) fn scrollbar_paint(leaves: &mut dyn Leaves) -> crate::paint::ScrollbarPaint {
    let thickness = number(&leaves.leaf(leaf!("scroll.scrollbar.thickness")), 6.0).max(0.0);
    let color =
        color(&leaves.leaf(leaf!("scroll.scrollbar.color"))).unwrap_or(Rgba8::new(0x80, 0x80, 0x80, 0x99));
    crate::paint::ScrollbarPaint { thickness, color }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use crate::value::Color;

    /// Leaves from a map, with the schema defaults for everything else.
    fn leaves(values: &[(&str, Value)]) -> impl FnMut(Leaf) -> Value + use<> {
        let map: BTreeMap<String, Value> = values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        move |leaf: Leaf| {
            map.get(leaf.path()).cloned().unwrap_or_else(|| {
                let default = leaf.entry().map_or("none", |e| e.default);
                crate::syntax::parse_expr(default).unwrap_or(Value::None)
            })
        }
    }

    fn sym(name: &str) -> Value {
        Value::Symbol(Rc::from(name))
    }

    #[test]
    fn defaults_give_the_default_style() {
        let style = layout_style(&mut leaves(&[]), ScrollState::default(), false);
        assert_eq!(style, Style::DEFAULT);
    }

    #[test]
    fn the_playground_toolbar() {
        let mut toolbar = leaves(&[
            ("geometry.position.y", Value::Number(-16.0)),
            ("geometry.position.alignment", sym("bottom")),
            ("layout.flow", sym("horizontal")),
            ("layout.distribution.gap", Value::Number(4.0)),
            ("layout.distribution.padding.top", Value::Number(4.0)),
            ("layout.distribution.padding.end", Value::Number(4.0)),
            ("layout.distribution.padding.bottom", Value::Number(4.0)),
            ("layout.distribution.padding.start", Value::Number(4.0)),
        ]);
        let style = layout_style(&mut toolbar, ScrollState::default(), false);
        assert_eq!(style.y, Length::px(-16.0));
        assert_eq!(style.alignment, Some(Align::Bottom));
        assert_eq!(style.flow, Flow::Horizontal);
        assert_eq!(style.padding, Padding::all(4.0));
        assert_eq!(style.gap, 4.0);
    }

    #[test]
    fn sizes_and_scrollers() {
        let mut workspace = leaves(&[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", Value::Length { px: -16.0, pct: 100.0 }),
            ("layout.flow", sym("free")),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("both")),
            ("scroll.zoom.min", Value::Number(0.1)),
            ("scroll.zoom.max", Value::Number(8.0)),
            ("scroll.pan.bounds", sym("unbounded")),
        ]);
        let style = layout_style(&mut workspace, ScrollState { offset: None, zoom: Some(2.0) }, false);
        assert_eq!(style.width, SizeValue::Fill);
        assert_eq!(style.height, SizeValue::Length(Length { px: -16.0, percent: 100.0 }));
        assert_eq!(style.flow, Flow::Free);
        assert!(style.clipping);
        let scroll = style.scroll.unwrap();
        assert_eq!(
            (scroll.axis, scroll.zoom, scroll.zoom_min, scroll.zoom_max),
            (ScrollAxis::Both, 2.0, 0.1, 8.0)
        );
        assert_eq!(scroll.pan_bounds, PanBounds::Unbounded);
    }

    #[test]
    fn text_and_inputs_are_measured() {
        let style = layout_style(&mut leaves(&[("input.type", sym("line"))]), ScrollState::default(), false);
        assert!(style.text_input);
        assert_eq!(style.content, Content::Text);
        let label = layout_style(&mut leaves(&[]), ScrollState::default(), true);
        assert_eq!(label.content, Content::Text);
    }

    #[test]
    fn logical_edges_mirror_in_rtl() {
        let blue = Value::Color(Color { r: 13, g: 153, b: 255, a: 255 });
        let values = [
            ("appearance.fill.color", blue.clone()),
            ("appearance.border.width.start", Value::Number(1.0)),
            ("appearance.border.color", blue),
            ("appearance.border.radius.top-start", Value::Number(8.0)),
            ("appearance.border.radius.bottom-end", Value::Length { px: 0.0, pct: 50.0 }),
        ];
        let ltr = visuals(&mut leaves(&values), false, 100.0, 40.0);
        assert_eq!(ltr.fill_color, Some(Rgba8 { r: 13, g: 153, b: 255, a: 255 }));
        assert_eq!(ltr.radii, [8.0, 0.0, 20.0, 0.0]);
        assert_eq!(
            ltr.border.as_ref().unwrap().widths,
            Sides { top: 0.0, right: 0.0, bottom: 0.0, left: 1.0 }
        );
        let rtl = visuals(&mut leaves(&values), true, 100.0, 40.0);
        assert_eq!(rtl.radii, [0.0, 8.0, 0.0, 20.0]);
        assert_eq!(rtl.border.unwrap().widths, Sides { top: 0.0, right: 1.0, bottom: 0.0, left: 0.0 });
    }

    #[test]
    fn no_border_without_width() {
        let v = visuals(&mut leaves(&[]), false, 10.0, 10.0);
        assert_eq!(v.border, None);
        assert_eq!(v.fill_color, None);
        assert_eq!(v.opacity, 1.0);
    }
}
