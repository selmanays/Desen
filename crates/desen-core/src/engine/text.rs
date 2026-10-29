//! Resolved `content.text.*` and `input.type` leaves to the paragraph
//! input model (schema/02 TX1–TX11, TX14; schema/03 I1).

use crate::layout::{Direction, Length};
use crate::leaf;
use crate::paint::Paint;
use crate::text::BundledFamily;
use crate::text::paragraph::{
    DecorationLine, Overflow, ParagraphKind, TextAlign, TextSpan, TextStyle, VerticalAlign, Wrapping,
};
use crate::value::{Record, Value};
use desen_frame::Rgba8;
use std::collections::BTreeMap;

use super::style::{Leaves, color, length, solid_paint};

fn symbol(value: &Value) -> Option<&str> {
    match value {
        Value::Symbol(name) => Some(name),
        Value::Asset(asset)
            if asset.kind() == crate::value::AssetKind::Font
                && asset.package().is_some_and(|package| package.starts_with("desen@")) =>
        {
            Some(asset.stem())
        }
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
        secure: false,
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

fn decoration(value: &Value) -> Option<DecorationLine> {
    match symbol(value) {
        Some("underline") => Some(DecorationLine::Underline),
        Some("strikethrough") => Some(DecorationLine::Strikethrough),
        Some("overline") => Some(DecorationLine::Overline),
        _ => None,
    }
}

#[derive(Default)]
struct RunFields {
    family: Option<BundledFamily>,
    weight: Option<f64>,
    italic: Option<bool>,
    size: Option<f64>,
    tracking: Option<Length>,
    fill: Option<Paint>,
    background: Option<Rgba8>,
    decoration: Option<DecorationLine>,
}

impl RunFields {
    fn read(run: &Record, styles: Option<&Record>) -> Self {
        let kind = run.get("kind").and_then(symbol);
        let named = kind.and_then(|kind| styles.and_then(|styles| styles.get(kind))).and_then(|v| match v {
            Value::Record(record) => Some(&**record),
            _ => None,
        });
        let field = |key: &str| {
            run.get(key)
                .filter(|v| !matches!(v, Value::None))
                .or_else(|| named.and_then(|r| r.get(key)).filter(|v| !matches!(v, Value::None)))
        };
        Self {
            family: field("font")
                .and_then(symbol)
                .map(|s| if s == "mono" { BundledFamily::Mono } else { BundledFamily::Sans })
                .or((kind == Some("code")).then_some(BundledFamily::Mono)),
            weight: field("weight").and_then(number).or((kind == Some("bold")).then_some(700.0)),
            italic: field("italic")
                .and_then(|v| match v {
                    Value::Boolean(b) => Some(*b),
                    _ => None,
                })
                .or((kind == Some("italic")).then_some(true)),
            size: field("size").and_then(number),
            tracking: field("tracking").and_then(length),
            fill: field("fill").and_then(solid_paint),
            background: field("background").and_then(color),
            decoration: field("decoration").and_then(decoration).or(match kind {
                Some("link") => Some(DecorationLine::Underline),
                Some("strikethrough") => Some(DecorationLine::Strikethrough),
                _ => None,
            }),
        }
    }
}

#[derive(Default)]
struct RunStack {
    family: BTreeMap<usize, BundledFamily>,
    weight: BTreeMap<usize, f64>,
    italic: BTreeMap<usize, bool>,
    size: BTreeMap<usize, f64>,
    tracking: BTreeMap<usize, Length>,
    fill: BTreeMap<usize, Paint>,
    background: BTreeMap<usize, Rgba8>,
    decoration: BTreeMap<usize, DecorationLine>,
}

fn stack<T: Clone>(values: &mut BTreeMap<usize, T>, index: usize, value: &Option<T>, insert: bool) {
    if insert {
        if let Some(value) = value {
            values.insert(index, value.clone());
        }
    } else {
        values.remove(&index);
    }
}

impl RunStack {
    fn change(&mut self, index: usize, fields: &RunFields, insert: bool) {
        stack(&mut self.family, index, &fields.family, insert);
        stack(&mut self.weight, index, &fields.weight, insert);
        stack(&mut self.italic, index, &fields.italic, insert);
        stack(&mut self.size, index, &fields.size, insert);
        stack(&mut self.tracking, index, &fields.tracking, insert);
        stack(&mut self.fill, index, &fields.fill, insert);
        stack(&mut self.background, index, &fields.background, insert);
        stack(&mut self.decoration, index, &fields.decoration, insert);
    }

    fn span(
        &self,
        start: usize,
        end: usize,
        base: &TextStyle,
        base_decoration: Option<DecorationLine>,
    ) -> TextSpan {
        TextSpan {
            start,
            end,
            style: TextStyle {
                family: self.family.last_key_value().map_or(base.family, |(_, v)| *v),
                weight: self.weight.last_key_value().map_or(base.weight, |(_, v)| *v),
                italic: self.italic.last_key_value().map_or(base.italic, |(_, v)| *v),
                size: self.size.last_key_value().map_or(base.size, |(_, v)| *v),
                tracking: self.tracking.last_key_value().map_or(base.tracking, |(_, v)| *v),
                ..*base
            }
            .sanitized(),
            fill: self.fill.last_key_value().map(|(_, v)| v.clone()),
            background: self.background.last_key_value().map(|(_, v)| *v),
            decoration: self.decoration.last_key_value().map(|(_, v)| *v).or(base_decoration),
        }
    }
}

/// Resolve overlapping runs with one ordered stack per field. Work follows
/// authored boundaries rather than comparing every run with every grapheme.
pub fn text_spans(leaves: &mut dyn Leaves, base: &TextStyle, text: &str) -> Vec<TextSpan> {
    let runs = leaves.leaf(leaf!("content.text.runs"));
    let styles = leaves.leaf(leaf!("content.text.run-styles"));
    let styles = match &styles {
        Value::Record(r) => Some(&**r),
        _ => None,
    };
    let base_decoration = decoration(&leaves.leaf(leaf!("content.text.decoration.line")));
    let Value::List(runs) = runs else { return Vec::new() };
    if runs.is_empty() {
        return Vec::new();
    }
    let count = crate::unicode::graphemes(text).count();
    let mut fields = Vec::new();
    let mut events: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    for run in runs.iter() {
        let Value::Record(run) = run else { continue };
        let index =
            |key| run.get(key).and_then(number).map(|n| n.max(0.0).min(count as f64).floor() as usize);
        let (Some(start), Some(end)) = (index("start"), index("end")) else { continue };
        if start >= end {
            continue;
        }
        let i = fields.len();
        fields.push(RunFields::read(run, styles));
        events.entry(start).or_default().push((i, true));
        events.entry(end).or_default().push((i, false));
    }
    let mut active = RunStack::default();
    let mut previous = 0;
    let mut out = Vec::new();
    for (at, changes) in events {
        if previous < at {
            out.push(active.span(previous, at, base, base_decoration));
        }
        for (i, insert) in changes {
            if let Some(fields) = fields.get(i) {
                active.change(i, fields, insert);
            }
        }
        previous = at;
    }
    if previous < count {
        out.push(active.span(previous, count, base, base_decoration));
    }
    out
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
                secure: false,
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
