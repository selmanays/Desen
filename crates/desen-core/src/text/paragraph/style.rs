//! The resolved text style of one paragraph: the `content.text.*` leaves of
//! schema/02 that shape and lay out text, and the paragraph direction.

use super::DecorationLine;
use crate::layout::{Direction, Length};
use crate::paint::Paint;
use crate::text::bundled::BundledFamily;
use desen_frame::Rgba8;

/// A resolved, non-overlapping range in grapheme indices (TX6).
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub style: TextStyle,
    pub fill: Option<Paint>,
    pub background: Option<Rgba8>,
    pub decoration: Option<DecorationLine>,
}

/// `content.text.alignment` (TX8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
    Left,
    Right,
    Justify,
}

/// `content.text.vertical-alignment` (TX11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VerticalAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

/// `content.text.wrapping` (TX9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Wrapping {
    #[default]
    Words,
    Characters,
    Off,
}

/// `content.text.overflow` (TX10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Clip,
    Ellipsis,
    MiddleEllipsis,
}

/// What the paragraph displays (TX14, schema/03 I1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParagraphKind {
    /// `content.text.value` of a thing that is not a text input.
    #[default]
    Text,
    /// The display text of an `input.type: line` input: one line that
    /// scrolls horizontally; `wrapping`, `max-lines` and `overflow` have no
    /// effect.
    LineInput,
    /// The display text of an `input.type: multiline` input: it wraps by
    /// `wrapping` and scrolls vertically; `max-lines` and `overflow` have no
    /// effect.
    MultilineInput,
}

impl ParagraphKind {
    pub fn is_input(self) -> bool {
        !matches!(self, ParagraphKind::Text)
    }
}

/// The text style leaves, resolved. [`TextStyle::sanitized`] brings any
/// value into its schema range, so layout never sees NaN or a negative
/// size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// `input.secure-entry` (I8): one bullet per source grapheme, with
    /// caret offsets still referring to the real text. Placeholders are unmasked.
    pub secure: bool,
    /// The engine family when `package_family` is absent (TX1).
    pub family: BundledFamily,
    /// Actual immutable package family, local to the owning font registry.
    pub package_family: Option<crate::text::PackageFamilyId>,
    /// `content.text.weight`, 1..1000 (TX2).
    pub weight: f64,
    /// `content.text.italic` (TX3).
    pub italic: bool,
    /// `content.text.size` in px, ≥ 0.
    pub size: f64,
    /// `content.text.line-height`: a multiple of `size`; `None` is the face's
    /// natural line height (TX5).
    pub line_height: Option<f64>,
    /// `content.text.tracking`: px plus a percentage of `size` (TX5).
    pub tracking: Length,
    pub alignment: TextAlign,
    pub vertical_alignment: VerticalAlign,
    pub wrapping: Wrapping,
    /// `content.text.max-lines`, ≥ 1.
    pub max_lines: Option<u32>,
    pub overflow: Overflow,
    /// The effective `layout.direction`: the paragraph's base direction
    /// (TX8).
    pub direction: Direction,
}

impl Default for TextStyle {
    /// The schema defaults.
    fn default() -> Self {
        TextStyle {
            secure: false,
            family: BundledFamily::Sans,
            package_family: None,
            weight: 400.0,
            italic: false,
            size: 14.0,
            line_height: None,
            tracking: Length::ZERO,
            alignment: TextAlign::Start,
            vertical_alignment: VerticalAlign::Top,
            wrapping: Wrapping::Words,
            max_lines: None,
            overflow: Overflow::Visible,
            direction: Direction::Ltr,
        }
    }
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

impl TextStyle {
    /// The style with every number in its schema range: weight 1..1000,
    /// size and line height ≥ 0, max-lines ≥ 1, and finite tracking.
    pub fn sanitized(&self) -> TextStyle {
        TextStyle {
            weight: finite_or(self.weight, 400.0).clamp(1.0, 1000.0),
            size: finite_or(self.size, 0.0).max(0.0),
            line_height: self.line_height.filter(|m| m.is_finite()).map(|m| m.max(0.0)),
            tracking: Length {
                px: finite_or(self.tracking.px, 0.0),
                percent: finite_or(self.tracking.percent, 0.0),
            },
            max_lines: self.max_lines.map(|n| n.max(1)),
            ..*self
        }
    }

    /// The style a paragraph of `kind` lays out with: TX14 makes
    /// `max-lines` and `overflow` ineffective on text inputs and `wrapping`
    /// ineffective on a `line` input, which never wraps (I9).
    pub fn effective(&self, kind: ParagraphKind) -> TextStyle {
        let style = self.sanitized();
        match kind {
            ParagraphKind::Text => style,
            ParagraphKind::LineInput => {
                TextStyle { wrapping: Wrapping::Off, max_lines: None, overflow: Overflow::Visible, ..style }
            }
            ParagraphKind::MultilineInput => {
                TextStyle { max_lines: None, overflow: Overflow::Visible, ..style }
            }
        }
    }

    /// The tracking in px added after a grapheme (TX5).
    pub fn tracking_px(&self) -> f64 {
        let px = self.tracking.px + self.tracking.percent / 100.0 * self.size;
        if px.is_finite() { px + 0.0 } else { 0.0 }
    }
}
