//! Native source output projection. It retains semantics deltas, never a design graph.
use super::{
    pipeline::Pipeline,
    program::Program,
    semantics::{Semantics, SourceAnchor},
};
use crate::layout::{Matrix, Rect};
use crate::runtime::library_live::{SemanticView, SourceOwner};
use desen_frame::{SemanticsDiff, SemanticsNode};
use std::collections::{BTreeMap, BTreeSet};

struct RawNode {
    node: SemanticsNode,
    focusable: bool,
}
#[derive(Default)]
struct Source {
    nodes: BTreeMap<String, RawNode>,
    focus: Option<String>,
    mark: (u64, u64),
}
#[derive(Clone, PartialEq)]
struct Placement {
    owner: SourceOwner,
    prefix: String,
    anchor: SourceAnchor,
    matrix: Matrix,
    clips: Vec<Rect>,
}
pub(super) struct Host<'a> {
    pub semantics: &'a Semantics,
    pub pipeline: &'a Pipeline,
    pub program: &'a dyn Program,
    pub density: f64,
    pub focused_owner: Option<SourceOwner>,
}
#[derive(Default)]
pub(super) struct Composition {
    sources: BTreeMap<SourceOwner, Source>,
    placements: Vec<Placement>,
    sent: BTreeMap<String, SemanticsNode>,
    focus: Option<String>,
    host_walk: u64,
    pub(super) revision: u64,
}
fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}
fn depth(nodes: &BTreeMap<String, SemanticsNode>, id: &str) -> usize {
    let mut n = 0;
    let mut parent = nodes.get(id).and_then(|node| node.parent.as_deref());
    while let Some(id) = parent {
        n += 1;
        if n > nodes.len() {
            break;
        }
        parent = nodes.get(id).and_then(|node| node.parent.as_deref());
    }
    n
}
fn mapped(node: &SemanticsNode, p: &Placement) -> Option<SemanticsNode> {
    let bounds = Rect::new(
        node.bounds.x.into(),
        node.bounds.y.into(),
        node.bounds.width.into(),
        node.bounds.height.into(),
    );
    let mut bounds = p.matrix.apply_rect(&bounds)?;
    for clip in &p.clips {
        bounds = intersection(bounds, *clip);
    }
    let mut out = node.clone();
    out.id = format!("{}{}", p.prefix, node.id);
    out.parent = node
        .parent
        .as_ref()
        .map(|parent| format!("{}{parent}", p.prefix))
        .or_else(|| p.anchor.parent.clone());
    out.bounds =
        desen_frame::Rect::new(bounds.x as f32, bounds.y as f32, bounds.width as f32, bounds.height as f32);
    if ![out.bounds.x, out.bounds.y, out.bounds.width, out.bounds.height].iter().all(|n| n.is_finite()) {
        return None;
    }
    for (_, ids) in &mut out.relations {
        for id in ids {
            *id = format!("{}{id}", p.prefix);
        }
    }
    Some(out)
}
fn placement(
    view: &SemanticView<'_>,
    semantics: &Semantics,
    pipeline: &Pipeline,
    program: &dyn Program,
    density: f64,
    old_anchor: Option<&SourceAnchor>,
) -> Option<Placement> {
    let anchor = old_anchor.cloned().or_else(|| semantics.source_anchor(pipeline, view.owner.thing))?;
    let entry = pipeline.entry_of(view.owner.thing)?;
    let laid = pipeline.layout.node(entry.node)?;
    let local = pipeline
        .painted_boxes
        .get(&entry.node)
        .map(|p| p.matrix)
        .or_else(|| pipeline.layout.local_to_viewport(&pipeline.tree, entry.node).ok())?;
    let window = Matrix::scale(density, density);
    let content = Matrix::translate(laid.content_box.x, laid.content_box.y);
    let child_density = view.engine.native_semantics_density();
    if !child_density.is_finite() || child_density <= 0.0 || !density.is_finite() || density <= 0.0 {
        return None;
    }
    let matrix = window
        .then_apply(&local)
        .then_apply(&content)
        .then_apply(&Matrix::scale(1.0 / child_density, 1.0 / child_density));
    // The same real content clip used by native frame import; parent clips
    // are taken from the current painted hit chain, including fixed resets.
    let content_bounds = window.then_apply(&local).apply_rect(&laid.content_box)?;
    let mut clips = vec![content_bounds];
    let mut at = pipeline.hits.iter().position(|hit| hit.id == view.owner.thing);
    while let Some(index) = at {
        let hit = pipeline.hits.get(index)?;
        if let Some((clip, _)) = hit.clip {
            clips.push(window.apply_rect(&clip)?);
        }
        if hit.fixed {
            break;
        }
        at = hit.parent;
    }
    Some(Placement {
        owner: view.owner,
        prefix: format!("{}/+", program.identity(view.owner.thing)?),
        anchor,
        matrix,
        clips,
    })
}
impl Composition {
    pub(super) fn native_focus(&self) -> Option<&String> {
        self.focus.as_ref()
    }
    pub(super) fn new(host: &Semantics) -> Self {
        Self {
            sent: host.native_nodes().into_iter().map(|n| (n.id.clone(), n)).collect(),
            focus: host.native_focus().cloned(),
            ..Self::default()
        }
    }
    pub(super) fn route(&self, id: &str) -> Option<(SourceOwner, String)> {
        self.sent.get(id)?;
        self.placements.iter().find_map(|p| {
            let local = id.strip_prefix(&p.prefix)?;
            self.sources.get(&p.owner)?.nodes.contains_key(local).then(|| (p.owner, local.to_string()))
        })
    }
    pub(super) fn update(
        &mut self,
        host_diff: Option<SemanticsDiff>,
        context: Host<'_>,
        views: Vec<SemanticView<'_>>,
        pending: Vec<(SourceOwner, SemanticsDiff)>,
    ) -> Option<SemanticsDiff> {
        let Host { semantics: host, pipeline, program, density, focused_owner } = context;
        let active: BTreeSet<_> = views.iter().map(|v| v.owner).collect();
        let retired = self.sources.keys().any(|owner| !active.contains(owner));
        self.sources.retain(|owner, _| active.contains(owner));
        let mut announcements = host_diff.as_ref().map(|diff| diff.announcements.clone()).unwrap_or_default();
        let mut source_announcements = Vec::new();
        let changed = !pending.is_empty();
        for (owner, diff) in pending {
            let Some(view) = views.iter().find(|v| v.owner == owner) else { continue };
            let source = self.sources.entry(owner).or_default();
            source.focus = diff.focus;
            source_announcements.extend(diff.announcements.into_iter().map(|notice| (owner, notice)));
            for node in diff.add.into_iter().chain(diff.update) {
                let focusable = view.engine.native_semantics_focusable(&node.id);
                source.nodes.insert(node.id.clone(), RawNode { node, focusable });
            }
            let mut remove: BTreeSet<_> = diff.remove.into_iter().collect();
            loop {
                let before = remove.len();
                for (id, node) in &source.nodes {
                    if node.node.parent.as_ref().is_some_and(|p| remove.contains(p)) {
                        remove.insert(id.clone());
                    }
                }
                if remove.len() == before {
                    break;
                }
            }
            source.nodes.retain(|id, _| !remove.contains(id));
        }
        let mut metadata_changed = false;
        for view in &views {
            if let Some(source) = self.sources.get_mut(&view.owner) {
                let mark = view.engine.native_semantics_mark();
                if source.mark != mark {
                    for (id, node) in &mut source.nodes {
                        let focusable = view.engine.native_semantics_focusable(id);
                        metadata_changed |= node.focusable != focusable;
                        node.focusable = focusable;
                    }
                    source.mark = mark;
                }
            }
        }
        if metadata_changed {
            self.revision = self.revision.wrapping_add(1);
        }
        let same_walk = self.host_walk == host.native_walk();
        let placements: Vec<_> = views
            .iter()
            .filter_map(|view| {
                let old = if same_walk {
                    self.placements.iter().find(|p| p.owner.thing == view.owner.thing).map(|p| &p.anchor)
                } else {
                    None
                };
                placement(view, host, pipeline, program, density, old)
            })
            .collect();
        self.host_walk = host.native_walk();
        announcements.extend(
            source_announcements
                .into_iter()
                .filter(|(owner, _)| placements.iter().any(|p| p.owner == *owner))
                .map(|(_, notice)| notice),
        );
        let focus = focused_owner
            .and_then(|owner| {
                placements.iter().find(|p| p.owner == owner).and_then(|p| {
                    self.sources.get(&owner)?.focus.as_ref().map(|id| format!("{}{id}", p.prefix))
                })
            })
            .or_else(|| focused_owner.is_none().then(|| host.native_focus().cloned()).flatten());
        if host_diff.is_none()
            && !retired
            && !changed
            && !metadata_changed
            && placements == self.placements
            && focus == self.focus
            && announcements.is_empty()
        {
            return None;
        }
        let mut next: BTreeMap<_, _> = host.native_nodes().into_iter().map(|n| (n.id.clone(), n)).collect();
        let mut imports = Vec::new();
        let mut insertions = Vec::new();
        for p in &placements {
            let Some(source) = self.sources.get(&p.owner) else { continue };
            let allowed: BTreeSet<_> = source
                .nodes
                .iter()
                .filter(|(_, n)| !p.anchor.presentational || n.focusable)
                .map(|(id, _)| id.clone())
                .collect();
            let mut rows = Vec::new();
            for (id, raw) in &source.nodes {
                if !allowed.contains(id) {
                    continue;
                }
                let mut node = raw.node.clone();
                // Presentational ancestors pass only real native focusable
                // descendants; no synthetic role is manufactured.
                while let Some(parent) = node.parent.clone() {
                    if allowed.contains(&parent) {
                        break;
                    }
                    node.parent = source.nodes.get(&parent).and_then(|parent| parent.node.parent.clone());
                }
                if let Some(node) = mapped(&node, p) {
                    rows.push((id.clone(), node));
                }
            }
            let order = |id: &String| {
                let mut order = Vec::new();
                let mut at = Some(id.as_str());
                while let Some(id) = at {
                    let Some(raw) = source.nodes.get(id) else { break };
                    order.push(raw.node.index);
                    if order.len() > source.nodes.len() {
                        break;
                    }
                    at = raw.node.parent.as_deref();
                }
                order.reverse();
                order
            };
            if p.anchor.presentational {
                let mut siblings: BTreeMap<_, Vec<_>> = BTreeMap::new();
                for (id, node) in &rows {
                    siblings.entry(node.parent.clone()).or_default().push(id.clone());
                }
                for ids in siblings.values_mut() {
                    ids.sort_by_key(&order);
                }
                for (id, node) in &mut rows {
                    if let Some(index) =
                        siblings.get(&node.parent).and_then(|ids| ids.iter().position(|other| other == id))
                    {
                        node.index = index as u32;
                    }
                }
            }
            let mut roots: Vec<_> =
                rows.iter().filter(|(_, n)| n.parent == p.anchor.parent).map(|(id, _)| id.clone()).collect();
            roots.sort_by_key(&order);
            for (_, node) in &mut rows {
                if let Some(at) = roots.iter().position(|id| format!("{}{id}", p.prefix) == node.id) {
                    node.index = p.anchor.index.saturating_add(at as u32);
                }
            }
            insertions.push((p.anchor.parent.clone(), p.anchor.index, p.anchor.order, roots.len() as u32));
            imports.push((p, rows));
        }
        for node in next.values_mut() {
            let shift: u32 = insertions
                .iter()
                .filter(|(parent, index, _, _)| parent == &node.parent && *index <= node.index)
                .map(|(_, _, _, count)| *count)
                .sum();
            node.index = node.index.saturating_add(shift);
        }
        for (p, rows) in imports {
            for (_, mut node) in rows {
                if node.parent == p.anchor.parent {
                    let shift: u32 = insertions
                        .iter()
                        .filter(|(parent, index, order, _)| {
                            parent == &node.parent
                                && (*index < p.anchor.index
                                    || *index == p.anchor.index && *order < p.anchor.order)
                        })
                        .map(|(_, _, _, count)| *count)
                        .sum();
                    node.index = node.index.saturating_add(shift);
                }
                next.insert(node.id.clone(), node);
            }
        }
        let focus = focus.filter(|id| next.contains_key(id));
        let mut add: Vec<_> = next
            .iter()
            .filter(|(id, _)| !self.sent.contains_key(*id))
            .map(|(_, node)| node.clone())
            .collect();
        add.sort_by_key(|node| (depth(&next, &node.id), node.index, node.id.clone()));
        let update: Vec<_> = next
            .iter()
            .filter(|(id, node)| self.sent.get(*id).is_some_and(|old| old != *node))
            .map(|(_, node)| node.clone())
            .collect();
        let removed: BTreeSet<_> = self.sent.keys().filter(|id| !next.contains_key(*id)).cloned().collect();
        let remove = removed
            .iter()
            .filter(|id| {
                self.sent.get(*id).and_then(|n| n.parent.as_ref()).is_none_or(|p| !removed.contains(p))
            })
            .cloned()
            .collect::<Vec<_>>();
        let different = !add.is_empty()
            || !update.is_empty()
            || !remove.is_empty()
            || focus != self.focus
            || !announcements.is_empty();
        if different {
            self.revision = self.revision.wrapping_add(1);
        }
        self.sent = next;
        self.placements = placements;
        self.focus = focus.clone();
        different.then_some(SemanticsDiff { add, update, remove, focus, announcements })
    }
    #[cfg(test)]
    pub(super) fn heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        use std::mem::size_of;

        size_of::<Self>()
            + count.map(self.sources.len(), size_of::<SourceOwner>(), size_of::<Source>())
            + self
                .sources
                .values()
                .map(|s| {
                    count.map(s.nodes.len(), size_of::<String>(), size_of::<RawNode>())
                        + s.nodes
                            .iter()
                            .map(|(id, n)| id.capacity() + node_heap_bytes(&n.node))
                            .sum::<usize>()
                        + s.focus.as_ref().map_or(0, String::capacity)
                })
                .sum::<usize>()
            + count.map(self.sent.len(), size_of::<String>(), size_of::<SemanticsNode>())
            + self.sent.iter().map(|(id, n)| id.capacity() + node_heap_bytes(n)).sum::<usize>()
            + self.placements.capacity() * size_of::<Placement>()
            + self
                .placements
                .iter()
                .map(|p| {
                    p.prefix.capacity()
                        + p.anchor.parent.as_ref().map_or(0, String::capacity)
                        + p.clips.capacity() * size_of::<Rect>()
                })
                .sum::<usize>()
            + self.focus.as_ref().map_or(0, String::capacity)
    }
}

/// Owned payloads in the native output cache and its pending transport queue.
pub(crate) fn node_heap_bytes(n: &SemanticsNode) -> usize {
    use std::mem::size_of;
    n.id.capacity()
        + n.parent.as_ref().map_or(0, String::capacity)
        + n.role.capacity()
        + n.name.capacity()
        + n.description.capacity()
        + n.value.as_ref().map_or(0, String::capacity)
        + n.states.capacity() * size_of::<(String, String)>()
        + n.states.iter().map(|(a, b)| a.capacity() + b.capacity()).sum::<usize>()
        + n.relations.capacity() * size_of::<(String, Vec<String>)>()
        + n.relations
            .iter()
            .map(|(a, b)| {
                a.capacity()
                    + b.capacity() * size_of::<String>()
                    + b.iter().map(String::capacity).sum::<usize>()
            })
            .sum::<usize>()
        + n.actions.capacity() * size_of::<String>()
        + n.actions.iter().map(String::capacity).sum::<usize>()
        + n.custom_actions.capacity() * size_of::<desen_frame::CustomAction>()
        + n.custom_actions.iter().map(|a| a.name.capacity() + a.label.capacity()).sum::<usize>()
}
#[cfg(test)]
pub(crate) fn diff_heap_bytes(diff: &SemanticsDiff) -> usize {
    use std::mem::size_of;
    (diff.add.capacity() + diff.update.capacity()) * size_of::<SemanticsNode>()
        + diff.add.iter().chain(&diff.update).map(node_heap_bytes).sum::<usize>()
        + diff.remove.capacity() * size_of::<String>()
        + diff.remove.iter().map(String::capacity).sum::<usize>()
        + diff.focus.as_ref().map_or(0, String::capacity)
        + diff.announcements.capacity() * size_of::<desen_frame::Announcement>()
        + diff.announcements.iter().map(|notice| notice.text.capacity()).sum::<usize>()
}
