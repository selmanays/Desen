//! Static pagination references and layout-task source requests (schema/04 D1-D5).

use super::scope::{Cx, Scope};
use super::world::{G, LayerKind, NodeKind, Site};
use crate::reactive::NodeId;
use crate::syntax::node::Node;
use crate::value::{ThingRef, Value};

pub(crate) fn reference(cx: &mut Cx<'_>, g: &mut G, mut site: Site, value: &Value) -> Option<NodeId> {
    let mut value = value.clone();
    for _ in 0..=crate::layout::MAX_DEPTH {
        let Node::Var { name } = value.as_node()? else { return None };
        let mut scope = Scope { cx: &mut *cx, g: &mut *g, site, event: None, tokens: Default::default() };
        let node = scope.find_var(name)?;
        if scope.cx.w.requests.sources.contains(node) {
            return Some(node);
        }
        let NodeKind::Param { copy, index } = *scope.cx.w.nodes.get(&node)? else { return None };
        let program = scope.cx.w.program.clone();
        let slot = scope.cx.w.copy(copy).and_then(|copy| scope.cx.w.slot(copy.slot))?;
        let def = program.def(slot.def)?;
        let declaring = def.instance_of.and_then(|template| program.def(template)).unwrap_or(def);
        let parameter = declaring.layer.params.get(index)?;
        // A source parameter is read-only. Values cannot manufacture a
        // source identity, and a bind parameter never grants this route.
        if parameter.bind {
            return None;
        }
        value =
            slot.arguments.as_ref().and_then(|args| args.get(&parameter.name)).cloned().or_else(|| {
                def.arguments.iter().find(|(name, _)| name == &parameter.name).map(|(_, value)| value.clone())
            })?;
        site = Site::Copy(copy, LayerKind::Own);
    }
    None
}

pub(crate) fn queue(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    start: bool,
    measurement: super::PaginationMeasurement,
) {
    if cx.w.canvas.is_some() || cx.w.task.is_none() {
        return;
    }
    let Some((layer, value)) =
        super::props::winning_line(cx, g, thing, crate::leaf!("data.pagination.source"))
    else {
        return;
    };
    let Some(cell) = reference(cx, g, Site::Thing(thing, layer), &value) else { return };
    if let Err(error) = super::sources::page(cx, g, cell, start, measurement) {
        cx.w.report(error.code, error.message, cx.w.thing_origin(thing));
    }
}
