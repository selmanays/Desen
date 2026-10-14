//! Static `@name` resolution (spec 05 §6.3).
//!
//! The search walks from the line's site to its file's root. At each
//! ancestor A it tries A, then A's subtree breadth-first; the nearest match
//! wins, first by ancestor distance, then by depth. Each page root has its
//! own definition tree, so the search never enters another root or an
//! instantiated template (written fill things are children and are searched). Every `@name` written in the
//! package is resolved once when the program is built.

use crate::base::bytes::Count;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use super::{DefId, HandlerKind, Program};
use crate::syntax::node::Node;
use crate::syntax::normal::for_each_child;
use crate::value::Value;

/// Where `@name` leads from its site: `up` lexical steps to the ancestor A
/// where the match was found, then down through `down` (child definitions
/// from A to the target, the target last; empty when A is the target).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePath {
    pub up: u32,
    pub down: Vec<DefId>,
    pub target: DefId,
}

#[derive(Debug, Default)]
pub(super) struct NameCache {
    resolved: BTreeMap<(DefId, Rc<str>), Option<NamePath>>,
}

impl NameCache {
    /// About how many heap bytes its resolutions hold.
    pub(super) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>, count: Count) -> usize {
        count.map(
            self.resolved.len(),
            std::mem::size_of::<(DefId, Rc<str>)>(),
            std::mem::size_of::<Option<NamePath>>(),
        ) + self
            .resolved
            .iter()
            .map(|((_, name), path)| {
                count.text(name, seen)
                    + path.as_ref().map_or(0, |path| path.down.capacity() * std::mem::size_of::<DefId>())
            })
            .sum::<usize>()
    }

    pub(super) fn build(program: &Program) -> NameCache {
        let mut cache = NameCache::default();
        for def in &program.defs {
            let mut names: Vec<Rc<str>> = Vec::new();
            let mut collect = |value: &Value| collect_names(value, &mut names, 0);
            def.arguments.iter().for_each(|(_, v)| collect(v));
            def.layer.props.iter().for_each(|l| collect(&l.value));
            def.layer.handlers.iter().for_each(|l| {
                collect(&l.value);
                if let HandlerKind::When { test, .. } = &l.kind {
                    collect(test);
                }
            });
            def.layer.derived.iter().for_each(|d| collect(&d.value));
            def.layer.locals.iter().filter_map(|d| d.default.as_ref()).for_each(&mut collect);
            if let Some(repeat) = &def.repeat {
                collect(&repeat.source);
                if let Some(key) = &repeat.key {
                    collect(key);
                }
            }
            for line in &def.layer.handlers {
                if let HandlerKind::Listen { thing, .. } = &line.kind {
                    names.push(thing.clone());
                }
            }
            for name in names {
                cache
                    .resolved
                    .entry((def.id, name.clone()))
                    .or_insert_with(|| search(program, def.id, &name));
            }
        }
        cache
    }

    pub(super) fn resolve(&self, program: &Program, site: DefId, name: &str) -> Option<NamePath> {
        match self.resolved.get(&(site, Rc::from(name))) {
            Some(path) => path.clone(),
            None => search(program, site, name),
        }
    }
}

const MAX_VALUE_DEPTH: u32 = 256;

fn collect_names(value: &Value, names: &mut Vec<Rc<str>>, depth: u32) {
    if depth > MAX_VALUE_DEPTH {
        return;
    }
    match value {
        Value::Expr(node) => {
            if let Node::Thing { name, .. } = &**node
                && !names.contains(name)
            {
                names.push(name.clone());
            }
            for_each_child(node, &mut |child| collect_names(child, names, depth + 1));
        }
        Value::List(items) => items.iter().for_each(|v| collect_names(v, names, depth + 1)),
        Value::Record(record) => record.iter().for_each(|(_, v)| collect_names(v, names, depth + 1)),
        _ => {}
    }
}

/// The 05 §6.3 search; `None` when nothing matches or two matches tie
/// (D1001/D1002 in the check).
fn search(program: &Program, site: DefId, name: &str) -> Option<NamePath> {
    let mut at = site;
    let mut up = 0u32;
    loop {
        let def = program.def(at)?;
        if &*def.name == name {
            return Some(NamePath { up, down: Vec::new(), target: at });
        }
        if let Some(down) = breadth_first(program, at, name)? {
            let target = *down.last()?;
            return Some(NamePath { up, down, target });
        }
        at = def.parent?;
        up += 1;
    }
}

/// Searches the subtree below `root` level by level. `Some(None)` when no
/// match; `None` when two matches tie at the nearest depth.
fn breadth_first(program: &Program, root: DefId, name: &str) -> Option<Option<Vec<DefId>>> {
    let mut parents: BTreeMap<DefId, DefId> = BTreeMap::new();
    let mut level: VecDeque<DefId> =
        program.def(root).map(|d| d.children.iter().copied().collect()).unwrap_or_default();
    for child in &level {
        parents.insert(*child, root);
    }
    while !level.is_empty() {
        let matches: Vec<DefId> =
            level.iter().copied().filter(|d| program.def(*d).is_some_and(|def| &*def.name == name)).collect();
        match matches.as_slice() {
            [] => {}
            [found] => {
                let mut path = vec![*found];
                let mut at = *found;
                while let Some(parent) = parents.get(&at).copied() {
                    if parent == root {
                        break;
                    }
                    path.push(parent);
                    at = parent;
                }
                path.reverse();
                return Some(Some(path));
            }
            _ => return None,
        }
        let mut next = VecDeque::new();
        for def in level {
            for child in program.def(def).map(|d| d.children.as_slice()).unwrap_or(&[]) {
                parents.insert(*child, def);
                next.push_back(*child);
            }
        }
        level = next;
    }
    Some(None)
}
