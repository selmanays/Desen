//! Resolved `content.text.*` and `input.type` leaves to the paragraph
//! input model (schema/02 TX1–TX11, TX14; schema/03 I1).

use crate::layout::Direction;
use crate::leaf;
use crate::text::BundledFamily;
use crate::text::paragraph::{Overflow, ParagraphKind, TextAlign, TextStyle, VerticalAlign, Wrapping};
use crate::value::Value;

use super::style::{Leaves, length, required};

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
/// `direction`. Incomplete typography has no text projection. Only
/// explicitly selected bundled families are supported by this build.
pub fn text_style(leaves: &mut dyn Leaves, direction: Direction) -> Option<TextStyle> {
    if !required(leaves, "content.text") {
        return None;
    }
    let kind = paragraph_kind(leaves);
    if (!kind.is_input() && !required(leaves, "content.text.value"))
        || (kind == ParagraphKind::MultilineInput && !required(leaves, "input.type"))
    {
        return None;
    }
    let family = match symbol(&leaves.leaf(leaf!("content.text.font"))) {
        Some("mono") => BundledFamily::Mono,
        Some("sans") => BundledFamily::Sans,
        _ => {
            leaves.unsupported("the selected content.text.font; supported families are sans and mono");
            return None;
        }
    };
    let max_lines = number(&leaves.leaf(leaf!("content.text.max-lines")))
        .map(|n| if n >= f64::from(u32::MAX) { u32::MAX } else { n.floor().max(1.0) as u32 });
    let style = TextStyle {
        family,
        weight: number(&leaves.leaf(leaf!("content.text.weight")))?,
        italic: matches!(leaves.leaf(leaf!("content.text.italic")), Value::Boolean(true)),
        size: number(&leaves.leaf(leaf!("content.text.size")))?,
        line_height: number(&leaves.leaf(leaf!("content.text.line-height"))),
        tracking: length(&leaves.leaf(leaf!("content.text.tracking"))).unwrap_or(crate::layout::Length::ZERO),
        alignment: match symbol(&leaves.leaf(leaf!("content.text.alignment"))) {
            Some("center") => TextAlign::Center,
            Some("end") => TextAlign::End,
            Some("left") => TextAlign::Left,
            Some("right") => TextAlign::Right,
            Some("justify") => TextAlign::Justify,
            Some("start") => TextAlign::Start,
            _ => return None,
        },
        vertical_alignment: match symbol(&leaves.leaf(leaf!("content.text.vertical-alignment"))) {
            Some("center") => VerticalAlign::Center,
            Some("bottom") => VerticalAlign::Bottom,
            Some("top") => VerticalAlign::Top,
            _ => return None,
        },
        // A line input cannot wrap; input overflow is handled by its scroll model.
        wrapping: if kind == ParagraphKind::LineInput {
            Wrapping::Off
        } else {
            match symbol(&leaves.leaf(leaf!("content.text.wrapping"))) {
                Some("characters") => Wrapping::Characters,
                Some("off") => Wrapping::Off,
                Some("words") => Wrapping::Words,
                _ => return None,
            }
        },
        max_lines,
        overflow: if kind.is_input() {
            Overflow::Visible
        } else {
            match symbol(&leaves.leaf(leaf!("content.text.overflow"))) {
                Some("clip") => Overflow::Clip,
                Some("ellipsis") => Overflow::Ellipsis,
                Some("middle-ellipsis") => Overflow::MiddleEllipsis,
                Some("visible") => Overflow::Visible,
                _ => return None,
            }
        },
        direction,
    };
    Some(style.sanitized())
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
    use crate::layout::Length;
    use crate::schema::Leaf;

    fn leaves(set: &[(&str, Value)]) -> impl FnMut(Leaf) -> Value + use<> {
        let map: BTreeMap<String, Value> = crate::test_design::presentation()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .chain(set.iter().map(|(k, v)| (k.to_string(), v.clone())))
            .collect();
        move |leaf: Leaf| map.get(leaf.path()).cloned().unwrap_or(Value::None)
    }

    fn sym(name: &str) -> Value {
        Value::Symbol(name.into())
    }

    #[test]
    fn unset_leaves_do_not_make_typography() {
        let mut l = |_: Leaf| Value::None;
        assert_eq!(text_style(&mut l, Direction::Ltr), None);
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
        let style = text_style(&mut l, Direction::Rtl).unwrap();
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
                wrapping: Wrapping::Off,
                max_lines: Some(2),
                overflow: Overflow::Visible,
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
            ("content.text.font", sym("sans")),
        ]);
        let style = text_style(&mut l, Direction::Ltr).unwrap();
        assert_eq!((style.size, style.weight, style.max_lines), (0.0, 1000.0, Some(1)));
        assert_eq!(style.tracking, Length::px(3.0));
        assert_eq!(style.family, BundledFamily::Sans);
    }
}
