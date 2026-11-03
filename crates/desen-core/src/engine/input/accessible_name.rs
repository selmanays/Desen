use super::{Cx, FocusTree, ThingId};
use crate::engine::semantics::{self, names};
use crate::{leaf, value::Value};
use std::rc::Rc;
struct Native<'c, 'a, 'scope> {
    cx: &'c mut Cx<'a, 'scope>,
}
impl names::Source for Native<'_, '_, '_> {
    type Key = ThingId;
    fn node(&mut self, thing: ThingId) -> Option<names::Node<ThingId>> {
        let entry = self.cx.pipeline.entry_of(thing)?;
        if !entry.facts.shown || self.cx.program.navigation_covered(thing) {
            return None;
        }
        let input = entry.facts.input.as_ref().map(|i| (semantics::input_role(i), i.secure));
        let chain: Vec<_> = self.cx.tree().chain(thing).collect();
        if chain
            .into_iter()
            .any(|thing| self.cx.leaf(thing, leaf!("accessibility.semantics.hidden")) == Value::Boolean(true))
        {
            return None;
        }
        let text = match self.cx.leaf(thing, leaf!("content.text.value")) {
            Value::Text(t) => t,
            _ => Rc::from(""),
        };
        let label = match self.cx.leaf(thing, leaf!("accessibility.label")) {
            Value::Text(t) => Some(t),
            _ => None,
        };
        let merge = self.cx.leaf(thing, leaf!("accessibility.semantics.merge")) == Value::Boolean(true);
        let role = match self.cx.leaf(thing, leaf!("accessibility.role")) {
            Value::Symbol(role) => Some(role),
            _ => input.map(|(role, _)| Rc::from(role)).or_else(|| {
                if !text.is_empty() {
                    Some(Rc::from(semantics::STATIC_TEXT))
                } else {
                    (label.is_some() || merge || self.cx.tree().focusable(thing)).then(|| Rc::from("group"))
                }
            }),
        };
        let own = match input {
            Some((_, true)) => None,
            Some(_) => match self.cx.leaf(thing, leaf!("input.value")) {
                Value::Text(t) => Some(t),
                _ => None,
            },
            None => Some(text.clone()),
        };
        let labelled_by = match self.cx.leaf(thing, leaf!("accessibility.relations.labelled-by")) {
            Value::Thing(r) => self.cx.program.thing_id(r),
            _ => None,
        };
        let described_by = match self.cx.leaf(thing, leaf!("accessibility.relations.described-by")) {
            Value::Thing(r) => self.cx.program.thing_id(r),
            _ => None,
        };
        Some(names::Node {
            role,
            label,
            own,
            text,
            labelled_by,
            described_by,
            merge,
            placeholder: if input.is_some() {
                match self.cx.leaf(thing, leaf!("input.placeholder")) {
                    Value::Text(t) => Some(t),
                    _ => None,
                }
            } else {
                None
            },
            description: match self.cx.leaf(thing, leaf!("accessibility.description")) {
                Value::Text(t) => Some(t),
                _ => None,
            },
            validation_error: if input.is_some() {
                match self.cx.leaf(thing, leaf!("input.validation.error")) {
                    Value::Text(t) => Some(t),
                    _ => None,
                }
            } else {
                None
            },
        })
    }
    fn children(&mut self, thing: ThingId) -> Vec<ThingId> {
        let tree = self.cx.tree();
        let children: Vec<_> = (0..tree.child_count(thing)).filter_map(|i| tree.child(thing, i)).collect();
        let mut ordered: Vec<_> = children
            .into_iter()
            .map(|thing| {
                let order = match self.cx.leaf(thing, leaf!("accessibility.reading-order")) {
                    Value::Number(n) if n.is_finite() => n,
                    _ => 0.0,
                };
                (thing, order)
            })
            .collect();
        semantics::sort_reading(&mut ordered, |(_, order)| *order);
        ordered.into_iter().map(|(thing, _)| thing).collect()
    }
}
pub(super) fn name(cx: &mut Cx<'_, '_>, thing: ThingId) -> String {
    let mut source = Native { cx };
    let mut resolver = names::Resolver::new(&mut source);
    let named = resolver.name(thing).text;
    if named.trim().is_empty() { resolver.subtree_text(thing).to_string() } else { named.to_string() }
}
