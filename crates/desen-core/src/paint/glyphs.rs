//! Glyph resources (spec 09 §3.2 items 7–8): outlines come from the core's
//! fonts, are sent once when first used and released when no part uses them.

use std::collections::BTreeMap;

use desen_frame::{ColorLayer, Command, GlyphResource, Point, Resource};

use super::geom::Aabb;

/// A glyph outline in em units, y growing downward, synthetic bold and
/// oblique already applied.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlyphOutline {
    pub commands: Vec<Command>,
    /// COLR version 0 layers, for colour glyphs.
    pub color_layers: Option<Vec<ColorLayer>>,
}

/// Where outlines come from: the core's fonts (`crate::text`). Paint asks
/// once per glyph while the glyph stays in use.
/// Native text admits its complete actually drawn paragraph through the
/// same checked face decoder before entering this resource-only boundary.
pub trait GlyphSource {
    /// An unknown face or glyph gives an empty outline.
    fn outline(&mut self, face: u32, glyph: u32) -> GlyphOutline;
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    id: u64,
    used: u64,
    /// The outline's control-point box in em: curves stay inside it.
    em: Option<Aabb>,
}

#[derive(Debug, Default)]
pub(crate) struct GlyphCache {
    entries: BTreeMap<(u32, u32, bool), Entry>,
}

pub(crate) struct Use<'a> {
    pub serial: u64,
    pub next_id: &'a super::ids::Ids,
    pub source: &'a mut dyn GlyphSource,
    pub added: &'a mut Vec<Resource>,
}

impl GlyphCache {
    /// The resource id of a glyph used in frame `serial`; a new glyph gets an
    /// id and its outline goes to `added`.
    pub fn resolve(
        &mut self,
        face: u32,
        glyph: u32,
        mirrored: bool,
        at: &mut Use<'_>,
    ) -> (u64, Option<Aabb>) {
        if let Some(entry) = self.entries.get_mut(&(face, glyph, mirrored)) {
            entry.used = at.serial;
            return (entry.id, entry.em);
        }
        let mut outline = at.source.outline(face, glyph);
        if mirrored {
            mirror_outline(&mut outline);
        }
        let id = super::builder::next(at.next_id);
        let mut em = bounds(&outline.commands);
        for layer in outline.color_layers.iter().flatten() {
            if let Some(b) = bounds(&layer.commands) {
                em = Some(Aabb::union_opt(em, b));
            }
        }
        at.added.push(Resource::Glyph(GlyphResource {
            id,
            commands: outline.commands,
            color_layers: outline.color_layers,
        }));
        self.entries.insert((face, glyph, mirrored), Entry { id, used: at.serial, em });
        (id, em)
    }

    /// Drops every glyph not used in frame `serial`, in key order.
    pub fn sweep(&mut self, serial: u64, removed: &mut Vec<u64>) {
        self.entries.retain(|_, entry| {
            let keep = entry.used == serial;
            if !keep {
                removed.push(entry.id);
            }
            keep
        });
    }
}

pub(super) fn bounds(commands: &[Command]) -> Option<Aabb> {
    let mut b: Option<Aabb> = None;
    let mut add = |p: &Point| {
        let (x, y) = (p.x as f64, p.y as f64);
        if x.is_finite() && y.is_finite() {
            b = Some(Aabb::union_opt(b, Aabb { x0: x, y0: y, x1: x, y1: y }));
        }
    };
    for command in commands {
        match command {
            Command::Move(p) | Command::Line(p) => add(p),
            Command::Quad(c, p) | Command::Conic(c, p, _) => {
                add(c);
                add(p);
            }
            Command::Cubic(c1, c2, p) => {
                add(c1);
                add(c2);
                add(p);
            }
            Command::Close => {}
        }
    }
    b
}

// Append in paint/glyphs.rs; Entry has no further owning allocation.
#[cfg(test)]
impl GlyphCache {
    pub(crate) fn retained_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        count.map(self.entries.len(), std::mem::size_of::<(u32, u32, bool)>(), std::mem::size_of::<Entry>())
    }
}

/// Actual-outline fallback when Unicode supplies no character counterpart.
/// Preserve colour order/foreground markers and every non-x coordinate.
fn mirror_outline(outline: &mut GlyphOutline) {
    let mut all = bounds(&outline.commands);
    for layer in outline.color_layers.iter().flatten() {
        if let Some(rect) = bounds(&layer.commands) {
            all = Some(Aabb::union_opt(all, rect));
        }
    }
    let Some(rect) = all else { return };
    let axis = (rect.x0 + rect.x1) as f32;
    let reflect = |point: &mut Point| {
        point.x = axis - point.x;
    };
    let commands = |values: &mut [Command]| {
        for value in values {
            match value {
                Command::Move(p) | Command::Line(p) => reflect(p),
                Command::Quad(c, p) | Command::Conic(c, p, _) => {
                    reflect(c);
                    reflect(p);
                }
                Command::Cubic(a, b, p) => {
                    reflect(a);
                    reflect(b);
                    reflect(p);
                }
                Command::Close => {}
            }
        }
    };
    commands(&mut outline.commands);
    for layer in outline.color_layers.iter_mut().flatten() {
        commands(&mut layer.commands);
    }
}
