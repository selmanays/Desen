//! A TrueType (`glyf`) font parser.
//!
//! [`Font`] holds a font file and the headers parsed once at load; tables
//! are read lazily from the bytes afterwards. Every read is bounds-checked:
//! a malformed font yields a [`FontError`], never a panic.

mod cmap;
mod color;
mod feature_variations;
mod glyf;
mod layout;
pub(crate) mod reader;
mod substitution;
mod variation;

use std::fmt;
use std::sync::Arc;

use reader::{fixed_at, i16_at, tag_at, u16_at, u32_at};

pub use glyf::{OutlinePoint, RawOutline};
pub use layout::GlyphClass;
pub use variation::Axis;

pub(crate) use layout::{PosGlyph, Positioner};
pub(crate) use variation::{Hvar, VarStore};

/// A four-byte OpenType tag.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(pub [u8; 4]);

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tag({self})")
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &byte in &self.0 {
            let c = if byte.is_ascii_graphic() || byte == b' ' { char::from(byte) } else { '?' };
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

/// A glyph index in a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct GlyphId(pub u16);

impl GlyphId {
    /// The glyph every font draws for a character it does not map.
    pub const NOTDEF: GlyphId = GlyphId(0);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// The file is not a TrueType font (CFF, a collection, WOFF, ...).
    Unsupported(&'static str),
    MissingTable(Tag),
    /// A table is truncated or inconsistent; the text names the table.
    Malformed(&'static str),
    GlyphOutOfRange(GlyphId),
    /// A bounded font operation exhausted its work or nesting allowance.
    Limit(&'static str),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::Unsupported(what) => write!(f, "unsupported font: {what}"),
            FontError::MissingTable(tag) => write!(f, "missing required table '{tag}'"),
            FontError::Malformed(what) => write!(f, "malformed font: {what}"),
            FontError::GlyphOutOfRange(glyph) => write!(f, "glyph {} is out of range", glyph.0),
            FontError::Limit(what) => write!(f, "font operation limit: {what}"),
        }
    }
}

impl std::error::Error for FontError {}

#[derive(Clone)]
enum FontData {
    Static(&'static [u8]),
    Shared(Arc<[u8]>),
}

impl FontData {
    fn bytes(&self) -> &[u8] {
        match self {
            FontData::Static(bytes) => bytes,
            FontData::Shared(bytes) => bytes,
        }
    }
}

/// A byte range of one table inside the font file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TableRange {
    start: usize,
    end: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Tables {
    pub(crate) hmtx: Option<TableRange>,
    pub(crate) loca: Option<TableRange>,
    pub(crate) glyf: Option<TableRange>,
    pub(crate) cmap: Option<TableRange>,
    pub(crate) kern: Option<TableRange>,
    pub(crate) gdef: Option<TableRange>,
    pub(crate) gpos: Option<TableRange>,
    pub(crate) gsub: Option<TableRange>,
    pub(crate) gvar: Option<TableRange>,
    pub(crate) hvar: Option<TableRange>,
    pub(crate) mvar: Option<TableRange>,
}

/// Font-wide metrics in font units, y growing upward, before variations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub units_per_em: u16,
    /// `hhea` ascender, descender (usually negative) and line gap.
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    /// `OS/2` typographic and Windows metrics.
    pub typo_ascender: i16,
    pub typo_descender: i16,
    pub typo_line_gap: i16,
    pub win_ascent: u16,
    pub win_descent: u16,
    /// `OS/2` version 2 and later.
    pub x_height: Option<i16>,
    pub cap_height: Option<i16>,
    pub strikeout_size: i16,
    pub strikeout_position: i16,
    /// `post`: the top of the underline and its thickness.
    pub underline_position: i16,
    pub underline_thickness: i16,
    pub italic_angle: f64,
    /// `OS/2` usWeightClass.
    pub weight_class: u16,
    /// `head` bounding box of all glyphs: xMin, yMin, xMax, yMax.
    pub bounds: [i16; 4],
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Variations {
    pub(crate) axes: Vec<Axis>,
    pub(crate) avar: Vec<Vec<(i16, i16)>>,
    pub(crate) gvar: Option<variation::Gvar>,
}

/// A parsed TrueType font file.
#[derive(Clone)]
pub struct Font {
    data: FontData,
    table_list: Vec<(Tag, TableRange)>,
    pub(crate) tables: Tables,
    pub(crate) num_glyphs: u16,
    pub(crate) long_loca: bool,
    num_h_metrics: u16,
    metrics: FontMetrics,
    cmap: cmap::CmapSubtable,
    pub(crate) variations: Variations,
    pub(crate) gdef: Option<layout::Gdef>,
    pub(crate) gpos: Option<layout::Gpos>,
    pub(crate) gsub: Option<substitution::Gsub>,
    pub(crate) colors: Option<color::ColorGlyphs>,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font")
            .field("bytes", &self.data.bytes().len())
            .field("glyphs", &self.num_glyphs)
            .field("axes", &self.variations.axes)
            .finish_non_exhaustive()
    }
}

impl Font {
    /// Parses a font whose bytes live for the whole program (the bundled
    /// fonts).
    pub fn from_static(bytes: &'static [u8]) -> Result<Font, FontError> {
        Font::parse(FontData::Static(bytes))
    }

    /// Parses a font from owned or shared bytes (package fonts).
    pub fn from_shared(bytes: Arc<[u8]>) -> Result<Font, FontError> {
        Font::parse(FontData::Shared(bytes))
    }

    fn parse(data: FontData) -> Result<Font, FontError> {
        let bytes = data.bytes();
        let table_list = parse_directory(bytes)?;
        let find = |tag: &[u8; 4]| table_list.iter().find(|(t, _)| t.0 == *tag).map(|(_, range)| *range);
        let require = |tag: &[u8; 4]| find(tag).ok_or(FontError::MissingTable(Tag(*tag)));
        let slice = |range: TableRange| bytes.get(range.start..range.end).unwrap_or(&[]);

        let head = slice(require(b"head")?);
        let hhea = slice(require(b"hhea")?);
        let maxp = slice(require(b"maxp")?);
        let os2 = slice(require(b"OS/2")?);
        let post = slice(require(b"post")?);
        let tables = Tables {
            hmtx: Some(require(b"hmtx")?),
            loca: Some(require(b"loca")?),
            glyf: Some(require(b"glyf")?),
            cmap: Some(require(b"cmap")?),
            kern: find(b"kern"),
            gdef: find(b"GDEF"),
            gpos: find(b"GPOS"),
            gsub: find(b"GSUB"),
            gvar: find(b"gvar"),
            hvar: find(b"HVAR"),
            mvar: find(b"MVAR"),
        };

        let bad_head = || FontError::Malformed("head");
        if u32_at(head, 12).ok_or_else(bad_head)? != 0x5F0F_3CF5 {
            return Err(bad_head());
        }
        let units_per_em = u16_at(head, 18).ok_or_else(bad_head)?;
        if !(16..=16384).contains(&units_per_em) {
            return Err(bad_head());
        }
        let read_head = |at| i16_at(head, at).ok_or_else(bad_head);
        let bounds = [read_head(36)?, read_head(38)?, read_head(40)?, read_head(42)?];
        let long_loca = match read_head(50)? {
            0 => false,
            1 => true,
            _ => return Err(bad_head()),
        };

        let num_glyphs = u16_at(maxp, 4).ok_or(FontError::Malformed("maxp"))?;
        if num_glyphs == 0 {
            return Err(FontError::Malformed("maxp: no glyphs"));
        }

        let bad_hhea = || FontError::Malformed("hhea");
        let num_h_metrics = u16_at(hhea, 34).ok_or_else(bad_hhea)?;
        if num_h_metrics == 0 || num_h_metrics > num_glyphs {
            return Err(bad_hhea());
        }
        let hmtx_len = tables.hmtx.map_or(0, |r| r.end - r.start);
        if hmtx_len < usize::from(num_h_metrics) * 4 {
            return Err(FontError::Malformed("hmtx"));
        }
        let loca_len = tables.loca.map_or(0, |r| r.end - r.start);
        if loca_len < (usize::from(num_glyphs) + 1) * if long_loca { 4 } else { 2 } {
            return Err(FontError::Malformed("loca"));
        }

        let bad_os2 = || FontError::Malformed("OS/2");
        let os2_version = u16_at(os2, 0).ok_or_else(bad_os2)?;
        let read_os2 = |at| i16_at(os2, at).ok_or_else(bad_os2);
        let (x_height, cap_height) =
            if os2_version >= 2 { (Some(read_os2(86)?), Some(read_os2(88)?)) } else { (None, None) };
        let bad_post = || FontError::Malformed("post");
        let metrics = FontMetrics {
            units_per_em,
            ascender: i16_at(hhea, 4).ok_or_else(bad_hhea)?,
            descender: i16_at(hhea, 6).ok_or_else(bad_hhea)?,
            line_gap: i16_at(hhea, 8).ok_or_else(bad_hhea)?,
            typo_ascender: read_os2(68)?,
            typo_descender: read_os2(70)?,
            typo_line_gap: read_os2(72)?,
            win_ascent: u16_at(os2, 74).ok_or_else(bad_os2)?,
            win_descent: u16_at(os2, 76).ok_or_else(bad_os2)?,
            x_height,
            cap_height,
            strikeout_size: read_os2(26)?,
            strikeout_position: read_os2(28)?,
            underline_position: i16_at(post, 8).ok_or_else(bad_post)?,
            underline_thickness: i16_at(post, 10).ok_or_else(bad_post)?,
            italic_angle: fixed_at(post, 4).ok_or_else(bad_post)?,
            weight_class: u16_at(os2, 4).ok_or_else(bad_os2)?,
            bounds,
        };

        let cmap = cmap::select(slice(require(b"cmap")?))?;

        let mut variations = Variations::default();
        if let Some(fvar) = find(b"fvar") {
            variations.axes = variation::parse_fvar(slice(fvar))?;
            if let Some(avar) = find(b"avar") {
                variations.avar = variation::parse_avar(slice(avar), variations.axes.len())?;
            }
            if let Some(gvar) = tables.gvar {
                variations.gvar =
                    Some(variation::parse_gvar(slice(gvar), variations.axes.len(), num_glyphs)?);
            }
        }

        let gdef = tables.gdef.map(|r| layout::parse_gdef(slice(r))).transpose()?;
        let default_coords = vec![0; variations.axes.len()];
        let gpos = tables.gpos.map(|r| layout::parse_gpos(slice(r), &default_coords)).transpose()?;
        let gsub =
            tables.gsub.map(|r| substitution::parse(slice(r), num_glyphs, &default_coords)).transpose()?;
        let colors = match (find(b"COLR"), find(b"CPAL")) {
            (Some(colr), Some(cpal)) => {
                Some(color::ColorGlyphs::parse(slice(colr), slice(cpal), num_glyphs)?)
            }
            _ => None, // OpenType: ignore COLR without its palette table.
        };

        Ok(Font {
            data,
            table_list,
            tables,
            num_glyphs,
            long_loca,
            num_h_metrics,
            metrics,
            cmap,
            variations,
            gdef,
            gpos,
            gsub,
            colors,
        })
    }

    /// The Face owns these programs; selecting an instance never mutates a
    /// sibling Face or the shared immutable font bytes.
    pub(crate) fn select_layout_instance(&mut self, coords: &[i16]) -> Result<(), FontError> {
        let gpos = self.table_data(self.tables.gpos);
        if feature_variations::present(gpos) {
            self.gpos = Some(layout::parse_gpos(gpos, coords)?);
        }
        let gsub = self.table_data(self.tables.gsub);
        if feature_variations::present(gsub) {
            self.gsub = Some(substitution::parse(gsub, self.num_glyphs, coords)?);
        }
        Ok(())
    }

    pub(crate) fn table_data(&self, range: Option<TableRange>) -> &[u8] {
        match range {
            Some(range) => self.data.bytes().get(range.start..range.end).unwrap_or(&[]),
            None => &[],
        }
    }

    pub(crate) fn same_source(&self, other: &Self) -> bool {
        self.data.bytes() == other.data.bytes()
    }

    pub(crate) fn ligature_carets(
        &self,
        glyph: GlyphId,
        coords: &[i16],
        store: Option<&VarStore>,
    ) -> Result<Option<Vec<f64>>, FontError> {
        let mut outline = None;
        layout::ligature_carets(self, glyph, store, |point| {
            if outline.is_none() {
                outline = Some(self.raw_outline(glyph, coords)?);
            }
            outline
                .as_ref()
                .and_then(|outline| outline.points.get(usize::from(point)))
                .map(|point| point.x)
                .ok_or(FontError::Malformed("GDEF ligature point"))
        })
    }

    pub(crate) fn table_version(&self, tag: Tag) -> Option<u16> {
        let range = self.table_list.iter().find(|(wanted, _)| *wanted == tag)?.1;
        reader::u16_at(self.table_data(Some(range)), 0)
    }

    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let bytes = match &self.data {
            FontData::Static(_) => 0,
            FontData::Shared(bytes) => count
                .shared(
                    bytes.as_ptr() as usize,
                    Arc::strong_count(bytes),
                    crate::base::bytes::text(bytes.len()),
                    seen,
                )
                .unwrap_or(0),
        };
        bytes
            + self.table_list.capacity() * size_of::<(Tag, TableRange)>()
            + self.variations.axes.capacity() * size_of::<Axis>()
            + self.variations.avar.capacity() * size_of::<Vec<(i16, i16)>>()
            + self.variations.avar.iter().map(|map| map.capacity() * size_of::<(i16, i16)>()).sum::<usize>()
            + self.gpos.as_ref().map_or(0, |gpos| gpos.retained_heap_bytes(count))
            + self.gsub.as_ref().map_or(0, |gsub| gsub.retained_heap_bytes(count, seen))
            + self.colors.as_ref().map_or(0, |colors| colors.retained_heap_bytes())
    }

    /// Whether the font has a table with this tag.
    pub fn has_table(&self, tag: Tag) -> bool {
        self.table_list.iter().any(|(t, _)| *t == tag)
    }

    /// The tags of every table, in directory order.
    pub fn table_tags(&self) -> impl Iterator<Item = Tag> + '_ {
        self.table_list.iter().map(|(tag, _)| *tag)
    }

    pub fn glyph_count(&self) -> u16 {
        self.num_glyphs
    }

    pub fn metrics(&self) -> &FontMetrics {
        &self.metrics
    }

    pub fn units_per_em(&self) -> u16 {
        self.metrics.units_per_em
    }

    /// The variation axes from `fvar`; empty for a static font.
    pub fn axes(&self) -> &[Axis] {
        &self.variations.axes
    }

    /// The glyph `cmap` maps `c` to, or `None` (draw [`GlyphId::NOTDEF`]).
    pub fn glyph_index(&self, c: char) -> Option<GlyphId> {
        let glyph = cmap::lookup(self.table_data(self.tables.cmap), self.cmap, u32::from(c))?;
        (glyph.0 < self.num_glyphs).then_some(glyph)
    }

    /// The default-instance advance width from `hmtx`, in font units.
    pub fn default_advance(&self, glyph: GlyphId) -> u16 {
        let index = glyph.0.min(self.num_h_metrics - 1);
        u16_at(self.table_data(self.tables.hmtx), usize::from(index) * 4).unwrap_or(0)
    }

    pub fn glyph_class(&self, glyph: GlyphId) -> GlyphClass {
        layout::glyph_class(self, glyph)
    }

    /// The glyph's bounding box as stored in `glyf` (default instance), or
    /// `None` for a glyph without outline.
    pub fn stored_glyph_bounds(&self, glyph: GlyphId) -> Result<Option<[i16; 4]>, FontError> {
        glyf::stored_bounds(self, glyph)
    }

    /// Normalized F2Dot14 coordinates for user-space axis values; missing
    /// axes take their default.
    pub fn normalized_coords(&self, values: &[(Tag, f64)]) -> Vec<i16> {
        variation::normalize(&self.variations.axes, &self.variations.avar, values)
    }

    /// The glyph's contours in font units at normalized `coords`.
    pub fn raw_outline(&self, glyph: GlyphId, coords: &[i16]) -> Result<RawOutline, FontError> {
        glyf::resolve(self, coords, glyph).map(|(outline, _)| outline)
    }

    pub(crate) fn resolve_glyph(
        &self,
        glyph: GlyphId,
        coords: &[i16],
    ) -> Result<(RawOutline, [(f64, f64); 4]), FontError> {
        glyf::resolve(self, coords, glyph)
    }

    pub(crate) fn mvar_deltas(&self, coords: &[i16]) -> Result<Vec<(Tag, f64)>, FontError> {
        match self.tables.mvar {
            Some(range) if !coords.is_empty() => variation::mvar_deltas(self.table_data(Some(range)), coords),
            _ => Ok(Vec::new()),
        }
    }
}

fn parse_directory(bytes: &[u8]) -> Result<Vec<(Tag, TableRange)>, FontError> {
    let malformed = || FontError::Malformed("table directory");
    match tag_at(bytes, 0).ok_or_else(malformed)? {
        [0, 1, 0, 0] | [b't', b'r', b'u', b'e'] => {}
        [b'O', b'T', b'T', b'O'] => return Err(FontError::Unsupported("CFF outlines")),
        [b't', b't', b'c', b'f'] => return Err(FontError::Unsupported("font collection")),
        [b'w', b'O', b'F', b'F'] | [b'w', b'O', b'F', b'2'] => return Err(FontError::Unsupported("WOFF")),
        _ => return Err(FontError::Unsupported("not a TrueType font")),
    }
    let count = usize::from(u16_at(bytes, 4).ok_or_else(malformed)?);
    let mut tables = Vec::with_capacity(count);
    for index in 0..count {
        let record = 12 + index * 16;
        let tag = Tag(tag_at(bytes, record).ok_or_else(malformed)?);
        let offset = u32_at(bytes, record + 8).ok_or_else(malformed)?;
        let length = u32_at(bytes, record + 12).ok_or_else(malformed)?;
        let start = usize::try_from(offset).map_err(|_| malformed())?;
        let end =
            start.checked_add(usize::try_from(length).map_err(|_| malformed())?).ok_or_else(malformed)?;
        if end > bytes.len() {
            return Err(FontError::Malformed("table directory: table past the end of the file"));
        }
        tables.push((tag, TableRange { start, end }));
    }
    Ok(tables)
}
