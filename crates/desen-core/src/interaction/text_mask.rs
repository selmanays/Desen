//! The schema03 mask grammar, shared by editing and native validation.
use super::{Segmenter, next_grapheme};
use crate::unicode::{GeneralCategory, general_category};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Digit,
    Letter,
    Grapheme,
    Literal(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mask {
    source: String,
    parts: Vec<Part>,
}

impl Part {
    fn accepts(&self, text: &str) -> bool {
        let Some(first) = text.chars().next() else { return false };
        match self {
            Self::Digit => general_category(first) == GeneralCategory::Nd,
            Self::Letter => matches!(
                general_category(first),
                GeneralCategory::Lu
                    | GeneralCategory::Ll
                    | GeneralCategory::Lt
                    | GeneralCategory::Lm
                    | GeneralCategory::Lo
            ),
            Self::Grapheme => true,
            Self::Literal(_) => false,
        }
    }
}

impl Mask {
    pub(crate) fn parse(source: &str) -> Option<Self> {
        let mut parts = Vec::new();
        let mut chars = source.chars();
        while let Some(c) = chars.next() {
            parts.push(match c {
                '#' => Part::Digit,
                'A' => Part::Letter,
                '*' => Part::Grapheme,
                '\\' => Part::Literal(chars.next()?),
                c => Part::Literal(c),
            });
        }
        Some(Self { source: source.to_owned(), parts })
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    pub(crate) fn complete(&self, value: &str, seg: &impl Segmenter) -> bool {
        let mut at = 0;
        for part in &self.parts {
            match part {
                Part::Literal(c) => {
                    if !value[at..].starts_with(*c) {
                        return false;
                    }
                    at += c.len_utf8();
                }
                slot => {
                    if at == value.len() {
                        return false;
                    }
                    let end = next_grapheme(seg, value, at);
                    if !slot.accepts(&value[at..end]) {
                        return false;
                    }
                    at = end;
                }
            }
        }
        at == value.len()
    }

    /// Emit slots and authored literals, retaining actual grapheme boundaries.
    /// Both replacement endpoints are mapped so max-length can truncate only
    /// the inserted segment, rather than the old prefix or suffix.
    pub(crate) fn format(
        &self,
        value: &str,
        start: usize,
        caret: usize,
        seg: &impl Segmenter,
    ) -> (String, usize, usize) {
        if value.is_empty() {
            return (String::new(), 0, 0);
        }
        let mut out = String::new();
        let mut at = 0;
        let mut from = 0;
        let mut focus = 0;
        let mut filled = false;
        let has_slots = self.parts.iter().any(|part| !matches!(part, Part::Literal(_)));
        for part in &self.parts {
            match part {
                Part::Literal(c) => {
                    if at == value.len() && !filled {
                        break;
                    }
                    out.push(*c);
                    if value[at..].starts_with(*c) {
                        at += c.len_utf8();
                    }
                }
                slot => {
                    let mut found = None;
                    while at < value.len() {
                        let end = next_grapheme(seg, value, at);
                        if slot.accepts(&value[at..end]) {
                            found = Some(end);
                            break;
                        }
                        at = end;
                    }
                    let Some(end) = found else { break };
                    out.push_str(&value[at..end]);
                    at = end;
                    filled = true;
                }
            }
            if at <= start {
                from = out.len();
            }
            if at <= caret {
                focus = out.len();
            }
        }
        if has_slots && !filled {
            return (String::new(), 0, 0);
        }
        (out, from, focus)
    }

    /// A generated literal has no independent editable value. At a collapsed
    /// caret, deletion continues to the adjacent populated slot in its direction.
    pub(crate) fn deletion(
        &self,
        value: &str,
        from: usize,
        to: usize,
        forward: bool,
        seg: &impl Segmenter,
    ) -> (usize, usize) {
        let mut at = 0;
        let mut slots = Vec::new();
        for part in &self.parts {
            if at >= value.len() {
                break;
            }
            match part {
                Part::Literal(c) => {
                    if !value[at..].starts_with(*c) {
                        return (from, to);
                    }
                    at += c.len_utf8();
                }
                slot => {
                    let end = next_grapheme(seg, value, at);
                    if !slot.accepts(&value[at..end]) {
                        return (from, to);
                    }
                    slots.push((at, end));
                    at = end;
                }
            }
        }
        if slots.iter().any(|&(a, b)| a < to && b > from) {
            return (from, to);
        }
        if forward {
            slots.into_iter().find(|&(a, _)| a >= to).map_or((from, to), |(_, b)| (from, b))
        } else {
            slots.into_iter().rev().find(|&(_, b)| b <= from).map_or((from, to), |(a, _)| (a, to))
        }
    }
}
