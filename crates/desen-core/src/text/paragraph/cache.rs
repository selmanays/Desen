//! [`ShapeCache`]: shaped texts kept by content, so a text shown again in
//! the same shaping style, such as a remounted or repeated label, is not
//! shaped again.
//!
//! An entry is keyed by its text and its [`ShapeStyle`], which holds every
//! input shaping reads besides the registry's faces: a cache serves one
//! registry. The entries' bytes stay within a budget: the least recently
//! used go first, and an entry larger than 1/LARGEST_SHARE of the budget is
//! not kept. Recency counts lookups, so what a cache holds depends only on
//! the lookups made.

use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

use crate::text::registry::FontRegistry;

#[cfg(test)]
use super::shaping::shape_text;
use super::shaping::{ShapeRange, ShapeStyle, Shaped, shape_ranges, shape_text_spans};
use super::{Paragraph, ParagraphKind, TextSpan, TextStyle};

type ShapeKey = (ShapeStyle, Vec<ShapeRange>);

/// The part of the budget one entry may take: one long text does not push
/// out many short ones.
const LARGEST_SHARE: usize = 16;

#[derive(Debug, Clone)]
struct Kept {
    shaped: Rc<Shaped>,
    bytes: usize,
    /// The lookup that last used it.
    used: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct ShapeCache {
    budget: usize,
    font_owner: Option<Rc<crate::text::registry::FontOwnership>>,
    /// The bytes of the kept entries.
    bytes: usize,
    lookups: u64,
    /// By shaping style, then text.
    kept: BTreeMap<ShapeKey, BTreeMap<Rc<str>, Kept>>,
    /// The kept entries by last use, least recent first.
    by_use: BTreeMap<u64, (ShapeKey, Rc<str>)>,
}

impl ShapeCache {
    #[cfg(test)]
    pub(crate) fn oracle_evict(&mut self) {
        let budget = self.budget;
        let owner = self.font_owner.clone();
        *self = Self::new(budget);
        self.font_owner = owner;
    }

    /// A cache that keeps at most `budget` bytes of shaped text.
    pub fn new(budget: usize) -> ShapeCache {
        ShapeCache {
            budget,
            font_owner: None,
            bytes: 0,
            lookups: 0,
            kept: BTreeMap::new(),
            by_use: BTreeMap::new(),
        }
    }

    pub(crate) fn retain_fonts(&mut self, owner: Rc<crate::text::registry::FontOwnership>) {
        self.font_owner = Some(owner);
    }

    /// The paragraph [`Paragraph::new`] builds from the same input, from
    /// the kept shaping of its text when there is one.
    #[cfg(test)]
    pub fn paragraph(
        &mut self,
        fonts: &FontRegistry,
        text: &Rc<str>,
        style: &TextStyle,
        kind: ParagraphKind,
    ) -> Paragraph {
        self.paragraph_spans(fonts, text, style, kind, &[])
    }

    pub fn paragraph_spans(
        &mut self,
        fonts: &FontRegistry,
        text: &Rc<str>,
        style: &TextStyle,
        kind: ParagraphKind,
        spans: &[TextSpan],
    ) -> Paragraph {
        let style = style.effective(kind);
        let shaped =
            self.shaped(fonts, text, (ShapeStyle::of(&style), shape_ranges(spans, ShapeStyle::of(&style))));
        let mut paragraph = Paragraph::with_shaped(shaped, style, kind, spans);
        if let Some(owner) = &self.font_owner {
            paragraph.retain_fonts(Rc::clone(owner));
        }
        paragraph
    }

    /// `text` shaped in `style`: the kept entry, or a new one.
    fn shaped(&mut self, fonts: &FontRegistry, text: &Rc<str>, style: ShapeKey) -> Rc<Shaped> {
        self.lookups += 1;
        let now = self.lookups;
        if let Some(kept) = self.kept.get_mut(&style).and_then(|texts| texts.get_mut(&**text)) {
            if let Some(key) = self.by_use.remove(&kept.used) {
                self.by_use.insert(now, key);
            }
            kept.used = now;
            return Rc::clone(&kept.shaped);
        }
        let shaped = Rc::new(shape_text_spans(fonts, Rc::clone(text), &style.0, &style.1));
        // Failed shaping is never admitted to the reusable shape cache.
        if shaped.error.is_some() {
            return shaped;
        }
        // Both indexes own the style ranges; include their buffers in the budget.
        let bytes = shaped.bytes() + 2 * style.1.len() * size_of::<ShapeRange>();
        if bytes <= self.budget / LARGEST_SHARE {
            self.make_room(bytes);
            self.bytes += bytes;
            self.by_use.insert(now, (style.clone(), Rc::clone(text)));
            let kept = Kept { shaped: Rc::clone(&shaped), bytes, used: now };
            self.kept.entry(style).or_default().insert(Rc::clone(text), kept);
        }
        shaped
    }

    /// Drops the least recently used entries until `bytes` more fit.
    fn make_room(&mut self, bytes: usize) {
        while self.bytes + bytes > self.budget {
            let Some((_, (style, text))) = self.by_use.pop_first() else { break };
            let Some(texts) = self.kept.get_mut(&style) else { continue };
            if let Some(kept) = texts.remove(&text) {
                self.bytes -= kept.bytes;
            }
            if texts.is_empty() {
                self.kept.remove(&style);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Direction, Length};
    use crate::text::bundled::BundledFamily;
    use crate::text::paragraph::{Overflow, TextAlign, TextBox, Wrapping};

    fn fonts() -> FontRegistry {
        FontRegistry::bundled().unwrap()
    }

    /// The kept texts, least recently used first.
    fn kept(cache: &ShapeCache) -> Vec<&str> {
        cache.by_use.values().map(|(_, text)| &**text).collect()
    }

    /// The cache's accounting agrees with its entries.
    fn check(cache: &ShapeCache) {
        let entries: Vec<&Kept> = cache.kept.values().flat_map(BTreeMap::values).collect();
        assert_eq!(entries.len(), cache.by_use.len());
        assert_eq!(entries.iter().map(|k| k.bytes).sum::<usize>(), cache.bytes);
        assert!(entries.iter().all(|k| {
            cache.by_use.get(&k.used).is_some_and(|(key, _)| {
                k.bytes == k.shaped.bytes() + 2 * key.1.len() * size_of::<ShapeRange>()
            })
        }));
        assert!(entries.iter().all(|k| cache.by_use.get(&k.used).is_some_and(|(_, t)| *t == k.shaped.text)));
        assert!(cache.bytes <= cache.budget);
        assert!(cache.kept.values().all(|texts| !texts.is_empty()));
    }

    #[test]
    fn a_kept_shaping_builds_the_paragraph_a_new_one_would() {
        let fonts = fonts();
        let mut cache = ShapeCache::new(1 << 20);
        let base = TextStyle { size: 13.0, ..TextStyle::default() };
        let styles = [
            base,
            TextStyle { family: BundledFamily::Mono, italic: true, weight: 700.0, ..base },
            TextStyle { line_height: Some(1.5), tracking: Length { px: -0.5, percent: 2.0 }, ..base },
            TextStyle { alignment: TextAlign::Justify, wrapping: Wrapping::Characters, ..base },
            TextStyle { overflow: Overflow::Ellipsis, max_lines: Some(1), ..base },
            TextStyle { direction: Direction::Rtl, overflow: Overflow::MiddleEllipsis, ..base },
        ];
        let texts = ["", "Hello", "one\ntwo \n", "Merhaba dünya — 你好世界 👋🏽 مرحبا", "a\u{A0}b\tc  "];
        let kinds = [ParagraphKind::Text, ParagraphKind::LineInput, ParagraphKind::MultilineInput];
        // Twice over: the second round finds every shaping kept.
        for _ in 0..2 {
            for text in texts {
                for style in styles {
                    for kind in kinds {
                        let mut expected = Paragraph::new(&fonts, text, &style, kind);
                        let mut built = cache.paragraph(&fonts, &text.into(), &style, kind);
                        assert_eq!(
                            format!("{built:?}"),
                            format!("{expected:?}"),
                            "{text:?} {style:?} {kind:?}"
                        );
                        let frame = TextBox::new(Some(40.0), Some(30.0));
                        built.layout(frame);
                        expected.layout(frame);
                        assert_eq!(
                            format!("{built:?}"),
                            format!("{expected:?}"),
                            "{text:?} {style:?} {kind:?}"
                        );
                    }
                }
            }
        }
        check(&cache);
        // One entry per text and shaping style: the kinds and the leaves
        // shaping does not read share it.
        let shaping_styles = 4;
        assert_eq!(cache.by_use.len(), texts.len() * shaping_styles);
        assert_eq!(cache.lookups, 2 * (texts.len() * styles.len() * kinds.len()) as u64);
    }

    #[test]
    fn paragraphs_of_one_text_and_shaping_style_share_it() {
        let fonts = fonts();
        let mut cache = ShapeCache::new(1 << 20);
        let style = TextStyle { size: 12.0, ..TextStyle::default() };
        let label: Rc<str> = "Label".into();
        let shaped = |p: &Paragraph| Rc::clone(&p.shaped);
        let first = shaped(&cache.paragraph(&fonts, &label, &style, ParagraphKind::Text));
        let same = [
            TextStyle { alignment: TextAlign::End, ..style },
            TextStyle { tracking: Length { px: 1.0, percent: 0.0 }, ..style },
            TextStyle { wrapping: Wrapping::Off, overflow: Overflow::Clip, max_lines: Some(2), ..style },
        ];
        for other in same {
            let p = cache.paragraph(&fonts, &"Label".into(), &other, ParagraphKind::Text);
            assert!(Rc::ptr_eq(&first, &shaped(&p)), "{other:?}");
        }
        let input = cache.paragraph(&fonts, &label, &style, ParagraphKind::LineInput);
        assert!(Rc::ptr_eq(&first, &shaped(&input)));
        let apart = [
            TextStyle { direction: Direction::Rtl, ..style },
            TextStyle { size: 12.5, ..style },
            TextStyle { weight: 600.0, ..style },
            TextStyle { italic: true, ..style },
            TextStyle { family: BundledFamily::Mono, ..style },
            TextStyle { line_height: Some(1.2), ..style },
            TextStyle { size: 0.0, ..style },
        ];
        for other in apart {
            let p = cache.paragraph(&fonts, &label, &other, ParagraphKind::Text);
            assert!(!Rc::ptr_eq(&first, &shaped(&p)), "{other:?}");
        }
        let longer = cache.paragraph(&fonts, &"Label ".into(), &style, ParagraphKind::Text);
        assert!(!Rc::ptr_eq(&first, &shaped(&longer)));
        check(&cache);
        assert_eq!(cache.by_use.len(), 1 + apart.len() + 1);
    }

    #[test]
    fn the_least_recently_used_shapings_go_first() {
        let fonts = fonts();
        let style = TextStyle::default();
        // Labels of one length and structure take the same bytes; the
        // budget holds LARGEST_SHARE of them, each exactly its share.
        let labels: Vec<String> = (0..20).map(|i| format!("row{i:02}")).collect();
        let bytes = |text: &str| shape_text(&fonts, text.into(), &ShapeStyle::of(&style)).bytes();
        let size = bytes(&labels[0]);
        assert!(labels.iter().all(|l| bytes(l) == size));
        let names =
            |range: std::ops::Range<usize>| -> Vec<&str> { labels[range].iter().map(|l| &**l).collect() };
        let run = || {
            let mut cache = ShapeCache::new(size * LARGEST_SHARE);
            let show = |cache: &mut ShapeCache, text: &str| {
                let p = cache.paragraph(&fonts, &text.into(), &style, ParagraphKind::Text);
                assert_eq!(p.text(), text);
                check(cache);
            };
            for label in &labels[..16] {
                show(&mut cache, label);
            }
            assert_eq!(kept(&cache), names(0..16), "a full budget");
            show(&mut cache, &labels[0]);
            assert_eq!(kept(&cache), [names(1..16), names(0..1)].concat(), "a use makes it the most recent");
            show(&mut cache, &labels[16]);
            show(&mut cache, &labels[17]);
            assert_eq!(
                kept(&cache),
                [names(3..16), names(0..1), names(16..18)].concat(),
                "row01, row02 went"
            );
            // A text larger than its share is shaped but not kept.
            let long = "a long label ".repeat(8);
            assert!(bytes(&long) > size);
            show(&mut cache, &long);
            assert_eq!(kept(&cache).len(), 16);
            assert!(!kept(&cache).contains(&long.as_str()));
            kept(&cache).iter().map(|t| t.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(run(), run(), "the same lookups keep the same entries");
    }
}
