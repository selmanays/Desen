//! `cmap`: character to glyph mapping, Unicode subtables of format 4 and 12.

use super::reader::{u16_at, u32_at};
use super::{FontError, GlyphId};

/// The chosen Unicode subtable, as its byte range inside the `cmap` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CmapSubtable {
    pub(crate) offset: usize,
    pub(crate) format: u16,
}

/// Picks the best Unicode subtable: full-repertoire format 12 before BMP
/// format 4, Windows before Unicode platform at the same coverage.
pub(crate) fn select(cmap: &[u8]) -> Result<CmapSubtable, FontError> {
    let malformed = || FontError::Malformed("cmap");
    let count = u16_at(cmap, 2).ok_or_else(malformed)?;
    let mut best: Option<(u8, CmapSubtable)> = None;
    for index in 0..usize::from(count) {
        let record = 4 + index * 8;
        let platform = u16_at(cmap, record).ok_or_else(malformed)?;
        let encoding = u16_at(cmap, record + 2).ok_or_else(malformed)?;
        let offset = u32_at(cmap, record + 4).ok_or_else(malformed)?;
        let offset = usize::try_from(offset).map_err(|_| malformed())?;
        let Some(format) = u16_at(cmap, offset) else { continue };
        let rank = match (platform, encoding, format) {
            (3, 10, 12) => 0,
            (0, 4 | 6, 12) => 1,
            (0, 0..=3, 12) => 2,
            (3, 1, 4) => 3,
            (0, 0..=3, 4) => 4,
            _ => continue,
        };
        let subtable = CmapSubtable { offset, format };
        if validate(cmap, subtable).is_none() {
            continue;
        }
        if best.is_none_or(|(best_rank, _)| rank < best_rank) {
            best = Some((rank, subtable));
        }
    }
    best.map(|(_, subtable)| subtable)
        .ok_or(FontError::Malformed("cmap: no Unicode subtable of format 4 or 12"))
}

/// Checks that the fixed-size parts of a subtable are inside the table.
fn validate(cmap: &[u8], subtable: CmapSubtable) -> Option<()> {
    let base = subtable.offset;
    match subtable.format {
        4 => {
            let seg_count_x2 = usize::from(u16_at(cmap, base + 6)?);
            if seg_count_x2 == 0 || seg_count_x2 % 2 != 0 {
                return None;
            }
            // Four parallel arrays and the reserved pad.
            let end = base + 14 + seg_count_x2 * 4 + 2;
            (end <= cmap.len()).then_some(())
        }
        12 => {
            let groups = usize::try_from(u32_at(cmap, base + 12)?).ok()?;
            let end = base.checked_add(16)?.checked_add(groups.checked_mul(12)?)?;
            (end <= cmap.len()).then_some(())
        }
        _ => None,
    }
}

/// The glyph for `c`, or `None` when the subtable does not map it.
pub(crate) fn lookup(cmap: &[u8], subtable: CmapSubtable, c: u32) -> Option<GlyphId> {
    let glyph = match subtable.format {
        4 => lookup_format4(cmap, subtable.offset, c)?,
        12 => lookup_format12(cmap, subtable.offset, c)?,
        _ => return None,
    };
    (glyph != 0).then_some(GlyphId(glyph))
}

fn lookup_format4(cmap: &[u8], base: usize, c: u32) -> Option<u16> {
    let c = u16::try_from(c).ok()?;
    let seg_count = usize::from(u16_at(cmap, base + 6)?) / 2;
    let ends = base + 14;
    let starts = ends + seg_count * 2 + 2;
    let deltas = starts + seg_count * 2;
    let range_offsets = deltas + seg_count * 2;
    // Binary search for the first segment whose end code is >= c.
    let (mut low, mut high) = (0, seg_count);
    while low < high {
        let mid = (low + high) / 2;
        if u16_at(cmap, ends + mid * 2)? < c {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    let segment = low;
    if segment >= seg_count {
        return None;
    }
    let start = u16_at(cmap, starts + segment * 2)?;
    if c < start {
        return None;
    }
    let delta = u16_at(cmap, deltas + segment * 2)?;
    let range_offset_at = range_offsets + segment * 2;
    let range_offset = usize::from(u16_at(cmap, range_offset_at)?);
    if range_offset == 0 {
        return Some(c.wrapping_add(delta));
    }
    // The offset is relative to the idRangeOffset entry itself.
    let at = range_offset_at + range_offset + usize::from(c - start) * 2;
    let glyph = u16_at(cmap, at)?;
    if glyph == 0 { None } else { Some(glyph.wrapping_add(delta)) }
}

fn lookup_format12(cmap: &[u8], base: usize, c: u32) -> Option<u16> {
    let count = usize::try_from(u32_at(cmap, base + 12)?).ok()?;
    let groups = base + 16;
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = (low + high) / 2;
        let group = groups + mid * 12;
        let start = u32_at(cmap, group)?;
        let end = u32_at(cmap, group + 4)?;
        if c < start {
            high = mid;
        } else if c > end {
            low = mid + 1;
        } else {
            let first = u32_at(cmap, group + 8)?;
            return u16::try_from(first.checked_add(c - start)?).ok();
        }
    }
    None
}
