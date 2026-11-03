//! A face: a font at one instance of its variation axes, optionally with a
//! synthetic oblique (TX3), and its glyph outlines as Frame commands.

use desen_frame::{Command, Point};

use super::font::{Font, FontError, GlyphClass, GlyphId, Hvar, RawOutline, Tag, VarStore};

/// tan(SYNTHETIC_OBLIQUE) for the 12° of spec 07 §17, as a constant so that
/// every platform shears identically.
pub const SYNTHETIC_OBLIQUE_SHEAR: f64 = 0.212_556_561_670_022_13;

/// Font-wide metrics of a face in font units, y growing upward, with
/// variations applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceMetrics {
    pub units_per_em: f64,
    /// `hhea` ascender (above the baseline, positive).
    pub ascender: f64,
    /// `hhea` descender (below the baseline, usually negative).
    pub descender: f64,
    pub line_gap: f64,
    pub x_height: Option<f64>,
    pub cap_height: Option<f64>,
    /// `post`: the top of the underline relative to the baseline (usually
    /// negative) and its thickness.
    pub underline_position: f64,
    pub underline_thickness: f64,
    /// `OS/2`: the top of the strikeout relative to the baseline and its
    /// thickness.
    pub strikeout_position: f64,
    pub strikeout_thickness: f64,
}

/// Vertical metrics at a size, in px. `ascent` and `descent` are distances
/// from the baseline (both positive for ordinary fonts).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMetrics {
    pub ascent: f64,
    pub descent: f64,
    pub line_gap: f64,
}

impl LineMetrics {
    /// The natural line height of TX5: ascender − descender + line gap.
    pub fn height(&self) -> f64 {
        self.ascent + self.descent + self.line_gap
    }
}

#[derive(Debug, Clone)]
pub struct Face {
    font: Font,
    coords: Vec<i16>,
    synthetic_oblique: bool,
    hvar: Option<Hvar>,
    gdef_store: Option<VarStore>,
    metrics: FaceMetrics,
}

impl Face {
    /// The face at user-space axis values (for example `wght` 700); axes
    /// without a value take their default. Values for a static font are
    /// ignored.
    pub fn new(mut font: Font, axis_values: &[(Tag, f64)]) -> Result<Face, FontError> {
        let coords = if font.axes().is_empty() { Vec::new() } else { font.normalized_coords(axis_values) };
        font.select_layout_instance(&coords)?;
        let varied = coords.iter().any(|&c| c != 0);
        let hvar = match font.tables.hvar {
            Some(range) if varied => Some(Hvar::new(font.table_data(Some(range)), &coords)?),
            _ => None,
        };
        let gdef_store = match (&font.gdef, varied) {
            (Some(gdef), true) => match gdef.var_store {
                Some(offset) => Some(VarStore::new(font.table_data(font.tables.gdef), offset, &coords)?),
                None => None,
            },
            _ => None,
        };
        let metrics = face_metrics(&font, if varied { &coords } else { &[] })?;
        Ok(Face { font, coords, synthetic_oblique: false, hvar, gdef_store, metrics })
    }

    /// This face sheared by SYNTHETIC_OBLIQUE (TX3).
    pub fn with_synthetic_oblique(mut self) -> Face {
        self.synthetic_oblique = true;
        self
    }

    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.font.retained_heap_bytes(count, seen)
            + self.coords.capacity() * std::mem::size_of::<i16>()
            + self.hvar.as_ref().map_or(0, Hvar::retained_heap_bytes)
            + self.gdef_store.as_ref().map_or(0, VarStore::retained_heap_bytes)
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    /// Normalized F2Dot14 coordinates, one per `fvar` axis.
    pub fn coords(&self) -> &[i16] {
        &self.coords
    }

    pub fn is_synthetic_oblique(&self) -> bool {
        self.synthetic_oblique
    }

    pub fn metrics(&self) -> &FaceMetrics {
        &self.metrics
    }

    pub fn units_per_em(&self) -> f64 {
        self.metrics.units_per_em
    }

    /// Vertical metrics at `size` px per em.
    pub fn line_metrics(&self, size: f64) -> LineMetrics {
        let scale = size / self.metrics.units_per_em;
        LineMetrics {
            ascent: self.metrics.ascender * scale,
            descent: -self.metrics.descender * scale + 0.0,
            line_gap: self.metrics.line_gap * scale,
        }
    }

    pub fn glyph_index(&self, c: char) -> Option<GlyphId> {
        self.font.glyph_index(c)
    }

    /// Whether `cmap` maps every character of `text`.
    pub fn covers(&self, text: &str) -> bool {
        text.chars().all(|c| self.glyph_index(c).is_some())
    }

    pub fn glyph_class(&self, glyph: GlyphId) -> GlyphClass {
        self.font.glyph_class(glyph)
    }

    fn is_varied(&self) -> bool {
        self.coords.iter().any(|&c| c != 0)
    }

    /// The advance width in font units at this instance: `hmtx` plus the
    /// `HVAR` delta, or the phantom-point deltas when `HVAR` is absent.
    pub fn advance(&self, glyph: GlyphId) -> f64 {
        let base = f64::from(self.font.default_advance(glyph));
        if !self.is_varied() {
            return base;
        }
        let hvar_delta = self.hvar.as_ref().and_then(|hvar| {
            let table = self.font.table_data(self.font.tables.hvar);
            hvar.advance_delta(table, glyph)
        });
        match hvar_delta {
            Some(delta) => base + delta,
            None => match self.font.resolve_glyph(glyph, &self.coords) {
                Ok((_, phantom)) => base + phantom[1].0 - phantom[0].0,
                Err(_) => base,
            },
        }
    }

    pub(crate) fn same_instance(&self, other: &Self) -> bool {
        self.synthetic_oblique == other.synthetic_oblique
            && self.coords == other.coords
            && self.font.same_source(&other.font)
    }

    /// Interior caret positions at the actual face instance, in px.
    pub(crate) fn ligature_carets(&self, glyph: GlyphId, size: f64) -> Result<Option<Vec<f64>>, FontError> {
        self.font.ligature_carets(glyph, &self.coords, self.gdef_store()).map(|positions| {
            positions.map(|positions| positions.into_iter().map(|x| x * size / self.units_per_em()).collect())
        })
    }

    pub(crate) fn gdef_store(&self) -> Option<&VarStore> {
        self.gdef_store.as_ref()
    }

    /// The glyph's contours in font units at this instance, y upward,
    /// without the synthetic oblique.
    pub fn raw_outline(&self, glyph: GlyphId) -> Result<RawOutline, FontError> {
        self.font.raw_outline(glyph, &self.coords)
    }

    /// The glyph outline as path commands in em units with y growing
    /// downward (spec 09 §3.2 item 8), the synthetic oblique applied.
    /// Actual COLR v0 layers, in painter order; foreground stays dynamic.
    pub fn color_layers(&self, glyph: GlyphId) -> Result<Option<Vec<desen_frame::ColorLayer>>, FontError> {
        let Some(layers) = self.font.colors.as_ref().and_then(|c| c.layers(glyph)) else { return Ok(None) };
        layers
            .map(|(glyph, color)| {
                self.outline(glyph).map(|commands| desen_frame::ColorLayer { commands, color })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// The complete native outline, including every actual COLR layer.
    /// Both paragraph admission and the resource source use this decoder.
    pub(crate) fn glyph_outline(&self, glyph: GlyphId) -> Result<crate::paint::GlyphOutline, FontError> {
        if let Some(layers) = self.color_layers(glyph)? {
            return Ok(crate::paint::GlyphOutline { commands: Vec::new(), color_layers: Some(layers) });
        }
        Ok(crate::paint::GlyphOutline { commands: self.outline(glyph)?, color_layers: None })
    }

    pub fn outline(&self, glyph: GlyphId) -> Result<Vec<Command>, FontError> {
        let outline = self.raw_outline(glyph)?;
        let shear = if self.synthetic_oblique { SYNTHETIC_OBLIQUE_SHEAR } else { 0.0 };
        Ok(outline_commands(&outline, 1.0 / self.metrics.units_per_em, shear))
    }
}

fn face_metrics(font: &Font, coords: &[i16]) -> Result<FaceMetrics, FontError> {
    let m = font.metrics();
    let deltas = font.mvar_deltas(coords)?;
    let delta = |tag: &[u8; 4]| deltas.iter().find(|(t, _)| t.0 == *tag).map_or(0.0, |(_, d)| *d);
    Ok(FaceMetrics {
        units_per_em: f64::from(m.units_per_em),
        ascender: f64::from(m.ascender) + delta(b"hasc"),
        descender: f64::from(m.descender) + delta(b"hdsc"),
        line_gap: f64::from(m.line_gap) + delta(b"hlgp"),
        x_height: m.x_height.map(|v| f64::from(v) + delta(b"xhgt")),
        cap_height: m.cap_height.map(|v| f64::from(v) + delta(b"cpht")),
        underline_position: f64::from(m.underline_position) + delta(b"undo"),
        underline_thickness: f64::from(m.underline_thickness) + delta(b"unds"),
        strikeout_position: f64::from(m.strikeout_position) + delta(b"stro"),
        strikeout_thickness: f64::from(m.strikeout_size) + delta(b"strs"),
    })
}

/// Converts TrueType contours (quadratic, with implied on-curve midpoints
/// between consecutive off-curve points) into path commands. Font units
/// are multiplied by `scale`, y is flipped to grow downward, and x is
/// sheared by `shear` per unit of height above the baseline.
pub fn outline_commands(outline: &RawOutline, scale: f64, shear: f64) -> Vec<Command> {
    // Adding +0 turns a negated zero into +0, so equal outlines are equal bits.
    let point =
        |x: f64, y: f64| Point { x: ((x + shear * y) * scale + 0.0) as f32, y: (-y * scale + 0.0) as f32 };
    let mut commands = Vec::with_capacity(outline.points.len() + outline.contour_ends.len() * 2);
    let mut start = 0;
    for &end in &outline.contour_ends {
        let Some(contour) = outline.points.get(start..=end) else { break };
        start = end + 1;
        let Some(first) = contour.first() else { continue };
        let Some(last) = contour.last() else { continue };
        let n = contour.len();
        // Start on an on-curve point, or at the implied midpoint between the
        // last and first points when every point is off-curve.
        let on_curve = contour.iter().position(|p| p.on_curve);
        let origin = match on_curve.and_then(|index| contour.get(index)) {
            Some(p) => (p.x, p.y),
            None => ((last.x + first.x) / 2.0, (last.y + first.y) / 2.0),
        };
        let all_off = on_curve.is_none();
        let first_index = on_curve.unwrap_or(0);
        commands.push(Command::Move(point(origin.0, origin.1)));
        let mut pending: Option<(f64, f64)> = None;
        let steps = if all_off { n } else { n - 1 };
        for k in 1..=steps {
            let index = if all_off { (k - 1) % n } else { (first_index + k) % n };
            let Some(p) = contour.get(index) else { break };
            if p.on_curve {
                match pending.take() {
                    Some(control) => {
                        commands.push(Command::Quad(point(control.0, control.1), point(p.x, p.y)));
                    }
                    None => commands.push(Command::Line(point(p.x, p.y))),
                }
            } else {
                if let Some(control) = pending {
                    let mid = ((control.0 + p.x) / 2.0, (control.1 + p.y) / 2.0);
                    commands.push(Command::Quad(point(control.0, control.1), point(mid.0, mid.1)));
                }
                pending = Some((p.x, p.y));
            }
        }
        // Back to the start: a pending control point makes a final curve;
        // a straight closing edge is implied by Close.
        if let Some(control) = pending {
            commands.push(Command::Quad(point(control.0, control.1), point(origin.0, origin.1)));
        }
        commands.push(Command::Close);
    }
    commands
}
