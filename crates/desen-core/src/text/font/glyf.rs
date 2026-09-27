//! `glyf` and `loca`: TrueType outlines, simple and composite, with
//! variation deltas applied.

use super::reader::{Reader, i16_at, u16_at, u32_at};
use super::variation::{GlyphPoints, add_glyph_deltas};
use super::{Font, FontError, GlyphId};

/// Composite nesting deeper than this is treated as malformed (it also
/// stops reference cycles).
const MAX_COMPONENT_DEPTH: u32 = 16;
/// Upper bounds on the points and on the component glyphs of one resolved
/// glyph, so that nested composites cannot make a glyph exponentially
/// large or slow.
const MAX_POINTS: usize = 1 << 17;
const MAX_COMPONENTS: u32 = 1 << 14;

/// A resolved outline in font units, y growing upward.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawOutline {
    pub points: Vec<OutlinePoint>,
    /// The index of the last point of each contour.
    pub contour_ends: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlinePoint {
    pub x: f64,
    pub y: f64,
    pub on_curve: bool,
}

/// The raw bytes of a glyph in `glyf`; empty for a glyph with no outline.
pub(crate) fn glyph_bytes(font: &Font, glyph: GlyphId) -> Result<&[u8], FontError> {
    let malformed = || FontError::Malformed("loca");
    if glyph.0 >= font.num_glyphs {
        return Err(FontError::GlyphOutOfRange(glyph));
    }
    let loca = font.table_data(font.tables.loca);
    let index = usize::from(glyph.0);
    let (start, end) = if font.long_loca {
        let start = u32_at(loca, index * 4).ok_or_else(malformed)?;
        let end = u32_at(loca, index * 4 + 4).ok_or_else(malformed)?;
        (usize::try_from(start).map_err(|_| malformed())?, usize::try_from(end).map_err(|_| malformed())?)
    } else {
        let start = u16_at(loca, index * 2).ok_or_else(malformed)?;
        let end = u16_at(loca, index * 2 + 2).ok_or_else(malformed)?;
        (usize::from(start) * 2, usize::from(end) * 2)
    };
    if start > end {
        return Err(malformed());
    }
    font.table_data(font.tables.glyf).get(start..end).ok_or(FontError::Malformed("glyf: glyph out of table"))
}

/// The glyph's bounding box as stored in `glyf` (xMin, yMin, xMax, yMax),
/// or `None` for an empty glyph.
pub(crate) fn stored_bounds(font: &Font, glyph: GlyphId) -> Result<Option<[i16; 4]>, FontError> {
    let data = glyph_bytes(font, glyph)?;
    if data.is_empty() {
        return Ok(None);
    }
    let read = |at| i16_at(data, at).ok_or(FontError::Malformed("glyf: header"));
    Ok(Some([read(2)?, read(4)?, read(6)?, read(8)?]))
}

/// Resolves a glyph to points and contours at the font's instance
/// coordinates, together with the variation deltas of its four phantom
/// points (left, right, top and bottom side bearings).
pub(crate) fn resolve(
    font: &Font,
    coords: &[i16],
    glyph: GlyphId,
) -> Result<(RawOutline, [(f64, f64); 4]), FontError> {
    let mut outline = RawOutline::default();
    let mut budget = MAX_COMPONENTS;
    let phantom = resolve_into(font, coords, glyph, 0, &mut budget, &mut outline)?;
    Ok((outline, phantom))
}

fn resolve_into(
    font: &Font,
    coords: &[i16],
    glyph: GlyphId,
    depth: u32,
    budget: &mut u32,
    out: &mut RawOutline,
) -> Result<[(f64, f64); 4], FontError> {
    if depth > MAX_COMPONENT_DEPTH {
        return Err(FontError::Malformed("glyf: composite glyphs nest too deeply"));
    }
    *budget = budget.checked_sub(1).ok_or(FontError::Malformed("glyf: too many components"))?;
    let data = glyph_bytes(font, glyph)?;
    if data.is_empty() {
        return phantom_deltas_only(font, coords, glyph, 0);
    }
    let contours = i16_at(data, 0).ok_or(FontError::Malformed("glyf: header"))?;
    if contours >= 0 {
        let (points, ends) = parse_simple(data, usize::from(contours.unsigned_abs()))?;
        if out.points.len() + points.len() > MAX_POINTS {
            return Err(FontError::Malformed("glyf: too many points"));
        }
        let mut deltas = vec![(0.0, 0.0); points.len() + 4];
        if let (Some(gvar), false) = (&font.variations.gvar, coords.iter().all(|&c| c == 0)) {
            let mut original: Vec<(f64, f64)> = points.iter().map(|p| (p.x, p.y)).collect();
            original.extend([(0.0, 0.0); 4]);
            let glyph_points = GlyphPoints { original: &original, contour_ends: &ends };
            add_glyph_deltas(
                font.table_data(font.tables.gvar),
                gvar,
                glyph,
                coords,
                &glyph_points,
                &mut deltas,
            )?;
        }
        let base = out.points.len();
        out.points.extend(points.iter().zip(&deltas).map(|(p, d)| OutlinePoint {
            x: p.x + d.0,
            y: p.y + d.1,
            ..*p
        }));
        out.contour_ends.extend(ends.iter().map(|end| end + base));
        Ok(phantom_of(&deltas))
    } else {
        resolve_composite(font, coords, glyph, data, depth, budget, out)
    }
}

fn phantom_of(deltas: &[(f64, f64)]) -> [(f64, f64); 4] {
    let mut phantom = [(0.0, 0.0); 4];
    let start = deltas.len().saturating_sub(4);
    for (slot, delta) in phantom.iter_mut().zip(deltas.get(start..).unwrap_or(&[])) {
        *slot = *delta;
    }
    phantom
}

fn phantom_deltas_only(
    font: &Font,
    coords: &[i16],
    glyph: GlyphId,
    point_count: usize,
) -> Result<[(f64, f64); 4], FontError> {
    let mut deltas = vec![(0.0, 0.0); point_count + 4];
    if let (Some(gvar), false) = (&font.variations.gvar, coords.iter().all(|&c| c == 0)) {
        let original = vec![(0.0, 0.0); point_count + 4];
        let glyph_points = GlyphPoints { original: &original, contour_ends: &[] };
        add_glyph_deltas(font.table_data(font.tables.gvar), gvar, glyph, coords, &glyph_points, &mut deltas)?;
    }
    Ok(phantom_of(&deltas))
}

fn parse_simple(data: &[u8], contour_count: usize) -> Result<(Vec<OutlinePoint>, Vec<usize>), FontError> {
    let malformed = || FontError::Malformed("glyf: simple glyph");
    let mut reader = Reader::new(data, 10);
    let mut ends = Vec::with_capacity(contour_count);
    let mut previous: Option<usize> = None;
    for _ in 0..contour_count {
        let end = usize::from(reader.u16().ok_or_else(malformed)?);
        if previous.is_some_and(|p| end < p) {
            return Err(malformed());
        }
        previous = Some(end);
        ends.push(end);
    }
    let point_count = previous.map_or(0, |last| last + 1);
    let instructions = usize::from(reader.u16().ok_or_else(malformed)?);
    reader.skip(instructions).ok_or_else(malformed)?;
    let mut flags = Vec::with_capacity(point_count);
    while flags.len() < point_count {
        let flag = reader.u8().ok_or_else(malformed)?;
        flags.push(flag);
        if flag & 0x08 != 0 {
            let repeat = reader.u8().ok_or_else(malformed)?;
            for _ in 0..repeat {
                flags.push(flag);
            }
        }
    }
    flags.truncate(point_count);
    let mut points: Vec<OutlinePoint> =
        flags.iter().map(|&flag| OutlinePoint { x: 0.0, y: 0.0, on_curve: flag & 0x01 != 0 }).collect();
    // At most 65536 steps of at most 32768 each: an i32 cannot overflow.
    let mut value: i32 = 0;
    for (point, &flag) in points.iter_mut().zip(&flags) {
        value += read_coordinate(&mut reader, flag, 0x02, 0x10).ok_or_else(malformed)?;
        point.x = f64::from(value);
    }
    value = 0;
    for (point, &flag) in points.iter_mut().zip(&flags) {
        value += read_coordinate(&mut reader, flag, 0x04, 0x20).ok_or_else(malformed)?;
        point.y = f64::from(value);
    }
    // Duplicate ends leave empty contours; they draw nothing.
    ends.dedup();
    Ok((points, ends))
}

fn read_coordinate(reader: &mut Reader<'_>, flag: u8, short: u8, same_or_positive: u8) -> Option<i32> {
    if flag & short != 0 {
        let magnitude = i32::from(reader.u8()?);
        Some(if flag & same_or_positive != 0 { magnitude } else { -magnitude })
    } else if flag & same_or_positive != 0 {
        Some(0)
    } else {
        reader.i16().map(i32::from)
    }
}

const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
const ARGS_ARE_XY_VALUES: u16 = 0x0002;
const WE_HAVE_A_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;
const SCALED_COMPONENT_OFFSET: u16 = 0x0800;

struct Component {
    glyph: GlyphId,
    flags: u16,
    arg1: i32,
    arg2: i32,
    /// x' = a·x + c·y, y' = b·x + d·y.
    matrix: [f64; 4],
}

fn parse_components(data: &[u8]) -> Result<Vec<Component>, FontError> {
    let malformed = || FontError::Malformed("glyf: composite glyph");
    let mut reader = Reader::new(data, 10);
    let mut components = Vec::new();
    loop {
        let flags = reader.u16().ok_or_else(malformed)?;
        let glyph = GlyphId(reader.u16().ok_or_else(malformed)?);
        let signed = flags & ARGS_ARE_XY_VALUES != 0;
        let (arg1, arg2) = match (flags & ARG_1_AND_2_ARE_WORDS != 0, signed) {
            (true, true) => (
                i32::from(reader.i16().ok_or_else(malformed)?),
                i32::from(reader.i16().ok_or_else(malformed)?),
            ),
            (true, false) => (
                i32::from(reader.u16().ok_or_else(malformed)?),
                i32::from(reader.u16().ok_or_else(malformed)?),
            ),
            (false, true) => {
                (i32::from(reader.i8().ok_or_else(malformed)?), i32::from(reader.i8().ok_or_else(malformed)?))
            }
            (false, false) => {
                (i32::from(reader.u8().ok_or_else(malformed)?), i32::from(reader.u8().ok_or_else(malformed)?))
            }
        };
        let mut f2dot14 = || reader.i16().map(|v| f64::from(v) / 16384.0).ok_or_else(malformed);
        let matrix = if flags & WE_HAVE_A_SCALE != 0 {
            let scale = f2dot14()?;
            [scale, 0.0, 0.0, scale]
        } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
            let x = f2dot14()?;
            let y = f2dot14()?;
            [x, 0.0, 0.0, y]
        } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
            [f2dot14()?, f2dot14()?, f2dot14()?, f2dot14()?]
        } else {
            [1.0, 0.0, 0.0, 1.0]
        };
        components.push(Component { glyph, flags, arg1, arg2, matrix });
        if flags & MORE_COMPONENTS == 0 {
            return Ok(components);
        }
    }
}

fn resolve_composite(
    font: &Font,
    coords: &[i16],
    glyph: GlyphId,
    data: &[u8],
    depth: u32,
    budget: &mut u32,
    out: &mut RawOutline,
) -> Result<[(f64, f64); 4], FontError> {
    let components = parse_components(data)?;
    // A composite's gvar points are its component offsets, then phantoms.
    let mut deltas = vec![(0.0, 0.0); components.len() + 4];
    if let (Some(gvar), false) = (&font.variations.gvar, coords.iter().all(|&c| c == 0)) {
        let original: Vec<(f64, f64)> = components
            .iter()
            .map(|c| (f64::from(c.arg1), f64::from(c.arg2)))
            .chain([(0.0, 0.0); 4])
            .collect();
        let glyph_points = GlyphPoints { original: &original, contour_ends: &[] };
        add_glyph_deltas(font.table_data(font.tables.gvar), gvar, glyph, coords, &glyph_points, &mut deltas)?;
    }
    for (component, delta) in components.iter().zip(&deltas) {
        let mut child = RawOutline::default();
        resolve_into(font, coords, component.glyph, depth + 1, budget, &mut child)?;
        let [a, b, c, d] = component.matrix;
        for point in &mut child.points {
            let (x, y) = (point.x, point.y);
            point.x = a * x + c * y;
            point.y = b * x + d * y;
        }
        let (dx, dy) = if component.flags & ARGS_ARE_XY_VALUES != 0 {
            let (x, y) = (f64::from(component.arg1) + delta.0, f64::from(component.arg2) + delta.1);
            if component.flags & SCALED_COMPONENT_OFFSET != 0 {
                (a * x + c * y, b * x + d * y)
            } else {
                (x, y)
            }
        } else {
            // Point matching: the parent's point arg1 meets the child's point arg2.
            let parent = usize::try_from(component.arg1).ok().and_then(|i| out.points.get(i));
            let child_point = usize::try_from(component.arg2).ok().and_then(|i| child.points.get(i));
            match (parent, child_point) {
                (Some(p), Some(q)) => (p.x - q.x, p.y - q.y),
                _ => return Err(FontError::Malformed("glyf: component anchor point out of range")),
            }
        };
        if out.points.len() + child.points.len() > MAX_POINTS {
            return Err(FontError::Malformed("glyf: too many points"));
        }
        let base = out.points.len();
        out.points.extend(child.points.iter().map(|p| OutlinePoint { x: p.x + dx, y: p.y + dy, ..*p }));
        out.contour_ends.extend(child.contour_ends.iter().map(|end| end + base));
    }
    Ok(phantom_of(&deltas))
}
