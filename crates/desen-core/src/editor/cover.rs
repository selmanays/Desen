//! The minimal cover (08 §8.10 item 4): when a leaf a shorthand group
//! covers changes, the thing's lines of that group are written again as
//! the fewest lines that assign the same leaves.

use crate::schema::{self, Class, SchemaEntry};
use crate::syntax::document::{Member, Thing};
use crate::syntax::node::{Node, UnaryOp};
use crate::value::Value;

/// A shorthand group (not a composite one) with the leaves it covers.
fn shorthand_group(entry: &SchemaEntry) -> bool {
    entry.class == Class::Group && entry.shorthand.is_some() && entry.composite.is_empty()
}

/// The shorthand group whose lines `key` belongs to: the group itself, the
/// group of an alias, or the group that covers a leaf.
fn group_of(key: &str) -> Option<&'static SchemaEntry> {
    let entry = schema::entry(key)?;
    if shorthand_group(entry) {
        return Some(entry);
    }
    let mut parent = entry.parent();
    while let Some(path) = parent {
        let group = schema::entry(path)?;
        if shorthand_group(group) && (entry.class == Class::Alias || group.covers.contains(&entry.path)) {
            return Some(group);
        }
        if entry.class == Class::Alias {
            return None;
        }
        parent = group.parent();
    }
    None
}

/// A one-leaf shorthand and its leaf name the same editable value.
/// Reuse the existing line, including its note, instead of making a tie.
pub(crate) fn single_leaf_line<'a>(thing: &'a Thing, key: &str) -> Option<&'a str> {
    let group = group_of(key)?;
    let [leaf] = group.covers else { return None };
    if key != group.path && key != *leaf {
        return None;
    }
    thing.properties.iter().find(|(k, _)| k == group.path || k == leaf).map(|(k, _)| k.as_str())
}

/// A constant line value: a literal, a token or a negated token. The
/// minimal cover rewrites a group's lines only when every one of them is.
pub fn constant(value: &Value) -> bool {
    match value.as_node() {
        None => value.is_plain(),
        Some(Node::Variable { .. } | Node::VariablePart { .. }) => true,
        Some(Node::Unary { operator: UnaryOp::Minus, operand }) => {
            matches!(operand.as_node(), Some(Node::Variable { .. } | Node::VariablePart { .. }))
        }
        Some(_) => false,
    }
}

/// Rewrites `thing`'s lines of the group `key` belongs to as a minimal
/// cover and returns the keys of the group's lines afterwards; nothing
/// when `key` belongs to no shorthand group or the rule does not apply.
///
/// The rule applies only when every line of the group is a constant. It
/// is also left alone when a line of the group has a comment, which a
/// rewrite could not keep, or when two lines of equal coverage assign the
/// same leaf (D2103), where no leaf value is defined.
pub(crate) fn rewrite(thing: &mut Thing, key: &str) -> Vec<String> {
    let Some(group) = group_of(key) else { return Vec::new() };
    let aliases: Vec<&'static SchemaEntry> =
        schema::children(group.path).filter(|e| e.class == Class::Alias).collect();
    let belongs =
        |k: &str| k == group.path || aliases.iter().any(|a| a.path == k) || group.covers.contains(&k);
    let lines: Vec<(String, Member)> = thing.properties.iter().filter(|(k, _)| belongs(k)).cloned().collect();
    if lines.iter().any(|(_, m)| !constant(&m.value) || m.note.is_some()) {
        return Vec::new();
    }
    // What each covered leaf gets: the line of least coverage (schema/00
    // §7.4).
    let coverage = |k: &str| -> usize {
        if k == group.path {
            group.covers.len()
        } else {
            aliases.iter().find(|a| a.path == k).map_or(1, |a| a.covers.len())
        }
    };
    let assigns = |k: &str, leaf: &str| -> bool {
        k == leaf || k == group.path || aliases.iter().any(|a| a.path == k && a.covers.contains(&leaf))
    };
    let mut values: Vec<Option<Value>> = Vec::with_capacity(group.covers.len());
    for leaf in group.covers {
        let mut best: Option<(usize, &Value)> = None;
        let mut tie = false;
        for (k, member) in &lines {
            if !assigns(k, leaf) {
                continue;
            }
            let c = coverage(k);
            match best {
                Some((b, _)) if c > b => {}
                Some((b, _)) if c == b => tie = true,
                _ => {
                    best = Some((c, &member.value));
                    tie = false;
                }
            }
        }
        if tie {
            return Vec::new();
        }
        values.push(best.map(|(_, v)| v.clone()));
    }
    let value_of = |leaf: &str| -> Option<&Value> {
        group.covers.iter().position(|l| *l == leaf).and_then(|i| values.get(i)).and_then(Option::as_ref)
    };
    let mut cover: Vec<(String, Value)> = Vec::new();
    let first = values.first().cloned().flatten();
    if let Some(first) = first.filter(|f| values.iter().all(|v| v.as_ref() == Some(f))) {
        cover.push((group.path.to_string(), first));
    } else {
        let mut written: Vec<&str> = Vec::new();
        for alias in &aliases {
            let leaves: Vec<Option<&Value>> = alias.covers.iter().map(|l| value_of(l)).collect();
            let Some(Some(v)) = leaves.first().copied().map(|v| v.cloned()) else { continue };
            let equal = leaves.iter().all(|l| *l == Some(&v));
            let free = alias.covers.iter().all(|l| !written.contains(l));
            if equal && free {
                cover.push((alias.path.to_string(), v));
                written.extend(alias.covers.iter().copied());
            }
        }
        for leaf in group.covers {
            if let Some(v) = value_of(leaf)
                && !written.contains(leaf)
            {
                cover.push((leaf.to_string(), v.clone()));
            }
        }
    }
    thing.properties.retain(|(k, _)| !belongs(k));
    let keys = cover.iter().map(|(k, _)| k.clone()).collect();
    thing.properties.extend(cover.into_iter().map(|(k, v)| (k, Member::new(v))));
    keys
}
