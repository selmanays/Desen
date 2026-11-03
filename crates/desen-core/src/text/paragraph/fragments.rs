//! Real fragment shaping when a legal wrap/ellipsis cuts a shared glyph.
//! Fonts are immutable shared owners; this module never clones a parser or
//! changes the reusable whole-text shape cache.

use super::shaping::{GlyphPiece, Grapheme, Shaped, assign_glyphs};
use crate::text::font::{FontError, Tag};
use crate::text::shape::{ShapeOptions, shape};
use crate::unicode::bidi;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LigatureSpan {
    pub first: usize,
    pub last: usize,
    pub script: Tag,
}

#[derive(Debug, Clone)]
struct Fragment {
    first: usize,
    graphemes: Vec<Grapheme>,
    glyphs: Vec<GlyphPiece>,
    independent: bool,
}

#[derive(Debug, Clone)]
struct CertifiedFragment {
    fragment: Fragment,
    pen: Vec<f64>,
}

impl CertifiedFragment {
    fn bytes(&self) -> usize {
        use std::mem::size_of;
        // Distinct live buffers fit the address space, as in LineState.
        self.fragment.graphemes.capacity() * size_of::<Grapheme>()
            + self.fragment.glyphs.capacity() * size_of::<GlyphPiece>()
            + self.pen.capacity() * size_of::<f64>()
    }
}

/// One optional decomposition per original glyph owner, held only while
/// laying out one actual box. A replacement cannot accumulate overlapping
/// copies of that owner's source. The immutable whole shape is untouched.
#[derive(Debug)]
pub(super) struct Measurement {
    entries: Vec<Option<CertifiedFragment>>,
    memory: crate::base::memory::Memory,
    allocation: crate::base::memory::Allocation,
}

impl Clone for Measurement {
    fn clone(&self) -> Self {
        let mut copy = Self {
            entries: self.entries.clone(),
            memory: self.memory.clone(),
            allocation: self.memory.own(0),
        };
        copy.weigh();
        copy
    }
}

impl Measurement {
    pub(super) fn new(memory: crate::base::memory::Memory, owners: usize) -> Self {
        let mut entries = Vec::with_capacity(owners);
        entries.resize_with(owners, || None);
        let mut value = Self { entries, allocation: memory.own(0), memory };
        value.weigh();
        value
    }

    // Construction and cloning enumerate each owner once. A normal
    // remember/replacement updates only that owner's capacity delta.
    fn weigh(&mut self) {
        use std::mem::size_of;
        let base =
            self.entries.capacity() * size_of::<Option<CertifiedFragment>>() + size_of::<Measurement>();
        let bytes = base + self.entries.iter().flatten().map(CertifiedFragment::bytes).sum::<usize>();
        self.allocation.resize(bytes);
    }

    fn get(&self, owner: usize, range: &Range<usize>) -> Option<&CertifiedFragment> {
        self.entries.get(owner)?.as_ref().filter(|entry| {
            range.start >= entry.fragment.first
                && range.end <= entry.fragment.first + entry.fragment.graphemes.len()
        })
    }

    fn width(&self, owner: usize, range: &Range<usize>) -> Option<f64> {
        let entry = self.get(owner, range)?;
        let first = entry.fragment.first;
        Some(entry.pen[range.end - first] - entry.pen[range.start - first])
    }

    fn remember(&mut self, owner: usize, fragment: Fragment) {
        if !fragment.independent {
            return;
        }
        let mut pen = Vec::with_capacity(fragment.graphemes.len() + 1);
        pen.push(0.0);
        let mut advance = 0.0;
        for grapheme in &fragment.graphemes {
            advance += grapheme.advance;
            pen.push(advance);
        }
        let entry = CertifiedFragment { fragment, pen };
        let previous = self.entries[owner].as_ref().map_or(0, CertifiedFragment::bytes);
        let current = self.allocation.bounds().0;
        assert!(previous <= current, "the replaced buffer belongs to this actual ledger");
        let bytes = current - previous + entry.bytes();
        self.entries[owner] = Some(entry);
        self.allocation.resize(bytes);
    }

    fn fragment(&self, owner: usize, range: &Range<usize>) -> Option<Fragment> {
        let source = &self.get(owner, range)?.fragment;
        let start = range.start - source.first;
        let end = range.end - source.first;
        let from = source.graphemes.get(start)?.glyph_start;
        let to = source.graphemes.get(end - 1)?.glyph_end;
        let mut graphemes = source.graphemes[start..end].to_vec();
        for grapheme in &mut graphemes {
            grapheme.glyph_start -= from;
            grapheme.glyph_end -= from;
        }
        Some(Fragment {
            first: range.start,
            graphemes,
            glyphs: source.glyphs[from..to].to_vec(),
            independent: true,
        })
    }
}

impl Shaped {
    fn span_at(&self, g: usize) -> Option<LigatureSpan> {
        let index = self.ligatures.partition_point(|span| span.first <= g).checked_sub(1)?;
        self.ligatures.get(index).copied().filter(|span| g < span.last)
    }

    // At most the two glyph owners intersected by the range endpoints.
    // Fully retained glyphs are never reshaped while measuring a prefix.
    fn partials(&self, range: Range<usize>) -> Vec<(LigatureSpan, Range<usize>)> {
        let mut out = Vec::new();
        if range.is_empty() {
            return out;
        }
        for g in [range.start, range.end - 1] {
            let Some(span) = self.span_at(g) else {
                continue;
            };
            let part = range.start.max(span.first)..range.end.min(span.last);
            if part.start == span.first && part.end == span.last {
                continue;
            }
            if out.last().is_some_and(|(_, previous): &(LigatureSpan, Range<usize>)| *previous == part) {
                continue;
            }
            out.push((span, part));
        }
        out
    }

    fn fragment(&self, span: LigatureSpan, range: Range<usize>) -> Result<Fragment, FontError> {
        let first =
            self.graphemes.get(range.start).ok_or(FontError::Malformed("ligature component range"))?;
        let lease = self
            .face_leases
            .get(first.face)
            .and_then(Option::as_ref)
            .ok_or(FontError::Malformed("retained ligature face"))?;
        let face = lease.face();
        let size = self.faces.get(first.face).ok_or(FontError::Malformed("ligature face metrics"))?.size;
        let mut text = String::new();
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        let mut mirrored = Vec::new();
        for g in &self.graphemes[range.clone()] {
            starts.push(text.len());
            if self.secure {
                // Secure editing retains source offsets, never source glyphs.
                text.push('•');
                ends.push(text.len());
                continue;
            }
            for (at, ch) in self.text[g.start..g.end].char_indices() {
                let odd = self.bidi.level_at(g.start + at) % 2 == 1;
                if odd && bidi::needs_mirror_glyph(ch) {
                    mirrored.push(text.len());
                }
                text.push(if odd { bidi::mirror(ch) } else { ch });
            }
            ends.push(text.len());
        }
        let run = shape(face, size, &text, &ShapeOptions { script: span.script, clusters: &starts });
        if let Some(error) = &run.error {
            return Err(error.clone());
        }
        let mut graphemes = self.graphemes[range.clone()].to_vec();
        for g in &mut graphemes {
            g.advance = 0.0;
            g.glyph_start = 0;
            g.glyph_end = 0;
        }
        let mut glyphs = Vec::new();
        assign_glyphs(
            &run,
            &ends,
            &mirrored,
            self.bidi.level_at(first.start) & 1 != 0,
            &mut graphemes,
            &mut glyphs,
        );
        let independent = crate::text::shape::independent_boundaries(face, &text, span.script);
        Ok(Fragment { first: range.start, graphemes, glyphs, independent })
    }

    pub(super) fn fragment_width_delta(
        &self,
        range: Range<usize>,
        mut measured: Option<&mut Measurement>,
    ) -> Result<f64, FontError> {
        let mut delta = 0.0;
        for (span, part) in self.partials(range) {
            let owner = self.ligatures.partition_point(|candidate| candidate.first < span.first);
            let new = if let Some(width) = measured.as_deref().and_then(|value| value.width(owner, &part)) {
                width
            } else {
                let fragment = self.fragment(span, part.clone())?;
                let width = fragment.graphemes.iter().map(|g| g.advance).sum();
                if let Some(value) = measured.as_deref_mut() {
                    value.remember(owner, fragment);
                }
                width
            };
            let old = self.pen[part.end] - self.pen[part.start];
            delta += new - old;
        }
        Ok(delta)
    }
}

pub(super) fn prepare(p: &super::Paragraph, state: &mut super::lines::LineState) -> Result<(), FontError> {
    state.advances.clear();
    state.advances.extend(p.shaped.graphemes.iter().map(|g| g.advance));
    state.fragment_ranges.clear();
    state.fragment_ranges.resize(p.grapheme_count(), None);
    state.fragment_glyphs.clear();
    state.glyph_owner_ends.clear();
    state.glyph_owner_ends.extend(1..=p.grapheme_count());
    for span in &p.shaped.ligatures {
        state.glyph_owner_ends[span.first] = span.last;
    }
    for line in &state.lines {
        let pieces = match line.ellipsis {
            Some(e) => [Some(line.start..e.at), Some(e.resume..line.end)],
            None => [Some(line.start..line.end), None],
        };
        for piece in pieces.into_iter().flatten() {
            for (span, part) in p.shaped.partials(piece) {
                let owner = p.shaped.ligatures.partition_point(|candidate| candidate.first < span.first);
                let cached =
                    p.fragment_measurement.borrow().as_ref().and_then(|value| value.fragment(owner, &part));
                let fragment = match cached {
                    Some(fragment) => fragment,
                    None => p.shaped.fragment(span, part)?,
                };
                let base = state.fragment_glyphs.len();
                state.fragment_glyphs.extend(fragment.glyphs);
                let mut next = fragment.first + fragment.graphemes.len();
                for (offset, g) in fragment.graphemes.iter().enumerate().rev() {
                    let at = fragment.first + offset;
                    if g.glyph_start != g.glyph_end {
                        state.glyph_owner_ends[at] = next;
                        next = at;
                    } else {
                        state.glyph_owner_ends[at] = at + 1;
                    }
                }
                for (offset, g) in fragment.graphemes.into_iter().enumerate() {
                    let at = fragment.first + offset;
                    state.advances[at] = g.advance;
                    state.fragment_ranges[at] = Some(base + g.glyph_start..base + g.glyph_end);
                }
            }
        }
    }
    Ok(())
}
