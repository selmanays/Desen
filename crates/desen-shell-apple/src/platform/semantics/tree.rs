//! Candidate for a safe shared Apple semantics consumer; not installed/tested.
//! Core owns roles, accessible names, relations, live-region rules and focus.

use desen_frame::{Announcement, AssistAction, AssistInput, Politeness, SemanticsDiff, SemanticsNode};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Token(pub u64);

#[derive(Debug, Clone)]
pub struct Entry {
    pub token: Token,
    pub node: SemanticsNode,
}

#[derive(Debug, Default)]
pub struct Changes {
    pub upsert: Vec<String>,
    /// Full transitive removal after reparents have been applied.
    pub removed: Vec<String>,
    pub focus: Option<String>,
    pub focus_changed: bool,
    pub announcements: Vec<Announcement>,
}

#[derive(Debug, Default)]
pub struct Tree {
    nodes: BTreeMap<String, Entry>,
    children: BTreeMap<Option<String>, BTreeSet<(u32, String)>>,
    focus: Option<String>,
    next: u64,
}

impl Tree {
    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.nodes.get(id)
    }
    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&Entry> {
        self.children
            .get(&parent.map(str::to_owned))
            .into_iter()
            .flatten()
            .filter_map(|(_, id)| self.nodes.get(id))
            .collect()
    }

    pub fn relation(&self, id: &str, relation: &str) -> Vec<&Entry> {
        self.get(id)
            .into_iter()
            .flat_map(|entry| &entry.node.relations)
            .filter(|(name, _)| name == relation)
            .flat_map(|(_, ids)| ids)
            .filter_map(|id| self.get(id))
            .collect()
    }

    fn unlink(&mut self, node: &SemanticsNode) {
        if let Some(children) = self.children.get_mut(&node.parent) {
            children.remove(&(node.index, node.id.clone()));
            if children.is_empty() {
                self.children.remove(&node.parent);
            }
        }
    }

    fn put(&mut self, mut node: SemanticsNode, added: bool) -> bool {
        // Defensive at the external boundary. Never retain a secure value even
        // if a malformed future producer accidentally supplies it.
        if node.protected {
            node.value = None;
        }
        let previous = self.nodes.remove(&node.id);
        if let Some(old) = &previous {
            self.unlink(&old.node);
        }
        let token = match previous {
            Some(old) if !added => old.token,
            _ => {
                let Some(next) = self.next.checked_add(1) else {
                    // Token exhaustion is fail-closed: no reused native identity.
                    return false;
                };
                self.next = next;
                Token(self.next)
            }
        };
        self.children.entry(node.parent.clone()).or_default().insert((node.index, node.id.clone()));
        self.nodes.insert(node.id.clone(), Entry { token, node });
        true
    }

    /// Input is the actual, already typed Core diff, not reconstructed Frame
    /// text or a new tree walk. Do not call any Objective-C API while mutating.
    pub fn apply(&mut self, diff: SemanticsDiff) -> Changes {
        let old_focus = self.focus.clone();
        let mut changes = Changes::default();
        for node in diff.add {
            changes.upsert.extend(node.parent.iter().cloned());
            changes.upsert.push(node.id.clone());
            if let Some(old) = self.nodes.get(&node.id) {
                changes.upsert.extend(old.node.parent.iter().cloned());
            }
            if !self.put(node, true) {
                return self.exhausted(changes);
            }
        }
        for node in diff.update {
            changes.upsert.extend(node.parent.iter().cloned());
            changes.upsert.push(node.id.clone());
            if let Some(old) = self.nodes.get(&node.id) {
                changes.upsert.extend(old.node.parent.iter().cloned());
            }
            if !self.put(node, false) {
                return self.exhausted(changes);
            }
        }
        let mut pending = diff.remove;
        let mut visited = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id.clone()) {
                continue;
            }
            // The graph is now post-update: an escaped/reparented descendant
            // no longer occurs under the removed ancestor and survives.
            if let Some(children) = self.children.remove(&Some(id.clone())) {
                pending.extend(children.into_iter().map(|(_, id)| id));
            }
            if let Some(entry) = self.nodes.remove(&id) {
                self.unlink(&entry.node);
                changes.upsert.extend(entry.node.parent.iter().cloned());
                changes.removed.push(id);
            }
        }
        self.focus = diff.focus.filter(|id| self.nodes.contains_key(id));
        changes.focus = self.focus.clone();
        changes.focus_changed = old_focus != self.focus;
        changes.announcements = diff
            .announcements
            .into_iter()
            .filter(|announcement| announcement.politeness != Politeness::Off)
            .collect();
        changes.upsert.retain(|id| self.nodes.contains_key(id));
        changes.upsert.sort();
        changes.upsert.dedup();
        changes
    }

    fn exhausted(&mut self, mut changes: Changes) -> Changes {
        // Never reuse a platform token, including after a view reload. Retire
        // every real native element on the unreachable u64 exhaustion path.
        changes.removed.extend(self.nodes.keys().cloned());
        changes.removed.extend(changes.upsert.iter().cloned());
        changes.removed.sort();
        changes.removed.dedup();
        self.clear();
        changes.upsert.clear();
        changes.focus = None;
        changes.focus_changed = true;
        changes.announcements.clear();
        changes
    }

    pub fn cursor(&self, id: &str, token: Token) -> Option<desen_frame::InputKind> {
        self.current(id, token)?;
        Some(desen_frame::InputKind::AssistCursor(Some(id.to_owned())))
    }

    pub fn current(&self, id: &str, token: Token) -> Option<&Entry> {
        self.get(id).filter(|entry| entry.token == token)
    }

    /// Platform callbacks queue this existing input through Driver::Pending.
    /// Returning Some authorizes queueing, not successful Core consumption.
    pub fn assist(&self, id: &str, token: Token, action: AssistAction) -> Option<AssistInput> {
        let entry = self.current(id, token)?;
        if entry.node.states.iter().any(|(key, value)| key == "disabled" && value == "true") {
            return None;
        }
        let supported = match &action {
            // Cursor reveal must not steal the keyboard's focus.
            AssistAction::ScrollIntoView => true,
            AssistAction::Activate => entry.node.actions.iter().any(|a| a == "activate"),
            AssistAction::Focus => entry.node.actions.iter().any(|a| a == "focus"),
            AssistAction::Increment => entry.node.actions.iter().any(|a| a == "increment"),
            AssistAction::Decrement => entry.node.actions.iter().any(|a| a == "decrement"),
            AssistAction::Dismiss => entry.node.actions.iter().any(|a| a == "dismiss"),
            AssistAction::ScrollForward => entry.node.actions.iter().any(|a| a == "scroll-forward"),
            AssistAction::ScrollBackward => entry.node.actions.iter().any(|a| a == "scroll-backward"),
            AssistAction::Invoke(name) => entry.node.custom_actions.iter().any(|a| a.name == *name),
        };
        supported.then(|| AssistInput { node: id.to_owned(), action })
    }

    /// Session/view close invalidates every outstanding platform element.
    /// Do not reset next: an externally retained element may outlive clear.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.children.clear();
        self.focus = None;
    }
}

/// Device-pixel semantics bounds become view-local logical points exactly once.
/// The platform converts that result to the real current screen coordinate space.
pub fn logical_bounds(bounds: desen_frame::Rect, density: f64) -> Option<desen_frame::Rect> {
    if !density.is_finite() || density <= 0.0 {
        return None;
    }
    let values = [bounds.x, bounds.y, bounds.width, bounds.height];
    if !values.iter().all(|value| value.is_finite()) || bounds.width < 0.0 || bounds.height < 0.0 {
        return None;
    }
    let converted = values.map(|value| (f64::from(value) / density) as f32);
    if !converted.iter().all(|value| value.is_finite()) {
        return None;
    }
    Some(desen_frame::Rect { x: converted[0], y: converted[1], width: converted[2], height: converted[3] })
}
