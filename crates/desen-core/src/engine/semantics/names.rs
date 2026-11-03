//! Shared A4 name/description rules over actual native source projections.
//! Sources retain their own geometry, identities and dependency tracking.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Node<K> {
    pub role: Option<Rc<str>>,
    pub label: Option<Rc<str>>,
    /// A role-less/static-text thing's own text, including a display-only input.
    pub own: Option<Rc<str>>,
    /// Only the actual `content.text.value` used by A4 subtree naming.
    pub text: Rc<str>,
    pub placeholder: Option<Rc<str>>,
    pub labelled_by: Option<K>,
    pub description: Option<Rc<str>>,
    pub described_by: Option<K>,
    pub validation_error: Option<Rc<str>>,
    pub merge: bool,
}

pub(crate) trait Source {
    type Key: Copy + Ord;
    /// None means that the actual thing is absent/hidden in this projection.
    fn node(&mut self, key: Self::Key) -> Option<Node<Self::Key>>;
    /// Actual children in native reading order, never a copied authored graph.
    fn children(&mut self, key: Self::Key) -> Vec<Self::Key>;
}

#[derive(Clone, Debug)]
pub(crate) struct Named {
    pub text: Rc<str>,
    pub from_relation: bool,
}

pub(crate) struct Resolver<'a, S: Source> {
    source: &'a mut S,
    names: BTreeMap<S::Key, Named>,
    visiting: BTreeSet<S::Key>,
}

impl<'a, S: Source> Resolver<'a, S> {
    pub(crate) fn new(source: &'a mut S) -> Self {
        Self { source, names: BTreeMap::new(), visiting: BTreeSet::new() }
    }

    pub(crate) fn name(&mut self, key: S::Key) -> Named {
        let mut stack = vec![(key, false)];
        while let Some((current, exit)) = stack.pop() {
            if self.names.contains_key(&current) {
                continue;
            }
            if exit {
                let result = self.resolve_name(current);
                self.visiting.remove(&current);
                self.names.insert(current, result);
                continue;
            }
            if !self.visiting.insert(current) {
                continue;
            }
            stack.push((current, true));
            let Some(node) = self.source.node(current) else { continue };
            if node.label.as_ref().is_some_and(|text| gives(text)) {
                continue;
            }
            let mut dependencies = Vec::new();
            if let Some(target) = node.labelled_by {
                dependencies.push(target);
            }
            if node.merge {
                dependencies.extend(self.source.children(current));
            }
            for dependency in dependencies.into_iter().rev() {
                if !self.visiting.contains(&dependency) && !self.names.contains_key(&dependency) {
                    stack.push((dependency, false));
                }
            }
        }
        self.names.get(&key).cloned().unwrap_or_else(empty)
    }

    fn resolve_name(&mut self, key: S::Key) -> Named {
        let Some(node) = self.source.node(key) else { return empty() };
        if let Some(label) = node.label.filter(|text| gives(text)) {
            return Named { text: label, from_relation: false };
        }
        if let Some(target) = node.labelled_by {
            let name = self.names.get(&target).cloned().unwrap_or_else(empty);
            if gives(&name.text) {
                return Named { text: name.text, from_relation: true };
            }
        }
        if node.merge {
            let mut text = String::new();
            if let Some(own) = node.own.as_ref().filter(|text| gives(text)) {
                join(&mut text, &own);
            }
            for child in self.source.children(key) {
                let name = self.names.get(&child).cloned().unwrap_or_else(empty);
                if gives(&name.text) {
                    join(&mut text, &name.text);
                }
            }
            if gives(&text) {
                return Named { text: text.into(), from_relation: false };
            }
        }
        if node.role.as_deref().is_some_and(|role| super::CONTENT_NAMED.contains(&role)) {
            let text = self.subtree_text(key);
            if gives(&text) {
                return Named { text, from_relation: false };
            }
        }
        if node.role.as_deref().is_none_or(|role| role == super::STATIC_TEXT)
            && let Some(own) = node.own.filter(|text| gives(text))
        {
            return Named { text: own, from_relation: false };
        }
        if let Some(placeholder) = node.placeholder.filter(|text| gives(text)) {
            return Named { text: placeholder, from_relation: false };
        }
        empty()
    }

    pub(crate) fn description(&mut self, key: S::Key) -> Named {
        let Some(node) = self.source.node(key) else { return empty() };
        if let Some(description) = node.description.filter(|text| gives(text)) {
            return Named { text: description, from_relation: false };
        }
        if let Some(target) = node.described_by {
            let text = self.subtree_text(target);
            if gives(&text) {
                return Named { text, from_relation: true };
            }
        }
        node.validation_error
            .filter(|text| gives(text))
            .map_or_else(empty, |text| Named { text, from_relation: false })
    }

    pub(crate) fn subtree_text(&mut self, key: S::Key) -> Rc<str> {
        let mut text = String::new();
        let mut stack = vec![key];
        let mut visited = BTreeSet::new();
        while let Some(key) = stack.pop() {
            if !visited.insert(key) {
                continue;
            }
            let Some(node) = self.source.node(key) else { continue };
            if gives(&node.text) {
                join(&mut text, &node.text);
            }
            stack.extend(self.source.children(key).into_iter().rev());
        }
        text.into()
    }
}

fn gives(text: &str) -> bool {
    !text.trim().is_empty()
}
fn join(out: &mut String, text: &str) {
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str(text);
}
fn empty() -> Named {
    Named { text: Rc::from(""), from_relation: false }
}
