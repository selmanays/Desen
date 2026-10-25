//! State declaration renames use the checker's resolved occurrences.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::{
    Page, Rejection, ThingRef, refs,
    tree::{self, Edit},
};
use crate::{
    check::{self, Typing},
    syntax::{
        document::{Package, ThingTree},
        identity,
        node::{NameOrHole, Node},
    },
    value::Value,
};

fn address(target: &str) -> Option<(ThingRef, String, String)> {
    let (owner, entry) = target.split_once('@')?;
    let (key, name) = entry.rsplit_once(':')?;
    let key = identity::unescape(key)?;
    if !matches!(key.as_str(), "state.local" | "state.derived") {
        return None;
    }
    let name = identity::unescape(name.strip_prefix('$')?)?;
    crate::syntax::lexer::is_name(&name)
        .then(|| (ThingRef::from_identity(owner), key, name))
        .and_then(|(owner, key, name)| Some((owner?, key, name)))
}

pub(super) fn recognizes(target: &str) -> bool {
    address(target).is_some()
}

pub(super) fn rename(edit: &mut Edit, target: &str, name: &str) -> Result<(), Rejection> {
    let (owner, key, old) =
        address(target).ok_or_else(|| Rejection::new("There is no such state declaration."))?;
    if !crate::syntax::lexer::is_name(name) || old == name {
        return Err(Rejection::new("A state rename needs a different declaration name."));
    }
    let before = check::binding_snapshot(&edit.document, &edit.context);
    let mut document = before.normal.clone();
    let thing =
        tree::thing(&document, &owner).ok_or_else(|| Rejection::new("The state owner does not exist."))?;
    let entries = thing
        .property(&key)
        .and_then(|m| m.value.as_node())
        .and_then(|n| match n {
            Node::Declarations { entries } => Some(entries),
            _ => None,
        })
        .ok_or_else(|| Rejection::new("The state declaration does not exist."))?;
    if !entries.iter().any(|e| e.name.as_ref() == old.as_str())
        || entries.iter().any(|e| e.name.as_ref() == name)
    {
        return Err(Rejection::new("The state declaration is missing or its new name is already used."));
    }
    let mut written = Vec::new();
    let mut keys = BTreeMap::new();
    let mut map = super::IdentityMap::default();
    let new_target =
        identity::entry_identity(&identity::member_identity(&owner.identity(), &key), name, true);
    map.add(target.to_string(), Some(new_target));
    let wanted = Some(target.to_string());
    let source = RenameSource { owner: &owner, key: &key, old: &old, new: name, typing: &before.typing };
    let mut rewrite = |original: &Value, node: &Node| -> Option<Value> {
        let targets = before.typing.binding_targets(original)?;
        if targets.len() != 1 || !targets.contains(&wanted) {
            return None;
        }
        Some(Value::expr(match node {
            Node::Var { .. } => Node::Var { name: Rc::from(name) },
            Node::StateOf { target, .. } => Node::StateOf { target: target.clone(), name: Rc::from(name) },
            Node::Undo { .. } => Node::Undo { state: NameOrHole::Name(Rc::from(name)) },
            Node::Redo { .. } => Node::Redo { state: NameOrHole::Name(Rc::from(name)) },
            Node::ClearHistory { .. } => Node::ClearHistory { state: NameOrHole::Name(Rc::from(name)) },
            Node::GroupHistory { key, .. } => {
                Node::GroupHistory { state: NameOrHole::Name(Rc::from(name)), key: key.clone() }
            }
            _ => return None,
        }))
    };
    for (page_name, page) in &mut document.pages {
        for definition in &mut page.trees {
            rewrite_tree(
                definition,
                &Page::new(page_name),
                &source,
                &mut rewrite,
                &mut written,
                &mut keys,
                &mut map,
            )?;
        }
    }
    for (template, definition) in &mut document.templates {
        rewrite_tree(
            definition,
            &Page::template(template),
            &source,
            &mut rewrite,
            &mut written,
            &mut keys,
            &mut map,
        )?;
    }
    let after = check::binding_snapshot(&document, &edit.context);
    if !same_bindings(&before.normal, &before.typing, &after.normal, &after.typing, &map, &keys) {
        return Err(Rejection::new("Renaming this state would change what a reference names."));
    }
    edit.document = document;
    edit.map.then(&map);
    edit.written.extend(written);
    Ok(())
}

type KeyMoves = BTreeMap<(String, String), String>;

#[derive(Clone, Copy)]
struct RenameSource<'a> {
    owner: &'a ThingRef,
    key: &'a str,
    old: &'a str,
    new: &'a str,
    typing: &'a Typing,
}

fn rewrite_tree(
    tree: &mut ThingTree,
    page: &Page,
    source: &RenameSource<'_>,
    rewrite: &mut dyn FnMut(&Value, &Node) -> Option<Value>,
    written: &mut Vec<String>,
    keys: &mut KeyMoves,
    map: &mut super::IdentityMap,
) -> Result<(), Rejection> {
    let RenameSource { owner, key, old, new, typing } = *source;
    for (id, path) in tree::preorder(tree) {
        let here = ThingRef { page: page.clone(), path };
        let identity = here.identity();
        let own = here == *owner;
        let thing = &mut tree.things[id.0 as usize];
        for (argument, member) in &mut thing.arguments {
            let value = refs::map_occurrences(&member.value, rewrite);
            if value != member.value {
                written.push(identity::member_identity(&identity, argument));
                member.value = value;
            }
        }
        for (property, member) in &mut thing.properties {
            let old_property = property.clone();
            let mut value = refs::map_occurrences(&member.value, rewrite);
            if own
                && (*property == key
                    || (key == "state.local"
                        && matches!(property.as_str(), "state.persistence" | "state.history")))
                && let Some(Node::Declarations { entries }) = value.as_node()
            {
                let mut entries = entries.clone();
                if let Some(entry) = entries.iter_mut().find(|e| &*e.name == old) {
                    entry.name = Rc::from(new);
                    let old_id =
                        identity::entry_identity(&identity::member_identity(&identity, property), old, true);
                    map.add(
                        old_id,
                        Some(identity::entry_identity(
                            &identity::member_identity(&identity, property),
                            new,
                            true,
                        )),
                    );
                    value = Value::expr(Node::Declarations { entries });
                }
            }
            if let Some(args) = typing.key_values(&identity, property) {
                let mapped: Vec<_> = args.iter().map(|v| refs::map_occurrences(v, rewrite)).collect();
                if mapped != args {
                    let parts = mapped
                        .iter()
                        .map(crate::syntax::printer::inline_text)
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| Rejection::new("The renamed key has no source form."))?;
                    let path = property.split('(').next().unwrap_or(property);
                    let renamed = crate::syntax::parse_key(&format!("{path}({})", parts.join(", ")))
                        .map_err(|_| Rejection::new("The renamed key is invalid."))?;
                    keys.insert((identity.clone(), property.clone()), renamed.clone());
                    map.add(
                        identity::member_identity(&identity, property),
                        Some(identity::member_identity(&identity, &renamed)),
                    );
                    *property = renamed;
                }
            }
            if value != member.value || *property != old_property {
                written.push(identity::member_identity(&identity, &old_property));
                if *property != old_property {
                    written.push(identity::member_identity(&identity, property));
                }
                member.value = value;
            }
        }
    }
    if owner.page == *page && tree.root().is_some_and(|root| owner.path.first() == Some(&root.name)) {
        written.extend(refs::rewrite_state_examples(tree, page, &owner.path, key, old, new));
    }
    Ok(())
}

fn pair(a: &Value, at: &Typing, b: &Value, bt: &Typing, map: &super::IdentityMap) -> bool {
    let targets = |typing: &Typing, value: &Value, moving: bool| -> Option<BTreeSet<Option<String>>> {
        typing.binding_targets(value).map(|targets| {
            targets
                .iter()
                .map(|target| target.as_ref().and_then(|t| if moving { map.map(t) } else { Some(t.clone()) }))
                .collect()
        })
    };
    if targets(at, a, true) != targets(bt, b, false) {
        return false;
    }
    match (a, b) {
        (Value::Expr(a), Value::Expr(b)) if std::mem::discriminant(&**a) == std::mem::discriminant(&**b) => {
            let (mut aa, mut bb) = (Vec::new(), Vec::new());
            crate::syntax::normal::for_each_child(a, &mut |v| aa.push(v.clone()));
            crate::syntax::normal::for_each_child(b, &mut |v| bb.push(v.clone()));
            aa.len() == bb.len() && aa.iter().zip(&bb).all(|(a, b)| pair(a, at, b, bt, map))
        }
        (Value::List(a), Value::List(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| pair(a, at, b, bt, map))
        }
        (Value::Record(a), Value::Record(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|((_, a), (_, b))| pair(a, at, b, bt, map))
        }
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

fn same_bindings(
    a: &Package,
    at: &Typing,
    b: &Package,
    bt: &Typing,
    map: &super::IdentityMap,
    keys: &KeyMoves,
) -> bool {
    for (file, tree) in a.source_trees() {
        let Some(page) = Page::from_file(&file) else {
            return false;
        };
        for (id, path) in tree::preorder(tree) {
            let owner = ThingRef { page: page.clone(), path }.identity();
            let Some(thing) = tree.get(id) else {
                return false;
            };
            let Some(reference) = ThingRef::from_identity(&owner) else {
                return false;
            };
            let Some(next_thing) = tree::thing(b, &reference) else {
                return false;
            };
            if thing.arguments.len() != next_thing.arguments.len()
                || thing.properties.len() != next_thing.properties.len()
            {
                return false;
            }
            for (name, member) in &thing.arguments {
                let Some(other) = next_thing.arguments.get(name) else {
                    return false;
                };
                if !pair(&member.value, at, &other.value, bt, map) {
                    return false;
                }
            }
            for (key, member) in &thing.properties {
                let next = keys.get(&(owner.clone(), key.clone())).map_or(key.as_str(), String::as_str);
                let Some((_, other_member)) = next_thing.properties.iter().find(|(key, _)| key == next)
                else {
                    return false;
                };
                if !pair(&member.value, at, &other_member.value, bt, map) {
                    return false;
                }
                if let Some(args) = at.key_values(&owner, key) {
                    let Some(other) = bt.key_values(&owner, next) else {
                        return false;
                    };
                    if args.len() != other.len()
                        || !args.iter().zip(other).all(|(a, b)| pair(a, at, b, bt, map))
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}
