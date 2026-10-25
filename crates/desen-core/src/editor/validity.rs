//! Local and global validity (08 §8.4). A new error is a (code, target
//! identity) pair the document did not have before the command (item 4);
//! identities a command moved (a rename, a move) are followed, so an error
//! that only moved with its node is not new.

use std::collections::BTreeSet;

use crate::diag::Diagnostic;
use crate::syntax::document::Package;

/// The error diagnostics of a document, and the bytes of its canonical
/// text, `None` when a node has no normal form.
#[derive(Debug, Clone, Default)]
pub(crate) struct Errors {
    list: Vec<Diagnostic>,
    bytes: Option<u64>,
}

/// Where a diagnostic points: its target identity, or its file when it has
/// none.
fn place(d: &Diagnostic) -> &str {
    d.identity.as_deref().unwrap_or(&d.file)
}

impl Errors {
    pub fn of(document: &Package, context: &crate::check::Context) -> Self {
        let (diagnostics, bytes) = crate::check::checked_with(document, context);
        Errors { list: diagnostics.iter().filter(|d| d.is_error()).cloned().collect(), bytes }
    }

    pub fn list(&self) -> &[Diagnostic] {
        &self.list
    }

    pub fn bytes(&self) -> Option<u64> {
        self.bytes
    }

    /// The errors whose (code, place) pair `before` does not have, once
    /// `before`'s places are moved by `map`.
    pub fn new_since<'a>(&'a self, before: &Errors, map: &IdentityMap) -> Vec<&'a Diagnostic> {
        new_diagnostics(&self.list, &before.list, map)
    }
}

/// The diagnostics of `after` whose (code, place) pair `before` does not
/// have, once `before`'s places are moved by `map` (item 4).
pub(crate) fn new_diagnostics<'a>(
    after: &'a [Diagnostic],
    before: &[Diagnostic],
    map: &IdentityMap,
) -> Vec<&'a Diagnostic> {
    let old: BTreeSet<(&str, String)> =
        before.iter().filter_map(|d| map.map(place(d)).map(|p| (d.code, p))).collect();
    after.iter().filter(|d| !old.contains(&(d.code, place(d).to_string()))).collect()
}

/// Whether `identity` is `prefix` or a node inside it: a descendant thing
/// (`/`), a line (`@`), an entry (`:`), or, for a file, a node of it (`#`).
pub(crate) fn within(identity: &str, prefix: &str) -> bool {
    identity == prefix
        || (identity.starts_with(prefix)
            && matches!(identity.as_bytes().get(prefix.len()), Some(b'/' | b'@' | b':' | b'#')))
}

/// Whether a command that wrote `written` wrote the node `d` points at, or
/// a node that holds it. A diagnostic without an identity is about a whole
/// file: it counts when the command wrote into that file.
pub(crate) fn wrote(written: &[String], d: &Diagnostic) -> bool {
    match &d.identity {
        Some(identity) => written.iter().any(|w| within(identity, w)),
        None => written.iter().any(|w| w.split('#').next() == Some(d.file.as_str())),
    }
}

/// How a command moved identities: each prefix to its new text, or to
/// nothing when the node was deleted.
#[derive(Debug, Clone, Default)]
pub(crate) struct IdentityMap {
    moves: Vec<(String, Option<String>)>,
}

impl IdentityMap {
    pub fn add(&mut self, from: String, to: Option<String>) {
        self.moves.push((from, to));
    }

    /// Whether the command moved no identity.
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }

    /// The prefixes the command moved or deleted, and where it moved them.
    pub fn identities(&self) -> impl Iterator<Item = &str> {
        self.moves.iter().flat_map(|(from, to)| std::iter::once(from.as_str()).chain(to.as_deref()))
    }

    /// Composes successive edits: an identity goes where this edit and
    /// then `next` take it. A name `next` reuses after this edit moved or
    /// deleted its node names a new node, so `next`'s moves of it never
    /// take the original node's identity.
    pub fn then(&mut self, next: &IdentityMap) {
        let mut moves = Vec::with_capacity(self.moves.len() + next.moves.len());
        for (from, to) in &self.moves {
            moves.push((from.clone(), to.as_ref().and_then(|identity| next.map(identity))));
            let Some(to) = to else { continue };
            // `next` moving a node inside this move's result moves the node
            // that came from there, unless a closer move of this edit took it.
            for (inner, image) in &next.moves {
                let Some(rest) = inner.strip_prefix(to.as_str()) else { continue };
                if rest.is_empty() || !within(inner, to) {
                    continue;
                }
                let origin = format!("{from}{rest}");
                if self.taking(&origin).is_some_and(|(by, _)| by == from) {
                    moves.push((origin, image.clone()));
                }
            }
        }
        // `next`'s other moves take the identities this edit left in place.
        moves.extend(next.moves.iter().filter(|(from, _)| self.taking(from).is_none()).cloned());
        self.moves = moves;
    }

    /// The move that takes `identity`: the closest prefix it is within.
    fn taking(&self, identity: &str) -> Option<&(String, Option<String>)> {
        self.moves.iter().filter(|(from, _)| within(identity, from)).max_by_key(|(from, _)| from.len())
    }

    /// Where `identity` is after the command; `None` when it was deleted.
    pub fn map(&self, identity: &str) -> Option<String> {
        match self.taking(identity) {
            None => Some(identity.to_string()),
            Some((_, None)) => None,
            Some((from, Some(to))) => Some(format!("{to}{}", identity.get(from.len()..).unwrap_or(""))),
        }
    }
}
