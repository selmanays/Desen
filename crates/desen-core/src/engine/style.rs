//! Resolved property values to the layout and paint input models.
//!
//! The runtime resolves every leaf (precedence, spread, effective
//! inheritance); this module only maps those values to the layout `Style`
//! (schema/01 GEOMETRY, LAYOUT; schema/03 SCROLL) and to paint visuals
//! (schema/02 APPEARANCE). A leaf is read through `Leaves`, which returns
//! the resolved value, or None when no design source sets it.

use desen_frame::Rgba8;

use crate::layout::{
    Align, Alignment, Content, Direction, Distribution, Edge, EdgeSet, Flow, Justification, Length,
    LineAlignment, Padding, PanBounds, PositionMode, Scroll, ScrollAxis, SizeValue, Style, Track,
};
use crate::leaf;
use crate::paint::{Border, BorderPlacement, Paint, Sides};
use crate::schema::Leaf;
use crate::value::Value;

/// Reads a thing's resolved leaves.
pub trait Leaves {
    fn leaf(&mut self, leaf: Leaf) -> Value;

    fn missing(&mut self, _capability: &str, _paths: &[&str]) {}

    fn unsupported(&mut self, _feature: &str) {}
}

/// Check the schema's requirements against resolved design sources. This
/// neither writes properties nor chooses replacements for missing values.
pub fn required(leaves: &mut dyn Leaves, capability: &str) -> bool {
    let missing = crate::schema::relationships::missing(capability, &mut |leaf| leaves.leaf(leaf));
    if missing.is_empty() {
        true
    } else {
        leaves.missing(capability, &missing);
        false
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

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(value) if value.is_finite() => Some(*value),
        _ => None,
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

fn size(value: &Value) -> Option<SizeValue> {
    match value {
        Value::Symbol(name) if &**name == "fill" => Some(SizeValue::Fill),
        Value::Symbol(name) if &**name == "fit" => Some(SizeValue::Fit),
        other => length(other).map(SizeValue::Length),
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

fn flow(leaves: &mut dyn Leaves) -> Option<Flow> {
    Some(match symbol(&leaves.leaf(leaf!("layout.flow"))) {
        Some("horizontal") => Flow::Horizontal,
        Some("wrap") if required(leaves, "layout.flow.wrap") => Flow::Wrap {
            line_gap: length(&leaves.leaf(leaf!("layout.flow.wrap.line-gap"))).map(|l| l.px),
            line_alignment: match symbol(&leaves.leaf(leaf!("layout.flow.wrap.line-alignment"))) {
                Some("center") => LineAlignment::Center,
                Some("end") => LineAlignment::End,
                Some("start") => LineAlignment::Start,
                _ => return None,
            },
        },
        Some("grid") if required(leaves, "layout.flow.grid") => Flow::Grid {
            columns: tracks(&leaves.leaf(leaf!("layout.flow.grid.columns"))),
            rows: tracks(&leaves.leaf(leaf!("layout.flow.grid.rows"))),
            row_gap: length(&leaves.leaf(leaf!("layout.flow.grid.row-gap"))).map(|l| l.px),
        },
        Some("overlay") => Flow::Overlay,
        Some("free") => Flow::Free,
        Some("vertical") => Flow::Vertical,
        _ => return None,
    })
}

fn direction(value: &Value) -> Option<Direction> {
    match symbol(value) {
        Some("ltr") => Some(Direction::Ltr),
        Some("rtl") => Some(Direction::Rtl),
        _ => None,
    }
}

fn edge(value: &Value) -> Option<Edge> {
    Some(match symbol(value)? {
        "top" => Edge::Top,
        "bottom" => Edge::Bottom,
        "start" => Edge::Start,
        "end" => Edge::End,
        "left" => Edge::Left,
        "right" => Edge::Right,
        _ => return None,
    })
}

/// The engine-held scroll state a scroller lays out with (S4, S6): the
/// offset and zoom the engine applies before layout's clamps.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollState {
    pub offset: Option<crate::layout::Point>,
    pub zoom: Option<f64>,
}

/// The layout input of one thing. `text` says whether the thing shows text
/// (its `content.text.value` or a text input), which layout measures.
pub fn layout_style(
    leaves: &mut dyn Leaves,
    scroll_state: ScrollState,
    text: bool,
    children: bool,
) -> Option<Style> {
    for leaf in crate::compile::UNSUPPORTED_TRANSFORM_LEAVES {
        if !matches!(leaves.leaf(leaf), Value::None) {
            leaves.unsupported(&format!("the authored {}", leaf.path()));
            return None;
        }
    }
    let layout = !children || required(leaves, "layout");
    let mut style = Style::DEFAULT;
    style.visible = !matches!(leaves.leaf(leaf!("existence.visible")), Value::Boolean(false));
    style.position = match symbol(&leaves.leaf(leaf!("geometry.position"))) {
        Some("absolute") => PositionMode::Absolute,
        Some("fixed") => PositionMode::Fixed,
        Some("sticky") => PositionMode::Sticky,
        Some("relative") => PositionMode::Relative,
        None => PositionMode::Unspecified,
        _ => return None,
    };
    if style.position == PositionMode::Sticky {
        required(leaves, "geometry.position.sticky");
        style.sticky_edges = match leaves.leaf(leaf!("geometry.position.sticky.edges")) {
            Value::List(items) => EdgeSet::of(&items.iter().map(edge).collect::<Option<Vec<_>>>()?),
            Value::None => EdgeSet::EMPTY,
            _ => return None,
        };
        style.sticky_offset =
            length(&leaves.leaf(leaf!("geometry.position.sticky.offset"))).map_or(0.0, |l| l.px);
    }
    style.x = length(&leaves.leaf(leaf!("geometry.position.x"))).unwrap_or(Length::ZERO);
    style.y = length(&leaves.leaf(leaf!("geometry.position.y"))).unwrap_or(Length::ZERO);
    style.alignment = symbol(&leaves.leaf(leaf!("geometry.position.alignment"))).and_then(align);
    style.width = size(&leaves.leaf(leaf!("geometry.size.width"))).unwrap_or(SizeValue::px(0.0));
    style.height = size(&leaves.leaf(leaf!("geometry.size.height"))).unwrap_or(SizeValue::px(0.0));
    style.min_width = length(&leaves.leaf(leaf!("geometry.size.min.width")));
    style.min_height = length(&leaves.leaf(leaf!("geometry.size.min.height")));
    style.max_width = length(&leaves.leaf(leaf!("geometry.size.max.width")));
    style.max_height = length(&leaves.leaf(leaf!("geometry.size.max.height")));
    style.aspect_ratio = match leaves.leaf(leaf!("geometry.size.aspect-ratio")) {
        Value::Number(ratio) if ratio.is_finite() && ratio > 0.0 => Some(ratio),
        _ => None,
    };
    style.flow =
        if children && layout { flow(leaves).unwrap_or(Flow::Unspecified) } else { Flow::Unspecified };
    style.direction = direction(&leaves.leaf(leaf!("layout.direction")));
    let pad = |leaves: &mut dyn Leaves, edge: Leaf| length(&leaves.leaf(edge)).map_or(0.0, |l| l.px);
    style.padding = Padding {
        top: pad(leaves, leaf!("layout.distribution.padding.top")),
        end: pad(leaves, leaf!("layout.distribution.padding.end")),
        bottom: pad(leaves, leaf!("layout.distribution.padding.bottom")),
        start: pad(leaves, leaf!("layout.distribution.padding.start")),
    };
    style.gap = length(&leaves.leaf(leaf!("layout.distribution.gap"))).map_or(0.0, |l| l.px);
    let arranged = !matches!(style.flow, Flow::Unspecified | Flow::Free);
    if arranged && !required(leaves, "layout.distribution") {
        style.flow = Flow::Unspecified;
    } else if arranged {
        style.align_children = match symbol(&leaves.leaf(leaf!("layout.distribution.alignment"))) {
            Some("start") => Alignment::Start,
            Some("center") => Alignment::Center,
            Some("end") => Alignment::End,
            Some("baseline") => Alignment::Baseline,
            Some("stretch") => Alignment::Stretch,
            _ => return None,
        };
        style.justification = match symbol(&leaves.leaf(leaf!("layout.distribution.justification"))) {
            Some("center") => Justification::Center,
            Some("end") => Justification::End,
            Some("start") => Justification::Start,
            _ => return None,
        };
        style.distribution = match symbol(&leaves.leaf(leaf!("layout.distribution.distribution"))) {
            Some("space-between") => Distribution::SpaceBetween,
            Some("space-around") => Distribution::SpaceAround,
            Some("space-evenly") => Distribution::SpaceEvenly,
            Some("packed") => Distribution::Packed,
            _ => return None,
        };
    }
    style.grow = number(&leaves.leaf(leaf!("layout.child.grow"))).unwrap_or(0.0);
    style.shrink = number(&leaves.leaf(leaf!("layout.child.shrink"))).unwrap_or(0.0);
    style.basis = length(&leaves.leaf(leaf!("layout.child.basis")));
    style.span_columns =
        number(&leaves.leaf(leaf!("layout.child.span.columns"))).unwrap_or(0.0).clamp(1.0, 1000.0) as u32;
    style.span_rows =
        number(&leaves.leaf(leaf!("layout.child.span.rows"))).unwrap_or(0.0).clamp(1.0, 1000.0) as u32;
    style.order = number(&leaves.leaf(leaf!("layout.child.order"))).unwrap_or(0.0);
    let scrollable = matches!(leaves.leaf(leaf!("scroll.scrollable")), Value::Boolean(true));
    // A scroller always clips (S5).
    style.clipping = scrollable || matches!(leaves.leaf(leaf!("appearance.clipping")), Value::Boolean(true));
    if scrollable && required(leaves, "scroll") {
        let zoom_value = number(&leaves.leaf(leaf!("scroll.zoom.value")));
        let min = number(&leaves.leaf(leaf!("scroll.zoom.min")));
        let max = number(&leaves.leaf(leaf!("scroll.zoom.max")));
        let zooming = zoom_value.is_some() || min.is_some() || max.is_some();
        let complete = !zooming || required(leaves, "scroll.zoom");
        let (zoom, zoom_min, zoom_max) = if zooming && complete {
            (scroll_state.zoom.or(zoom_value)?, min?, max?)
        } else {
            // No zoom operation: coordinates retain their scale.
            (1.0, 1.0, 1.0)
        };
        style.scroll = Some(Scroll {
            axis: match symbol(&leaves.leaf(leaf!("scroll.axis"))) {
                Some("horizontal") => ScrollAxis::Horizontal,
                Some("both") => ScrollAxis::Both,
                Some("vertical") => ScrollAxis::Vertical,
                _ => return None,
            },
            offset: scroll_state.offset,
            zoom,
            zoom_min,
            zoom_max,
            pan_bounds: match symbol(&leaves.leaf(leaf!("scroll.pan.bounds"))) {
                Some("unbounded") => PanBounds::Unbounded,
                Some("content") => PanBounds::Content,
                _ => return None,
            },
        });
    }
    style.text_input = matches!(symbol(&leaves.leaf(leaf!("input.type"))), Some("line" | "multiline"));
    style.content = if text || style.text_input { Content::Text } else { Content::None };
    // Layout asks the text producer for actual glyph bounds. Other paint
    // outside the box stays unknown until it has its own proven bound.
    let clipped_ink = style.clipping
        || style.text_input
        || matches!(symbol(&leaves.leaf(leaf!("content.text.overflow"))), Some("clip" | "ellipsis"));
    let outside_border =
        matches!(symbol(&leaves.leaf(leaf!("appearance.border.alignment"))), Some("center" | "outside"))
            && [
                leaf!("appearance.border.width.top"),
                leaf!("appearance.border.width.end"),
                leaf!("appearance.border.width.bottom"),
                leaf!("appearance.border.width.start"),
            ]
            .iter()
            .any(|&leaf| length(&leaves.leaf(leaf)).is_some_and(|width| width.px > 0.0));
    style.paint_contained = !outside_border;
    style.text_ink = text && !clipped_ink;
    Some(style)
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
#[derive(Debug, Clone, PartialEq)]
pub struct Visuals {
    pub fill_color: Option<Rgba8>,
    /// Physical radii (top-left, top-right, bottom-right, bottom-left) in px;
    /// PA1's reduction is left to paint.
    pub radii: [f64; 4],
    pub border: Option<Border>,
    pub clipping: bool,
    pub opacity: f64,
}

/// Maps the appearance leaves; `rtl` is the effective direction (logical
/// edges and corners mirror in `rtl`, schema/00 §7.6) and `width`,
/// `height` the laid-out border box (`%` radii use its shorter side, PA1).
pub fn visuals(leaves: &mut dyn Leaves, rtl: bool, width: f64, height: f64) -> Visuals {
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
    let border = if (widths.top > 0.0 || widths.right > 0.0 || widths.bottom > 0.0 || widths.left > 0.0)
        && required(leaves, "appearance.border")
    {
        solid_paint(&leaves.leaf(leaf!("appearance.border.color"))).and_then(|paint| {
            Some(Border {
                widths,
                paint,
                style: match symbol(&leaves.leaf(leaf!("appearance.border.style"))) {
                    Some("dashed") => desen_frame::BorderStyle::Dashed,
                    Some("dotted") => desen_frame::BorderStyle::Dotted,
                    Some("solid") => desen_frame::BorderStyle::Solid,
                    _ => return None,
                },
                placement: match symbol(&leaves.leaf(leaf!("appearance.border.alignment"))) {
                    Some("center") => BorderPlacement::Center,
                    Some("outside") => BorderPlacement::Outside,
                    Some("inside") => BorderPlacement::Inside,
                    _ => return None,
                },
            })
        })
    } else {
        None
    };
    Visuals {
        fill_color: color(&leaves.leaf(leaf!("appearance.fill.color"))),
        radii,
        border,
        clipping: matches!(leaves.leaf(leaf!("appearance.clipping")), Value::Boolean(true))
            || matches!(leaves.leaf(leaf!("scroll.scrollable")), Value::Boolean(true)),
        opacity: number(&leaves.leaf(leaf!("existence.opacity"))).map_or(1.0, |v| v.clamp(0.0, 1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use crate::value::Color;

    /// Leaves from an explicitly authored test presentation.
    fn leaves(values: &[(&str, Value)]) -> impl FnMut(Leaf) -> Value + use<> {
        let map: BTreeMap<String, Value> = crate::test_design::presentation()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .chain(values.iter().map(|(k, v)| (k.to_string(), v.clone())))
            .collect();
        move |leaf: Leaf| map.get(leaf.path()).cloned().unwrap_or(Value::None)
    }

    fn sym(name: &str) -> Value {
        Value::Symbol(Rc::from(name))
    }

    #[test]
    fn absent_properties_add_no_size_or_arrangement() {
        let style = layout_style(&mut |_: Leaf| Value::None, ScrollState::default(), false, true);
        let style = style.unwrap();
        assert_eq!((style.width, style.height), (SizeValue::px(0.0), SizeValue::px(0.0)));
        assert_eq!(style.position, PositionMode::Unspecified);
        assert_eq!(style.flow, Flow::Unspecified);
        assert_eq!(style.padding, Padding::all(0.0));
    }

    #[test]
    fn sticky_projects_the_authored_edges_and_offset() {
        let style = layout_style(
            &mut leaves(&[
                ("geometry.position", sym("sticky")),
                ("geometry.position.sticky.edges", Value::list(vec![sym("bottom"), sym("start")])),
                ("geometry.position.sticky.offset", Value::Number(7.0)),
            ]),
            ScrollState::default(),
            false,
            false,
        )
        .unwrap();
        assert_eq!(
            style.sticky_edges,
            crate::layout::EdgeSet::of(&[crate::layout::Edge::Bottom, crate::layout::Edge::Start])
        );
        assert_eq!(style.sticky_offset, 7.0);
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
        let style = layout_style(&mut toolbar, ScrollState::default(), false, true).unwrap();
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
        let style =
            layout_style(&mut workspace, ScrollState { offset: None, zoom: Some(2.0) }, false, true).unwrap();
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
        let style =
            layout_style(&mut leaves(&[("input.type", sym("line"))]), ScrollState::default(), false, true)
                .unwrap();
        assert!(style.text_input);
        assert_eq!(style.content, Content::Text);
        let label = layout_style(&mut leaves(&[]), ScrollState::default(), true, true).unwrap();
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
