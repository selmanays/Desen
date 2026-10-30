//! Native physical drag/reorder projection; no authored Thing or source write.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::engine) enum DragKind {
    Preparation { visible: bool },
    Payload { visible: bool },
    Reorder { source: ThingId, target: Option<ThingId>, to: usize },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::engine) struct DragProjection {
    pub item: ThingId,
    pub kind: DragKind,
    pub matrix: Matrix,
    pub frame: Rect,
    pub offset: layout::Point,
}

pub(super) struct DragLayout {
    pub(super) projection: DragProjection,
    node: NodeId,
    actual_style: Option<Style>,
    gap: Option<NodeId>,
    pub(super) target: Option<NodeId>,
}

impl Pipeline {
    pub(in crate::engine) fn drag_pose(&self, item: ThingId) -> Option<(Matrix, Rect)> {
        let entry = self.entry_of(item)?;
        let mut frame = self.layout.node(entry.node)?.frame;
        let (matrix, sent) = self.builder.last_painted_pose(&self.paint, item)?;
        frame.width = sent.width;
        frame.height = sent.height;
        Some((Matrix(matrix), frame))
    }

    pub(in crate::engine) fn drag_members(&self, container: ThingId, omit: Option<ThingId>) -> Vec<ThingId> {
        let Some(entry) = self.entry_of(container) else { return Vec::new() };
        self.layout
            .flow_children(entry.node)
            .iter()
            .filter_map(|node| {
                let slot = self.slots.get(*node as usize)?;
                let thing = slot.thing?;
                let child = self.entries.get(slot.index)?;
                (child.node == *node
                    && child.thing == thing
                    && Some(thing) != omit
                    && child.facts.shown
                    && child.position.in_flow())
                .then_some(thing)
            })
            .collect()
    }

    pub(in crate::engine) fn drag_content_point(
        &self,
        container: ThingId,
        point: layout::Point,
    ) -> Option<layout::Point> {
        let entry = self.entry_of(container)?;
        let painted = self.painted_boxes.get(&entry.node);
        let mut matrix = painted
            .map(|painted| painted.matrix)
            .or_else(|| self.layout.local_to_viewport(&self.tree, entry.node).ok())?;
        let scroll = painted.and_then(|painted| painted.scroll).or_else(|| {
            self.layout.node(entry.node).and_then(|laid| laid.scroll).map(|scroll| crate::paint::Scroll {
                offset: crate::paint::Point64::new(scroll.offset.x, scroll.offset.y),
                zoom: scroll.zoom,
            })
        });
        if let Some(scroll) = scroll {
            let camera = Matrix::scale(scroll.zoom, scroll.zoom)
                .then_apply(&Matrix::translate(-scroll.offset.x, -scroll.offset.y));
            matrix = matrix.then_apply(&camera);
        }
        matrix.inverse()?.apply(point)
    }

    pub(in crate::engine) fn drag_preview(&self) -> Option<crate::paint::DragPreview> {
        let mut drag = self.drag.as_ref()?.projection;
        if matches!(drag.kind, DragKind::Preparation { .. }) {
            // The normal press-completion frame settled the real PaintTree;
            // take its actual current sent pose, not a guessed authored box.
            let (matrix, frame) = self.drag_pose(drag.item)?;
            drag.matrix = matrix;
            drag.frame = frame;
        }
        let (lifted, visible, opacity) = match drag.kind {
            DragKind::Payload { visible } | DragKind::Preparation { visible } => {
                (false, visible, 0.6) // L07 DRAG_PREVIEW_OPACITY.
            }
            DragKind::Reorder { .. } => (true, true, 1.0),
        };
        Some(crate::paint::DragPreview {
            source: drag.item,
            matrix: Matrix::translate(drag.offset.x, drag.offset.y).then_apply(&drag.matrix).0,
            bounds: crate::paint::Rect64::new(0.0, 0.0, drag.frame.width, drag.frame.height),
            opacity,
            lifted,
            visible,
            preparing: matches!(drag.kind, DragKind::Preparation { .. }),
        })
    }

    pub(in crate::engine) fn finish_drag_preparation(&mut self) {
        if self.drag.as_ref().is_some_and(|drag| matches!(drag.projection.kind, DragKind::Preparation { .. }))
        {
            self.clear_drag_layout();
        }
    }

    pub(in crate::engine) fn drag_lifted(&self, item: ThingId) -> bool {
        let Some(drag) = &self.drag else { return false };
        if !matches!(drag.projection.kind, DragKind::Reorder { .. }) {
            return false;
        }
        let mut at = Some(item);
        while let Some(thing) = at {
            if thing == drag.projection.item {
                return true;
            }
            at = self.parents.get(&thing).copied();
        }
        false
    }

    pub(in crate::engine) fn set_drag_projection(
        &mut self,
        projection: Option<DragProjection>,
    ) -> Result<bool, &'static str> {
        let previous = self.drag.as_ref().map(|drag| drag.projection);
        if previous == projection {
            return Ok(false);
        }
        let item_changed = previous.zip(projection).is_some_and(|(old, new)| old.item != new.item);
        let layout_changed = match (previous.map(|p| p.kind), projection.map(|p| p.kind)) {
            (
                Some(DragKind::Reorder { source: a, target: b, to: c }),
                Some(DragKind::Reorder { source: x, target: y, to: z }),
            ) => (a, b, c) != (x, y, z) || item_changed,
            (Some(DragKind::Reorder { .. }), _) | (_, Some(DragKind::Reorder { .. })) => true,
            _ => false,
        };
        let compatible = self.drag.as_ref().zip(projection).is_some_and(|(old, new)| {
            old.projection.item == new.item
                && matches!(
                    (old.projection.kind, new.kind),
                    (DragKind::Payload { .. }, DragKind::Payload { .. })
                        | (DragKind::Reorder { .. }, DragKind::Reorder { .. })
                )
        });
        if !compatible {
            self.clear_drag_layout();
        }
        let Some(projection) = projection else {
            if layout_changed {
                self.invalidate();
            }
            return Ok(true);
        };
        let Some(node) = self.nodes.get(&projection.item).copied() else { return Ok(true) };
        if self.drag.is_none() {
            let actual_style = matches!(projection.kind, DragKind::Reorder { .. })
                .then(|| self.tree.style(node).cloned())
                .flatten();
            self.drag =
                Some(Box::new(DragLayout { projection, node, actual_style, gap: None, target: None }));
        }
        if let Some(drag) = &mut self.drag {
            drag.projection = projection;
        }
        if layout_changed {
            if let Err(error) = self.apply_drag_layout() {
                self.clear_drag_layout();
                self.invalidate();
                return Err(error);
            }
            self.invalidate();
        }
        Ok(true)
    }

    fn clear_drag_layout(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        if let Some(target) = drag.target {
            self.tree.clear_projected_order(target);
        }
        if let Some(gap) = drag.gap {
            let _ = self.tree.remove(gap);
            if let Some(slot) = self.slots.get_mut(gap as usize) {
                *slot = Slot::FREE;
            }
            self.free.push(gap);
        }
        if self.nodes.get(&drag.projection.item).copied() == Some(drag.node)
            && let Some(actual) = drag.actual_style
            && let Some(style) = self.tree.style_mut(drag.node)
        {
            *style = actual;
        }
    }

    /// Only the private layout projection changes. Source property reads and
    /// the mounted logical tree keep their original values and identities.
    pub(super) fn projected_drag_style(&mut self, node: NodeId, style: Style) -> Style {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.node == node) else { return style };
        if !matches!(drag.projection.kind, DragKind::Reorder { .. }) {
            return style;
        }
        drag.actual_style = Some(style.clone());
        lifted_style(style, drag.projection.frame)
    }

    fn apply_drag_layout(&mut self) -> Result<(), &'static str> {
        let Some(mut drag) = self.drag.take() else { return Ok(()) };
        let DragKind::Reorder { target, .. } = drag.projection.kind else {
            self.drag = Some(drag);
            return Ok(());
        };
        if let Some(actual) = drag.actual_style.as_ref()
            && let Some(style) = self.tree.style_mut(drag.node)
        {
            *style = lifted_style(actual.clone(), drag.projection.frame);
        }
        let target = target.and_then(|thing| self.nodes.get(&thing).copied());
        if target != drag.target {
            if let Some(old) = drag.target {
                self.tree.clear_projected_order(old);
            }
            if let Some(gap) = drag.gap {
                let _ = self.tree.remove(gap);
            }
            drag.target = target;
        }
        if let Some(target) = target {
            let gap = match drag.gap {
                Some(gap) => Some(gap),
                None => self.free.pop().or_else(|| {
                    let node = NodeId::try_from(self.slots.len()).ok().filter(|id| *id <= MAX_NODE_ID)?;
                    self.slots.push(Slot::FREE);
                    Some(node)
                }),
            };
            let Some(gap) = gap else {
                self.drag = Some(drag);
                return Err("The native reorder gap exceeds MAX_NODE_ID.");
            };
            {
                drag.gap = Some(gap);
                if !self.tree.contains(gap) {
                    // This node is only the real lifted border-box space.
                    // It has no ThingId, handler, source, semantics or paint.
                    let style = Style {
                        width: layout::SizeValue::px(drag.projection.frame.width),
                        height: layout::SizeValue::px(drag.projection.frame.height),
                        shrink: 0.0,
                        ..Style::default()
                    };
                    if self.tree.insert_child(target, gap, style).is_err() {
                        self.drag = Some(drag);
                        return Err("The native reorder gap exceeds the real layout tree bounds.");
                    }
                }
            }
        }
        self.drag = Some(drag);
        if let Some(target) = target {
            let mut order = self.tree.children(target).to_vec();
            self.project_drag_order(target, &mut order);
            self.tree
                .project_children(target, &order)
                .map_err(|_| "The native reorder order is not the actual child permutation.")?;
        }
        Ok(())
    }

    pub(super) fn project_drag_order(&self, parent: NodeId, order: &mut Vec<NodeId>) {
        let Some(drag) = &self.drag else { return };
        let DragKind::Reorder { to, .. } = drag.projection.kind else { return };
        let (Some(target), Some(gap)) = (drag.target, drag.gap) else { return };
        if target != parent || !self.tree.contains(gap) {
            return;
        }
        order.retain(|node| *node != gap);
        // Native child.order is applied first, with the same stable source
        // tie order as Solver::prepare. The gap then changes physical order.
        order.sort_by(|a, b| {
            let order =
                |node| self.tree.style(node).map_or(0.0, |s| if s.order.is_finite() { s.order } else { 0.0 });
            order(*a).total_cmp(&order(*b))
        });
        let mut index = order.len();
        let mut count = 0;
        for (at, node) in order.iter().copied().enumerate() {
            let participant = self
                .slots
                .get(node as usize)
                .and_then(|slot| slot.thing)
                .and_then(|thing| self.entry_of(thing))
                .is_some_and(|entry| {
                    entry.thing != drag.projection.item
                        && entry.facts.shown
                        && matches!(entry.position, PositionMode::Relative | PositionMode::Sticky)
                });
            if participant {
                if count == to {
                    index = at;
                    break;
                }
                count += 1;
            }
        }
        order.insert(index, gap);
    }
}

fn lifted_style(mut style: Style, frame: Rect) -> Style {
    style.position = PositionMode::Absolute;
    style.x = Length::px(frame.x);
    style.y = Length::px(frame.y);
    style.alignment = None;
    style.width = layout::SizeValue::px(frame.width);
    style.height = layout::SizeValue::px(frame.height);
    style.min_width = Some(Length::px(frame.width));
    style.max_width = Some(Length::px(frame.width));
    style.min_height = Some(Length::px(frame.height));
    style.max_height = Some(Length::px(frame.height));
    style.aspect_ratio = None;
    style
}

#[cfg(test)]
impl DragLayout {
    pub(super) fn heap_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.actual_style.as_ref().map_or(0, Style::retained_heap_bytes)
    }
}
