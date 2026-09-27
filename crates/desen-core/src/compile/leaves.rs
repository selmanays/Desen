//! Where the leaves of a definition's things take their values from
//! (03 §9, §11): computed once per definition, since a thing's own and
//! template layers are fixed for as long as it stays mounted.

use std::collections::BTreeMap;

use crate::leaf;
use crate::schema::Leaf;

use super::{Layer, LayerKind};

/// A source of a leaf's value in one layer of a thing (03 §11.1): a
/// property line, by its index in the layer's `props`, or the layer's
/// `structure.spread`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Line(LayerKind, usize),
    Spread(LayerKind),
}

/// The leaves a thing of a definition takes a value for from somewhere
/// other than the schema default, each with its sources strongest first
/// (03 §11.1–§11.2): the thing's own lines by coverage, its own spread,
/// then the template root's lines and spread. A bind leaf is among them
/// even without a source, as the engine may hold its value (schema/00
/// §9.2). Every other leaf reads its schema default for as long as the
/// thing stays mounted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeafSources {
    /// The leaves, in ontology order.
    leaves: Vec<Leaf>,
    /// Where each leaf's sources end in `sources`; they start where the
    /// previous leaf's end.
    ends: Vec<u32>,
    sources: Vec<Source>,
    /// The bind leaves among them that some source can assign.
    assigned_binds: Vec<Leaf>,
}

impl LeafSources {
    /// The sources of a definition's things: its own layer and, for an
    /// instance root, its template root's layer.
    pub fn new(own: &Layer, template: Option<&Layer>) -> LeafSources {
        let mut by_leaf: BTreeMap<Leaf, Vec<Source>> = BTreeMap::new();
        let layers = [(LayerKind::Own, Some(own)), (LayerKind::Template, template)];
        for (kind, layer) in layers.into_iter().filter_map(|(kind, layer)| Some((kind, layer?))) {
            // A smaller coverage is stronger, then the earlier line.
            let mut lines: Vec<(Leaf, u32, usize)> = Vec::new();
            for (index, line) in layer.props.iter().enumerate() {
                let composite = line.composite.iter().map(|target| target.leaf);
                for leaf in line.whole.iter().copied().chain(composite) {
                    lines.push((leaf, line.coverage, index));
                }
            }
            lines.sort_unstable();
            // A line covering a leaf both whole and through a field is one
            // source.
            lines.dedup_by_key(|&mut (leaf, _, index)| (leaf, index));
            for (leaf, _, index) in lines {
                by_leaf.entry(leaf).or_default().push(Source::Line(kind, index));
            }
            if layer.spread.is_some() {
                for leaf in Leaf::all().filter(|&leaf| spread_reaches(leaf)) {
                    by_leaf.entry(leaf).or_default().push(Source::Spread(kind));
                }
            }
        }
        for leaf in Leaf::all().filter(|leaf| leaf.is_bind()) {
            by_leaf.entry(leaf).or_default();
        }
        let mut out = LeafSources::default();
        for (leaf, sources) in by_leaf {
            if leaf.is_bind() && !sources.is_empty() {
                out.assigned_binds.push(leaf);
            }
            out.leaves.push(leaf);
            out.sources.extend(sources);
            out.ends.push(out.sources.len() as u32);
        }
        out
    }

    /// The leaf's place among these leaves: `None` for a leaf that reads
    /// its schema default.
    pub fn slot(&self, leaf: Leaf) -> Option<usize> {
        self.leaves.binary_search(&leaf).ok()
    }

    /// The sources of the leaf in `slot`, strongest first.
    pub fn sources(&self, slot: usize) -> &[Source] {
        let start = slot.checked_sub(1).and_then(|previous| self.ends.get(previous)).copied().unwrap_or(0);
        let end = self.ends.get(slot).copied().unwrap_or(start);
        self.sources.get(start as usize..end as usize).unwrap_or_default()
    }

    /// The sources of a leaf, strongest first; none for a leaf that reads
    /// its schema default and for an unassigned bind leaf.
    pub fn of(&self, leaf: Leaf) -> &[Source] {
        self.slot(leaf).map_or(&[], |slot| self.sources(slot))
    }

    /// The number of leaves.
    pub fn len(&self) -> usize {
        self.leaves.len()
    }

    pub fn is_empty(&self) -> bool {
        self.leaves.is_empty()
    }

    /// The leaves, in ontology order.
    pub fn leaves(&self) -> &[Leaf] {
        &self.leaves
    }

    /// The bind leaves some source can assign, in ontology order.
    pub fn assigned_binds(&self) -> &[Leaf] {
        &self.assigned_binds
    }
}

/// Whether a `structure.spread` is a source of a leaf (03 §11): of every
/// leaf but `existence.mounted` and the `structure.*` ones, which a spread
/// never takes (03 §9 item 3). A static leaf keeps the source although no
/// spread sets it (03 §11.3 item 4): a spread that fails is reported at
/// the leaf that read it (07 §15), as it would be at any other.
pub fn spread_reaches(leaf: Leaf) -> bool {
    !leaf.path().starts_with("structure.") && leaf != leaf!("existence.mounted")
}
