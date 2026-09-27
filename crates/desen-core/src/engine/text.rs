//! Resolved `content.text.*` and `input.type` leaves to the paragraph
//! input model (schema/02 TX1–TX11, TX14; schema/03 I1).

use crate::layout::{Direction, Length};
use crate::leaf;
use crate::text::BundledFamily;
use crate::text::paragraph::{Overflow, ParagraphKind, TextAlign, TextStyle, VerticalAlign, Wrapping};
use crate::value::Value;

use super::style::{Leaves, length};

fn symbol(value: &Value) -> Option<&str> {
    match value {
        Value::Symbol(name) => Some(name),
        _ => None,
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(x) if x.is_finite() => Some(*x),
        _ => None,
    }
}

/// The text style of a thing whose effective `layout.direction` is
/// `direction`. Values of the wrong kind take the schema default. Only the
/// engine families are supported: a font other than `mono` shapes as
/// `sans`, the first fallback of TX4.
pub fn text_style(leaves: &mut dyn Leaves, direction: Direction) -> TextStyle {
    let defaults = TextStyle::default();
    let family = match symbol(&leaves.leaf(leaf!("content.text.font"))) {
        Some("mono") => BundledFamily::Mono,
        _ => BundledFamily::Sans,
    };
    let max_lines = number(&leaves.leaf(leaf!("content.text.max-lines")))
        .map(|n| if n >= f64::from(u32::MAX) { u32::MAX } else { n.floor().max(1.0) as u32 });
    let style = TextStyle {
        family,
        weight: number(&leaves.leaf(leaf!("content.text.weight"))).unwrap_or(defaults.weight),
        italic: matches!(leaves.leaf(leaf!("content.text.italic")), Value::Boolean(true)),
        size: number(&leaves.leaf(leaf!("content.text.size"))).unwrap_or(defaults.size),
        line_height: number(&leaves.leaf(leaf!("content.text.line-height"))),
        tracking: length(&leaves.leaf(leaf!("content.text.tracking"))).unwrap_or(Length::ZERO),
        alignment: match symbol(&leaves.leaf(leaf!("content.text.alignment"))) {
            Some("center") => TextAlign::Center,
            Some("end") => TextAlign::End,
            Some("left") => TextAlign::Left,
            Some("right") => TextAlign::Right,
            Some("justify") => TextAlign::Justify,
            _ => TextAlign::Start,
        },
        vertical_alignment: match symbol(&leaves.leaf(leaf!("content.text.vertical-alignment"))) {
            Some("center") => VerticalAlign::Center,
            Some("bottom") => VerticalAlign::Bottom,
            _ => VerticalAlign::Top,
        },
        wrapping: match symbol(&leaves.leaf(leaf!("content.text.wrapping"))) {
            Some("characters") => Wrapping::Characters,
            Some("off") => Wrapping::Off,
            _ => Wrapping::Words,
        },
        max_lines,
        overflow: match symbol(&leaves.leaf(leaf!("content.text.overflow"))) {
            Some("clip") => Overflow::Clip,
            Some("ellipsis") => Overflow::Ellipsis,
            Some("middle-ellipsis") => Overflow::MiddleEllipsis,
            _ => Overflow::Visible,
        },
        direction,
    };
    style.sanitized()
}

/// What a thing's text is: a text input's display text when `input.type`
/// is `line` or `multiline` (I1), `content.text.value` otherwise.
pub fn paragraph_kind(leaves: &mut dyn Leaves) -> ParagraphKind {
    match symbol(&leaves.leaf(leaf!("input.type"))) {
        Some("line") => ParagraphKind::LineInput,
        Some("multiline") => ParagraphKind::MultilineInput,
        _ => ParagraphKind::Text,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::schema::Leaf;

    fn leaves(set: &[(&str, Value)]) -> impl FnMut(Leaf) -> Value + use<> {
        let map: BTreeMap<String, Value> = set.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        move |leaf: Leaf| map.get(leaf.path()).cloned().unwrap_or(Value::None)
    }

    fn sym(name: &str) -> Value {
        Value::Symbol(name.into())
    }

    #[test]
    fn unset_leaves_give_the_schema_defaults() {
        let mut l = leaves(&[]);
        assert_eq!(text_style(&mut l, Direction::Ltr), TextStyle::default());
        assert_eq!(paragraph_kind(&mut l), ParagraphKind::Text);
    }

    #[test]
    fn leaves_map_to_the_style() {
        let mut l = leaves(&[
            ("content.text.font", sym("mono")),
            ("content.text.weight", Value::Number(600.0)),
            ("content.text.italic", Value::Boolean(true)),
            ("content.text.size", Value::Number(12.0)),
            ("content.text.line-height", Value::Number(1.5)),
            ("content.text.tracking", Value::Length { px: 1.0, pct: 2.0 }),
            ("content.text.alignment", sym("justify")),
            ("content.text.vertical-alignment", sym("center")),
            ("content.text.wrapping", sym("characters")),
            ("content.text.max-lines", Value::Number(2.7)),
            ("content.text.overflow", sym("middle-ellipsis")),
            ("input.type", sym("line")),
        ]);
        let style = text_style(&mut l, Direction::Rtl);
        assert_eq!(
            style,
            TextStyle {
                family: BundledFamily::Mono,
                weight: 600.0,
                italic: true,
                size: 12.0,
                line_height: Some(1.5),
                tracking: Length { px: 1.0, percent: 2.0 },
                alignment: TextAlign::Justify,
                vertical_alignment: VerticalAlign::Center,
                wrapping: Wrapping::Characters,
                max_lines: Some(2),
                overflow: Overflow::MiddleEllipsis,
                direction: Direction::Rtl,
            }
        );
        assert_eq!(paragraph_kind(&mut l), ParagraphKind::LineInput);
    }

    #[test]
    fn out_of_range_values_are_brought_into_range() {
        let mut l = leaves(&[
            ("content.text.size", Value::Number(-4.0)),
            ("content.text.weight", Value::Number(5000.0)),
            ("content.text.max-lines", Value::Number(0.0)),
            ("content.text.tracking", Value::Number(3.0)),
            ("content.text.font", Value::Text("mono".into())),
        ]);
        let style = text_style(&mut l, Direction::Ltr);
        assert_eq!((style.size, style.weight, style.max_lines), (0.0, 1000.0, Some(1)));
        assert_eq!(style.tracking, Length::px(3.0));
        assert_eq!(style.family, BundledFamily::Sans);
    }
}
