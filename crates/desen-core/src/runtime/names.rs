//! Runtime thing lookups: `@name[k…]` (05 §6.3–§6.4) and `@{id}` (§6.5).

use std::rc::Rc;

use super::world::{LayerKind, Site, World};
use crate::value::{ThingRef, Value};

/// Resolves `@name[keys…]` from a site. The static path goes up to the
/// ancestor where the name was found; the runtime walk goes up the same
/// number of lexical levels from the site's copy and then down through the
/// path's definitions, choosing a copy by the next key at every repeated
/// thing it passes. `None` for a thing that is not mounted.
pub(crate) fn thing_named(w: &World, site: Site, name: &str, keys: &[Value]) -> Option<ThingRef> {
    named(w, site, name, keys).filter(|r| w.is_mounted(*r))
}

/// The thing `@name[keys…]` names from a site, also while it is being
/// unmounted: the `T` of an `events.listen.T.…` key, which hears its
/// `lifecycle.destroy` (06 §4.7 item 6).
pub(crate) fn listened(w: &World, site: Site, name: &str) -> Option<ThingRef> {
    named(w, site, name, &[])
}

fn named(w: &World, site: Site, name: &str, keys: &[Value]) -> Option<ThingRef> {
    let (anchor, path) = named_anchor(w, site, name)?;
    follow(w, anchor, &path.down, keys)
}

/// A static reference's lexical anchor, definition path and evaluated keys.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrozenName {
    anchor: ThingRef,
    down: Vec<crate::compile::DefId>,
    keys: Vec<Value>,
}

pub(crate) fn freeze(w: &World, site: Site, name: &str, keys: &[Value]) -> Option<FrozenName> {
    let (anchor, path) = named_anchor(w, site, name)?;
    Some(FrozenName { anchor, down: path.down, keys: keys.to_vec() })
}

fn named_anchor(w: &World, site: Site, name: &str) -> Option<(ThingRef, crate::compile::NamePath)> {
    let site_def = w.site_def(site)?;
    let path = w.program.resolve_name(site_def, name)?;
    // The frame the walk starts from: the site's thing, or for a copy the
    // lexical parent it would mount under (one level already climbed).
    let (mut at, mut layer, mut up) = match site {
        Site::Definition(_) => return None,
        Site::Thing(r, layer) => (r, layer, path.up),
        Site::Copy(c, _) => {
            if path.up == 0 {
                return None;
            }
            let (parent, layer) = w.slot(w.copy(c)?.slot)?.lexical?;
            (parent, layer, path.up - 1)
        }
    };
    while up > 0 {
        if layer == LayerKind::Template {
            return None;
        }
        let t = w.thing(at)?;
        let (parent, parent_layer) = w.slot(w.copy(t.copy)?.slot)?.lexical?;
        at = parent;
        layer = parent_layer;
        up -= 1;
    }
    Some((at, path))
}

pub(crate) fn resolve_frozen(w: &World, target: &FrozenName) -> Option<ThingRef> {
    follow(w, target.anchor, &target.down, &target.keys)
}

fn follow(w: &World, mut at: ThingRef, down: &[crate::compile::DefId], keys: &[Value]) -> Option<ThingRef> {
    let mut keys = keys.iter();
    for def in down {
        let t = w.thing(at)?;
        let slot_id = t.lexical.iter().copied().find(|s| w.slot(*s).is_some_and(|slot| slot.def == *def))?;
        let slot = w.slot(slot_id)?;
        let copy = if slot.source.is_some() {
            let key = keys.next()?;
            slot.copies.iter().copied().find(|c| w.copy(*c).is_some_and(|copy| copy.key == *key))?
        } else {
            *slot.copies.first()?
        };
        at = w.copy(copy)?.thing?;
    }
    Some(at)
}

/// The ancestors of a thing, itself first.
fn ancestors(w: &World, r: ThingRef) -> Vec<ThingRef> {
    let mut out = vec![r];
    let mut at = r;
    while let Some(parent) = w.thing(at).and_then(|t| t.parent) {
        out.push(parent);
        at = parent;
    }
    out
}

/// Resolves `@{id}` from the id index (a map from id text to the things
/// carrying it, in tree pre-order). Candidates are ordered by the steps up
/// from the reference thing to the lowest common ancestor, then the steps
/// down, then tree order; the flag reports a tie of the first two (R7001).
pub(crate) fn thing_by_id(
    w: &World,
    index: &Value,
    id: &Rc<str>,
    reference: Option<ThingRef>,
) -> (Option<ThingRef>, bool) {
    let Value::Record(index) = index else { return (None, false) };
    let Some(Value::List(candidates)) = index.get(id) else { return (None, false) };
    let candidates: Vec<ThingRef> = candidates
        .iter()
        .filter_map(|v| match v {
            Value::Thing(r) if w.is_mounted(*r) => Some(*r),
            _ => None,
        })
        .collect();
    let Some(reference) = reference else { return (candidates.first().copied(), false) };
    let mine = ancestors(w, reference);
    let mut ranked: Vec<(usize, usize, usize, ThingRef)> = candidates
        .iter()
        .enumerate()
        .map(|(order, c)| {
            let theirs = ancestors(w, *c);
            let common = theirs.iter().position(|a| mine.contains(a));
            let (up, down) = match common {
                Some(down) => {
                    let lca = theirs.get(down).copied();
                    (mine.iter().position(|a| Some(*a) == lca).unwrap_or(usize::MAX), down)
                }
                None => (usize::MAX, usize::MAX),
            };
            (up, down, order, *c)
        })
        .collect();
    ranked.sort();
    let tie = match ranked.as_slice() {
        [a, b, ..] => a.0 == b.0 && a.1 == b.1,
        _ => false,
    };
    (ranked.first().map(|r| r.3), tie)
}

#[cfg(test)]
impl FrozenName {
    pub(super) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleValue {
        use super::oracle::{record, sequence};
        record([
            ("anchor", o.thing_semantic(self.anchor)),
            ("definitions", sequence(self.down.iter().map(|d| o.definition(*d)))),
            ("keys", sequence(self.keys.iter().map(|v| o.value(v)))),
        ])
    }
}
