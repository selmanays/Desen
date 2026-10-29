//! Where the leaves of a definition's things take their values from
//! (03 §9, §11): computed once per definition, since a thing's own and
//! template layers are fixed for as long as it stays mounted.

use std::collections::BTreeMap;

use crate::leaf;
use crate::schema::Leaf;

use super::{Layer, LayerKind};

#[cfg(test)]
thread_local! {
    static SLOT_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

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
#[derive(Debug, Clone, Default, Eq)]
pub struct LeafSources {
    shared: Option<std::rc::Rc<LeafSources>>,
    /// The leaves, in ontology order.
    leaves: Vec<Leaf>,
    /// The first schema-index block in `slots`; each block maps its set
    /// leaves to consecutive source slots.
    first_block: usize,
    slots: Vec<LeafSlots>,
    /// Where each leaf's sources end in `sources`; they start where the
    /// previous leaf's end.
    ends: Vec<u32>,
    sources: Vec<Source>,
    /// The bind leaves among them that some source can assign.
    assigned_binds: Vec<Leaf>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LeafSlots {
    bits: u64,
    first_slot: u32,
}

impl LeafSources {
    pub(super) fn shared(tables: std::rc::Rc<Self>) -> Self {
        Self { shared: Some(tables), ..Self::default() }
    }
    pub(super) fn shared_bytes(
        shared: &std::rc::Rc<Self>,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        count
            .shared(
                std::rc::Rc::as_ptr(shared) as usize,
                std::rc::Rc::strong_count(shared),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<LeafSources>(),
                seen,
            )
            .map_or(0, |bytes| bytes + shared.heap_bytes(seen, count))
    }
    fn tables(&self) -> &Self {
        self.shared.as_deref().map_or(self, Self::tables)
    }

    /// About how many heap bytes its tables hold.
    pub(crate) fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        if let Some(shared) = &self.shared {
            return Self::shared_bytes(shared, seen, count);
        }
        let LeafSources { shared: _, leaves, first_block: _, slots, ends, sources, assigned_binds } = self;
        leaves.capacity() * std::mem::size_of::<Leaf>()
            + slots.capacity() * std::mem::size_of::<LeafSlots>()
            + ends.capacity() * std::mem::size_of::<u32>()
            + sources.capacity() * std::mem::size_of::<Source>()
            + assigned_binds.capacity() * std::mem::size_of::<Leaf>()
    }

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
        if let (Some(first), Some(last)) = (out.leaves.first(), out.leaves.last()) {
            out.first_block = first.index() / u64::BITS as usize;
            let last_block = last.index() / u64::BITS as usize;
            out.slots.resize(last_block - out.first_block + 1, LeafSlots::default());
            for (slot, leaf) in out.leaves.iter().enumerate() {
                let index = leaf.index();
                let block = &mut out.slots[index / u64::BITS as usize - out.first_block];
                if block.bits == 0 {
                    block.first_slot = slot as u32;
                }
                block.bits |= 1 << (index % u64::BITS as usize);
            }
        }
        out
    }

    /// The leaf's place among these leaves: `None` for a leaf that reads
    /// its schema default.
    pub fn slot(&self, leaf: Leaf) -> Option<usize> {
        if let Some(shared) = &self.shared {
            return shared.slot(leaf);
        }
        let index = leaf.index();
        let block = (index / u64::BITS as usize).checked_sub(self.first_block)?;
        let slots = self.slots.get(block)?;
        let bit = 1 << (index % u64::BITS as usize);
        (slots.bits & bit != 0)
            .then(|| slots.first_slot as usize + (slots.bits & (bit - 1)).count_ones() as usize)
    }

    /// The sources of the leaf in `slot`, strongest first.
    pub fn sources(&self, slot: usize) -> &[Source] {
        if let Some(shared) = &self.shared {
            return shared.sources(slot);
        }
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
        if let Some(shared) = &self.shared {
            return shared.len();
        }
        self.leaves.len()
    }

    pub fn is_empty(&self) -> bool {
        if let Some(shared) = &self.shared {
            return shared.is_empty();
        }
        self.leaves.is_empty()
    }

    /// The leaves, in ontology order.
    pub fn leaves(&self) -> &[Leaf] {
        if let Some(shared) = &self.shared {
            return shared.leaves();
        }
        &self.leaves
    }

    /// The bind leaves some source can assign, in ontology order.
    pub fn assigned_binds(&self) -> &[Leaf] {
        if let Some(shared) = &self.shared {
            return shared.assigned_binds();
        }
        &self.assigned_binds
    }
}

impl PartialEq for LeafSources {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.tables(), other.tables());
        a.leaves == b.leaves
            && a.first_block == b.first_block
            && a.slots == b.slots
            && a.ends == b.ends
            && a.sources == b.sources
            && a.assigned_binds == b.assigned_binds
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::Program;
    use std::cell::Cell;

    #[test]
    fn source_slots_keep_their_order_without_searching_leaves() {
        let files = [
            (
                "package.dsn",
                "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  \
                     engine: \"1.0\"\n  entry: s\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n\n  thing instance\n    structure.instance: tile\n    \
                     appearance.fill.color: #FF00FF\n    layout.distribution.padding: 4\n\n  \
                     thing spread\n    structure.spread: { existence.opacity: 0.75 }\n\n  \
                     thing sparse\n    identity.tags: [one, two]\n    \
                     accessibility.actions.custom: [{ name: \"go\", label: \"Go\" }]\n",
            ),
            (
                "templates/tile.dsn",
                "thing tile\n  structure.template: true\n  appearance.fill.color: #00FF00\n  \
                     layout.distribution.padding: 8\n",
            ),
        ];
        let files: Vec<(String, Vec<u8>)> =
            files.iter().map(|(path, text)| ((*path).to_string(), text.as_bytes().to_vec())).collect();
        let (package, diagnostics) = crate::check::check_files(&files);
        // Any spread is a source of every leaf it reaches; this one's
        // constants are only the warning of 03 §9 item 9.
        let codes: Vec<&str> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["D2113"], "{diagnostics:#?}");
        let program = Program::new(&package.unwrap()).unwrap();
        let empty = LeafSources::default();
        SLOT_COMPARISONS.with(|n| n.set(0));
        for _ in 0..3 {
            for leaf in Leaf::all() {
                assert_eq!(empty.slot(leaf), None);
                for def in &program.defs {
                    let expected = def.leaves.leaves().iter().position(|&source| source == leaf);
                    assert_eq!(def.leaves.slot(leaf), expected, "{}: {}", def.name, leaf.path());
                    assert_eq!(
                        def.leaves.of(leaf),
                        expected.map_or(&[][..], |slot| def.leaves.sources(slot)),
                        "{}: {}",
                        def.name,
                        leaf.path(),
                    );
                }
            }
        }
        assert_eq!(SLOT_COMPARISONS.with(Cell::get), 0, "resolved leaves need no key comparisons");
    }
}
