//! Tab sees one logical native tree, borrowing actual engines and things.

use super::scene::ThingId;
use super::window_focus::Target;
use super::{Engine, tree::Tree};
use crate::interaction::focus::{Focus, FocusScope, FocusTarget, FocusTree, Restore, TabTree};
use crate::interaction::keys::TabDirection;

#[derive(Clone, Copy)]
struct Node<'a> {
    engine: &'a Engine,
    thing: ThingId,
}
impl PartialEq for Node<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.engine, other.engine) && self.thing == other.thing
    }
}

struct Window<'a> {
    engine: &'a Engine,
    root: Node<'a>,
}
impl<'a> Window<'a> {
    fn target(&self, target: &Target) -> Option<FocusTarget<Node<'a>>> {
        let engine = self.engine.scope_engine(&target.scope)?;
        let node = |thing| Node { engine, thing };
        Some(match target.target {
            FocusTarget::Thing(thing) => FocusTarget::Thing(node(thing)),
            FocusTarget::Link(thing, run) => FocusTarget::Link(node(thing), run),
        })
    }

    fn source(&self, node: Node<'a>) -> Option<Node<'a>> {
        let owner =
            node.engine.embedded.owner(node.thing).filter(|owner| node.engine.source_can_receive(*owner))?;
        let engine = node.engine.embedded.input_engine(owner)?;
        let thing =
            engine.program.navigation_target(None).or_else(|| Tree::new(&engine.pipeline).root_thing())?;
        Some(Node { engine, thing })
    }

    fn contains(&self, ancestor: Node<'a>, target: Node<'a>) -> bool {
        let mut at = Some(target);
        while let Some(node) = at {
            if node == ancestor {
                return true;
            }
            at = self.tab_parent(node);
        }
        false
    }
}

impl<'a> TabTree for Window<'a> {
    type Id = Node<'a>;
    fn tab_root(&self) -> Self::Id {
        self.root
    }
    fn tab_parent(&self, node: Self::Id) -> Option<Self::Id> {
        if let Some(thing) = FocusTree::parent(&Tree::new(&node.engine.pipeline), node.thing) {
            return Some(Node { thing, ..node });
        }
        let path = node.engine.input.window.scope();
        let (owner, parent) = path.split_last()?;
        Some(Node { engine: self.engine.scope_engine(parent)?, thing: owner.thing })
    }
    fn tab_child_count(&self, node: Self::Id) -> usize {
        FocusTree::child_count(&Tree::new(&node.engine.pipeline), node.thing)
            + usize::from(self.source(node).is_some())
    }
    fn tab_child(&self, node: Self::Id, index: usize) -> Option<Self::Id> {
        let source = self.source(node);
        if index == 0 && source.is_some() {
            return source;
        }
        let index = index.checked_sub(usize::from(source.is_some()))?;
        FocusTree::child(&Tree::new(&node.engine.pipeline), node.thing, index)
            .map(|thing| Node { thing, ..node })
    }
    fn tab_focusable(&self, node: Self::Id) -> bool {
        self.source(node).is_none() && FocusTree::focusable(&Tree::new(&node.engine.pipeline), node.thing)
    }
    fn tab_order(&self, node: Self::Id) -> f64 {
        FocusTree::focus_order(&Tree::new(&node.engine.pipeline), node.thing)
    }
    fn tab_scope(&self, node: Self::Id) -> Option<FocusScope<Self::Id>> {
        let scope = FocusTree::scope(&Tree::new(&node.engine.pipeline), node.thing)?;
        let restore = match scope.restore {
            Restore::Previous => Restore::Previous,
            Restore::Skip => Restore::Skip,
            Restore::Thing(thing) => Restore::Thing(Node { thing, ..node }),
        };
        Some(FocusScope {
            trap: scope.trap,
            navigation: scope.navigation,
            wrap: scope.wrap,
            typeahead: scope.typeahead,
            entry: scope.entry,
            restore,
        })
    }
    fn tab_links(&self, node: Self::Id) -> u32 {
        if self.source(node).is_some() {
            0
        } else {
            FocusTree::link_stops(&Tree::new(&node.engine.pipeline), node.thing)
        }
    }
    fn tab_selected(&self, node: Self::Id) -> bool {
        FocusTree::selected(&Tree::new(&node.engine.pipeline), node.thing)
    }
    fn tab_remembered(&self, scope: Self::Id, members: &[Self::Id]) -> Option<Self::Id> {
        if let Some(target) =
            scope.engine.input.foreign_focus_member(scope.thing).and_then(|target| self.target(target))
            && let Some(member) =
                members.iter().copied().find(|member| self.contains(*member, target.thing()))
        {
            return Some(member);
        }
        scope
            .engine
            .input
            .focus
            .remembered_member(scope.thing)
            .map(|thing| Node { thing, ..scope })
            .filter(|member| members.contains(member))
    }
}

pub(super) fn target(engine: &Engine, direction: TabDirection) -> Option<Target> {
    let root = engine.program.navigation_target(None).or_else(|| Tree::new(&engine.pipeline).root_thing())?;
    let tree = Window { engine, root: Node { engine, thing: root } };
    let focused = engine.input.window.focus_target().and_then(|target| tree.target(&target));
    let next = Focus::new().tab_from(&tree, focused, direction)?;
    let node = next.thing();
    let target = match next {
        FocusTarget::Thing(_) => FocusTarget::Thing(node.thing),
        FocusTarget::Link(_, run) => FocusTarget::Link(node.thing, run),
    };
    Some(node.engine.input.window.scoped(target))
}
