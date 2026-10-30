//! Native state retained through one replacement and its initial layout.
//! Raw references keep their owners; graph nodes and active work restart.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{LayerKind, Runtime, world::World};
use crate::compile::{DefId, Program};
use crate::diag::Diagnostic;
use crate::types::Type;
use crate::value::{Record, ThingRef, Value};

pub(crate) type CellKey = (usize, Rc<str>, LayerKind, Rc<str>);

pub(crate) struct Cell {
    definition: DefId,
    declaration: usize,
    value: Value,
}

#[derive(Clone)]
pub(crate) struct Destination {
    pub identity: String,
    pub arguments: Record,
    pub overlay: bool,
}

/// Opaque cross-revision state; it owns actual declared types through the
/// old immutable Program and carries no synthetic state or geometry.
pub struct ReloadState {
    program: Rc<Program>,
    cells: BTreeMap<CellKey, Cell>,
    pub(crate) destinations: Vec<Destination>,
    pub(crate) configured_entry: Option<String>,
    pub(crate) source_entry: Option<usize>,
    pub(crate) navigation_restored: bool,
    pub(crate) current: Option<usize>,
    pub(crate) roots: BTreeMap<ThingRef, usize>,
    request_cursor: u64,
    mount_cursor: u64,
    store: BTreeMap<[u8; 32], Vec<u8>>,
    stored_bytes: usize,
    resources: Option<super::requests::ReloadResources>,
    thing_generations: Vec<u32>,
}

impl Runtime {
    pub(crate) fn reload_state(&self) -> Result<ReloadState, Vec<Diagnostic>> {
        let mut cells = BTreeMap::new();
        for (destination, root) in self.w.destinations.iter().enumerate() {
            let mut todo = vec![root.root];
            while let Some(reference) = todo.pop() {
                let Some(thing) = self.w.thing(reference) else { continue };
                for (layer, definition, nodes) in [
                    (LayerKind::Own, Some(thing.def), &thing.own),
                    (LayerKind::Template, thing.template, &thing.template_decls),
                ] {
                    let Some(definition) = definition else { continue };
                    let Some(def) = self.w.program.def(definition) else { continue };
                    for (declaration, (local, node)) in def.layer.locals.iter().zip(&nodes.locals).enumerate()
                    {
                        let Some(value) = self.g.stored_cell(*node) else {
                            return Err(vec![Diagnostic::new(
                                "R7011",
                                "A mounted local has no stored native cell.",
                            )]);
                        };
                        value.retain_reference_types(&self.w.program);
                        cells.insert(
                            (destination, thing.identity.clone(), layer, local.name.clone()),
                            Cell { definition, declaration, value: value.clone() },
                        );
                    }
                }
                todo.extend(self.w.child_things(reference));
            }
        }
        let destinations = super::navigation::reload_destinations(&self.w);
        for destination in &destinations {
            Value::record(destination.arguments.clone()).retain_reference_types(&self.w.program);
        }
        Ok(ReloadState {
            program: self.w.program.clone(),
            cells,
            destinations,
            current: Some(0),
            roots: BTreeMap::new(),
            configured_entry: self.w.program.entry.map(|entry| self.w.program.runtime_identity(entry)),
            source_entry: self
                .w
                .destinations
                .iter()
                .position(|destination| Some(destination.root) == self.w.source_entry),
            navigation_restored: false,
            request_cursor: self.request_cursor(),
            mount_cursor: self.w.mount_seq,
            store: self.w.store.clone(),
            stored_bytes: self.w.stored_bytes,
            resources: Some(self.w.requests.reload_resources(&self.g, &self.w.program)?),
            thing_generations: self.w.things.iter().map(|entry| entry.generation).collect(),
        })
    }

    pub(crate) fn install_reload(&mut self, mut state: ReloadState) -> Result<(), Vec<Diagnostic>> {
        if self.w.launched || !self.w.things.is_empty() {
            return Err(vec![Diagnostic::new("R7011", "Reload requires an unlaunched native runtime.")]);
        }
        let count = u32::try_from(state.thing_generations.len())
            .map_err(|_| vec![Diagnostic::new("R7011", "The actual thing arena cannot be addressed.")])?;
        let resources = state
            .resources
            .take()
            .ok_or_else(|| vec![Diagnostic::new("R7011", "Reload resources were already consumed.")])?;
        for (slot, generation) in (0..count).zip(state.thing_generations.drain(..)) {
            let next = generation.checked_add(1);
            self.w
                .things
                .push(super::world::ThingEntry { generation: next.unwrap_or(generation), rec: None });
            // An exhausted slot stays vacant; an old reference can never
            // become a new mount by wrapping its actual generation.
            if next.is_some() {
                self.w.free_things.push(slot);
            }
        }
        self.w.requests.install_reload_resources(&mut self.g, resources);
        self.continue_request_ids_after(state.request_cursor);
        self.w.mount_seq = state.mount_cursor;
        // The ephemeral store belongs to the host mount; only a change of
        // source owner/name discards it (04 §3.6).
        if state.program.owner == self.w.program.owner && state.program.name == self.w.program.name {
            self.w.store = std::mem::take(&mut state.store);
            self.w.stored_bytes = state.stored_bytes;
        }
        self.w.reload = Some(Box::new(state));
        Ok(())
    }
}

pub(crate) fn local(
    w: &mut World,
    reference: ThingRef,
    identity: &Rc<str>,
    layer: LayerKind,
    name: &Rc<str>,
    ty: &Type,
) -> Option<Value> {
    w.reload.as_ref()?;
    let mut root = reference;
    while let Some(parent) = w.thing(root).and_then(|thing| thing.parent) {
        root = parent;
    }
    let program = &w.program;
    let state = w.reload.as_mut()?;
    let destination = state.roots.get(&root).copied().or(state.current)?;
    let cell = state.cells.remove(&(destination, identity.clone(), layer, name.clone()))?;
    let old = state.program.def(cell.definition)?.layer.locals.get(cell.declaration)?;
    super::library_instance::declared_type_unchanged(&old.ty, &state.program.types, ty, &program.types)
        .then_some(cell.value)
}

impl ReloadState {
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use crate::base::bytes::Count;
        use std::mem::size_of;
        let Self {
            program,
            cells,
            destinations,
            current: _,
            roots,
            request_cursor: _,
            mount_cursor: _,
            store,
            stored_bytes: _,
            resources,
            thing_generations,
            configured_entry,
            source_entry: _,
            navigation_restored: _,
        } = self;
        let mut bytes = size_of::<Self>()
            + Count::Most.map(cells.len(), size_of::<CellKey>(), size_of::<Cell>())
            + Count::Most.map(roots.len(), size_of::<ThingRef>(), size_of::<usize>())
            + destinations.capacity() * size_of::<Destination>()
            + Count::Most.map(store.len(), size_of::<[u8; 32]>(), size_of::<Vec<u8>>());
        for ((_, identity, _, name), cell) in cells {
            bytes += Value::text_bytes(identity, seen)
                + Value::text_bytes(name, seen)
                + cell.value.heap_bytes(seen);
        }
        for destination in destinations {
            bytes += destination.identity.capacity() + destination.arguments.heap_bytes(seen);
        }
        bytes += store.values().map(Vec::capacity).sum::<usize>();
        if seen.insert(Rc::as_ptr(program) as usize) {
            bytes += 2 * size_of::<usize>() + size_of::<Program>() + program.heap_bytes(seen, Count::Most);
        }
        bytes
            + resources.as_ref().map_or(0, |resources| resources.heap_bytes(seen))
            + thing_generations.capacity() * size_of::<u32>()
            + configured_entry.as_ref().map_or(0, String::capacity)
    }
}

pub(crate) fn restored_source_entry(w: &World) -> Option<(Option<ThingRef>, bool)> {
    let state = w.reload.as_ref().filter(|state| state.navigation_restored)?;
    let entry = state.source_entry.and_then(|index| {
        state.roots.iter().find_map(|(root, old)| (*old == index && w.is_mounted(*root)).then_some(*root))
    });
    Some((entry, state.source_entry.is_some() && entry.is_none()))
}

impl Runtime {
    pub(crate) fn reload_layout_complete(&mut self) {
        self.w.reload = None;
    }
}
