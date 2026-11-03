//! Bounded OpenType GSUB selection and glyph substitution. Tables remain
//! immutable; each shape owns its glyph identities and source clusters.

use super::reader::{tag_at, u16_at, u32_at};
use super::{Font, FontError, GlyphId, Tag};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MAX_WORK: usize = 1 << 22;
const MAX_DEPTH: usize = 16;
const MAX_SUBTABLES: usize = 1 << 12;
const FEATURES: [[u8; 4]; 7] = [*b"ccmp", *b"locl", *b"rlig", *b"liga", *b"clig", *b"calt", *b"rclt"];
fn bad() -> FontError {
    FontError::Malformed("GSUB")
}
fn limit() -> FontError {
    FontError::Limit("GSUB work/depth")
}

#[derive(Debug, Clone)]
struct Coverage(Vec<(u16, u16, usize)>);
impl Coverage {
    fn index(&self, glyph: u16) -> Option<usize> {
        let at = self.0.partition_point(|&(_, end, _)| end < glyph);
        self.0
            .get(at)
            .filter(|&&(start, _, _)| start <= glyph)
            .map(|&(start, _, index)| index + usize::from(glyph - start))
    }
    fn len(&self) -> usize {
        self.0.last().map_or(0, |&(a, b, i)| i + usize::from(b - a) + 1)
    }
}
#[derive(Debug, Clone)]
struct Classes(Vec<(u16, u16, u16)>);
impl Classes {
    fn get(&self, glyph: u16) -> u16 {
        let at = self.0.partition_point(|&(_, end, _)| end < glyph);
        self.0.get(at).filter(|&&(start, _, _)| start <= glyph).map_or(0, |&(_, _, class)| class)
    }
}
#[derive(Debug, Clone)]
enum Match {
    Glyph(u16),
    Covered(Arc<Coverage>),
    Class(Arc<Classes>, u16),
}
impl Match {
    fn test(&self, glyph: u16) -> bool {
        match self {
            Self::Glyph(g) => *g == glyph,
            Self::Covered(c) => c.index(glyph).is_some(),
            Self::Class(c, n) => c.get(glyph) == *n,
        }
    }
}
#[derive(Debug, Clone)]
struct Rule {
    back: Vec<Match>,
    input: Vec<Match>,
    ahead: Vec<Match>,
    actions: Vec<(usize, usize)>,
}
#[derive(Debug, Clone)]
enum Subtable {
    Single(Arc<Coverage>, Vec<u16>),
    Multiple(Arc<Coverage>, Vec<Vec<u16>>),
    Alternate(Arc<Coverage>, Vec<Vec<u16>>),
    Ligature(Arc<Coverage>, Vec<Vec<(Vec<u16>, u16)>>),
    Context(Arc<Coverage>, Vec<Rule>),
    Reverse(Arc<Coverage>, Vec<Arc<Coverage>>, Vec<Arc<Coverage>>, Vec<u16>),
}
#[derive(Debug, Clone)]
struct Lookup {
    flags: u16,
    mark_set: u16,
    reverse: bool,
    subtables: Vec<Subtable>,
}
#[derive(Debug, Clone)]
pub(crate) struct Gsub {
    scripts: BTreeMap<Tag, Vec<usize>>,
    lookups: Vec<Lookup>,
}

struct Parse<'a> {
    data: &'a [u8],
    glyph_count: u16,
    lookup_count: usize,
    work: usize,
}
impl Parse<'_> {
    fn spend(&mut self, n: usize) -> Result<(), FontError> {
        self.work = self.work.checked_sub(n).ok_or_else(limit)?;
        Ok(())
    }
    fn u16(&mut self, at: usize) -> Result<u16, FontError> {
        self.spend(1)?;
        u16_at(self.data, at).ok_or_else(bad)
    }
    fn at(&mut self, base: usize, field: usize) -> Result<usize, FontError> {
        let offset = usize::from(self.u16(base.checked_add(field).ok_or_else(bad)?)?);
        if offset == 0 {
            return Err(bad());
        }
        let at = base.checked_add(offset).ok_or_else(bad)?;
        if at >= self.data.len() {
            return Err(bad());
        }
        Ok(at)
    }
    fn glyph(&mut self, at: usize) -> Result<u16, FontError> {
        let g = self.u16(at)?;
        if g >= self.glyph_count {
            return Err(bad());
        }
        Ok(g)
    }
    fn array(&mut self, at: usize, count: usize, glyphs: bool) -> Result<Vec<u16>, FontError> {
        self.spend(count)?;
        let end = at.checked_add(count.checked_mul(2).ok_or_else(bad)?).ok_or_else(bad)?;
        let bytes = self.data.get(at..end).ok_or_else(bad)?;
        let values: Vec<_> = bytes.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        if glyphs && values.iter().any(|&g| g >= self.glyph_count) {
            return Err(bad());
        }
        Ok(values)
    }
    fn coverage(&mut self, at: usize) -> Result<Arc<Coverage>, FontError> {
        let format = self.u16(at)?;
        let n = usize::from(self.u16(at + 2)?);
        self.spend(n)?;
        let mut ranges = Vec::with_capacity(n);
        let mut last = None;
        let mut total = 0usize;
        match format {
            1 => {
                for i in 0..n {
                    let g = self.glyph(at + 4 + i * 2)?;
                    if last.is_some_and(|l| l >= g) {
                        return Err(bad());
                    }
                    ranges.push((g, g, i));
                    last = Some(g);
                }
            }
            2 => {
                for i in 0..n {
                    let p = at + 4 + i * 6;
                    let a = self.glyph(p)?;
                    let b = self.glyph(p + 2)?;
                    let index = usize::from(self.u16(p + 4)?);
                    if a > b || last.is_some_and(|l| l >= a) || index != total {
                        return Err(bad());
                    }
                    ranges.push((a, b, total));
                    total += usize::from(b - a) + 1;
                    last = Some(b);
                }
            }
            _ => return Err(bad()),
        }
        Ok(Arc::new(Coverage(ranges)))
    }
    fn classes(&mut self, at: usize) -> Result<Arc<Classes>, FontError> {
        let format = self.u16(at)?;
        let mut ranges = Vec::new();
        match format {
            1 => {
                let start = self.u16(at + 2)?;
                let n = usize::from(self.u16(at + 4)?);
                self.spend(n)?;
                if usize::from(start) + n > usize::from(self.glyph_count) {
                    return Err(bad());
                }
                for i in 0..n {
                    let g = start + i as u16;
                    ranges.push((g, g, self.u16(at + 6 + i * 2)?));
                }
            }
            2 => {
                let n = usize::from(self.u16(at + 2)?);
                self.spend(n)?;
                let mut last = None;
                for i in 0..n {
                    let p = at + 4 + i * 6;
                    let a = self.glyph(p)?;
                    let b = self.glyph(p + 2)?;
                    if a > b || last.is_some_and(|l| l >= a) {
                        return Err(bad());
                    }
                    ranges.push((a, b, self.u16(p + 4)?));
                    last = Some(b);
                }
            }
            _ => return Err(bad()),
        }
        Ok(Arc::new(Classes(ranges)))
    }
    fn actions(&mut self, at: usize, n: usize, _inputs: usize) -> Result<Vec<(usize, usize)>, FontError> {
        self.spend(n)?;
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let seq = usize::from(self.u16(at + i * 4)?);
            let lookup = usize::from(self.u16(at + i * 4 + 2)?);
            if lookup >= self.lookup_count {
                return Err(bad());
            }
            result.push((seq, lookup));
        }
        Ok(result)
    }
    fn matches(
        &mut self,
        at: usize,
        n: usize,
        class: Option<&Arc<Classes>>,
    ) -> Result<Vec<Match>, FontError> {
        Ok(self
            .array(at, n, class.is_none())?
            .into_iter()
            .map(|g| match class {
                Some(c) => Match::Class(c.clone(), g),
                None => Match::Glyph(g),
            })
            .collect())
    }
    fn coverages(&mut self, base: usize, at: usize, n: usize) -> Result<Vec<Arc<Coverage>>, FontError> {
        self.spend(n)?;
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let p = self.at(base, at - base + i * 2)?;
            result.push(self.coverage(p)?);
        }
        Ok(result)
    }
    fn context(&mut self, at: usize, chain: bool) -> Result<Subtable, FontError> {
        let format = self.u16(at)?;
        if format == 3 {
            let mut p = at + 2;
            let back = if chain {
                let n = usize::from(self.u16(p)?);
                p += 2;
                let c = self.coverages(at, p, n)?;
                p += n * 2;
                c.into_iter().map(Match::Covered).collect()
            } else {
                Vec::new()
            };
            let n = usize::from(self.u16(p)?);
            p += 2;
            if n == 0 {
                return Err(bad());
            }
            let action_count = if chain {
                0
            } else {
                let n = self.u16(p)?;
                p += 2;
                usize::from(n)
            };
            let input_cov = self.coverages(at, p, n)?;
            p += n * 2;
            let first = input_cov.first().ok_or_else(bad)?.clone();
            let input = input_cov.into_iter().map(Match::Covered).collect();
            let ahead = if chain {
                let m = usize::from(self.u16(p)?);
                p += 2;
                let v = self.coverages(at, p, m)?;
                p += m * 2;
                v.into_iter().map(Match::Covered).collect()
            } else {
                Vec::new()
            };
            let m = if chain {
                let m = self.u16(p)?;
                p += 2;
                usize::from(m)
            } else {
                action_count
            };
            let actions = self.actions(p, m, n)?;
            return Ok(Subtable::Context(first, vec![Rule { back, input, ahead, actions }]));
        }
        if format != 1 && format != 2 {
            return Err(bad());
        }
        let cov_at = self.at(at, 2)?;
        let cov = self.coverage(cov_at)?;
        let (back_classes, input_classes, ahead_classes, count_at, offsets_at) = if format == 1 {
            (None, None, None, at + 4, at + 6)
        } else if chain {
            let b = self.at(at, 4)?;
            let i = self.at(at, 6)?;
            let a = self.at(at, 8)?;
            (Some(self.classes(b)?), Some(self.classes(i)?), Some(self.classes(a)?), at + 10, at + 12)
        } else {
            let i = self.at(at, 4)?;
            (None, Some(self.classes(i)?), None, at + 6, at + 8)
        };
        let sets = usize::from(self.u16(count_at)?);
        self.spend(sets)?;
        if format == 1 && sets != cov.len() {
            return Err(bad());
        }
        let mut rules = Vec::new();
        for set in 0..sets {
            let offset = self.u16(offsets_at + set * 2)?;
            if offset == 0 {
                continue;
            }
            let base = at + usize::from(offset);
            let n = usize::from(self.u16(base)?);
            self.spend(n)?;
            let first = if let Some(classes) = &input_classes {
                Match::Class(classes.clone(), set as u16)
            } else {
                let mut remaining = set;
                let mut glyph = None;
                for &(a, b, _) in &cov.0 {
                    self.spend(1)?;
                    let count = usize::from(b - a) + 1;
                    if remaining < count {
                        glyph = Some(a + remaining as u16);
                        break;
                    }
                    remaining -= count;
                }
                Match::Glyph(glyph.ok_or_else(bad)?)
            };
            for rule in 0..n {
                let r = self.at(base, 2 + rule * 2)?;
                let mut p = r;
                let back = if chain {
                    let m = usize::from(self.u16(p)?);
                    p += 2;
                    let v = self.matches(p, m, back_classes.as_ref())?;
                    p += m * 2;
                    v
                } else {
                    Vec::new()
                };
                let m = usize::from(self.u16(p)?);
                p += 2;
                if m == 0 {
                    return Err(bad());
                }
                let action_count = if chain {
                    0
                } else {
                    let n = self.u16(p)?;
                    p += 2;
                    usize::from(n)
                };
                let mut input = vec![first.clone()];
                input.extend(self.matches(p, m - 1, input_classes.as_ref())?);
                p += (m - 1) * 2;
                let ahead = if chain {
                    let n = usize::from(self.u16(p)?);
                    p += 2;
                    let v = self.matches(p, n, ahead_classes.as_ref())?;
                    p += n * 2;
                    v
                } else {
                    Vec::new()
                };
                let action_count = if chain {
                    let n = self.u16(p)?;
                    p += 2;
                    usize::from(n)
                } else {
                    action_count
                };
                let actions = self.actions(p, action_count, m)?;
                rules.push(Rule { back, input, ahead, actions });
            }
        }
        Ok(Subtable::Context(cov, rules))
    }
    fn subtable(&mut self, kind: u16, at: usize) -> Result<Subtable, FontError> {
        if kind == 5 || kind == 6 {
            return self.context(at, kind == 6);
        }
        let format = self.u16(at)?;
        let c = self.at(at, 2)?;
        let cov = self.coverage(c)?;
        match kind {
            1 => {
                let values = match format {
                    1 => {
                        let delta = self.u16(at + 4)?;
                        let mut v = Vec::with_capacity(cov.len());
                        self.spend(cov.len())?;
                        for &(a, b, _) in &cov.0 {
                            for g in a..=b {
                                let out = g.wrapping_add(delta);
                                if out >= self.glyph_count {
                                    return Err(bad());
                                }
                                v.push(out);
                            }
                        }
                        v
                    }
                    2 => {
                        let n = usize::from(self.u16(at + 4)?);
                        if n != cov.len() {
                            return Err(bad());
                        }
                        self.array(at + 6, n, true)?
                    }
                    _ => return Err(bad()),
                };
                Ok(Subtable::Single(cov, values))
            }
            2 | 3 => {
                if format != 1 {
                    return Err(bad());
                }
                let n = usize::from(self.u16(at + 4)?);
                if n != cov.len() {
                    return Err(bad());
                }
                self.spend(n)?;
                let mut seqs = Vec::with_capacity(n);
                for i in 0..n {
                    let p = self.at(at, 6 + i * 2)?;
                    let m = usize::from(self.u16(p)?);
                    if m == 0 {
                        return Err(bad());
                    }
                    seqs.push(self.array(p + 2, m, true)?);
                }
                Ok(if kind == 2 { Subtable::Multiple(cov, seqs) } else { Subtable::Alternate(cov, seqs) })
            }
            4 => {
                if format != 1 {
                    return Err(bad());
                }
                let n = usize::from(self.u16(at + 4)?);
                if n != cov.len() {
                    return Err(bad());
                }
                self.spend(n)?;
                let mut sets = Vec::with_capacity(n);
                for i in 0..n {
                    let p = self.at(at, 6 + i * 2)?;
                    let m = usize::from(self.u16(p)?);
                    self.spend(m)?;
                    let mut set = Vec::with_capacity(m);
                    for j in 0..m {
                        let r = self.at(p, 2 + j * 2)?;
                        let out = self.glyph(r)?;
                        let count = usize::from(self.u16(r + 2)?);
                        if count == 0 {
                            return Err(bad());
                        }
                        set.push((self.array(r + 4, count - 1, true)?, out));
                    }
                    sets.push(set);
                }
                Ok(Subtable::Ligature(cov, sets))
            }
            8 => {
                if format != 1 {
                    return Err(bad());
                }
                let b = usize::from(self.u16(at + 4)?);
                let back = self.coverages(at, at + 6, b)?;
                let p = at + 6 + b * 2;
                let n = usize::from(self.u16(p)?);
                let ahead = self.coverages(at, p + 2, n)?;
                let p = p + 2 + n * 2;
                let n = usize::from(self.u16(p)?);
                if n != cov.len() {
                    return Err(bad());
                }
                let v = self.array(p + 2, n, true)?;
                Ok(Subtable::Reverse(cov, back, ahead, v))
            }
            _ => Err(FontError::Unsupported("GSUB lookup type")),
        }
    }
}

pub(crate) fn parse(data: &[u8], glyph_count: u16, coords: &[i16]) -> Result<Gsub, FontError> {
    if u16_at(data, 0) != Some(1) || !matches!(u16_at(data, 2), Some(0 | 1)) {
        return Err(FontError::Unsupported("GSUB version"));
    }
    let mut work = MAX_WORK;
    let alternates = super::feature_variations::select(data, coords, &mut work)?;
    let mut p = Parse { data, glyph_count, lookup_count: 0, work };
    let scripts_at = p.at(0, 4)?;
    let features_at = p.at(0, 6)?;
    let lookups_at = p.at(0, 8)?;
    let count = usize::from(p.u16(lookups_at)?);
    p.lookup_count = count;
    p.spend(count)?;
    let mut lookups = Vec::with_capacity(count);
    for i in 0..count {
        let at = p.at(lookups_at, 2 + i * 2)?;
        let kind = p.u16(at)?;
        if !(1..=8).contains(&kind) {
            return Err(FontError::Unsupported("GSUB lookup type"));
        }
        let flags = p.u16(at + 2)?;
        if flags & 0x00e0 != 0 {
            return Err(bad());
        }
        let n = usize::from(p.u16(at + 4)?);
        p.spend(n)?;
        let mark_set = if flags & 0x10 != 0 { p.u16(at + 6 + n * 2)? } else { 0 };
        let mut subtables = Vec::with_capacity(n);
        let mut inner_kind = None;
        for j in 0..n {
            let mut s = p.at(at, 6 + j * 2)?;
            let mut k = kind;
            if kind == 7 {
                if p.u16(s)? != 1 {
                    return Err(bad());
                }
                k = p.u16(s + 2)?;
                if !(1..=8).contains(&k) || k == 7 || inner_kind.is_some_and(|old| old != k) {
                    return Err(bad());
                }
                inner_kind = Some(k);
                let offset = usize::try_from(u32_at(data, s + 4).ok_or_else(bad)?).map_err(|_| bad())?;
                if offset == 0 {
                    return Err(bad());
                }
                s = s.checked_add(offset).filter(|&s| s < data.len()).ok_or_else(bad)?;
            }
            subtables.push(p.subtable(k, s)?);
        }
        lookups.push(Lookup { flags, mark_set, reverse: inner_kind.unwrap_or(kind) == 8, subtables });
    }
    let feature_count = usize::from(p.u16(features_at)?);
    p.spend(feature_count)?;
    let mut features = Vec::with_capacity(feature_count);
    for i in 0..feature_count {
        let r = features_at + 2 + i * 6;
        let tag = tag_at(data, r).ok_or_else(bad)?;
        let at = match alternates.get(&(i as u16)) {
            Some(&at) => at,
            None => p.at(features_at, 2 + i * 6 + 4)?,
        };
        let n = usize::from(p.u16(at + 2)?);
        let indices = p.array(at + 4, n, false)?;
        if indices.iter().any(|&v| usize::from(v) >= count) {
            return Err(bad());
        }
        features.push((tag, indices));
    }
    let script_count = usize::from(p.u16(scripts_at)?);
    p.spend(script_count)?;
    let mut scripts = BTreeMap::new();
    for i in 0..script_count {
        let r = scripts_at + 2 + i * 6;
        let tag = Tag(tag_at(data, r).ok_or_else(bad)?);
        let at = p.at(scripts_at, 2 + i * 6 + 4)?;
        let language_count = usize::from(p.u16(at + 2)?);
        p.spend(language_count)?;
        let default = p.u16(at)?;
        let mut langs = Vec::with_capacity(language_count + 1);
        if default != 0 {
            langs.push((true, at + usize::from(default)));
        }
        for j in 0..language_count {
            let lang = p.at(at, 4 + j * 6 + 4)?;
            langs.push((false, lang));
        }
        for (default, lang) in langs {
            if p.u16(lang)? != 0 {
                return Err(bad());
            }
            let required = p.u16(lang + 2)?;
            let n = usize::from(p.u16(lang + 4)?);
            let indices = p.array(lang + 6, n, false)?;
            let mut selected = BTreeSet::new();
            for (index, mandatory) in indices
                .into_iter()
                .map(|i| (i, false))
                .chain((required != 0xffff).then_some((required, true)))
            {
                let (tag, indices) = features.get(usize::from(index)).ok_or_else(bad)?;
                if mandatory || FEATURES.contains(tag) {
                    selected.extend(indices.iter().map(|&i| usize::from(i)));
                }
            }
            if selected.iter().map(|&i| lookups[i].subtables.len()).sum::<usize>() > MAX_SUBTABLES {
                return Err(limit());
            }
            if default {
                scripts.insert(tag, selected.into_iter().collect());
            }
        }
    }
    Ok(Gsub { scripts, lookups })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    pub(crate) glyph: GlyphId,
    pub(crate) cluster: usize,
}
struct Apply<'a> {
    font: &'a Font,
    program: &'a Gsub,
    glyphs: Vec<Glyph>,
    // Keep removed glyphs too: this set may admit unnecessary work, but can
    // never skip a lookup that a newly substituted glyph could match.
    present: Vec<u16>,
    seen: crate::base::hash::WordSet<u32>,
    work: usize,
}
impl Apply<'_> {
    fn spend(&mut self, n: usize) -> Result<(), FontError> {
        self.work = self.work.checked_sub(n).ok_or_else(limit)?;
        Ok(())
    }
    fn record_glyph(&mut self, glyph: u16) -> Result<(), FontError> {
        self.spend(1)?;
        if self.seen.insert(u32::from(glyph)) {
            // First-appearance order is deterministic; hash iteration never
            // chooses the number/order of charged coverage checks.
            self.present.push(glyph);
        }
        Ok(())
    }
    fn might_apply(&mut self, index: usize) -> Result<bool, FontError> {
        let lookup = self.program.lookups.get(index).ok_or_else(bad)?;
        for subtable in &lookup.subtables {
            self.work = self.work.checked_sub(1).ok_or_else(limit)?;
            let coverage = match subtable {
                Subtable::Single(c, _)
                | Subtable::Multiple(c, _)
                | Subtable::Alternate(c, _)
                | Subtable::Ligature(c, _)
                | Subtable::Context(c, _)
                | Subtable::Reverse(c, _, _, _) => c,
            };
            for &glyph in &self.present {
                self.work = self.work.checked_sub(1).ok_or_else(limit)?;
                if coverage.index(glyph).is_some() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    fn skip(&self, lookup: &Lookup, glyph: Glyph) -> bool {
        super::layout::lookup_skips(self.font, lookup.flags, lookup.mark_set, glyph.glyph)
    }
    fn step(&mut self, lookup: &Lookup, from: usize, back: bool) -> Result<Option<usize>, FontError> {
        let mut at = from;
        loop {
            if back {
                let Some(n) = at.checked_sub(1) else { return Ok(None) };
                at = n;
            } else if at >= self.glyphs.len() {
                return Ok(None);
            }
            self.spend(1)?;
            if !self.skip(lookup, self.glyphs[at]) {
                return Ok(Some(at));
            }
            if !back {
                at += 1;
            }
        }
    }
    fn positions(
        &mut self,
        lookup: &Lookup,
        start: usize,
        input: &[Match],
        back: &[Match],
        ahead: &[Match],
    ) -> Result<Option<Vec<usize>>, FontError> {
        let mut positions = Vec::with_capacity(input.len());
        let mut at = start;
        for (i, m) in input.iter().enumerate() {
            if i != 0 {
                let Some(next) = self.step(lookup, at + 1, false)? else { return Ok(None) };
                at = next;
            }
            self.spend(1)?;
            if !m.test(self.glyphs[at].glyph.0) {
                return Ok(None);
            }
            positions.push(at);
        }
        at = start;
        for m in back {
            let Some(prev) = self.step(lookup, at, true)? else { return Ok(None) };
            at = prev;
            self.spend(1)?;
            if !m.test(self.glyphs[at].glyph.0) {
                return Ok(None);
            }
        }
        at = positions.last().copied().unwrap_or(start);
        for m in ahead {
            let Some(next) = self.step(lookup, at + 1, false)? else { return Ok(None) };
            at = next;
            self.spend(1)?;
            if !m.test(self.glyphs[at].glyph.0) {
                return Ok(None);
            }
        }
        Ok(Some(positions))
    }
    fn lookup(&mut self, index: usize, at: usize, depth: usize) -> Result<Option<usize>, FontError> {
        self.spend(1)?;
        if depth >= MAX_DEPTH {
            return Err(limit());
        }
        let program = self.program;
        let lookup = program.lookups.get(index).ok_or_else(bad)?;
        if at >= self.glyphs.len() || self.skip(lookup, self.glyphs[at]) {
            return Ok(None);
        }
        for sub in &lookup.subtables {
            self.spend(1)?;
            match sub {
                Subtable::Single(cov, to) => {
                    if let Some(i) = cov.index(self.glyphs[at].glyph.0) {
                        self.record_glyph(to[i])?;
                        self.glyphs[at].glyph = GlyphId(to[i]);
                        return Ok(Some(at + 1));
                    }
                }
                Subtable::Alternate(cov, sets) => {
                    if let Some(i) = cov.index(self.glyphs[at].glyph.0) {
                        self.record_glyph(sets[i][0])?;
                        self.glyphs[at].glyph = GlyphId(sets[i][0]);
                        return Ok(Some(at + 1));
                    }
                }
                Subtable::Multiple(cov, sets) => {
                    if let Some(i) = cov.index(self.glyphs[at].glyph.0) {
                        let seq = &sets[i];
                        self.spend(seq.len())?;
                        if seq.len() != 1 {
                            // Vec::splice shifts this real suffix when the length changes.
                            self.spend(self.glyphs.len() - at - 1)?;
                        }
                        if self.glyphs.len() + seq.len() - 1 > self.glyphs.capacity() {
                            self.spend(self.glyphs.len())?;
                        }
                        let old = self.glyphs[at];
                        let mut replacement = Vec::with_capacity(seq.len());
                        for &g in seq {
                            self.record_glyph(g)?;
                            replacement.push(Glyph { glyph: GlyphId(g), cluster: old.cluster });
                        }
                        let n = replacement.len();
                        self.glyphs.splice(at..at + 1, replacement);
                        return Ok(Some(at + n));
                    }
                }
                Subtable::Ligature(cov, sets) => {
                    if let Some(i) = cov.index(self.glyphs[at].glyph.0) {
                        for (components, to) in &sets[i] {
                            let mut positions = vec![at];
                            let mut p = at;
                            let mut matched = true;
                            for &g in components {
                                let Some(next) = self.step(lookup, p + 1, false)? else {
                                    matched = false;
                                    break;
                                };
                                p = next;
                                self.spend(1)?;
                                if self.glyphs[p].glyph.0 != g {
                                    matched = false;
                                    break;
                                }
                                positions.push(p);
                            }
                            if matched {
                                let cluster = positions
                                    .iter()
                                    .map(|&p| self.glyphs[p].cluster)
                                    .min()
                                    .unwrap_or(self.glyphs[at].cluster);
                                let end = positions.last().copied().unwrap_or(at) + 1;
                                self.record_glyph(*to)?;
                                self.glyphs[at].glyph = GlyphId(*to);
                                self.glyphs[at].cluster = cluster;
                                for &p in positions[1..].iter().rev() {
                                    self.spend(self.glyphs.len() - p - 1)?;
                                    self.glyphs.remove(p);
                                }
                                for glyph in &mut self.glyphs[at + 1..end - components.len()] {
                                    glyph.cluster = cluster;
                                }
                                return Ok(Some(end - components.len()));
                            }
                        }
                    }
                }
                Subtable::Context(cov, rules) => {
                    if cov.index(self.glyphs[at].glyph.0).is_some() {
                        for rule in rules {
                            self.spend(1)?;
                            let Some(positions) =
                                self.positions(lookup, at, &rule.input, &rule.back, &rule.ahead)?
                            else {
                                continue;
                            };
                            let mut resume = positions.last().copied().unwrap_or(at) + 1;
                            for &(seq, child) in &rule.actions {
                                // OpenType sequenceIndex is relative to the sequence
                                // AFTER preceding actions, not original input identities.
                                let mut p = at;
                                for _ in 0..seq {
                                    let Some(next) = self.step(lookup, p + 1, false)? else {
                                        return Err(bad());
                                    };
                                    p = next;
                                }
                                if p >= resume {
                                    return Err(bad());
                                }
                                let before = self.glyphs.len();
                                if let Some(end) = self.lookup(child, p, depth + 1)? {
                                    if p < resume {
                                        resume = if self.glyphs.len() >= before {
                                            resume.saturating_add(self.glyphs.len() - before)
                                        } else {
                                            resume.saturating_sub(before - self.glyphs.len())
                                        };
                                    }
                                    resume = resume.max(end);
                                }
                            }
                            return Ok(Some(resume.min(self.glyphs.len())));
                        }
                    }
                }
                Subtable::Reverse(cov, back, ahead, to) => {
                    if let Some(i) = cov.index(self.glyphs[at].glyph.0) {
                        let input = [Match::Glyph(self.glyphs[at].glyph.0)];
                        self.spend(back.len() + ahead.len())?;
                        let back: Vec<_> = back.iter().cloned().map(Match::Covered).collect();
                        let ahead: Vec<_> = ahead.iter().cloned().map(Match::Covered).collect();
                        if self.positions(lookup, at, &input, &back, &ahead)?.is_some() {
                            self.record_glyph(to[i])?;
                            self.glyphs[at].glyph = GlyphId(to[i]);
                            return Ok(Some(at + 1));
                        }
                    }
                }
            }
        }
        Ok(None)
    }
}
impl Gsub {
    /// A certificate of no substitution, not a claim about the glyphs
    /// returned by one successful contextual application. If no selected
    /// input coverage intersects the actual cmap set, no contiguous cut
    /// can start a substitution either. The ordinary selection work/depth
    /// budget is unchanged; a failed certificate simply uses real shaping.
    pub(crate) fn inactive_for(
        &self,
        font: &Font,
        glyphs: impl IntoIterator<Item = GlyphId>,
        script: Tag,
    ) -> bool {
        let mut apply = Apply {
            font,
            program: self,
            glyphs: Vec::new(),
            present: Vec::new(),
            seen: Default::default(),
            work: MAX_WORK,
        };
        for glyph in glyphs {
            if apply.record_glyph(glyph.0).is_err() {
                return false;
            }
        }
        let selected = self
            .scripts
            .get(&script)
            .or_else(|| self.scripts.get(&Tag(*b"DFLT")))
            .or_else(|| self.scripts.get(&Tag(*b"latn")));
        selected
            .is_none_or(|indices| indices.iter().all(|&index| matches!(apply.might_apply(index), Ok(false))))
    }

    pub(crate) fn substitute(
        &self,
        font: &Font,
        glyphs: &[(GlyphId, usize)],
        script: Tag,
    ) -> Result<Vec<(GlyphId, usize)>, FontError> {
        if glyphs.len() > MAX_WORK {
            return Err(limit());
        }
        let mut apply = Apply {
            font,
            program: self,
            glyphs: glyphs.iter().map(|&(glyph, cluster)| Glyph { glyph, cluster }).collect(),
            present: Vec::new(),
            seen: Default::default(),
            work: MAX_WORK,
        };
        for &(glyph, _) in glyphs {
            apply.record_glyph(glyph.0)?;
        }
        let selected = self
            .scripts
            .get(&script)
            .or_else(|| self.scripts.get(&Tag(*b"DFLT")))
            .or_else(|| self.scripts.get(&Tag(*b"latn")));
        if let Some(indices) = selected {
            for &index in indices {
                if !apply.might_apply(index)? {
                    continue;
                }
                let lookup = &self.lookups[index];
                if lookup.reverse {
                    for at in (0..apply.glyphs.len()).rev() {
                        apply.lookup(index, at, 0)?;
                    }
                } else {
                    let mut at = 0;
                    while at < apply.glyphs.len() {
                        at = apply.lookup(index, at, 0)?.unwrap_or(at + 1);
                    }
                }
            }
        }
        Ok(apply.glyphs.into_iter().map(|g| (g.glyph, g.cluster)).collect())
    }
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        fn cov(
            c: &Arc<Coverage>,
            count: crate::base::bytes::Count,
            seen: &mut crate::base::hash::WordSet<usize>,
        ) -> usize {
            count
                .shared(
                    Arc::as_ptr(c) as usize,
                    Arc::strong_count(c),
                    crate::base::bytes::text(size_of::<Coverage>())
                        + c.0.capacity() * size_of::<(u16, u16, usize)>(),
                    seen,
                )
                .unwrap_or(0)
        }
        fn matcher(
            m: &Match,
            count: crate::base::bytes::Count,
            seen: &mut crate::base::hash::WordSet<usize>,
        ) -> usize {
            match m {
                Match::Glyph(_) => 0,
                Match::Covered(c) => cov(c, count, seen),
                Match::Class(c, _) => count
                    .shared(
                        Arc::as_ptr(c) as usize,
                        Arc::strong_count(c),
                        crate::base::bytes::text(size_of::<Classes>())
                            + c.0.capacity() * size_of::<(u16, u16, u16)>(),
                        seen,
                    )
                    .unwrap_or(0),
            }
        }
        let mut n = self.lookups.capacity() * size_of::<Lookup>()
            + count.map(self.scripts.len(), size_of::<Tag>(), size_of::<Vec<usize>>());
        n += self.scripts.values().map(|v| v.capacity() * size_of::<usize>()).sum::<usize>();
        for lookup in &self.lookups {
            n += lookup.subtables.capacity() * size_of::<Subtable>();
            for sub in &lookup.subtables {
                match sub {
                    Subtable::Single(c, v) => {
                        n += cov(c, count, seen) + v.capacity() * 2;
                    }
                    Subtable::Multiple(c, v) | Subtable::Alternate(c, v) => {
                        n += cov(c, count, seen) + v.capacity() * size_of::<Vec<u16>>();
                        for v in v {
                            n += v.capacity() * 2;
                        }
                    }
                    Subtable::Ligature(c, sets) => {
                        n += cov(c, count, seen) + sets.capacity() * size_of::<Vec<(Vec<u16>, u16)>>();
                        for set in sets {
                            n += set.capacity() * size_of::<(Vec<u16>, u16)>();
                            for (v, _) in set {
                                n += v.capacity() * 2;
                            }
                        }
                    }
                    Subtable::Context(c, rules) => {
                        n += cov(c, count, seen) + rules.capacity() * size_of::<Rule>();
                        for rule in rules {
                            for v in [&rule.back, &rule.input, &rule.ahead] {
                                n += v.capacity() * size_of::<Match>();
                                for m in v {
                                    n += matcher(m, count, seen);
                                }
                            }
                            n += rule.actions.capacity() * size_of::<(usize, usize)>();
                        }
                    }
                    Subtable::Reverse(c, b, a, v) => {
                        n += cov(c, count, seen) + v.capacity() * 2;
                        for arr in [b, a] {
                            n += arr.capacity() * size_of::<Arc<Coverage>>();
                            for c in arr {
                                n += cov(c, count, seen);
                            }
                        }
                    }
                }
            }
        }
        n
    }
}
