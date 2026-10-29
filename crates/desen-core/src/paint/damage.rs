//! Change detection and damage (spec 09 §3.2 items 6 and 14).
//!
//! Every frame is flattened into records: the layers, parent first, and the
//! drawable parts in paint order with their device-px bounds. Comparing two
//! frames' records says whether anything changed and which pixels may
//! differ: the old and new bounds of every part that was added, removed,
//! changed, moved within the paint order or lies under a changed layer.

use desen_frame::{Backdrop, Blend, Clip, Filter, Layer, PartKind, Rect};

use crate::base::hash::WordMap;

use super::geom::Aabb;

/// Integer device px, `x1` and `y1` exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IRect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl IRect {
    /// The pixels touched by `b`, inside a `width` × `height` window.
    pub fn covering(b: Aabb, width: i64, height: i64) -> Option<IRect> {
        let clamp = |v: f64, max: i64| v.clamp(0.0, max as f64) as i64;
        let r = IRect {
            x0: clamp(b.x0.floor(), width),
            y0: clamp(b.y0.floor(), height),
            x1: clamp(b.x1.ceil(), width),
            y1: clamp(b.y1.ceil(), height),
        };
        (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
    }

    fn union(self, o: IRect) -> IRect {
        IRect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    fn intersects(self, o: IRect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }

    fn area(self) -> i64 {
        (self.x1 - self.x0).saturating_mul(self.y1 - self.y0)
    }
}

/// A layer's own properties: everything but its parts.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayerProps {
    transform: [f32; 9],
    opacity: f32,
    blend: Blend,
    blur: f32,
    filters: Vec<Filter>,
    backdrop: Option<Backdrop>,
    clip: Option<Clip>,
    mask: Option<Box<Layer>>,
}

impl LayerProps {
    pub fn of(layer: &Layer) -> LayerProps {
        LayerProps {
            transform: layer.transform,
            opacity: layer.opacity,
            blend: layer.blend,
            blur: layer.blur,
            filters: layer.filters.clone(),
            backdrop: layer.backdrop,
            clip: layer.clip,
            mask: layer.mask.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct LayerRecord {
    pub id: u64,
    /// 0 for the root layer.
    pub parent: u64,
    pub props: Option<LayerProps>,
    /// Empty layers are left out of the Frame.
    pub kept: bool,
}

/// What a record draws: a leaf part, or a layer's backdrop.
#[allow(clippy::large_enum_variant, reason = "nearly every record is a part; boxing would allocate per part")]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Leaf {
    Part(PartKind),
    Backdrop(Backdrop),
}

#[derive(Debug, Clone)]
pub(crate) struct PartRecord {
    pub id: u64,
    pub layer: u64,
    pub leaf: Leaf,
    pub bounds: Option<IRect>,
    /// For a backdrop: the pixels it reads (its blur reaches past its shape).
    pub reads: Option<IRect>,
}

#[derive(Debug, Default)]
pub(crate) struct Records {
    pub layers: Vec<LayerRecord>,
    pub parts: Vec<PartRecord>,
}

impl Records {
    pub fn clear(&mut self) {
        self.layers.clear();
        self.parts.clear();
    }
}

/// Damage rectangles are merged down to at most this many.
const MAX_DAMAGE_RECTS: usize = 16;

/// A union of device-px rectangles, kept as a few disjoint-ish rectangles.
#[derive(Debug)]
pub(crate) struct Damage {
    rects: Vec<IRect>,
}

impl Damage {
    pub fn new() -> Self {
        Damage { rects: Vec::new() }
    }

    pub fn add(&mut self, r: Option<IRect>) {
        let Some(mut r) = r else { return };
        // Absorb every rectangle the new one touches, until none does.
        while let Some(i) = self.rects.iter().position(|o| o.intersects(r)) {
            r = r.union(self.rects.swap_remove(i));
        }
        self.rects.push(r);
        while self.rects.len() > MAX_DAMAGE_RECTS {
            self.merge_cheapest_pair();
        }
    }

    fn merge_cheapest_pair(&mut self) {
        let mut best: Option<(i64, usize, usize)> = None;
        for (i, a) in self.rects.iter().enumerate() {
            for (j, b) in self.rects.iter().enumerate().skip(i + 1) {
                let growth = a.union(*b).area().saturating_sub(a.area()).saturating_sub(b.area());
                if best.is_none_or(|(g, _, _)| growth < g) {
                    best = Some((growth, i, j));
                }
            }
        }
        if let Some((_, i, j)) = best {
            let b = self.rects.swap_remove(j);
            if let Some(a) = self.rects.get_mut(i) {
                *a = a.union(b);
            }
        }
    }

    fn touches(&self, r: IRect) -> bool {
        self.rects.iter().any(|o| o.intersects(r))
    }

    pub fn to_frame(&self) -> Vec<Rect> {
        self.rects
            .iter()
            .map(|r| Rect::new(r.x0 as f32, r.y0 as f32, (r.x1 - r.x0) as f32, (r.y1 - r.y0) as f32))
            .collect()
    }
}

/// Compares two frames' records; adds the pixels that may differ to
/// `damage` and says whether any layer or part changed.
pub(crate) fn diff(old: &Records, new: &Records, damage: &mut Damage) -> bool {
    let mut changed = false;

    let mut old_layers: Vec<(u64, usize)> =
        old.layers.iter().enumerate().filter(|(_, l)| l.kept).map(|(i, l)| (l.id, i)).collect();
    old_layers.sort_unstable();
    // Whether each new layer, or any layer above it, differs from before.
    let mut layer_changed: WordMap<u64, bool> = WordMap::default();
    for layer in new.layers.iter().filter(|l| l.kept) {
        let parent_changed = layer.parent != 0 && layer_changed.get(&layer.parent).copied().unwrap_or(true);
        let this = match find(&old_layers, layer.id).and_then(|i| old.layers.get(i)) {
            Some(o) => o.parent != layer.parent || o.props != layer.props || parent_changed,
            None => true,
        };
        changed |= this;
        layer_changed.insert(layer.id, this);
    }
    changed |= old_layers.iter().any(|(id, _)| !layer_changed.contains_key(id));

    let mut old_parts: Vec<(u64, usize)> = old.parts.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    old_parts.sort_unstable();
    let mut old_seen = vec![false; old.parts.len()];
    // (old index, new index) of the parts in both frames, in new paint order.
    let mut common: Vec<(usize, usize)> = Vec::new();
    for (ni, part) in new.parts.iter().enumerate() {
        let Some((oi, o)) = find(&old_parts, part.id).and_then(|i| old.parts.get(i).map(|o| (i, o))) else {
            changed = true;
            damage.add(part.bounds);
            continue;
        };
        if let Some(seen) = old_seen.get_mut(oi) {
            *seen = true;
        }
        let under_changed_layer = layer_changed.get(&part.layer).copied().unwrap_or(true);
        if o.layer != part.layer || under_changed_layer || o.leaf != part.leaf || o.bounds != part.bounds {
            changed = true;
            damage.add(o.bounds);
            damage.add(part.bounds);
        }
        common.push((oi, ni));
    }
    for (o, seen) in old.parts.iter().zip(&old_seen) {
        if !seen {
            changed = true;
            damage.add(o.bounds);
        }
    }

    // Parts whose order changed relative to others: everything outside a
    // longest run that kept its order. Where two parts swapped, at least one
    // of them is outside that run, and the pixels that differ lie in both.
    let old_order: Vec<usize> = common.iter().map(|&(oi, _)| oi).collect();
    for (keeps_order, &(oi, ni)) in longest_increasing(&old_order).iter().zip(&common) {
        if !keeps_order {
            changed = true;
            damage.add(old.parts.get(oi).and_then(|p| p.bounds));
            damage.add(new.parts.get(ni).and_then(|p| p.bounds));
        }
    }

    // A backdrop shows what is behind it: when that changes, so does it.
    let backdrops: Vec<(IRect, Option<IRect>)> =
        new.parts.iter().filter_map(|p| p.reads.map(|reads| (reads, p.bounds))).collect();
    let mut pending: Vec<bool> = vec![true; backdrops.len()];
    loop {
        let mut grew = false;
        for ((reads, bounds), pending) in backdrops.iter().zip(pending.iter_mut()) {
            if *pending && damage.touches(*reads) {
                *pending = false;
                damage.add(*bounds);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    changed
}

fn find(sorted: &[(u64, usize)], id: u64) -> Option<usize> {
    sorted.binary_search_by_key(&id, |&(k, _)| k).ok().and_then(|i| sorted.get(i)).map(|&(_, index)| index)
}

/// Marks the members of one longest strictly increasing subsequence.
fn longest_increasing(seq: &[usize]) -> Vec<bool> {
    const NO: usize = usize::MAX;
    let mut tails: Vec<usize> = Vec::new();
    let mut previous = vec![NO; seq.len()];
    for (i, &value) in seq.iter().enumerate() {
        let pos = tails.partition_point(|&t| seq.get(t).is_some_and(|&v| v < value));
        if pos > 0
            && let (Some(p), Some(&t)) = (previous.get_mut(i), tails.get(pos - 1))
        {
            *p = t;
        }
        if pos == tails.len() {
            tails.push(i);
        } else if let Some(t) = tails.get_mut(pos) {
            *t = i;
        }
    }
    let mut member = vec![false; seq.len()];
    let mut at = tails.last().copied().unwrap_or(NO);
    while let Some(m) = member.get_mut(at) {
        *m = true;
        at = previous.get(at).copied().unwrap_or(NO);
    }
    member
}

// Inline entries are stored in their Vec buffers.
#[cfg(test)]
impl Records {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        use std::mem::size_of;
        self.layers.capacity() * size_of::<LayerRecord>()
            + self.parts.capacity() * size_of::<PartRecord>()
            + self
                .layers
                .iter()
                .filter_map(|layer| layer.props.as_ref())
                .map(|props| props.filters.capacity() * size_of::<Filter>())
                .sum::<usize>()
            + self
                .parts
                .iter()
                .map(|part| match &part.leaf {
                    Leaf::Part(kind) => super::frames::bytes::part_heap_bytes(kind),
                    Leaf::Backdrop(_) => 0,
                })
                .sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Option<IRect> {
        Some(IRect { x0, y0, x1, y1 })
    }

    #[test]
    fn covering_rounds_outward_and_clips_to_the_window() {
        let b = Aabb { x0: -3.5, y0: 1.2, x1: 10.1, y1: 500.0 };
        assert_eq!(IRect::covering(b, 100, 100), r(0, 1, 11, 100));
        assert_eq!(IRect::covering(Aabb::UNBOUNDED, 8, 6), r(0, 0, 8, 6));
        assert_eq!(IRect::covering(Aabb { x0: 200.0, y0: 0.0, x1: 300.0, y1: 5.0 }, 100, 100), None);
    }

    #[test]
    fn overlapping_damage_merges_and_disjoint_damage_stays_apart() {
        let mut d = Damage::new();
        d.add(r(0, 0, 10, 10));
        d.add(r(50, 50, 60, 60));
        d.add(r(5, 5, 20, 20));
        assert_eq!(d.rects, vec![r(50, 50, 60, 60).unwrap(), r(0, 0, 20, 20).unwrap()]);
    }

    #[test]
    fn damage_is_capped_by_merging_the_cheapest_pair() {
        let mut d = Damage::new();
        for i in 0..(MAX_DAMAGE_RECTS as i64 + 1) {
            d.add(r(i * 10, 0, i * 10 + 5, 5));
        }
        assert_eq!(d.rects.len(), MAX_DAMAGE_RECTS);
    }

    #[test]
    fn longest_increasing_keeps_the_most_parts_in_place() {
        // One part moved from the end to the front.
        assert_eq!(longest_increasing(&[4, 0, 1, 2, 3]), vec![false, true, true, true, true]);
        assert_eq!(longest_increasing(&[0, 1, 2]), vec![true, true, true]);
        assert_eq!(longest_increasing(&[]), Vec::<bool>::new());
    }
}
