//! The DTCG Color module (2025.10): the `color` value, its color spaces and
//! their component ranges (§4.1, §4.2), and its one reading into Desen's
//! 8-bit sRGB `color` (02 §8.10).
//!
//! Only `srgb` reads into Desen. Each channel, and alpha, becomes
//! `round_half_away(c × 255)`: the rounding of every color result (05
//! §2.1). A channel is exact when that 8-bit value divided by 255, in
//! binary64, is the component itself, which is the number an export writes
//! back; a channel that is not, or a `hex` naming another color, is a D4610
//! warning. Every other color space, a `none` component and a part taken by
//! a reference are D4607 refusals that name what they meet: there is no
//! conversion and no gamut mapping (§5 is non-normative), so no color is
//! invented.

use super::{Decoded, Expect, Finding, Located, Part, ROUNDED, UNREPRESENTED_VALUE, VALUE, part};
use crate::base::json::{Json, Span};
use crate::base::math::round_half_away;
use crate::base::number::format_number;
use crate::binding::tree::{JsonKind, JsonNode};
use crate::value::Color;

/// The color spaces of Color §4.2, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorSpace {
    Srgb,
    SrgbLinear,
    Hsl,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
    DisplayP3,
    A98Rgb,
    ProphotoRgb,
    Rec2020,
    XyzD65,
    XyzD50,
}

impl ColorSpace {
    pub const ALL: [ColorSpace; 14] = [
        ColorSpace::Srgb,
        ColorSpace::SrgbLinear,
        ColorSpace::Hsl,
        ColorSpace::Hwb,
        ColorSpace::Lab,
        ColorSpace::Lch,
        ColorSpace::Oklab,
        ColorSpace::Oklch,
        ColorSpace::DisplayP3,
        ColorSpace::A98Rgb,
        ColorSpace::ProphotoRgb,
        ColorSpace::Rec2020,
        ColorSpace::XyzD65,
        ColorSpace::XyzD50,
    ];

    /// The identifier of `colorSpace`.
    pub fn name(self) -> &'static str {
        match self {
            ColorSpace::Srgb => "srgb",
            ColorSpace::SrgbLinear => "srgb-linear",
            ColorSpace::Hsl => "hsl",
            ColorSpace::Hwb => "hwb",
            ColorSpace::Lab => "lab",
            ColorSpace::Lch => "lch",
            ColorSpace::Oklab => "oklab",
            ColorSpace::Oklch => "oklch",
            ColorSpace::DisplayP3 => "display-p3",
            ColorSpace::A98Rgb => "a98-rgb",
            ColorSpace::ProphotoRgb => "prophoto-rgb",
            ColorSpace::Rec2020 => "rec2020",
            ColorSpace::XyzD65 => "xyz-d65",
            ColorSpace::XyzD50 => "xyz-d50",
        }
    }

    /// The space an identifier names; identifiers are exact.
    pub fn from_name(name: &str) -> Option<ColorSpace> {
        ColorSpace::ALL.into_iter().find(|space| space.name() == name)
    }

    /// The range of each of the three components, in order (§4.2 table).
    pub fn ranges(self) -> [Range; 3] {
        const UNIT: Range = Range { min: Some(0.0), max: Some(1.0), max_exclusive: false };
        const PERCENT: Range = Range { min: Some(0.0), max: Some(100.0), max_exclusive: false };
        const HUE: Range = Range { min: Some(0.0), max: Some(360.0), max_exclusive: true };
        const SIGNED: Range = Range { min: None, max: None, max_exclusive: false };
        const CHROMA: Range = Range { min: Some(0.0), max: None, max_exclusive: false };
        match self {
            ColorSpace::Srgb
            | ColorSpace::SrgbLinear
            | ColorSpace::DisplayP3
            | ColorSpace::A98Rgb
            | ColorSpace::ProphotoRgb
            | ColorSpace::Rec2020
            | ColorSpace::XyzD65
            | ColorSpace::XyzD50 => [UNIT; 3],
            ColorSpace::Hsl | ColorSpace::Hwb => [HUE, PERCENT, PERCENT],
            ColorSpace::Lab => [PERCENT, SIGNED, SIGNED],
            ColorSpace::Lch => [PERCENT, CHROMA, HUE],
            ColorSpace::Oklab => [UNIT, SIGNED, SIGNED],
            ColorSpace::Oklch => [UNIT, CHROMA, HUE],
        }
    }
}

/// The range of a component: bounds that may be open, and a top that hue
/// excludes (`0` to less than `360`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub max_exclusive: bool,
}

impl Range {
    pub fn contains(&self, x: f64) -> bool {
        let above = self.min.is_none_or(|min| x >= min);
        let below = self.max.is_none_or(|max| if self.max_exclusive { x < max } else { x <= max });
        above && below
    }

    fn describe(&self) -> String {
        match (self.min, self.max) {
            (Some(min), Some(max)) if self.max_exclusive => {
                format!("{} to less than {}", format_number(min), format_number(max))
            }
            (Some(min), Some(max)) => format!("{} to {}", format_number(min), format_number(max)),
            (Some(min), None) => format!("{} or more", format_number(min)),
            (None, Some(max)) => format!("at most {}", format_number(max)),
            (None, None) => "any number".to_string(),
        }
    }
}

/// A component: a number, or `none`, which is not applicable or not
/// specified and differs from `0` (§4.1.1.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Component {
    Number(f64),
    None,
}

/// A color `$value` (§4.1). A part may be a `$ref` (Format §7.3.1).
#[derive(Debug, Clone, PartialEq)]
pub struct ColorValue {
    pub space: Part<Located<ColorSpace>>,
    /// Always three: every space of §4.2 has three components.
    pub components: Vec<Part<Located<Component>>>,
    /// Absent means `1`, fully opaque (§4.1).
    pub alpha: Option<Part<Located<f64>>>,
    /// The 6-digit fallback; never read for the color itself.
    pub hex: Option<Part<Located<[u8; 3]>>>,
    pub span: Span,
}

/// Reads a color `$value`: an object with `colorSpace` and `components`,
/// and optional `alpha` and `hex`, nothing else. A component is checked
/// against its space's range when the space is written; a `$ref` part is
/// checked once the document is known (D4603, references D4604).
pub fn decode(node: &JsonNode, out: &mut Decoded) -> Option<ColorValue> {
    let Some(members) = node.members() else {
        out.refuse(VALUE, "A color is an object with `colorSpace` and `components` (Color §4.1).", node.span);
        return None;
    };
    let before = out.findings.len();
    for member in members {
        if !matches!(member.name.as_str(), "colorSpace" | "components" | "alpha" | "hex") {
            out.refuse(VALUE, format!("`{}` is not a property of a color.", member.name), member.name_span);
        }
    }
    let (Some(space_node), Some(components_node)) = (node.get("colorSpace"), node.get("components")) else {
        out.refuse(VALUE, "A color has `colorSpace` and `components` (Color §4.1).", node.span);
        return None;
    };
    let space = part(space_node, Expect::Literal("a color space", is_space), false, out, |n, out| {
        match n.as_str().and_then(ColorSpace::from_name) {
            Some(space) => Some(Located { value: space, span: n.span }),
            None => {
                out.refuse(VALUE, "`colorSpace` is one of the color spaces of Color §4.2.", n.span);
                None
            }
        }
    });
    let ranges = space.as_ref().and_then(Part::literal).map(|space| space.value.ranges());
    let mut components = Vec::new();
    match components_node.items() {
        Some(items) if items.len() == 3 => {
            for (index, item) in items.iter().enumerate() {
                let range = ranges.and_then(|ranges| ranges.get(index).copied());
                let expect = Expect::Literal("a number or `none`", is_component);
                components.extend(part(item, expect, false, out, |n, out| component(n, range, out)));
            }
        }
        _ => out.refuse(
            VALUE,
            "`components` is a list of three numbers or `none` (Color §4.2).",
            components_node.span,
        ),
    }
    let alpha = node.get("alpha").and_then(|n| {
        part(n, Expect::Literal("a number from 0 to 1", is_alpha), false, out, |n, out| match n.kind {
            JsonKind::Number(x) if (0.0..=1.0).contains(&x) => Some(Located { value: x, span: n.span }),
            _ => {
                out.refuse(VALUE, "`alpha` is a number from 0 to 1 (Color §4.1).", n.span);
                None
            }
        })
    });
    let hex = node.get("hex").and_then(|n| {
        part(n, Expect::Literal("a 6-digit hex color", is_hex), false, out, |n, out| {
            match n.as_str().and_then(parse_hex) {
                Some(rgb) => Some(Located { value: rgb, span: n.span }),
                None => {
                    out.refuse(VALUE, "`hex` is a 6-digit CSS hex color, `#RRGGBB` (Color §4.1).", n.span);
                    None
                }
            }
        })
    });
    if out.findings.len() > before {
        return None;
    }
    Some(ColorValue { space: space?, components, alpha, hex, span: node.span })
}

fn component(node: &JsonNode, range: Option<Range>, out: &mut Decoded) -> Option<Located<Component>> {
    match &node.kind {
        JsonKind::Number(x) => {
            if let Some(range) = range.filter(|range| !range.contains(*x)) {
                out.refuse(
                    VALUE,
                    format!(
                        "{} is outside this component's range, {} (Color §4.2).",
                        format_number(*x),
                        range.describe()
                    ),
                    node.span,
                );
                return None;
            }
            Some(Located { value: Component::Number(*x), span: node.span })
        }
        JsonKind::String(text) if text == "none" => Some(Located { value: Component::None, span: node.span }),
        _ => {
            out.refuse(VALUE, "A component is a number or `none` (Color §4.1).", node.span);
            None
        }
    }
}

fn is_space(node: &JsonNode) -> bool {
    node.as_str().and_then(ColorSpace::from_name).is_some()
}

fn is_component(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::Number(_)) || node.as_str() == Some("none")
}

fn is_alpha(node: &JsonNode) -> bool {
    matches!(node.kind, JsonKind::Number(x) if (0.0..=1.0).contains(&x))
}

fn is_hex(node: &JsonNode) -> bool {
    node.as_str().and_then(parse_hex).is_some()
}

/// `#RRGGBB` in either case: CSS hex digits are case-insensitive.
pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits =
        text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let byte = |i: usize| digits.get(i..i + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The 8-bit channel of a component from 0 to 1, `round_half_away(c ×
/// 255)`, and whether it is exact: the channel over 255, in binary64, is
/// `c` again. Every channel's own text, `format_number(q / 255)`, is
/// exact, so an export reads back unchanged.
pub fn channel(c: f64) -> (u8, bool) {
    let q = round_half_away(c * 255.0).clamp(0.0, 255.0);
    (q as u8, q / 255.0 == c)
}

/// The Desen `color` of a decoded value, with its D4610 warnings, or the
/// D4607 refusal of a value Desen does not represent: a space other than
/// `srgb`, a `none` component, or a space, component or alpha taken by a
/// reference (Desen keeps references to whole tokens only). A referenced
/// `hex` is a fallback the color does not need and is not read.
pub fn to_srgb8(value: &ColorValue) -> Result<(Color, Vec<Finding>), Finding> {
    let space = match &value.space {
        Part::Literal(space) => space,
        Part::Reference(reference) => return Err(by_reference("color space", reference.span())),
    };
    if space.value != ColorSpace::Srgb {
        return Err(Finding::new(
            UNREPRESENTED_VALUE,
            format!(
                "A `{}` color has no Desen form: Desen colors are 8-bit sRGB, and no color space is converted.",
                space.value.name()
            ),
            space.span,
        ));
    }
    let mut warnings = Vec::new();
    let mut quantize = |x: f64, span: Span, what: &str| {
        let (q, exact) = channel(x);
        if !exact {
            warnings.push(Finding::new(
                ROUNDED,
                format!(
                    "The {what} {} is not an 8-bit value: it is read as {q}/255, {}.",
                    format_number(x),
                    format_number(f64::from(q) / 255.0)
                ),
                span,
            ));
        }
        q
    };
    let mut rgb = Vec::with_capacity(3);
    for component in &value.components {
        match component {
            Part::Literal(Located { value: Component::Number(x), span }) => {
                rgb.push(quantize(*x, *span, "component"))
            }
            Part::Literal(Located { value: Component::None, span }) => {
                return Err(Finding::new(
                    UNREPRESENTED_VALUE,
                    "A `none` component has no Desen form: every sRGB channel is a number.",
                    *span,
                ));
            }
            Part::Reference(reference) => return Err(by_reference("component", reference.span())),
        }
    }
    let &[r, g, b] = rgb.as_slice() else {
        return Err(Finding::new(VALUE, "An sRGB color has three components.", value.span));
    };
    let a = match &value.alpha {
        None => 255,
        Some(Part::Literal(alpha)) => quantize(alpha.value, alpha.span, "alpha"),
        Some(Part::Reference(reference)) => return Err(by_reference("alpha", reference.span())),
    };
    if let Some(Part::Literal(hex)) = &value.hex
        && hex.value != [r, g, b]
    {
        let [hr, hg, hb] = hex.value;
        warnings.push(Finding::new(
                ROUNDED,
                format!(
                    "`hex` #{hr:02X}{hg:02X}{hb:02X} names another color than the components, #{r:02X}{g:02X}{b:02X}, which are read."
                ),
                hex.span,
            ));
    }
    Ok((Color { r, g, b, a }, warnings))
}

fn by_reference(what: &str, span: Span) -> Finding {
    Finding::new(
        UNREPRESENTED_VALUE,
        format!("A {what} taken by a reference has no Desen form: Desen references whole tokens only."),
        span,
    )
}

/// The DTCG value of a Desen color: `srgb` components `channel / 255`,
/// `alpha` only when it is not 255, and the `hex` fallback in upper case as
/// Desen writes colors (04 §10). [`to_srgb8`] reads it back unchanged and
/// without a warning.
pub fn to_json(color: Color) -> Json {
    let unit = |c: u8| Json::Number(f64::from(c) / 255.0);
    let mut members = vec![
        ("colorSpace".to_string(), Json::String("srgb".to_string())),
        ("components".to_string(), Json::Array(vec![unit(color.r), unit(color.g), unit(color.b)])),
    ];
    if color.a != 255 {
        members.push(("alpha".to_string(), unit(color.a)));
    }
    let hex = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
    members.push(("hex".to_string(), Json::String(hex)));
    Json::Object(members)
}
