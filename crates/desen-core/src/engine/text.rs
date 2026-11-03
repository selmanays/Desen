//! Resolved `content.text.*` and `input.type` leaves to the paragraph
//! input model (schema/02 TX1–TX11, TX14; schema/03 I1).

use crate::eval::{EvalError, EvalResult};
use crate::layout::{Direction, Length};
use crate::leaf;
use crate::paint::Paint;
use crate::text::paragraph::{
    DecorationLine, Overflow, ParagraphKind, TextAlign, TextSpan, TextStyle, VerticalAlign, Wrapping,
};
use crate::text::{BundledFamily, FontRegistry, PackageFamilyId};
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

/// General native family resolution. Bound package assets use their defining
/// identity, never the caller alias or a host/font spelling fallback.
pub(super) fn resolve_font(
    fonts: &FontRegistry,
    value: &Value,
) -> EvalResult<(BundledFamily, Option<PackageFamilyId>)> {
    let engine = |name: &str| match name {
        "sans" => Some(BundledFamily::Sans),
        "mono" => Some(BundledFamily::Mono),
        "emoji" => Some(BundledFamily::Emoji),
        _ => None,
    };
    match value {
        Value::Asset(asset) => {
            let (major, minor, patch) = super::load::ENGINE_VERSION;
            let builtin = format!("desen@{major}.{minor}.{patch}");
            if asset.kind() != crate::value::AssetKind::Font || !asset.is_bound() {
                return Err(EvalError::new("R7006", "The native font must be an exact bound font asset."));
            }
            if asset.package() == Some(builtin.as_str()) {
                return engine(asset.stem()).map(|family| (family, None)).ok_or_else(|| {
                    EvalError::new("R7005", "The requested engine font family is unavailable.")
                });
            }
            fonts.package_family(asset).map(|family| (BundledFamily::Sans, Some(family))).ok_or_else(|| {
                EvalError::new("R7005", "The requested package font's verified bytes are unavailable.")
            })
        }
        Value::Symbol(name) => engine(name)
            .map(|family| (family, None))
            .ok_or_else(|| EvalError::new("R7005", "An unbound package font cannot be rendered.")),
        // Incorrect leaf kinds use the existing schema-default boundary. A
        // checked authored font is always a bound AssetRef, never this arm.
        _ => Ok((BundledFamily::Sans, None)),
    }
}

/// Resolved layout and shape input for every actual native text owner.
pub fn text_style(
    leaves: &mut dyn Leaves,
    direction: Direction,
    fonts: &FontRegistry,
) -> EvalResult<TextStyle> {
    let defaults = TextStyle::default();
    let (family, package_family) = resolve_font(fonts, &leaves.leaf(leaf!("content.text.font")))?;
    let max_lines = number(&leaves.leaf(leaf!("content.text.max-lines")))
        .map(|n| if n >= f64::from(u32::MAX) { u32::MAX } else { n.floor().max(1.0) as u32 });
    let style = TextStyle {
        secure: false,
        family,
        package_family,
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
    Ok(style.sanitized())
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
    family: Option<(BundledFamily, Option<PackageFamilyId>)>,
    weight: Option<f64>,
    italic: Option<bool>,
    size: Option<f64>,
    tracking: Option<Length>,
    fill: Option<Paint>,
    background: Option<Rgba8>,
    decoration: Option<DecorationLine>,
}

impl RunFields {
    fn read(run: &Record, styles: Option<&Record>, fonts: &FontRegistry) -> EvalResult<Self> {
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
        Ok(Self {
            family: field("font")
                .map(|value| resolve_font(fonts, value))
                .transpose()?
                .or((kind == Some("code")).then_some((BundledFamily::Mono, None))),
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
        })
    }
}

#[derive(Default)]
struct RunStack {
    family: BTreeMap<usize, (BundledFamily, Option<PackageFamilyId>)>,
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
                family: self.family.last_key_value().map_or(base.family, |(_, v)| v.0),
                package_family: self.family.last_key_value().map_or(base.package_family, |(_, v)| v.1),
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
pub fn text_spans(
    leaves: &mut dyn Leaves,
    base: &TextStyle,
    text: &str,
    fonts: &FontRegistry,
) -> EvalResult<Vec<TextSpan>> {
    let runs = leaves.leaf(leaf!("content.text.runs"));
    let styles = leaves.leaf(leaf!("content.text.run-styles"));
    let styles = match &styles {
        Value::Record(r) => Some(&**r),
        _ => None,
    };
    let base_decoration = decoration(&leaves.leaf(leaf!("content.text.decoration.line")));
    let Value::List(runs) = runs else { return Ok(Vec::new()) };
    if runs.is_empty() {
        return Ok(Vec::new());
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
        fields.push(RunFields::read(run, styles, fonts)?);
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
    Ok(out)
}

/// A mounted display, not another source or world. Its geometry is the
/// NativeGeometry capsule already owned by NativeValues.
#[derive(Debug)]
pub(super) struct CapturedText {
    pub display: Option<std::rc::Rc<str>>,
    pub kind: ParagraphKind,
    pub placeholder: bool,
    pub secure: bool,
    pub shown: bool,
}
impl CapturedText {
    pub(super) fn wanted(&self, targets: &[(crate::schema::Leaf, Value)]) -> bool {
        self.shown || targets.iter().any(|(leaf, _)| leaf.path().starts_with("content.text."))
    }
    #[cfg(test)]
    pub(super) fn shared_heap(
        value: &std::rc::Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                std::rc::Rc::as_ptr(value) as usize,
                std::rc::Rc::strong_count(value),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| header + value.display.as_ref().map_or(0, |text| count.text(text, seen)))
    }
}

fn native_ink(value: &Value) -> Rgba8 {
    color(value)
        .or_else(|| match solid_paint(value) {
            Some(Paint::Gradient(gradient)) => gradient.stops.first().map(|stop| stop.color),
            _ => None,
        })
        .unwrap_or(Rgba8::new(0, 0, 0, 255))
}
pub(super) fn caret_width(leaves: &mut dyn Leaves) -> f64 {
    number(&leaves.leaf(leaf!("input.caret.width"))).unwrap_or(2.0).max(0.0)
}
pub(super) fn caret_color(leaves: &mut dyn Leaves) -> Rgba8 {
    let value = leaves.leaf(leaf!("input.caret.color"));
    color(&value).unwrap_or_else(|| native_ink(&leaves.leaf(leaf!("content.text.fill"))))
}
fn half_paint(mut paint: Paint) -> Paint {
    match &mut paint {
        Paint::Solid(color) => color.a /= 2,
        Paint::Gradient(gradient) => {
            for stop in &mut gradient.stops {
                stop.color.a /= 2;
            }
        }
    }
    paint
}
/// The same actual text paint inputs for mounted and frozen glyph production.
#[derive(Debug)]
pub(super) struct TextPaintStyle {
    pub ink: Rgba8,
    pub selection_color: Rgba8,
    run_paint: Paint,
    base_decoration: Option<DecorationLine>,
    decoration_color: Option<Rgba8>,
    decoration_thickness: Option<f64>,
    pub stroke: Option<crate::paint::TextStroke>,
}
impl TextPaintStyle {
    pub(super) fn read(leaves: &mut dyn Leaves, placeholder: bool) -> Self {
        let fill = leaves.leaf(leaf!("content.text.fill"));
        let ink = native_ink(&fill);
        let base = solid_paint(&fill).unwrap_or(Paint::Solid(ink));
        let run_paint = if placeholder {
            solid_paint(&leaves.leaf(leaf!("input.placeholder-fill"))).unwrap_or_else(|| half_paint(base))
        } else {
            leaves.consumes(leaf!("input.placeholder-fill"));
            base
        };
        let selection_color = color(&leaves.leaf(leaf!("content.text.selection.color")))
            .unwrap_or(Rgba8::new(13, 153, 255, 64));
        let base_decoration = decoration(&leaves.leaf(leaf!("content.text.decoration.line")));
        let decoration_color = color(&leaves.leaf(leaf!("content.text.decoration.color")));
        let decoration_thickness =
            length(&leaves.leaf(leaf!("content.text.decoration.thickness"))).map(|l| l.px.max(0.0));
        let stroke_width = number(&leaves.leaf(leaf!("content.text.stroke.width"))).unwrap_or(0.0).max(0.0);
        let stroke = if stroke_width > 0.0 {
            Some(crate::paint::TextStroke {
                width: stroke_width,
                paint: solid_paint(&leaves.leaf(leaf!("content.text.stroke.color")))
                    .unwrap_or(Paint::Solid(Rgba8::new(0, 0, 0, 255))),
            })
        } else {
            leaves.consumes(leaf!("content.text.stroke.color"));
            None
        };
        Self {
            ink,
            selection_color,
            run_paint,
            base_decoration,
            decoration_color,
            decoration_thickness,
            stroke,
        }
    }
}

pub(super) struct GlyphPaint {
    pub glyphs: Vec<crate::paint::Glyph>,
    pub lines: Vec<crate::text::paragraph::GlyphLine>,
    pub backgrounds: Vec<crate::paint::Highlight>,
    pub decorations: Vec<Vec<crate::paint::Decoration>>,
    pub paints: Vec<Paint>,
    pub stroke: Option<crate::paint::TextStroke>,
}
impl GlyphPaint {
    pub(super) fn runs(&self) -> Vec<crate::paint::TextRun<'_>> {
        self.lines
            .iter()
            .zip(&self.decorations)
            .zip(&self.paints)
            .map(|((line, decorations), paint)| crate::paint::TextRun {
                size: line.size,
                baseline: line.baseline,
                paint: paint.clone(),
                stroke: self.stroke.clone(),
                glyphs: self.glyphs.get(line.glyphs.clone()).unwrap_or_default(),
                decorations,
            })
            .collect()
    }
}

/// Shared native glyph/decorations producer; inputs are the ordinary paragraph.
pub(super) fn paint_glyphs(
    paragraph: &crate::text::paragraph::Paragraph,
    origin: crate::paint::Point64,
    style: &TextPaintStyle,
) -> GlyphPaint {
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    paragraph.write_glyphs(origin, &mut glyphs, &mut lines);
    let mut backgrounds = Vec::new();
    let mut decorations = Vec::new();
    let mut paints = Vec::new();
    for line in &lines {
        let range = line.span.and_then(|i| paragraph.spans().get(i));
        let fill = range.and_then(|s| s.fill.as_ref()).cloned().unwrap_or_else(|| style.run_paint.clone());
        let ink = match &fill {
            Paint::Solid(c) => *c,
            Paint::Gradient(g) => g.stops.first().map_or(style.ink, |s| s.color),
        };
        let mut underlines = Vec::new();
        if let Some(kind) = range.and_then(|s| s.decoration).or(style.base_decoration) {
            let mut geometry = Vec::new();
            paragraph.glyph_decorations(line, kind, &mut geometry);
            underlines.extend(geometry.into_iter().map(|span| crate::paint::Decoration {
                x: span.x + origin.x,
                width: span.width,
                offset: span.offset,
                thickness: style.decoration_thickness.unwrap_or(span.thickness),
                color: style.decoration_color.unwrap_or(ink),
            }));
        }
        if let Some(color) = range.and_then(|s| s.background) {
            let mut rect = line.bounds;
            rect.x += origin.x;
            rect.y += origin.y;
            backgrounds.push(crate::paint::Highlight { rect, color });
        }
        paints.push(fill);
        decorations.push(underlines);
    }
    GlyphPaint { glyphs, lines, backgrounds, decorations, paints, stroke: style.stroke.clone() }
}

pub(super) struct ResolvedText {
    pub text: std::rc::Rc<str>,
    pub style: TextStyle,
    pub spans: Vec<TextSpan>,
    pub kind: ParagraphKind,
    pub paint: TextPaintStyle,
    pub content: crate::paint::Rect64,
}
/// This is also used as frozen target admission: only leaves read by the
/// genuine native text owner are admitted, never an arbitrary prefix.
pub(super) fn resolve_native(
    leaves: &mut dyn Leaves,
    direction: Direction,
    display: &CapturedText,
    content: crate::paint::Rect64,
    fonts: &FontRegistry,
) -> crate::eval::EvalResult<ResolvedText> {
    let value = leaves.leaf(leaf!("content.text.value"));
    let kind = display.kind;
    let text = if kind.is_input() {
        display.display.clone().ok_or_else(|| {
            crate::eval::EvalError::not_implemented("Capturing an unavailable native input display")
        })?
    } else {
        match value {
            Value::Text(text) => text,
            _ => return Err(crate::eval::EvalError::new("R7006", "The frozen text input is not text.")),
        }
    };
    let mut style = text_style(leaves, direction, fonts)?;
    style.secure = display.secure;
    let spans = text_spans(leaves, &style, &text, fonts)?;
    let paint = TextPaintStyle::read(leaves, display.placeholder);
    Ok(ResolvedText { text, style, spans, kind, paint, content })
}

/// A failed paragraph is reported without replacing authored source or glyphs.
pub(super) fn shaping_failure(error: crate::text::FontError) -> crate::eval::EvalError {
    crate::eval::EvalError::new("R7215", format!("Font shaping could not complete: {error}."))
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
        assert_eq!(
            text_style(&mut l, Direction::Ltr, &FontRegistry::bundled().unwrap()).unwrap(),
            TextStyle::default()
        );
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
        let style = text_style(&mut l, Direction::Rtl, &FontRegistry::bundled().unwrap()).unwrap();
        assert_eq!(
            style,
            TextStyle {
                secure: false,
                family: BundledFamily::Mono,
                package_family: None,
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
        let style = text_style(&mut l, Direction::Ltr, &FontRegistry::bundled().unwrap()).unwrap();
        assert_eq!((style.size, style.weight, style.max_lines), (0.0, 1000.0, Some(1)));
        assert_eq!(style.tracking, Length::px(3.0));
        assert_eq!(style.family, BundledFamily::Sans);
    }
}
