//! TX13 owns positions; text shaping, hit geometry and editing stay in existing owners.
mod owner;
mod retire;
mod touch;
use super::*;
use crate::engine::scene::{Reports, same_tracker};
use crate::runtime::ResolvedReads;
use crate::text::selection::{End, Range};
use owner::{Position, Selection};

const META: &[Leaf] = &[
    leaf!("accessibility.reading-order"),
    leaf!("content.text.selection.enabled"),
    leaf!("content.text.selection.scope"),
];
const ENDPOINT_TEXT: &[Leaf] =
    &[leaf!("content.text.value"), leaf!("input.type"), leaf!("existence.visible")];
struct Watched {
    reads: Option<ResolvedReads>,
    mark: Option<u64>,
    values: [Value; 3],
}
pub(super) struct State {
    selection: Selection,
    watched: WordMap<ThingId, Watched>,
    reports: Reports,
    tracker: Option<Rc<()>>,
    touched: Vec<ThingId>,
    mark: Option<u64>,
    reconcile: bool,
    drag_unit: Option<(Position, Position, u32)>,
    endpoint_marks: [(Option<ThingId>, Option<u64>); 2],
    handle: Option<touch::HandleDrag>,
}

fn ordinary(cx: &Cx<'_, '_>, thing: ThingId) -> bool {
    cx.pipeline.entry_of(thing).is_some_and(|entry| {
        entry.facts.shown
            && entry.text.is_some_and(|text| !text.kind.is_input())
            && cx.pipeline.layout.node(entry.node).is_some_and(|laid| laid.seen && !laid.culled)
    })
}
fn endpoint_live(cx: &mut Cx<'_, '_>, thing: ThingId) -> bool {
    cx.program.mounted(thing) != Some(false)
        && cx.pipeline.entry_of(thing).is_some()
        && config_of(cx, thing).is_none()
        && cx.leaf(thing, leaf!("existence.visible")) != Value::Boolean(false)
        && cx.leaf(thing, leaf!("content.text.selection.enabled")) == Value::Boolean(true)
}
fn paragraph<'a>(cx: &Cx<'a, '_>, thing: ThingId) -> Option<&'a Paragraph> {
    let entry = cx.pipeline.entry_of(thing)?;
    cx.pipeline.measurer.as_ref()?.paragraph(entry.node)
}
fn position(cx: &Cx<'_, '_>, thing: ThingId, at: Point) -> Option<Position> {
    if !ordinary(cx, thing) {
        return None;
    }
    let local = cx.tree().to_local(thing, at)?;
    let entry = cx.pipeline.entry_of(thing)?;
    let content = cx.pipeline.layout.node(entry.node)?.content_box;
    let paragraph = cx.pipeline.measurer.as_ref()?.paragraph(entry.node)?;
    let hit = paragraph.hit(f64::from(local.x) - content.x, f64::from(local.y) - content.y);
    Some(Position { thing, grapheme: paragraph.grapheme_index(hit.offset) })
}
fn show_range(cx: &mut Cx<'_, '_>, thing: ThingId, range: Option<Range>) {
    cx.program.set_text_selection_range(&cx.pipeline.geometry(), thing, range);
}
fn candidate(cx: &mut Cx<'_, '_>, target: ThingId) -> Option<ThingId> {
    let chain: Vec<_> = cx.tree().chain(target).collect();
    chain.into_iter().find(|&thing| {
        ordinary(cx, thing)
            && cx.leaf(thing, leaf!("content.text.selection.enabled")) == Value::Boolean(true)
            && config_of(cx, thing).is_none()
    })
}
fn scope(cx: &mut Cx<'_, '_>, thing: ThingId) -> ThingId {
    let chain: Vec<_> = cx.tree().chain(thing).collect();
    chain
        .into_iter()
        .find(|&parent| cx.leaf(parent, leaf!("content.text.selection.scope")) == Value::Boolean(true))
        .unwrap_or(thing)
}
fn build(cx: &mut Cx<'_, '_>, scope: ThingId, lease: u64, anchor: Position) -> Option<State> {
    let root = cx.pipeline.index_of(scope)?;
    let reports = Reports::default();
    let mut touched = Vec::new();
    let tracker = cx.program.take_touched(&reports, &mut touched);
    let mut watched = WordMap::default();
    let mut members = Vec::new();
    let mut stack = vec![root];
    while let Some(index) = stack.pop() {
        let thing = cx.pipeline.entries.get(index)?.thing;
        // Read the same metadata once; handles report only actual changed owners.
        let values = std::array::from_fn(|index| cx.leaf(thing, META[index]));
        let reads = cx.program.resolve_read_leaves(thing, META);
        watched.insert(thing, Watched { reads, mark: cx.program.mark(), values });
        if cx.pipeline.entries.get(index)?.text.is_some_and(|text| !text.kind.is_input())
            && cx.leaf(thing, leaf!("content.text.selection.enabled")) == Value::Boolean(true)
            && config_of(cx, thing).is_none()
        {
            members.push(thing);
        }
        let children = cx.pipeline.children_of(index).to_vec();
        let mut ordered = Vec::with_capacity(children.len());
        for child in children {
            let id = cx.pipeline.entries.get(child)?.thing;
            let order = match cx.leaf(id, leaf!("accessibility.reading-order")) {
                Value::Number(order) => order,
                _ => 0.0,
            };
            ordered.push((child, order));
        }
        // This is the semantics owner's shared stable native sibling sort.
        super::super::semantics::sort_reading(&mut ordered, |item| item.1);
        stack.extend(ordered.into_iter().rev().map(|item| item.0));
    }
    Some(State {
        selection: Selection::new(scope, lease, members, anchor)?,
        watched,
        reports,
        tracker,
        touched: Vec::new(),
        mark: cx.program.mark(),
        reconcile: false,
        drag_unit: None,
        endpoint_marks: [(None, None); 2],
        handle: None,
    })
}
impl InputState {
    pub(super) fn window_text_source(&self, thing: ThingId) -> bool {
        self.window_text.as_ref().is_some_and(|state| {
            self.window.owns_text_selection(state.selection.lease) && state.selection.range(thing).is_some()
        })
    }
    pub(super) fn window_text_owner_live(&self, thing: ThingId) -> bool {
        self.window_text.as_ref().is_some_and(|state| {
            self.window.owns_text_selection(state.selection.lease) && state.selection.contains(thing)
        })
    }
    pub(super) fn window_text_claim(&self) -> Option<ThingId> {
        let claim = self.pointer.active_claim().filter(|claim| claim.kind == ClaimKind::TextSelection)?;
        self.window_text
            .as_ref()
            .filter(|state| {
                self.window.owns_text_selection(state.selection.lease)
                    && state.selection.contains(claim.thing)
            })
            .map(|_| claim.thing)
    }
    pub(super) fn clear_window_text(&mut self, cx: &mut Cx<'_, '_>, outside_press: bool) {
        if let Some(state) = self.window_text.take() {
            for (thing, range) in state.selection.clear() {
                show_range(cx, thing, range);
            }
            if self.window.owns_text_selection(state.selection.lease) {
                self.window.clear_text_selection();
            }
        }
        if outside_press {
            self.window.clear_text_selection();
        }
    }
    pub(super) fn window_text_selected_at(
        &self,
        cx: &Cx<'_, '_>,
        target: ThingId,
        at: Point,
    ) -> Option<ThingId> {
        let state = self.window_text.as_ref()?;
        if !self.window.owns_text_selection(state.selection.lease) {
            return None;
        }
        for thing in cx.tree().chain(target) {
            let Some(range) = state.selection.range(thing) else { continue };
            if !ordinary(cx, thing) {
                continue;
            }
            let local = cx.tree().to_local(thing, at)?;
            let entry = cx.pipeline.entry_of(thing)?;
            let content = cx.pipeline.layout.node(entry.node)?.content_box;
            let paragraph = cx.pipeline.measurer.as_ref()?.paragraph(entry.node)?;
            let start = paragraph.grapheme_offset(range.start);
            let end = match range.end {
                End::TextEnd => paragraph.text().len(),
                End::Grapheme(end) => paragraph.grapheme_offset(end),
            };
            let mut rects = Vec::new();
            paragraph.selection_rects(start, end, &mut rects);
            if rects.iter().any(|rect| {
                f64::from(local.x) >= content.x + rect.x
                    && f64::from(local.x) < content.x + rect.x + rect.width
                    && f64::from(local.y) >= content.y + rect.y
                    && f64::from(local.y) < content.y + rect.y + rect.height
            }) {
                return Some(thing);
            }
        }
        None
    }
    pub(super) fn window_text_press(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        count: u32,
        shift: bool,
        at: Option<Point>,
        modality: TaskModality,
    ) -> bool {
        if modality != TaskModality::Pointer {
            return false;
        }
        self.begin_window_text(cx, target, count, shift, at, modality)
    }
    fn begin_window_text(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        count: u32,
        shift: bool,
        at: Option<Point>,
        modality: TaskModality,
    ) -> bool {
        let Some(at) = at else { return false };
        let Some(thing) = candidate(cx, target) else {
            self.clear_window_text(cx, true);
            return false;
        };
        let Some(mut hit) = position(cx, thing, at) else { return false };
        let scope = scope(cx, thing);
        if shift && let Some(mut state) = self.window_text.take() {
            if state.selection.scope == scope && self.window.owns_text_selection(state.selection.lease) {
                state.drag_unit = None;
                for (thing, range) in state.selection.focus(hit) {
                    show_range(cx, thing, range);
                }
                self.window_text = Some(state);
                cx.out.builtins = true;
                cx.out.consumed = true;
                return true;
            }
            self.window_text = Some(state);
        }
        // Reuse the exact text editing unit function; never create an editor/model.
        let mut end = hit;
        if let Some(paragraph) = paragraph(cx, thing) {
            let offset = paragraph.grapheme_offset(hit.grapheme);
            let (start, finish) =
                crate::interaction::text_edit::selection_at(paragraph.text(), offset, count, &UNICODE);
            hit.grapheme = paragraph.grapheme_index(start);
            end.grapheme = paragraph.grapheme_index(finish);
        }
        self.clear_window_text(cx, true);
        let lease = self.window.claim_text_selection();
        let Some(mut state) = build(cx, scope, lease, hit) else {
            self.window.clear_text_selection();
            return false;
        };
        state.selection.touch = modality == TaskModality::Touch;
        for (thing, range) in state.selection.focus(end) {
            show_range(cx, thing, range);
        }
        state.drag_unit = Some((hit, end, count));
        self.window_text = Some(Box::new(state));
        let lands = press_focus(&cx.tree(), target);
        self.set_focus(cx, lands, modality, true);
        cx.out.builtins = true;
        cx.out.consumed = true;
        true
    }
    pub(super) fn window_text_move(&mut self, cx: &mut Cx<'_, '_>, at: Point) {
        let Some(mut state) = self.window_text.take() else { return };
        if !self.window.owns_text_selection(state.selection.lease) {
            for (thing, range) in state.selection.clear() {
                show_range(cx, thing, range);
            }
            return;
        }
        let at =
            state.handle.map_or(at, |handle| Point { x: at.x - handle.offset.x, y: at.y - handle.offset.y });
        let actual = hit_at(cx.pipeline, at).and_then(|target| candidate(cx, target));
        let target =
            actual.filter(|thing| state.selection.contains(*thing)).unwrap_or(state.selection.focus.thing);
        if let Some(position) = position(cx, target, at) {
            let changes = if let Some(handle) = state.handle {
                state.selection.span(handle.anchor, position)
            } else if let Some((origin_start, origin_end, count)) = state.drag_unit {
                let mut start = position;
                let mut end = position;
                if let Some(paragraph) = paragraph(cx, target) {
                    let at = paragraph.grapheme_offset(position.grapheme);
                    let (a, b) =
                        crate::interaction::text_edit::selection_at(paragraph.text(), at, count, &UNICODE);
                    start.grapheme = paragraph.grapheme_index(a);
                    end.grapheme = paragraph.grapheme_index(b);
                }
                if state.selection.before(start, origin_start) {
                    state.selection.span(origin_end, start)
                } else {
                    let end = if state.selection.before(end, origin_end) { origin_end } else { end };
                    state.selection.span(origin_start, end)
                }
            } else {
                state.selection.focus(position)
            };
            for (thing, range) in changes {
                show_range(cx, thing, range);
            }
        }
        self.window_text = Some(state);
    }
    pub(super) fn window_text_copy(&mut self, cx: &mut Cx<'_, '_>) -> Option<String> {
        let state = self.window_text.take()?;
        let copied = self
            .window
            .owns_text_selection(state.selection.lease)
            .then(|| {
                state.selection.copy(|thing| {
                    if !ordinary(cx, thing)
                        || cx.leaf(thing, leaf!("content.text.selection.enabled")) != Value::Boolean(true)
                        || cx.leaf(thing, leaf!("existence.visible")) == Value::Boolean(false)
                    {
                        return None;
                    }
                    match cx.leaf(thing, leaf!("content.text.value")) {
                        Value::Text(text) => Some(text),
                        _ => None,
                    }
                })
            })
            .flatten();
        self.window_text = Some(state);
        copied
    }
    /// Only the two real endpoints catch up at a task boundary. Full interior
    /// ranges clamp reactively in their native graph node, not in a frame scan.
    pub(super) fn catch_up_window_text(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(mut state) = self.window_text.take() else { return };
        if !self.window.owns_text_selection(state.selection.lease) {
            for (thing, range) in state.selection.clear() {
                show_range(cx, thing, range);
            }
            return;
        }
        let mut anchor = state.selection.anchor;
        let mut focus = state.selection.focus;
        for (slot, endpoint) in [&mut anchor, &mut focus].into_iter().enumerate() {
            let (owner, mark) = state.endpoint_marks[slot];
            let enabled =
                cx.leaf(endpoint.thing, leaf!("content.text.selection.enabled")) == Value::Boolean(true);
            if enabled
                && owner == Some(endpoint.thing)
                && mark.is_some_and(|mark| {
                    cx.program.unchanged_leaves_since(endpoint.thing, ENDPOINT_TEXT, mark)
                })
            {
                continue;
            }
            if !enabled || !endpoint_live(cx, endpoint.thing) {
                for (thing, range) in state.selection.clear() {
                    show_range(cx, thing, range);
                }
                self.window.clear_text_selection();
                return;
            }
            if let Value::Text(text) = cx.leaf(endpoint.thing, leaf!("content.text.value")) {
                endpoint.grapheme = endpoint.grapheme.min(crate::unicode::grapheme_count(&text));
            }
            state.endpoint_marks[slot] = (Some(endpoint.thing), cx.program.mark());
        }
        if anchor != state.selection.anchor || focus != state.selection.focus {
            // A real endpoint clamp changes at most its own range signals.
            let old_anchor = state.selection.anchor;
            let old_focus = state.selection.focus;
            let mut affected = crate::base::hash::WordSet::default();
            affected.extend([old_anchor.thing, old_focus.thing, anchor.thing, focus.thing]);
            let changes = state.selection.span(anchor, focus);
            for (thing, range) in changes {
                show_range(cx, thing, range);
            }
            for thing in affected {
                show_range(cx, thing, state.selection.range(thing));
            }
        }
        self.window_text = Some(state);
    }
    pub(super) fn window_text_needs_reconcile(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        let Some(mut state) = self.window_text.take() else { return false };
        if !self.window.owns_text_selection(state.selection.lease) {
            state.reconcile = true;
            self.window_text = Some(state);
            return true;
        }
        let tracker = cx.program.take_touched(&state.reports, &mut state.touched);
        let mut metadata_changed = !same_tracker(tracker.as_ref(), state.tracker.as_ref())
            || state.mark.is_none_or(|mark| !cx.program.structure_unchanged_since(mark));
        for &thing in &state.touched {
            let Some(read) = state.watched.get_mut(&thing) else { continue };
            let unchanged = match (&read.reads, read.mark) {
                (Some(reads), Some(mark)) => cx.program.resolved_reads_unchanged_since(thing, reads, mark),
                _ => false,
            };
            if !unchanged {
                // The capability's paired range node may be our own changed
                // range. Compare its actual scalar metadata before rebuilding
                // a scope: changed endpoints never scan the whole interior.
                let values = std::array::from_fn(|index| cx.leaf(thing, META[index]));
                metadata_changed |= read.values != values;
                read.values = values;
                read.reads = cx.program.resolve_read_leaves(thing, META);
                read.mark = cx.program.mark();
            }
        }
        state.tracker = tracker;
        state.mark = cx.program.mark();
        let changed = metadata_changed
            || [state.selection.anchor, state.selection.focus]
                .iter()
                .any(|position| !endpoint_live(cx, position.thing));
        state.reconcile |= changed;
        let changed = state.reconcile;
        self.window_text = Some(state);
        changed
    }
    pub(super) fn reconcile_window_text(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(old) = self.window_text.take() else { return };
        if !self.window.owns_text_selection(old.selection.lease)
            || !endpoint_live(cx, old.selection.anchor.thing)
            || !endpoint_live(cx, old.selection.focus.thing)
        {
            for (thing, range) in old.selection.clear() {
                show_range(cx, thing, range);
            }
            if self.window.owns_text_selection(old.selection.lease) {
                self.window.clear_text_selection();
            }
            return;
        }
        let mut anchor = old.selection.anchor;
        let mut focus = old.selection.focus;
        if let Some(p) = paragraph(cx, anchor.thing) {
            anchor.grapheme = anchor.grapheme.min(p.grapheme_count());
        }
        if let Some(p) = paragraph(cx, focus.thing) {
            focus.grapheme = focus.grapheme.min(p.grapheme_count());
        }
        let Some(mut new) = build(cx, old.selection.scope, old.selection.lease, anchor) else {
            for (thing, range) in old.selection.clear() {
                show_range(cx, thing, range);
            }
            self.window.clear_text_selection();
            return;
        };
        new.selection.touch = old.selection.touch;
        let _ = new.selection.focus(focus);
        new.drag_unit = old.drag_unit;
        new.handle = old.handle.filter(|handle| new.selection.contains(handle.anchor.thing));
        let mut union = crate::base::hash::WordSet::default();
        union.extend(old.selection.members().iter().copied());
        union.extend(new.selection.members().iter().copied());
        for thing in union {
            let before = old.selection.range(thing);
            let after = new.selection.range(thing);
            if before != after {
                show_range(cx, thing, after);
            }
        }
        self.window_text = Some(Box::new(new));
    }
    pub(super) fn window_text_select_all(&mut self, cx: &mut Cx<'_, '_>, input: &KeyInput) -> bool {
        let modifier = if is_apple(cx.os()) { input.modifiers.cmd } else { input.modifiers.ctrl };
        if input.key != "a" || !modifier || input.modifiers.alt || input.modifiers.shift {
            return false;
        }
        self.expand_window_text(cx)
    }
    fn expand_window_text(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        let Some(old) = self.window_text.take() else { return false };
        if !self.window.owns_text_selection(old.selection.lease) {
            self.window_text = Some(old);
            return false;
        }
        let eligible: Vec<_> =
            old.selection.members().iter().copied().filter(|&thing| ordinary(cx, thing)).collect();
        let Some(first) = eligible.first().copied() else {
            self.window_text = Some(old);
            return false;
        };
        let Some(last) = eligible.last().copied() else {
            self.window_text = Some(old);
            return false;
        };
        let anchor = Position { thing: first, grapheme: 0 };
        let Some(mut new) = build(cx, old.selection.scope, old.selection.lease, anchor) else {
            self.window_text = Some(old);
            return false;
        };
        let end = paragraph(cx, last).map_or(0, Paragraph::grapheme_count);
        new.selection.touch = old.selection.touch;
        let _ = new.selection.focus(Position { thing: last, grapheme: end });
        let mut union = crate::base::hash::WordSet::default();
        union.extend(old.selection.members().iter().copied());
        union.extend(new.selection.members().iter().copied());
        for thing in union {
            if old.selection.range(thing) != new.selection.range(thing) {
                show_range(cx, thing, new.selection.range(thing));
            }
        }
        self.window_text = Some(Box::new(new));
        cx.out.builtins = true;
        cx.out.consumed = true;
        true
    }
}

#[cfg(test)]
impl State {
    pub(super) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{optional, record, uint};
        record([
            ("selection", self.selection.oracle_snapshot(thing)),
            ("pending-reconcile", crate::runtime::oracle::boolean(self.reconcile)),
            (
                "drag-unit",
                optional(self.drag_unit, |(a, b, n)| {
                    record([
                        ("anchor", owner::oracle_position(a, thing)),
                        ("focus", owner::oracle_position(b, thing)),
                        ("unit", uint(u64::from(n))),
                    ])
                }),
            ),
            ("handle", optional(self.handle.as_ref(), |h| h.oracle_snapshot(thing))),
        ])
    }
}
