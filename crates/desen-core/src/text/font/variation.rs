//! Font variations: `fvar`, `avar`, `gvar`, item variation stores (`HVAR`,
//! `MVAR`, `GDEF`) and delta-set index maps.
//!
//! Normalized coordinates are kept as raw F2Dot14 bits so that every
//! implementation that rounds the same way computes the same instance.

use super::reader::{
    Reader, element, f2dot14_at, fixed_at, i8_at, i16_at, i32_at, offset32, tag_at, u8_at, u16_at, u32_at,
};
use super::{FontError, GlyphId, Tag};

/// One variation axis from `fvar`, in user-space units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub tag: Tag,
    pub min: f64,
    pub default: f64,
    pub max: f64,
}

pub(crate) fn parse_fvar(fvar: &[u8]) -> Result<Vec<Axis>, FontError> {
    let malformed = || FontError::Malformed("fvar");
    if u16_at(fvar, 0).ok_or_else(malformed)? != 1 {
        return Err(FontError::Unsupported("fvar version"));
    }
    let axes_offset = usize::from(u16_at(fvar, 4).ok_or_else(malformed)?);
    let axis_count = usize::from(u16_at(fvar, 8).ok_or_else(malformed)?);
    let axis_size = usize::from(u16_at(fvar, 10).ok_or_else(malformed)?);
    if axis_size < 20 {
        return Err(malformed());
    }
    let mut axes = Vec::with_capacity(axis_count);
    for index in 0..axis_count {
        let at = axes_offset + index * axis_size;
        let tag = Tag(tag_at(fvar, at).ok_or_else(malformed)?);
        let min = fixed_at(fvar, at + 4).ok_or_else(malformed)?;
        let default = fixed_at(fvar, at + 8).ok_or_else(malformed)?;
        let max = fixed_at(fvar, at + 12).ok_or_else(malformed)?;
        if !(min <= default && default <= max) {
            return Err(malformed());
        }
        axes.push(Axis { tag, min, default, max });
    }
    Ok(axes)
}

/// `avar` version 1: one piecewise-linear map per axis, as F2Dot14 pairs.
pub(crate) fn parse_avar(avar: &[u8], axis_count: usize) -> Result<Vec<Vec<(i16, i16)>>, FontError> {
    let malformed = || FontError::Malformed("avar");
    if u16_at(avar, 0).ok_or_else(malformed)? != 1 {
        return Err(FontError::Unsupported("avar version"));
    }
    if usize::from(u16_at(avar, 6).ok_or_else(malformed)?) != axis_count {
        return Err(malformed());
    }
    let mut reader = Reader::new(avar, 8);
    let mut maps = Vec::with_capacity(axis_count);
    for _ in 0..axis_count {
        let count = reader.u16().ok_or_else(malformed)?;
        let mut map = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let from = reader.i16().ok_or_else(malformed)?;
            let to = reader.i16().ok_or_else(malformed)?;
            map.push((from, to));
        }
        if map.windows(2).any(|pair| matches!(pair, [a, b] if a.0 > b.0)) {
            return Err(malformed());
        }
        maps.push(map);
    }
    Ok(maps)
}

/// Normalized F2Dot14 coordinates for user-space axis values; axes without
/// a value take their default.
pub(crate) fn normalize(axes: &[Axis], avar: &[Vec<(i16, i16)>], values: &[(Tag, f64)]) -> Vec<i16> {
    axes.iter()
        .enumerate()
        .map(|(index, axis)| {
            let value = values.iter().rev().find(|(tag, _)| *tag == axis.tag).map_or(axis.default, |v| v.1);
            let value = value.clamp(axis.min, axis.max);
            let normalized = if value < axis.default {
                (value - axis.default) / (axis.default - axis.min)
            } else if value > axis.default {
                (value - axis.default) / (axis.max - axis.default)
            } else {
                0.0
            };
            let mapped = match avar.get(index) {
                Some(map) if !map.is_empty() => apply_segment_map(map, normalized),
                _ => normalized,
            };
            to_f2dot14(mapped)
        })
        .collect()
}

fn apply_segment_map(map: &[(i16, i16)], value: f64) -> f64 {
    let point = |(from, to): (i16, i16)| (f2dot14(from), f2dot14(to));
    let mut previous: Option<(f64, f64)> = None;
    for &pair in map {
        let (from, to) = point(pair);
        if value == from {
            return to;
        }
        if value < from {
            return match previous {
                Some((prev_from, prev_to)) if from > prev_from => {
                    prev_to + (to - prev_to) * (value - prev_from) / (from - prev_from)
                }
                // Below the first entry the map is a plain shift.
                _ => value + to - from,
            };
        }
        previous = Some((from, to));
    }
    match previous {
        Some((from, to)) => value + to - from,
        None => value,
    }
}

pub(crate) fn f2dot14(raw: i16) -> f64 {
    f64::from(raw) / 16384.0
}

fn to_f2dot14(value: f64) -> i16 {
    let scaled = (value.clamp(-1.0, 1.0) * 16384.0).round_ties_even();
    // In range after the clamp: [-16384, 16384].
    scaled as i16
}

/// The scalar of one axis of a region (OpenType "Algorithm for
/// interpolation of instance values").
fn axis_scalar(coord: i16, start: i16, peak: i16, end: i16) -> f64 {
    if peak == 0 || start > peak || peak > end || (start < 0 && end > 0) {
        return 1.0;
    }
    if coord < start || coord > end {
        return 0.0;
    }
    if coord == peak {
        return 1.0;
    }
    let (coord, start, peak, end) = (f64::from(coord), f64::from(start), f64::from(peak), f64::from(end));
    if coord < peak { (coord - start) / (peak - start) } else { (end - coord) / (end - peak) }
}

// ---------------------------------------------------------------------------
// gvar

#[derive(Debug, Clone, Copy)]
pub(crate) struct Gvar {
    axis_count: usize,
    shared_tuples: usize,
    shared_tuple_count: usize,
    glyph_count: usize,
    long_offsets: bool,
    data_offset: usize,
}

pub(crate) fn parse_gvar(gvar: &[u8], axis_count: usize, glyph_count: u16) -> Result<Gvar, FontError> {
    let malformed = || FontError::Malformed("gvar");
    if u16_at(gvar, 0).ok_or_else(malformed)? != 1 {
        return Err(FontError::Unsupported("gvar version"));
    }
    if usize::from(u16_at(gvar, 4).ok_or_else(malformed)?) != axis_count {
        return Err(malformed());
    }
    let shared_tuple_count = usize::from(u16_at(gvar, 6).ok_or_else(malformed)?);
    let shared_tuples = usize::try_from(u32_at(gvar, 8).ok_or_else(malformed)?).map_err(|_| malformed())?;
    let count = u16_at(gvar, 12).ok_or_else(malformed)?;
    if count != glyph_count {
        return Err(malformed());
    }
    let long_offsets = u16_at(gvar, 14).ok_or_else(malformed)? & 1 != 0;
    let data_offset = usize::try_from(u32_at(gvar, 16).ok_or_else(malformed)?).map_err(|_| malformed())?;
    let glyph_count = usize::from(count);
    let offsets_size = (glyph_count + 1) * if long_offsets { 4 } else { 2 };
    let shared_size = shared_tuple_count * axis_count * 2;
    if 20 + offsets_size > gvar.len() || shared_tuples.saturating_add(shared_size) > gvar.len() {
        return Err(malformed());
    }
    Ok(Gvar { axis_count, shared_tuples, shared_tuple_count, glyph_count, long_offsets, data_offset })
}

impl Gvar {
    fn glyph_data<'a>(&self, gvar: &'a [u8], glyph: GlyphId) -> Option<&'a [u8]> {
        let index = usize::from(glyph.0);
        if index >= self.glyph_count {
            return None;
        }
        let (start, end) = if self.long_offsets {
            (u32_at(gvar, 20 + index * 4)?, u32_at(gvar, 24 + index * 4)?)
        } else {
            (u32::from(u16_at(gvar, 20 + index * 2)?) * 2, u32::from(u16_at(gvar, 22 + index * 2)?) * 2)
        };
        let start = self.data_offset.checked_add(usize::try_from(start).ok()?)?;
        let end = self.data_offset.checked_add(usize::try_from(end).ok()?)?;
        if start >= end {
            return None;
        }
        gvar.get(start..end)
    }
}

/// What a glyph's deltas are applied to.
pub(crate) struct GlyphPoints<'a> {
    /// Default-master coordinates of every point, phantom points last.
    pub(crate) original: &'a [(f64, f64)],
    /// Contour end indices; empty for a composite glyph, which has no
    /// inferred deltas.
    pub(crate) contour_ends: &'a [usize],
}

/// Adds the glyph's variation deltas at `coords` to `out` (one entry per
/// point, phantom points included).
pub(crate) fn add_glyph_deltas(
    gvar: &[u8],
    header: &Gvar,
    glyph: GlyphId,
    coords: &[i16],
    points: &GlyphPoints<'_>,
    out: &mut [(f64, f64)],
) -> Result<(), FontError> {
    let malformed = || FontError::Malformed("gvar: glyph variation data");
    let Some(data) = header.glyph_data(gvar, glyph) else { return Ok(()) };
    let point_count = out.len();
    let tuple_count_field = u16_at(data, 0).ok_or_else(malformed)?;
    let tuple_count = usize::from(tuple_count_field & 0x0FFF);
    let serialized_start = usize::from(u16_at(data, 2).ok_or_else(malformed)?);
    let mut serialized = Reader::new(data, serialized_start);
    let shared_points = if tuple_count_field & 0x8000 != 0 {
        Some(read_points(&mut serialized).ok_or_else(malformed)?)
    } else {
        None
    };
    let axis_count = header.axis_count;
    let mut headers = Reader::new(data, 4);
    let mut peak = vec![0i16; axis_count];
    let mut start = vec![0i16; axis_count];
    let mut end = vec![0i16; axis_count];
    let mut raw = vec![(0.0f64, 0.0f64); point_count];
    let mut touched = vec![false; point_count];
    for _ in 0..tuple_count {
        let size = usize::from(headers.u16().ok_or_else(malformed)?);
        let index = headers.u16().ok_or_else(malformed)?;
        if index & 0x8000 != 0 {
            for value in peak.iter_mut() {
                *value = headers.i16().ok_or_else(malformed)?;
            }
        } else {
            let shared = usize::from(index & 0x0FFF);
            if shared >= header.shared_tuple_count {
                return Err(malformed());
            }
            let at = header.shared_tuples + shared * axis_count * 2;
            for (axis, value) in peak.iter_mut().enumerate() {
                *value = f2dot14_at(gvar, at + axis * 2).ok_or_else(malformed)?;
            }
        }
        let intermediate = index & 0x4000 != 0;
        if intermediate {
            for value in start.iter_mut() {
                *value = headers.i16().ok_or_else(malformed)?;
            }
            for value in end.iter_mut() {
                *value = headers.i16().ok_or_else(malformed)?;
            }
        }
        let tuple_start = serialized.pos();
        serialized.skip(size).ok_or_else(malformed)?;
        let mut scalar = 1.0;
        for axis in 0..axis_count {
            let p = peak.get(axis).copied().unwrap_or(0);
            let (s, e) = if intermediate {
                (start.get(axis).copied().unwrap_or(0), end.get(axis).copied().unwrap_or(0))
            } else {
                (p.min(0), p.max(0))
            };
            scalar *= axis_scalar(coords.get(axis).copied().unwrap_or(0), s, p, e);
            if scalar == 0.0 {
                break;
            }
        }
        if scalar == 0.0 {
            continue;
        }
        let mut tuple = Reader::new(data.get(..tuple_start + size).ok_or_else(malformed)?, tuple_start);
        let private_points;
        let tuple_points = if index & 0x2000 != 0 {
            private_points = read_points(&mut tuple).ok_or_else(malformed)?;
            &private_points
        } else {
            shared_points.as_ref().ok_or_else(malformed)?
        };
        match tuple_points {
            Points::All => {
                let xs = read_deltas(&mut tuple, point_count).ok_or_else(malformed)?;
                let ys = read_deltas(&mut tuple, point_count).ok_or_else(malformed)?;
                for ((delta, x), y) in out.iter_mut().zip(xs).zip(ys) {
                    delta.0 += scalar * f64::from(x);
                    delta.1 += scalar * f64::from(y);
                }
            }
            Points::List(list) => {
                let xs = read_deltas(&mut tuple, list.len()).ok_or_else(malformed)?;
                let ys = read_deltas(&mut tuple, list.len()).ok_or_else(malformed)?;
                raw.iter_mut().for_each(|d| *d = (0.0, 0.0));
                touched.iter_mut().for_each(|t| *t = false);
                for ((&point, x), y) in list.iter().zip(xs).zip(ys) {
                    if let (Some(d), Some(t)) =
                        (raw.get_mut(usize::from(point)), touched.get_mut(usize::from(point)))
                    {
                        *d = (f64::from(x), f64::from(y));
                        *t = true;
                    }
                }
                if !points.contour_ends.is_empty() {
                    infer_deltas(points.original, points.contour_ends, &touched, &mut raw);
                }
                for (delta, r) in out.iter_mut().zip(&raw) {
                    delta.0 += scalar * r.0;
                    delta.1 += scalar * r.1;
                }
            }
        }
    }
    Ok(())
}

enum Points {
    All,
    List(Vec<u16>),
}

fn read_points(reader: &mut Reader<'_>) -> Option<Points> {
    let first = reader.u8()?;
    if first == 0 {
        return Some(Points::All);
    }
    let count = if first & 0x80 != 0 {
        (usize::from(first & 0x7F) << 8) | usize::from(reader.u8()?)
    } else {
        usize::from(first)
    };
    let mut points = Vec::with_capacity(count);
    let mut last: u16 = 0;
    while points.len() < count {
        let control = reader.u8()?;
        let run = usize::from(control & 0x7F) + 1;
        for _ in 0..run {
            let step = if control & 0x80 != 0 { reader.u16()? } else { u16::from(reader.u8()?) };
            last = last.wrapping_add(step);
            points.push(last);
        }
    }
    points.truncate(count);
    Some(Points::List(points))
}

fn read_deltas(reader: &mut Reader<'_>, count: usize) -> Option<Vec<i32>> {
    let mut deltas = Vec::with_capacity(count);
    while deltas.len() < count {
        let control = reader.u8()?;
        let run = usize::from(control & 0x3F) + 1;
        for _ in 0..run {
            let delta = match control & 0xC0 {
                0x80 => 0,
                0xC0 => reader.i32()?,
                0x40 => i32::from(reader.i16()?),
                _ => i32::from(reader.i8()?),
            };
            deltas.push(delta);
        }
    }
    deltas.truncate(count);
    Some(deltas)
}

/// Interpolates deltas of untouched points from their touched neighbours,
/// per contour and per axis (OpenType "Inferred deltas for un-referenced
/// point numbers").
fn infer_deltas(original: &[(f64, f64)], ends: &[usize], touched: &[bool], deltas: &mut [(f64, f64)]) {
    let mut start = 0;
    for &end in ends {
        if end < start || end >= original.len().min(touched.len()).min(deltas.len()) {
            return;
        }
        infer_contour(original, touched, deltas, start, end);
        start = end + 1;
    }
}

fn infer_contour(
    original: &[(f64, f64)],
    touched: &[bool],
    deltas: &mut [(f64, f64)],
    start: usize,
    end: usize,
) {
    let touched_points: Vec<usize> = (start..=end).filter(|&i| touched.get(i) == Some(&true)).collect();
    let Some(&first) = touched_points.first() else { return };
    if touched_points.len() == 1 {
        let shift = deltas.get(first).copied().unwrap_or((0.0, 0.0));
        for i in start..=end {
            if touched.get(i) != Some(&true)
                && let Some(d) = deltas.get_mut(i)
            {
                *d = shift;
            }
        }
        return;
    }
    let len = end - start + 1;
    for (k, &from) in touched_points.iter().enumerate() {
        let to = touched_points.get(k + 1).copied().unwrap_or(first);
        // Untouched points strictly between `from` and `to`, cyclically.
        let mut i = if from == end { start } else { from + 1 };
        let mut steps = 0;
        while i != to && steps < len {
            let (Some(&p), Some(&a), Some(&b), Some(&da), Some(&db)) =
                (original.get(i), original.get(from), original.get(to), deltas.get(from), deltas.get(to))
            else {
                return;
            };
            let x = infer_axis(p.0, a.0, b.0, da.0, db.0);
            let y = infer_axis(p.1, a.1, b.1, da.1, db.1);
            if let Some(d) = deltas.get_mut(i) {
                *d = (x, y);
            }
            i = if i == end { start } else { i + 1 };
            steps += 1;
        }
    }
}

fn infer_axis(value: f64, a: f64, b: f64, delta_a: f64, delta_b: f64) -> f64 {
    if a == b {
        return if delta_a == delta_b { delta_a } else { 0.0 };
    }
    let (low, high, delta_low, delta_high) =
        if a < b { (a, b, delta_a, delta_b) } else { (b, a, delta_b, delta_a) };
    if value <= low {
        delta_low
    } else if value >= high {
        delta_high
    } else {
        delta_low + (value - low) * (delta_high - delta_low) / (high - low)
    }
}

// ---------------------------------------------------------------------------
// Item variation stores

/// An item variation store with its region scalars at one instance.
#[derive(Debug, Clone, Default)]
pub(crate) struct VarStore {
    /// Offset of the store inside its table.
    offset: usize,
    scalars: Vec<f64>,
}

impl VarStore {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.scalars.capacity() * std::mem::size_of::<f64>()
    }

    pub(crate) fn new(table: &[u8], offset: usize, coords: &[i16]) -> Result<VarStore, FontError> {
        let malformed = || FontError::Malformed("item variation store");
        if u16_at(table, offset).ok_or_else(malformed)? != 1 {
            return Err(malformed());
        }
        let regions =
            offset.checked_add(offset32(table, offset + 2).ok_or_else(malformed)?).ok_or_else(malformed)?;
        let axis_count = usize::from(u16_at(table, regions).ok_or_else(malformed)?);
        let region_count = usize::from(u16_at(table, regions + 2).ok_or_else(malformed)?);
        let mut scalars = Vec::with_capacity(region_count);
        for region in 0..region_count {
            let mut scalar = 1.0;
            for axis in 0..axis_count {
                let at = element(regions + 4, region * axis_count + axis, 6).ok_or_else(malformed)?;
                let start = f2dot14_at(table, at).ok_or_else(malformed)?;
                let peak = f2dot14_at(table, at + 2).ok_or_else(malformed)?;
                let end = f2dot14_at(table, at + 4).ok_or_else(malformed)?;
                scalar *= axis_scalar(coords.get(axis).copied().unwrap_or(0), start, peak, end);
            }
            scalars.push(scalar);
        }
        Ok(VarStore { offset, scalars })
    }

    /// The interpolated delta of item (`outer`, `inner`), or `None` when
    /// the indices are out of range or the data is truncated.
    pub(crate) fn delta(&self, table: &[u8], outer: u16, inner: u16) -> Option<f64> {
        if outer == 0xFFFF && inner == 0xFFFF {
            return Some(0.0);
        }
        let count = u16_at(table, self.offset + 6)?;
        if outer >= count {
            return None;
        }
        let data = self
            .offset
            .checked_add(usize::try_from(u32_at(table, self.offset + 8 + usize::from(outer) * 4)?).ok()?)?;
        let item_count = u16_at(table, data)?;
        if inner >= item_count {
            return None;
        }
        let word_field = u16_at(table, data + 2)?;
        let long_words = word_field & 0x8000 != 0;
        let word_count = usize::from(word_field & 0x7FFF);
        let region_count = usize::from(u16_at(table, data + 4)?);
        if word_count > region_count {
            return None;
        }
        let (word_size, short_size) = if long_words { (4, 2) } else { (2, 1) };
        let row_size = word_count * word_size + (region_count - word_count) * short_size;
        let rows = data + 6 + region_count * 2;
        let row = element(rows, usize::from(inner), row_size)?;
        let mut delta = 0.0;
        let mut at = row;
        for index in 0..region_count {
            let region = usize::from(u16_at(table, data + 6 + index * 2)?);
            let value = match (index < word_count, long_words) {
                (true, true) => i32_at(table, at)?,
                (true, false) => i32::from(i16_at(table, at)?),
                (false, true) => i32::from(i16_at(table, at)?),
                (false, false) => i32::from(i8_at(table, at)?),
            };
            at += if index < word_count { word_size } else { short_size };
            delta += self.scalars.get(region)? * f64::from(value);
        }
        Some(delta)
    }
}

/// Maps a glyph (or other index) to an (outer, inner) delta-set index.
pub(crate) fn delta_set_index(table: &[u8], map: usize, index: u32) -> Option<(u16, u16)> {
    let format = u8_at(table, map)?;
    let entry_format = u8_at(table, map + 1)?;
    let (count, entries) = match format {
        0 => (u32::from(u16_at(table, map + 2)?), map + 4),
        1 => (u32_at(table, map + 2)?, map + 6),
        _ => return None,
    };
    if count == 0 {
        return None;
    }
    let entry_size = usize::from((entry_format & 0x30) >> 4) + 1;
    let inner_bits = u32::from(entry_format & 0x0F) + 1;
    let index = usize::try_from(index.min(count - 1)).ok()?;
    let mut entry: u32 = 0;
    for byte in 0..entry_size {
        entry = (entry << 8) | u32::from(u8_at(table, element(entries, index, entry_size)? + byte)?);
    }
    let outer = u16::try_from(entry >> inner_bits).ok()?;
    let inner = u16::try_from(entry & ((1u32 << inner_bits) - 1)).ok()?;
    Some((outer, inner))
}

/// `HVAR`: the advance delta of a glyph.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hvar {
    store: VarStore,
    advance_map: Option<usize>,
}

impl Hvar {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.store.retained_heap_bytes()
    }

    pub(crate) fn new(hvar: &[u8], coords: &[i16]) -> Result<Hvar, FontError> {
        let malformed = || FontError::Malformed("HVAR");
        if u16_at(hvar, 0).ok_or_else(malformed)? != 1 {
            return Err(FontError::Unsupported("HVAR version"));
        }
        let store_offset = offset32(hvar, 4).ok_or_else(malformed)?;
        let store = VarStore::new(hvar, store_offset, coords)?;
        let advance_map = offset32(hvar, 8);
        Ok(Hvar { store, advance_map })
    }

    pub(crate) fn advance_delta(&self, hvar: &[u8], glyph: GlyphId) -> Option<f64> {
        let (outer, inner) = match self.advance_map {
            Some(map) => delta_set_index(hvar, map, u32::from(glyph.0))?,
            None => (0, glyph.0),
        };
        self.store.delta(hvar, outer, inner)
    }
}

/// `MVAR`: deltas of font-wide metrics by value tag.
pub(crate) fn mvar_deltas(mvar: &[u8], coords: &[i16]) -> Result<Vec<(Tag, f64)>, FontError> {
    let malformed = || FontError::Malformed("MVAR");
    if u16_at(mvar, 0).ok_or_else(malformed)? != 1 {
        return Err(FontError::Unsupported("MVAR version"));
    }
    let record_size = usize::from(u16_at(mvar, 6).ok_or_else(malformed)?);
    let record_count = usize::from(u16_at(mvar, 8).ok_or_else(malformed)?);
    if record_count == 0 {
        return Ok(Vec::new());
    }
    if record_size < 8 {
        return Err(malformed());
    }
    let store_offset = usize::from(u16_at(mvar, 10).ok_or_else(malformed)?);
    if store_offset == 0 {
        return Err(malformed());
    }
    let store = VarStore::new(mvar, store_offset, coords)?;
    let mut deltas = Vec::with_capacity(record_count);
    for index in 0..record_count {
        let at = 12 + index * record_size;
        let tag = Tag(tag_at(mvar, at).ok_or_else(malformed)?);
        let outer = u16_at(mvar, at + 4).ok_or_else(malformed)?;
        let inner = u16_at(mvar, at + 6).ok_or_else(malformed)?;
        deltas.push((tag, store.delta(mvar, outer, inner).ok_or_else(malformed)?));
    }
    Ok(deltas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_follow_the_opentype_algorithm() {
        let one = 16384;
        let half = 8192;
        assert_eq!(axis_scalar(half, 0, one, one), 0.5);
        assert_eq!(axis_scalar(one, 0, one, one), 1.0);
        assert_eq!(axis_scalar(0, 0, one, one), 0.0);
        assert_eq!(axis_scalar(-half, 0, one, one), 0.0);
        // Peak 0 and inverted or zero-crossing regions do not constrain.
        assert_eq!(axis_scalar(half, 0, 0, 0), 1.0);
        assert_eq!(axis_scalar(half, -one, half, one), 1.0);
        // Intermediate region 0.25..0.75 peaking at 0.5.
        assert_eq!(axis_scalar(one / 4 + one / 8, one / 4, half, 12288), 0.5);
        assert_eq!(axis_scalar(12288, one / 4, half, 12288), 0.0);
    }

    #[test]
    fn normalization_clamps_and_maps_through_avar() {
        let axes = [Axis { tag: Tag(*b"wght"), min: 100.0, default: 400.0, max: 900.0 }];
        let none: [Vec<(i16, i16)>; 0] = [];
        assert_eq!(normalize(&axes, &none, &[]), vec![0]);
        assert_eq!(normalize(&axes, &none, &[(Tag(*b"wght"), 900.0)]), vec![16384]);
        assert_eq!(normalize(&axes, &none, &[(Tag(*b"wght"), 2000.0)]), vec![16384]);
        assert_eq!(normalize(&axes, &none, &[(Tag(*b"wght"), 250.0)]), vec![-8192]);
        assert_eq!(normalize(&axes, &none, &[(Tag(*b"wght"), 650.0)]), vec![8192]);
        // An avar map that sends 0.5 to 0.25.
        let avar = [vec![(-16384, -16384), (0, 0), (8192, 4096), (16384, 16384)]];
        assert_eq!(normalize(&axes, &avar, &[(Tag(*b"wght"), 650.0)]), vec![4096]);
        assert_eq!(normalize(&axes, &avar, &[(Tag(*b"wght"), 525.0)]), vec![2048]);
    }

    #[test]
    fn packed_points_and_deltas_decode() {
        // Three points 1, 3, 4 as byte runs; deltas: 2 bytes, then a zero run.
        let data = [3, 0x02, 1, 2, 1, 0x01, 5, (-3i8) as u8, 0x80];
        let mut reader = Reader::new(&data, 0);
        let Some(Points::List(points)) = read_points(&mut reader) else { panic!("expected a point list") };
        assert_eq!(points, vec![1, 3, 4]);
        assert_eq!(read_deltas(&mut reader, 3), Some(vec![5, -3, 0]));
        assert!(read_points(&mut Reader::new(&[0x81], 0)).is_none());
    }

    #[test]
    fn inferred_deltas_interpolate_and_shift() {
        // A square contour with points at x 0, 10, 10, 0; points 0 and 1 touched.
        let original = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (5.0, 5.0)];
        let touched = [true, true, false, false, false];
        let mut deltas = [(1.0, 0.0), (3.0, 2.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)];
        infer_deltas(&original, &[3], &touched, &mut deltas);
        // x: point 2 is at or past the reference at x 10, point 3 at the one
        // at x 0. y: both references sit at y 0 with different deltas, so
        // no delta is inferred.
        assert_eq!(deltas[2], (3.0, 0.0));
        assert_eq!(deltas[3], (1.0, 0.0));
        assert_eq!(deltas[4], (0.0, 0.0), "points past the last contour are never inferred");
        // A single touched point shifts its whole contour.
        let touched = [false, false, true, false, false];
        let mut deltas = [(0.0, 0.0), (0.0, 0.0), (4.0, -1.0), (0.0, 0.0), (0.0, 0.0)];
        infer_deltas(&original, &[3], &touched, &mut deltas);
        assert!(deltas[..4].iter().all(|d| *d == (4.0, -1.0)));
        // Between two references: linear interpolation.
        assert_eq!(infer_axis(5.0, 0.0, 10.0, 0.0, 10.0), 5.0);
        assert_eq!(infer_axis(5.0, 10.0, 10.0, 1.0, 2.0), 0.0);
    }
}
