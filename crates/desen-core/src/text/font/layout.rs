//! Glyph positioning: `GDEF` classes, `GPOS` (single, pair, mark-to-base
//! and mark-to-mark adjustments of the `kern`, `mark` and `mkmk` features)
//! and the legacy `kern` table.

use std::collections::{BTreeMap, BTreeSet};

use super::reader::{element, i16_at, offset16, offset32, tag_at, u16_at, u32_at};
use super::variation::VarStore;
use super::{Font, FontError, GlyphId, Tag};

pub(crate) fn lookup_skips(font: &Font, flags: u16, mark_set: u16, glyph: GlyphId) -> bool {
    match glyph_class(font, glyph) {
        GlyphClass::Base => flags & IGNORE_BASE_GLYPHS != 0,
        GlyphClass::Ligature => flags & IGNORE_LIGATURES != 0,
        GlyphClass::Mark => {
            if flags & IGNORE_MARKS != 0 {
                return true;
            }
            let Some(gdef) = &font.gdef else { return false };
            let data = font.table_data(font.tables.gdef);
            if flags & USE_MARK_FILTERING_SET != 0 {
                let found = || {
                    let sets = gdef.mark_sets?;
                    if u16_at(data, sets)? != 1 || mark_set >= u16_at(data, sets + 2)? {
                        return None;
                    }
                    let at = sets.checked_add(
                        usize::try_from(u32_at(data, sets + 4 + usize::from(mark_set) * 4)?).ok()?,
                    )?;
                    coverage(data, at, glyph)
                };
                return found().is_none();
            }
            let attach_type = flags >> 8;
            attach_type != 0
                && gdef.mark_attach_classes.map_or(0, |at| class_of(data, at, glyph)) != attach_type
        }
        GlyphClass::Unclassified | GlyphClass::Component => false,
    }
}

/// A `GDEF` glyph class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlyphClass {
    Unclassified,
    Base,
    Ligature,
    Mark,
    Component,
}

impl GlyphClass {
    fn from_value(value: u16) -> GlyphClass {
        match value {
            1 => GlyphClass::Base,
            2 => GlyphClass::Ligature,
            3 => GlyphClass::Mark,
            4 => GlyphClass::Component,
            _ => GlyphClass::Unclassified,
        }
    }
}

/// Offsets of the parts of `GDEF` this module uses.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Gdef {
    glyph_classes: Option<usize>,
    ligature_carets: Option<usize>,
    mark_attach_classes: Option<usize>,
    mark_sets: Option<usize>,
    pub(crate) var_store: Option<usize>,
}

pub(crate) fn parse_gdef(gdef: &[u8]) -> Result<Gdef, FontError> {
    let malformed = || FontError::Malformed("GDEF");
    if u16_at(gdef, 0).ok_or_else(malformed)? != 1 {
        return Err(FontError::Unsupported("GDEF version"));
    }
    let minor = u16_at(gdef, 2).ok_or_else(malformed)?;
    Ok(Gdef {
        glyph_classes: offset16(gdef, 4),
        ligature_carets: offset16(gdef, 8),
        mark_attach_classes: offset16(gdef, 10),
        mark_sets: if minor >= 2 { offset16(gdef, 12) } else { None },
        var_store: if minor >= 3 { offset32(gdef, 14) } else { None },
    })
}

/// Actual GDEF caret coordinates in font units. Point-index values use the
/// same varied outline as painting; only hinting Device deltas are omitted,
/// consistently with the unhinted glyph positioning path.
pub(crate) fn ligature_carets(
    font: &Font,
    glyph: GlyphId,
    store: Option<&VarStore>,
    mut point_x: impl FnMut(u16) -> Result<f64, FontError>,
) -> Result<Option<Vec<f64>>, FontError> {
    let bad = || FontError::Malformed("GDEF ligature caret");
    let Some(list) = font.gdef.as_ref().and_then(|gdef| gdef.ligature_carets) else { return Ok(None) };
    let data = font.table_data(font.tables.gdef);
    let coverage_at = list.checked_add(usize::from(u16_at(data, list).ok_or_else(bad)?)).ok_or_else(bad)?;
    let format = u16_at(data, coverage_at).ok_or_else(bad)?;
    let count = usize::from(u16_at(data, coverage_at + 2).ok_or_else(bad)?);
    let stride = match format {
        1 => 2,
        2 => 6,
        _ => return Err(bad()),
    };
    let last = coverage_at
        .checked_add(4)
        .and_then(|at| count.checked_mul(stride).and_then(|n| at.checked_add(n)))
        .ok_or_else(bad)?;
    if last > data.len() {
        return Err(bad());
    }
    let Some(index) = coverage(data, coverage_at, glyph) else { return Ok(None) };
    let glyph_count = u16_at(data, list + 2).ok_or_else(bad)?;
    if index >= glyph_count {
        return Err(bad());
    }
    let lig = list
        .checked_add(usize::from(u16_at(data, list + 4 + usize::from(index) * 2).ok_or_else(bad)?))
        .ok_or_else(bad)?;
    let count = usize::from(u16_at(data, lig).ok_or_else(bad)?);
    let mut values = Vec::with_capacity(count);
    for i in 0..count {
        let at =
            lig.checked_add(usize::from(u16_at(data, lig + 2 + i * 2).ok_or_else(bad)?)).ok_or_else(bad)?;
        let value = match u16_at(data, at).ok_or_else(bad)? {
            1 => f64::from(i16_at(data, at + 2).ok_or_else(bad)?),
            2 => point_x(u16_at(data, at + 2).ok_or_else(bad)?)?,
            3 => {
                let mut value = f64::from(i16_at(data, at + 2).ok_or_else(bad)?);
                let device = u16_at(data, at + 4).ok_or_else(bad)?;
                if device != 0 {
                    let device = at.checked_add(usize::from(device)).ok_or_else(bad)?;
                    let first = u16_at(data, device).ok_or_else(bad)?;
                    let second = u16_at(data, device + 2).ok_or_else(bad)?;
                    match u16_at(data, device + 4).ok_or_else(bad)? {
                        0x8000 => {
                            value += store.and_then(|store| store.delta(data, first, second)).unwrap_or(0.0);
                        }
                        1..=3 => {} // Hinting is not applied to outlines or GPOS.
                        _ => return Err(bad()),
                    }
                }
                value
            }
            _ => return Err(bad()),
        };
        if !value.is_finite() {
            return Err(bad());
        }
        values.push(value);
    }
    Ok(Some(values))
}

/// Coverage index of `glyph`, if covered.
fn coverage(table: &[u8], at: usize, glyph: GlyphId) -> Option<u16> {
    let g = glyph.0;
    match u16_at(table, at)? {
        1 => {
            let count = usize::from(u16_at(table, at + 2)?);
            let (mut low, mut high) = (0, count);
            while low < high {
                let mid = (low + high) / 2;
                let value = u16_at(table, at + 4 + mid * 2)?;
                match value.cmp(&g) {
                    std::cmp::Ordering::Less => low = mid + 1,
                    std::cmp::Ordering::Greater => high = mid,
                    std::cmp::Ordering::Equal => return u16::try_from(mid).ok(),
                }
            }
            None
        }
        2 => {
            let count = usize::from(u16_at(table, at + 2)?);
            let (mut low, mut high) = (0, count);
            while low < high {
                let mid = (low + high) / 2;
                let record = at + 4 + mid * 6;
                let start = u16_at(table, record)?;
                let end = u16_at(table, record + 2)?;
                if g < start {
                    high = mid;
                } else if g > end {
                    low = mid + 1;
                } else {
                    return u16_at(table, record + 4)?.checked_add(g - start);
                }
            }
            None
        }
        _ => None,
    }
}

/// Class of `glyph` in a class definition table; 0 when not listed.
fn class_of(table: &[u8], at: usize, glyph: GlyphId) -> u16 {
    class_lookup(table, at, glyph).unwrap_or(0)
}

fn class_lookup(table: &[u8], at: usize, glyph: GlyphId) -> Option<u16> {
    let g = glyph.0;
    match u16_at(table, at)? {
        1 => {
            let start = u16_at(table, at + 2)?;
            let count = u16_at(table, at + 4)?;
            let index = g.checked_sub(start)?;
            if index >= count {
                return None;
            }
            u16_at(table, at + 6 + usize::from(index) * 2)
        }
        2 => {
            let count = usize::from(u16_at(table, at + 2)?);
            let (mut low, mut high) = (0, count);
            while low < high {
                let mid = (low + high) / 2;
                let record = at + 4 + mid * 6;
                let start = u16_at(table, record)?;
                let end = u16_at(table, record + 2)?;
                if g < start {
                    high = mid;
                } else if g > end {
                    low = mid + 1;
                } else {
                    return u16_at(table, record + 4);
                }
            }
            None
        }
        _ => None,
    }
}

pub(crate) fn glyph_class(font: &Font, glyph: GlyphId) -> GlyphClass {
    match &font.gdef {
        Some(gdef) => match gdef.glyph_classes {
            Some(at) => GlyphClass::from_value(class_of(font.table_data(font.tables.gdef), at, glyph)),
            None => GlyphClass::Unclassified,
        },
        None => GlyphClass::Unclassified,
    }
}

// ---------------------------------------------------------------------------
// GPOS lookup selection

const LOOKUP_SINGLE: u16 = 1;
const LOOKUP_PAIR: u16 = 2;
const LOOKUP_MARK_TO_BASE: u16 = 4;
const LOOKUP_MARK_TO_MARK: u16 = 6;
const LOOKUP_EXTENSION: u16 = 9;

const IGNORE_BASE_GLYPHS: u16 = 0x0002;
const IGNORE_LIGATURES: u16 = 0x0004;
const IGNORE_MARKS: u16 = 0x0008;
const USE_MARK_FILTERING_SET: u16 = 0x0010;

/// The features this engine applies, from the default language system of
/// the run's script.
const FEATURES: [Tag; 3] = [Tag(*b"kern"), Tag(*b"mark"), Tag(*b"mkmk")];

/// The positioning lookups of every script's default language system.
#[derive(Debug, Clone, Default)]
pub(crate) struct Gpos {
    /// Every lookup some script uses, by lookup-list index.
    lookups: BTreeMap<u16, Lookup>,
    scripts: Vec<ScriptLookups>,
}

#[derive(Debug, Clone)]
struct ScriptLookups {
    script: Tag,
    /// Lookup-list indices in ascending order: lookups run in that order.
    lookups: Vec<u16>,
    has_kern: bool,
}

impl Gpos {
    pub(crate) fn retained_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        use std::mem::size_of;
        count.map(self.lookups.len(), size_of::<u16>(), size_of::<Lookup>())
            + self
                .lookups
                .values()
                .map(|lookup| lookup.subtables.capacity() * size_of::<(u16, usize)>())
                .sum::<usize>()
            + self.scripts.capacity() * size_of::<ScriptLookups>()
            + self.scripts.iter().map(|script| script.lookups.capacity() * size_of::<u16>()).sum::<usize>()
    }

    /// The lookups for `script`, falling back to `DFLT`, `dflt` and `latn`
    /// like other OpenType shapers.
    fn for_script(&self, script: Tag) -> Option<&ScriptLookups> {
        [script, Tag(*b"DFLT"), Tag(*b"dflt"), Tag(*b"latn")]
            .iter()
            .find_map(|wanted| self.scripts.iter().find(|s| s.script == *wanted))
    }
}

#[derive(Debug, Clone)]
struct Lookup {
    flag: u16,
    mark_set: u16,
    /// (lookup type, subtable offset inside GPOS), extensions resolved.
    subtables: Vec<(u16, usize)>,
}

/// Bounds on the work of selecting lookups and of applying them, so that a
/// crafted `GPOS` cannot make loading or shaping slow.
const MAX_SELECTION_READS: u32 = 1 << 22;
const MAX_SUBTABLES_PER_SCRIPT: usize = 1 << 12;
/// How far back a mark looks for the glyph it attaches to; longer runs of
/// marks stay unattached instead of making shaping quadratic.
const MAX_MARK_DISTANCE: usize = 64;

pub(crate) fn parse_gpos(gpos: &[u8], coords: &[i16]) -> Result<Gpos, FontError> {
    let malformed = || FontError::Malformed("GPOS");
    if u16_at(gpos, 0).ok_or_else(malformed)? != 1 || !matches!(u16_at(gpos, 2), Some(0 | 1)) {
        return Err(FontError::Unsupported("GPOS version"));
    }
    let (Some(script_list), Some(features), Some(lookup_list)) =
        (offset16(gpos, 4), offset16(gpos, 6), offset16(gpos, 8))
    else {
        return Ok(Gpos::default());
    };
    let feature_count = u16_at(gpos, features).ok_or_else(malformed)?;
    let lookup_count = u16_at(gpos, lookup_list).ok_or_else(malformed)?;
    let script_count = usize::from(u16_at(gpos, script_list).ok_or_else(malformed)?);
    let mut budget = MAX_SELECTION_READS as usize;
    let alternates = super::feature_variations::select(gpos, coords, &mut budget)?;
    let mut spend = || {
        budget = budget.checked_sub(1).ok_or(FontError::Malformed("GPOS: too many feature lookups"))?;
        Ok::<(), FontError>(())
    };
    let mut gpos_lookups = BTreeMap::new();
    let mut scripts = Vec::with_capacity(script_count);
    // Scripts often share a language system; select its lookups once.
    let mut by_lang_sys: BTreeMap<usize, (Vec<u16>, bool)> = BTreeMap::new();
    for script_index in 0..script_count {
        let record = script_list + 2 + script_index * 6;
        let script = Tag(tag_at(gpos, record).ok_or_else(malformed)?);
        let table = script_list + usize::from(u16_at(gpos, record + 4).ok_or_else(malformed)?);
        let Some(lang_sys) = offset16(gpos, table).map(|offset| table + offset) else { continue };
        if let Some((lookups, has_kern)) = by_lang_sys.get(&lang_sys) {
            scripts.push(ScriptLookups { script, lookups: lookups.clone(), has_kern: *has_kern });
            continue;
        }
        let mut feature_indices = Vec::new();
        let required = u16_at(gpos, lang_sys + 2).ok_or_else(malformed)?;
        if required != 0xFFFF {
            feature_indices.push(required);
        }
        let count = u16_at(gpos, lang_sys + 4).ok_or_else(malformed)?;
        for index in 0..usize::from(count) {
            spend()?;
            feature_indices.push(u16_at(gpos, lang_sys + 6 + index * 2).ok_or_else(malformed)?);
        }
        feature_indices.sort_unstable();
        feature_indices.dedup();
        let mut lookups = Vec::new();
        let mut has_kern = false;
        let mut seen_tables = BTreeSet::new();
        for feature in feature_indices {
            if feature >= feature_count {
                return Err(malformed());
            }
            let feature_record = features + 2 + usize::from(feature) * 6;
            let tag = Tag(tag_at(gpos, feature_record).ok_or_else(malformed)?);
            if feature != required && !FEATURES.contains(&tag) {
                continue;
            }
            let feature_table = alternates
                .get(&feature)
                .copied()
                .unwrap_or(features + usize::from(u16_at(gpos, feature_record + 4).ok_or_else(malformed)?));
            let lookup_indices = u16_at(gpos, feature_table + 2).ok_or_else(malformed)?;
            has_kern |= tag == Tag(*b"kern") && lookup_indices > 0;
            if !seen_tables.insert(feature_table) {
                continue;
            }
            for index in 0..usize::from(lookup_indices) {
                spend()?;
                lookups.push(u16_at(gpos, feature_table + 4 + index * 2).ok_or_else(malformed)?);
            }
        }
        // Lookups run in lookup-list order, each once.
        lookups.sort_unstable();
        lookups.dedup();
        let mut subtables = 0;
        for &index in &lookups {
            if index >= lookup_count {
                return Err(malformed());
            }
            let lookup = match gpos_lookups.entry(index) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let offset =
                        u16_at(gpos, lookup_list + 2 + usize::from(index) * 2).ok_or_else(malformed)?;
                    entry.insert(parse_lookup(gpos, lookup_list + usize::from(offset)).ok_or_else(malformed)?)
                }
            };
            subtables += lookup.subtables.len();
            if subtables > MAX_SUBTABLES_PER_SCRIPT {
                return Err(FontError::Malformed("GPOS: too many subtables"));
            }
        }
        by_lang_sys.insert(lang_sys, (lookups.clone(), has_kern));
        scripts.push(ScriptLookups { script, lookups, has_kern });
    }
    Ok(Gpos { lookups: gpos_lookups, scripts })
}

fn parse_lookup(gpos: &[u8], at: usize) -> Option<Lookup> {
    let kind = u16_at(gpos, at)?;
    let flag = u16_at(gpos, at + 2)?;
    let count = usize::from(u16_at(gpos, at + 4)?);
    let mut subtables = Vec::with_capacity(count);
    for index in 0..count {
        let subtable = at + usize::from(u16_at(gpos, at + 6 + index * 2)?);
        if kind == LOOKUP_EXTENSION {
            if u16_at(gpos, subtable)? != 1 {
                return None;
            }
            let inner_kind = u16_at(gpos, subtable + 2)?;
            let inner = subtable.checked_add(usize::try_from(u32_at(gpos, subtable + 4)?).ok()?)?;
            subtables.push((inner_kind, inner));
        } else {
            subtables.push((kind, subtable));
        }
    }
    let mark_set = if flag & USE_MARK_FILTERING_SET != 0 { u16_at(gpos, at + 6 + count * 2)? } else { 0 };
    Some(Lookup { flag, mark_set, subtables })
}

// ---------------------------------------------------------------------------
// Applying positioning

/// A glyph being positioned, in font units with y growing upward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PosGlyph {
    pub(crate) glyph: GlyphId,
    pub(crate) class: GlyphClass,
    pub(crate) advance: f64,
    pub(crate) x_offset: f64,
    pub(crate) y_offset: f64,
    /// For an attached mark: the glyph it sits on and the anchor offset.
    pub(crate) attach: Option<(usize, f64, f64)>,
}

/// Positioning state shared by the lookups.
pub(crate) struct Positioner<'a> {
    pub(crate) font: &'a Font,
    /// `GDEF`'s variation store at the face's instance, for device deltas.
    pub(crate) gdef_store: Option<&'a VarStore>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Value {
    x_placement: f64,
    y_placement: f64,
    x_advance: f64,
}

#[derive(Clone, Copy)]
enum PositioningOperation {
    Single,
    Pair,
    Mark(u16),
    Ignored,
}

fn positioning_operation(kind: u16) -> PositioningOperation {
    match kind {
        LOOKUP_SINGLE => PositioningOperation::Single,
        LOOKUP_PAIR => PositioningOperation::Pair,
        LOOKUP_MARK_TO_BASE | LOOKUP_MARK_TO_MARK => PositioningOperation::Mark(kind),
        // This is exactly the current producer's unsupported operation path.
        // New executable kinds must enter this typed classifier, so their
        // boundary behavior cannot silently retain the ignored certificate.
        _ => PositioningOperation::Ignored,
    }
}

impl Positioner<'_> {
    /// Certifies independence of every contiguous cut in this actual run.
    /// Marks and pair Value2 are conservative boundaries. Each remaining
    /// lookup must produce exactly zero on this actual glyph sequence;
    /// its last-pair omission then cannot change a retained glyph. Single
    /// positioning is included in that check rather than assumed harmless.
    pub(crate) fn independent_boundaries(&self, glyphs: &mut [PosGlyph], script: Tag) -> bool {
        if glyphs.iter().any(|g| g.class == GlyphClass::Mark) {
            return false;
        }
        let selected = self.font.gpos.as_ref().and_then(|gpos| Some((gpos, gpos.for_script(script)?)));
        let clear = |glyphs: &mut [PosGlyph]| {
            for glyph in glyphs {
                glyph.advance = 0.0;
                glyph.x_offset = 0.0;
                glyph.y_offset = 0.0;
                glyph.attach = None;
            }
        };
        let unchanged = |glyphs: &[PosGlyph]| {
            glyphs.iter().all(|glyph| {
                glyph.advance == 0.0
                    && glyph.x_offset == 0.0
                    && glyph.y_offset == 0.0
                    && glyph.attach.is_none()
            })
        };
        if let Some((gpos, selected)) = selected {
            for lookup in selected.lookups.iter().filter_map(|index| gpos.lookups.get(index)) {
                let (mut has_single, mut has_pair) = (false, false);
                for &(kind, subtable) in &lookup.subtables {
                    match positioning_operation(kind) {
                        PositioningOperation::Pair => {
                            has_pair = true;
                            let data = self.gpos();
                            let Some(offset) = u16_at(data, subtable + 2) else { return false };
                            let cover = subtable + usize::from(offset);
                            if glyphs.iter().any(|g| coverage(data, cover, g.glyph).is_some())
                                && u16_at(data, subtable + 6) != Some(0)
                            {
                                return false;
                            }
                        }
                        PositioningOperation::Mark(_) => {
                            // No actual glyph has the Mark class above;
                            // mark_attach's first guard rejects every one.
                        }
                        PositioningOperation::Single => has_single = true,
                        PositioningOperation::Ignored => {}
                    }
                }
                // Extension lookups may contain mixed executable kinds.
                // A successful zero pair can mask a nonzero single that a
                // cut exposes. Do not change parsing or ordinary shaping;
                // mixed Single/Pair lookups simply have no certificate.
                if has_single && has_pair {
                    return false;
                }
                clear(glyphs);
                self.apply_lookup(lookup, glyphs);
                if !unchanged(glyphs) {
                    return false;
                }
            }
        }
        if !selected.is_some_and(|(_, script)| script.has_kern) {
            clear(glyphs);
            self.apply_kern_table(glyphs);
            if !unchanged(glyphs) {
                return false;
            }
        }
        true
    }

    fn gpos(&self) -> &[u8] {
        self.font.table_data(self.font.tables.gpos)
    }

    fn gdef(&self) -> &[u8] {
        self.font.table_data(self.font.tables.gdef)
    }

    /// Applies `GPOS` for `script` (or `kern` when `GPOS` has no kerning
    /// for it), zeroes the advances of marks and resolves mark attachments.
    pub(crate) fn position(&self, glyphs: &mut [PosGlyph], script: Tag) {
        let selected = self.font.gpos.as_ref().and_then(|gpos| Some((gpos, gpos.for_script(script)?)));
        if let Some((gpos, script)) = selected {
            for lookup in script.lookups.iter().filter_map(|index| gpos.lookups.get(index)) {
                self.apply_lookup(lookup, glyphs);
            }
        }
        if !selected.is_some_and(|(_, script)| script.has_kern) {
            self.apply_kern_table(glyphs);
        }
        for glyph in glyphs.iter_mut().filter(|g| g.class == GlyphClass::Mark) {
            glyph.advance = 0.0;
        }
        resolve_attachments(glyphs);
    }

    fn skipped(&self, lookup: &Lookup, glyph: &PosGlyph) -> bool {
        lookup_skips(self.font, lookup.flag, lookup.mark_set, glyph.glyph)
    }

    fn next_unskipped(&self, lookup: &Lookup, glyphs: &[PosGlyph], from: usize) -> Option<usize> {
        (from..glyphs.len()).find(|&j| glyphs.get(j).is_some_and(|g| !self.skipped(lookup, g)))
    }

    fn apply_lookup(&self, lookup: &Lookup, glyphs: &mut [PosGlyph]) {
        let mut i = 0;
        while i < glyphs.len() {
            let Some(current) = glyphs.get(i).copied() else { break };
            if self.skipped(lookup, &current) {
                i += 1;
                continue;
            }
            let mut next = i + 1;
            for &(kind, subtable) in &lookup.subtables {
                let applied = match positioning_operation(kind) {
                    PositioningOperation::Single => self.single(subtable, glyphs, i),
                    PositioningOperation::Pair => {
                        self.pair(lookup, subtable, glyphs, i).map(|after| next = after)
                    }
                    PositioningOperation::Mark(kind) => self.mark_attach(lookup, kind, subtable, glyphs, i),
                    PositioningOperation::Ignored => None,
                };
                if applied.is_some() {
                    break;
                }
            }
            i = next.max(i + 1);
        }
    }

    fn value(&self, base: usize, at: usize, format: u16) -> Option<Value> {
        let gpos = self.gpos();
        let mut value = Value::default();
        let mut cursor = at;
        let mut read_field = |bit: u16| -> Option<i16> {
            if format & bit == 0 {
                return Some(0);
            }
            let v = i16_at(gpos, cursor)?;
            cursor += 2;
            Some(v)
        };
        value.x_placement = f64::from(read_field(0x0001)?);
        value.y_placement = f64::from(read_field(0x0002)?);
        value.x_advance = f64::from(read_field(0x0004)?);
        let _y_advance = read_field(0x0008)?;
        let x_placement_device = read_field(0x0010)?;
        let y_placement_device = read_field(0x0020)?;
        let x_advance_device = read_field(0x0040)?;
        value.x_placement += self.device_delta(base, x_placement_device as u16);
        value.y_placement += self.device_delta(base, y_placement_device as u16);
        value.x_advance += self.device_delta(base, x_advance_device as u16);
        Some(value)
    }

    /// The variation delta of a VariationIndex table; hinting device
    /// tables are ignored because hinting never runs.
    fn device_delta(&self, base: usize, offset: u16) -> f64 {
        if offset == 0 {
            return 0.0;
        }
        let gpos = self.gpos();
        let at = base + usize::from(offset);
        let (Some(outer), Some(inner), Some(0x8000)) =
            (u16_at(gpos, at), u16_at(gpos, at + 2), u16_at(gpos, at + 4))
        else {
            return 0.0;
        };
        self.gdef_store.and_then(|store| store.delta(self.gdef(), outer, inner)).unwrap_or(0.0)
    }

    fn single(&self, subtable: usize, glyphs: &mut [PosGlyph], i: usize) -> Option<()> {
        let gpos = self.gpos();
        let glyph = glyphs.get(i)?.glyph;
        let format = u16_at(gpos, subtable)?;
        let index = usize::from(coverage(gpos, subtable + usize::from(u16_at(gpos, subtable + 2)?), glyph)?);
        let value_format = u16_at(gpos, subtable + 4)?;
        let at = match format {
            1 => subtable + 6,
            2 => {
                if index >= usize::from(u16_at(gpos, subtable + 6)?) {
                    return None;
                }
                subtable + 8 + index * value_size(value_format)
            }
            _ => return None,
        };
        let value = self.value(subtable, at, value_format)?;
        apply_value(glyphs.get_mut(i)?, value);
        Some(())
    }

    /// Returns the index where the next pair search starts.
    fn pair(&self, lookup: &Lookup, subtable: usize, glyphs: &mut [PosGlyph], i: usize) -> Option<usize> {
        let gpos = self.gpos();
        let first = glyphs.get(i)?.glyph;
        let format = u16_at(gpos, subtable)?;
        let first_index =
            usize::from(coverage(gpos, subtable + usize::from(u16_at(gpos, subtable + 2)?), first)?);
        let j = self.next_unskipped(lookup, glyphs, i + 1)?;
        let second = glyphs.get(j)?.glyph;
        let format1 = u16_at(gpos, subtable + 4)?;
        let format2 = u16_at(gpos, subtable + 6)?;
        let (size1, size2) = (value_size(format1), value_size(format2));
        let (value1, value2) = match format {
            1 => {
                if first_index >= usize::from(u16_at(gpos, subtable + 8)?) {
                    return None;
                }
                let set = subtable + usize::from(u16_at(gpos, subtable + 10 + first_index * 2)?);
                let count = usize::from(u16_at(gpos, set)?);
                let record_size = 2 + size1 + size2;
                let (mut low, mut high) = (0, count);
                let mut found = None;
                while low < high {
                    let mid = (low + high) / 2;
                    let record = set + 2 + mid * record_size;
                    let glyph = u16_at(gpos, record)?;
                    match glyph.cmp(&second.0) {
                        std::cmp::Ordering::Less => low = mid + 1,
                        std::cmp::Ordering::Greater => high = mid,
                        std::cmp::Ordering::Equal => {
                            found = Some(record);
                            break;
                        }
                    }
                }
                let record = found?;
                // Device offsets in a PairSet's records are relative to the PairSet.
                (self.value(set, record + 2, format1)?, self.value(set, record + 2 + size1, format2)?)
            }
            2 => {
                let class1 = class_of(gpos, subtable + usize::from(u16_at(gpos, subtable + 8)?), first);
                let class2 = class_of(gpos, subtable + usize::from(u16_at(gpos, subtable + 10)?), second);
                let class1_count = u16_at(gpos, subtable + 12)?;
                let class2_count = u16_at(gpos, subtable + 14)?;
                if class1 >= class1_count || class2 >= class2_count {
                    return None;
                }
                let index = usize::from(class1) * usize::from(class2_count) + usize::from(class2);
                let record = element(subtable + 16, index, size1 + size2)?;
                (self.value(subtable, record, format1)?, self.value(subtable, record + size1, format2)?)
            }
            _ => return None,
        };
        apply_value(glyphs.get_mut(i)?, value1);
        if format2 != 0 {
            apply_value(glyphs.get_mut(j)?, value2);
            return Some(j + 1);
        }
        Some(j)
    }

    fn anchor(&self, at: usize) -> Option<(f64, f64)> {
        let gpos = self.gpos();
        let format = u16_at(gpos, at)?;
        let mut x = f64::from(i16_at(gpos, at + 2)?);
        let mut y = f64::from(i16_at(gpos, at + 4)?);
        match format {
            1 | 2 => {}
            3 => {
                x += self.device_delta(at, u16_at(gpos, at + 6)?);
                y += self.device_delta(at, u16_at(gpos, at + 8)?);
            }
            _ => return None,
        }
        Some((x, y))
    }

    fn mark_attach(
        &self,
        lookup: &Lookup,
        kind: u16,
        subtable: usize,
        glyphs: &mut [PosGlyph],
        i: usize,
    ) -> Option<()> {
        let gpos = self.gpos();
        let mark = glyphs.get(i)?;
        if mark.class != GlyphClass::Mark || u16_at(gpos, subtable)? != 1 {
            return None;
        }
        let mark_index =
            usize::from(coverage(gpos, subtable + usize::from(u16_at(gpos, subtable + 2)?), mark.glyph)?);
        // The glyph the mark attaches to: the previous non-mark for
        // mark-to-base, the directly preceding unskipped mark for mark-to-mark.
        let base = if kind == LOOKUP_MARK_TO_BASE {
            (i.saturating_sub(MAX_MARK_DISTANCE)..i)
                .rev()
                .find(|&j| glyphs.get(j).is_some_and(|g| g.class != GlyphClass::Mark))?
        } else {
            let j = (i.saturating_sub(MAX_MARK_DISTANCE)..i)
                .rev()
                .find(|&j| glyphs.get(j).is_some_and(|g| !self.skipped(lookup, g)))?;
            if glyphs.get(j)?.class != GlyphClass::Mark {
                return None;
            }
            j
        };
        let base_glyph = glyphs.get(base)?.glyph;
        let base_index =
            usize::from(coverage(gpos, subtable + usize::from(u16_at(gpos, subtable + 4)?), base_glyph)?);
        let class_count = usize::from(u16_at(gpos, subtable + 6)?);
        let mark_array = subtable + usize::from(u16_at(gpos, subtable + 8)?);
        let base_array = subtable + usize::from(u16_at(gpos, subtable + 10)?);
        if mark_index >= usize::from(u16_at(gpos, mark_array)?)
            || base_index >= usize::from(u16_at(gpos, base_array)?)
        {
            return None;
        }
        let mark_record = mark_array + 2 + mark_index * 4;
        let class = usize::from(u16_at(gpos, mark_record)?);
        if class >= class_count {
            return None;
        }
        let mark_anchor = self.anchor(mark_array + offset16(gpos, mark_record + 2)?)?;
        let base_anchor_offset =
            offset16(gpos, element(base_array + 2, base_index * class_count + class, 2)?)?;
        let base_anchor = self.anchor(base_array + base_anchor_offset)?;
        let mark = glyphs.get_mut(i)?;
        mark.attach = Some((base, base_anchor.0 - mark_anchor.0, base_anchor.1 - mark_anchor.1));
        Some(())
    }

    /// The legacy `kern` table: format 0 horizontal subtables, applied to
    /// adjacent non-mark glyphs.
    fn apply_kern_table(&self, glyphs: &mut [PosGlyph]) {
        let Some(range) = self.font.tables.kern else { return };
        let kern = self.font.table_data(Some(range));
        let subtables = kern_subtables(kern);
        if subtables.is_empty() {
            return;
        }
        let mut previous: Option<usize> = None;
        for i in 0..glyphs.len() {
            let Some(current) = glyphs.get(i).copied() else { break };
            if current.class == GlyphClass::Mark {
                continue;
            }
            if let Some(p) = previous
                && let Some(left) = glyphs.get(p).map(|g| g.glyph)
            {
                let adjustment: f64 = subtables
                    .iter()
                    .filter_map(|&(pairs, count)| kern_pair(kern, pairs, count, left, current.glyph))
                    .map(f64::from)
                    .sum();
                if let Some(glyph) = glyphs.get_mut(p) {
                    glyph.advance += adjustment;
                }
            }
            previous = Some(i);
        }
    }
}

fn value_size(format: u16) -> usize {
    (format & 0x00FF).count_ones() as usize * 2
}

fn apply_value(glyph: &mut PosGlyph, value: Value) {
    glyph.x_offset += value.x_placement;
    glyph.y_offset += value.y_placement;
    glyph.advance += value.x_advance;
}

/// Turns anchor attachments into offsets relative to each mark's own pen
/// position, following chains of marks on marks.
fn resolve_attachments(glyphs: &mut [PosGlyph]) {
    for i in 0..glyphs.len() {
        let Some((base, dx, dy)) = glyphs.get(i).and_then(|g| g.attach) else { continue };
        if base >= i {
            continue;
        }
        let Some(&base_glyph) = glyphs.get(base) else { continue };
        let between: f64 = glyphs.get(base..i).map_or(0.0, |run| run.iter().map(|g| g.advance).sum());
        if let Some(mark) = glyphs.get_mut(i) {
            mark.x_offset = base_glyph.x_offset + dx - between;
            mark.y_offset = base_glyph.y_offset + dy;
        }
    }
}

/// Horizontal, non-cross-stream, non-minimum format 0 subtables, as
/// (offset of the pair array, pair count). Both the Microsoft (version 0)
/// and the Apple (version 1) headers are read.
fn kern_subtables(kern: &[u8]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let Some(version) = u16_at(kern, 0) else { return found };
    let (count, mut at, apple) = match version {
        0 => (u32::from(u16_at(kern, 2).unwrap_or(0)), 4, false),
        1 => (u32_at(kern, 4).unwrap_or(0), 8, true),
        _ => return found,
    };
    for _ in 0..count {
        let (length, format, horizontal, header) = if apple {
            let Some(length) = u32_at(kern, at) else { break };
            let Some(coverage) = u16_at(kern, at + 4) else { break };
            // Apple: bit 15 vertical, bit 14 cross-stream, bit 13 variation.
            (usize::try_from(length).unwrap_or(0), coverage & 0xFF, coverage & 0xE000 == 0, 8)
        } else {
            let Some(length) = u16_at(kern, at + 2) else { break };
            let Some(coverage) = u16_at(kern, at + 4) else { break };
            // Microsoft: bit 0 horizontal, bit 1 minimum, bit 2 cross-stream.
            (usize::from(length), coverage >> 8, coverage & 0x0007 == 0x0001, 6)
        };
        if format == 0
            && horizontal
            && let Some(pairs) = u16_at(kern, at + header)
        {
            let pairs = usize::from(pairs);
            let start = at + header + 8;
            if start + pairs * 6 <= kern.len() {
                found.push((start, pairs));
            }
        }
        if length == 0 {
            break;
        }
        let Some(next) = at.checked_add(length) else { break };
        at = next;
    }
    found
}

fn kern_pair(kern: &[u8], pairs: usize, count: usize, left: GlyphId, right: GlyphId) -> Option<i16> {
    let key = (u32::from(left.0) << 16) | u32::from(right.0);
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = (low + high) / 2;
        let record = pairs + mid * 6;
        let pair = u32_at(kern, record)?;
        match pair.cmp(&key) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return i16_at(kern, record + 4),
        }
    }
    None
}
