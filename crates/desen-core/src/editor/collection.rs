//! Edits of variables collections by the general commands (08 §8.3): a
//! collection, its type, axis, scope and metadata, its groups and its
//! entries and their mode values, named by their identities (08 §6.1).

mod modes;

use std::rc::Rc;

use super::Rejection;
use super::tree::Edit;
use crate::syntax::document::{
    Axis, Collection, Group, Member, ModeValue, Package, Scope, TokenMeta, VarEntry,
};
use crate::syntax::node::{Node, expr};
use crate::value::Value;

/// A node of a variables file: its collection and the path below it.
struct Address<'a> {
    collection: &'a str,
    part: Option<&'a str>,
}

fn address(identity: &str) -> Option<Address<'_>> {
    let (file, path) = identity.split_once('#')?;
    let stem = file.strip_prefix("variables/")?.strip_suffix(".dsn")?;
    let (node, part) = path.split_once('/').map_or((path, None), |(node, part)| (node, Some(part)));
    (node == stem && crate::syntax::lexer::is_name(stem)).then_some(Address { collection: stem, part })
}

pub(crate) fn recognizes(identity: &str) -> bool {
    address(identity).is_some()
}

fn identity_of(collection: &str) -> String {
    format!("variables/{collection}.dsn#{collection}")
}

fn missing(identity: &str) -> Rejection {
    Rejection::new(format!("There is no collection node `{identity}`."))
}

fn collection<'a>(
    document: &'a mut Package,
    name: &str,
    identity: &str,
) -> Result<&'a mut Collection, Rejection> {
    document.variables.get_mut(name).ok_or_else(|| missing(identity))
}

/// Which metadata line a part names: `description`, `deprecated` or
/// `extension:<key>`.
enum MetaPart {
    Description,
    Deprecated,
    Extension(String),
    Not,
}

fn meta_part(part: &str) -> MetaPart {
    match part {
        "description" => MetaPart::Description,
        "deprecated" => MetaPart::Deprecated,
        _ => match part.strip_prefix("extension:").and_then(crate::syntax::identity::unescape) {
            Some(key) if !key.is_empty() => MetaPart::Extension(crate::unicode::nfc(&key)),
            _ => MetaPart::Not,
        },
    }
}

/// Writes (or with `None` removes) one metadata line; `false` when the
/// part names no metadata line.
fn set_meta(meta: &mut TokenMeta, part: &str, value: Option<&Value>) -> Result<bool, Rejection> {
    let line = |value: &Value| Member::new(value.clone());
    match meta_part(part) {
        MetaPart::Description => {
            if let Some(value) = value
                && !matches!(value, Value::Text(_))
            {
                return Err(Rejection::new("A description is a text."));
            }
            meta.description = value.map(line);
        }
        MetaPart::Deprecated => {
            if let Some(value) = value
                && !matches!(value, Value::Text(_) | Value::Boolean(_))
            {
                return Err(Rejection::new("`deprecated` is `true`, `false` or a text reason."));
            }
            meta.deprecated = value.map(line);
        }
        MetaPart::Extension(key) => {
            meta.extensions.retain(|(k, _)| *k != key);
            if let Some(value) = value {
                if !value.is_plain() {
                    return Err(Rejection::new("An extension value is a plain constant."));
                }
                let at = meta.extensions.partition_point(|(k, _)| k.as_bytes() < key.as_bytes());
                meta.extensions.insert(at, (key, line(value)));
            }
        }
        MetaPart::Not => return Ok(false),
    }
    Ok(true)
}

/// `create(collection, name, T)`: `variables/<name>.dsn` with `entry-1`
/// set to the zero value of T, or no entry when T has none (08 §8.3 item 5).
pub(crate) fn create(edit: &mut Edit, name: &str, ty: &Value) -> Result<(), Rejection> {
    let file = format!("variables/{name}.dsn");
    if let Some(d) = crate::syntax::stem_error(&file, name) {
        return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
    }
    let folded = name.to_ascii_lowercase();
    if let Some(other) = edit.document.variables.keys().find(|other| other.to_ascii_lowercase() == folded) {
        let message = if other == name {
            format!("There is already a collection `{name}`.")
        } else {
            format!("`{name}` differs from `{other}` only in letter case.")
        };
        let d = crate::diag::Diagnostic::new("D6005", message).in_file(file);
        return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
    }
    if !ty.as_node().is_some_and(Node::is_type) {
        return Err(Rejection::new("A collection is created with its type node."));
    }
    let entries = zero_entry(&edit.document, ty)
        .map(|value| VarEntry {
            name: "entry-1".to_string(),
            value,
            modes: None,
            meta: TokenMeta::default(),
            note: None,
        })
        .into_iter()
        .collect();
    edit.document.variables.insert(
        name.to_string(),
        Collection {
            name: name.to_string(),
            ty: ty.clone(),
            axis: None,
            meta: TokenMeta::default(),
            scope: None,
            groups: Vec::new(),
            entries,
            note: None,
            file: None,
        },
    );
    edit.written.push(identity_of(name));
    Ok(())
}

/// The value of the `entry-1` a `create(collection, name, T)` in
/// `document` makes: the zero value of T, `None` when T has none.
pub(crate) fn zero_entry(document: &Package, ty: &Value) -> Option<Value> {
    let types = crate::check::package_types(document);
    crate::types::lower::lower(ty, crate::types::lower::NameContext::Package)
        .ok()
        .and_then(|lowered| crate::types::zero_value(&lowered, &types))
        .and_then(|zero| crate::syntax::document_zero(&zero))
}

/// A symbol or text name of a command value's field.
fn word(value: &Value) -> Option<String> {
    match value {
        Value::Symbol(word) | Value::Text(word) => Some(word.to_string()),
        _ => None,
    }
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    match value {
        Value::Record(record) => record.get(name),
        _ => None,
    }
}

fn list(value: Option<&Value>) -> Option<Vec<&Value>> {
    match value? {
        Value::List(items) => Some(items.iter().collect()),
        _ => None,
    }
}

/// A path value's text: a path, or a text that spells one.
fn path_text(value: &Value) -> Option<String> {
    match value {
        Value::Path(path) => Some(path.to_string()),
        Value::Text(text) => Some(text.to_string()),
        _ => None,
    }
}

pub(crate) fn set(edit: &mut Edit, identity: &str, value: &Value) -> Result<(), Rejection> {
    if value.is_none() {
        return remove(edit, identity);
    }
    let at = address(identity).ok_or_else(|| missing(identity))?;
    let part =
        at.part.ok_or_else(|| Rejection::new("`set` names a collection's value, not the collection."))?;
    let base = identity_of(at.collection);
    let found = collection(&mut edit.document, at.collection, identity)?;
    let group = part.strip_prefix("group:");
    let entry_part = part.strip_prefix("entry:");
    let written = if part == "type" {
        {
            if !value.as_node().is_some_and(Node::is_type) {
                return Err(Rejection::new("A collection's type is a type node."));
            }
            found.ty = value.clone();
            base
        }
    } else if part == "axis" {
        {
            let name = field(value, "name").and_then(word);
            let modes: Option<Vec<String>> =
                list(field(value, "modes")).map(|items| items.into_iter().filter_map(word).collect());
            let (Some(name), Some(modes)) = (name, modes) else {
                return Err(Rejection::new("An axis is `{ name: symbol, modes: list<symbol> }`."));
            };
            if modes.is_empty()
                || !crate::syntax::lexer::is_name(&name)
                || !modes.iter().all(|m| crate::syntax::lexer::is_name(m))
            {
                return Err(Rejection::new("An axis has a name and one or more mode names."));
            }
            // Retained modes keep their lines; a new mode copies the first
            // retained mode's value of each entry (08 §8.3 item 2).
            for entry in &mut found.entries {
                if let Some(lines) = &mut entry.modes {
                    let first = lines
                        .iter()
                        .find(|line| modes.contains(&line.mode))
                        .or(lines.first())
                        .map(|line| line.value.clone())
                        .unwrap_or(Value::None);
                    let mut next = Vec::with_capacity(modes.len());
                    for mode in &modes {
                        match lines.iter().find(|line| &line.mode == mode) {
                            Some(line) => next.push(line.clone()),
                            None => {
                                next.push(ModeValue { mode: mode.clone(), value: first.clone(), note: None })
                            }
                        }
                    }
                    *lines = next;
                }
            }
            let note = found.axis.take().and_then(|axis| axis.note);
            found.axis = Some(Axis { name, modes, note });
            base
        }
    } else if part == "scope" {
        {
            let strict = matches!(field(value, "strict"), Some(Value::Boolean(true)));
            let paths: Option<Vec<String>> =
                list(field(value, "paths")).map(|items| items.into_iter().filter_map(path_text).collect());
            let Some(mut paths) = paths.filter(|paths| !paths.is_empty()) else {
                return Err(Rejection::new(
                    "A scope is `{ strict: boolean, paths: list<path> }` with one or more paths.",
                ));
            };
            if !paths.iter().all(|p| p.contains('.') && p.split('.').all(crate::syntax::lexer::is_name)) {
                return Err(Rejection::new("A scope path names a schema path."));
            }
            paths.sort_by_key(|path| crate::schema::entry_index(path).unwrap_or(usize::MAX));
            paths.dedup();
            let note = found.scope.take().and_then(|scope| scope.note);
            found.scope = Some(Scope { strict, paths, note });
            format!("{base}/scope")
        }
    } else if let Some(rest) = group {
        {
            let (path, meta) = rest.split_once('/').map_or((rest, None), |(p, m)| (p, Some(m)));
            let meta = meta.ok_or_else(|| Rejection::new("`set` names a group's metadata line."))?;
            if !(path.split('.').all(crate::syntax::lexer::is_name)) {
                return Err(Rejection::new(format!("`{path}` is not a group path.")));
            }
            let at = match found.groups.iter().position(|g| g.path == path) {
                Some(at) => at,
                None => {
                    let at = found.groups.partition_point(|g| g.path.as_str() < path);
                    found
                        .groups
                        .insert(at, Group { path: path.to_string(), meta: TokenMeta::default(), note: None });
                    at
                }
            };
            let group = found.groups.get_mut(at).ok_or_else(|| missing(identity))?;
            if !set_meta(&mut group.meta, meta, Some(value))? {
                return Err(missing(identity));
            }
            format!("{base}/group:{path}")
        }
    } else if let Some(rest) = entry_part {
        {
            let (path, sub) = rest.split_once('/').map_or((rest, None), |(p, s)| (p, Some(s)));
            if !crate::syntax::lexer::is_entry_path(path) {
                return Err(Rejection::new(format!("`{path}` is not an entry path.")));
            }
            let axis = found.axis.as_ref().map(|axis| axis.modes.clone());
            let position = found.entries.iter().position(|e| e.name == path);
            let mode = sub.and_then(|sub| sub.strip_prefix("mode:"));
            match sub {
                None => match position {
                    Some(at) => {
                        let entry = found.entries.get_mut(at).ok_or_else(|| missing(identity))?;
                        entry.value = value.clone();
                        entry.modes = None;
                    }
                    None => found.entries.push(VarEntry {
                        name: path.to_string(),
                        value: value.clone(),
                        modes: None,
                        meta: TokenMeta::default(),
                        note: None,
                    }),
                },
                Some(_) if mode.is_some() => {
                    let mode = mode.unwrap_or_default();
                    let modes = axis
                        .ok_or_else(|| Rejection::new("A collection without an axis has no mode values."))?;
                    if !modes.iter().any(|m| m == mode) {
                        return Err(Rejection::new(format!("The axis declares no mode `{mode}`.")));
                    }
                    let at = position.ok_or_else(|| missing(identity))?;
                    let entry = found.entries.get_mut(at).ok_or_else(|| missing(identity))?;
                    let lines = entry.modes.get_or_insert_with(|| {
                        modes
                            .iter()
                            .map(|m| ModeValue { mode: m.clone(), value: entry.value.clone(), note: None })
                            .collect()
                    });
                    entry.value = Value::None;
                    if let Some(line) = lines.iter_mut().find(|line| line.mode == mode) {
                        line.value = value.clone();
                    }
                }
                Some(sub) => {
                    let at = position.ok_or_else(|| missing(identity))?;
                    let entry = found.entries.get_mut(at).ok_or_else(|| missing(identity))?;
                    if !set_meta(&mut entry.meta, sub, Some(value))? {
                        return Err(missing(identity));
                    }
                }
            }
            format!("{base}/entry:{path}")
        }
    } else {
        if !set_meta(&mut found.meta, part, Some(value))? {
            return Err(missing(identity));
        }
        format!("{base}/{part}")
    };
    edit.written.push(written);
    Ok(())
}

pub(crate) fn remove(edit: &mut Edit, identity: &str) -> Result<(), Rejection> {
    let at = address(identity).ok_or_else(|| missing(identity))?;
    let base = identity_of(at.collection);
    let Some(part) = at.part else {
        edit.document.variables.remove(at.collection).ok_or_else(|| missing(identity))?;
        edit.map.add(base, None);
        edit.map.add(format!("variables/{}.dsn", at.collection), None);
        return Ok(());
    };
    let found = collection(&mut edit.document, at.collection, identity)?;
    let group = part.strip_prefix("group:");
    let entry_part = part.strip_prefix("entry:");
    let removed = if part == "type" {
        return Err(Rejection::new("A collection always has a type."));
    } else if part == "axis" {
        {
            // Each per-mode entry takes its first mode's value.
            for entry in &mut found.entries {
                if let Some(lines) = entry.modes.take() {
                    entry.value = lines.into_iter().next().map_or(Value::None, |line| line.value);
                }
            }
            found.axis.take().is_some()
        }
    } else if part == "scope" {
        found.scope.take().is_some()
    } else if let Some(rest) = group {
        match rest.split_once('/') {
            None => {
                let before = found.groups.len();
                found.groups.retain(|g| g.path != rest);
                before != found.groups.len()
            }
            Some((path, meta)) => match found.groups.iter_mut().find(|g| g.path == path) {
                Some(group) => set_meta(&mut group.meta, meta, None)?,
                None => false,
            },
        }
    } else if let Some(rest) = entry_part {
        match rest.split_once('/') {
            None => {
                let before = found.entries.len();
                found.entries.retain(|e| e.name != rest);
                before != found.entries.len()
            }
            Some((_, sub)) if sub.starts_with("mode:") => {
                return Err(Rejection::new("A mode value goes with its axis; change the axis instead."));
            }
            Some((path, sub)) => match found.entries.iter_mut().find(|e| e.name == path) {
                Some(entry) => set_meta(&mut entry.meta, sub, None)?,
                None => false,
            },
        }
    } else {
        set_meta(&mut found.meta, part, None)?
    };
    if !removed {
        return Err(missing(identity));
    }
    edit.map.add(identity.to_string(), None);
    edit.written.push(base);
    Ok(())
}

/// Renames a collection or an entry and rewrites every `var()` and
/// `var(c)` that names it (08 §8.10 item 5). `var()` never crosses
/// packages (02 §8.9), so a published package records no rename.
pub(crate) fn rename(edit: &mut Edit, identity: &str, name: &str) -> Result<(), Rejection> {
    let at = address(identity).ok_or_else(|| missing(identity))?;
    if at.part == Some("axis") {
        return modes::rename(edit, at.collection, None, name, identity);
    }
    if let Some(mode) = at.part.and_then(|part| part.strip_prefix("axis/mode:")) {
        let mode = crate::syntax::identity::unescape(mode).ok_or_else(|| missing(identity))?;
        return modes::rename(edit, at.collection, Some(&mode), name, identity);
    }
    let old = at.collection.to_string();
    let entry_path = at.part.and_then(|part| part.strip_prefix("entry:")).filter(|p| !p.contains('/'));
    match at.part {
        None => {
            if name == old {
                return Ok(());
            }
            let mut found = edit.document.variables.remove(&old).ok_or_else(|| missing(identity))?;
            let mut probe = Edit::with_context(&edit.document, edit.context.clone());
            if let Err(e) = create(&mut probe, name, &found.ty) {
                edit.document.variables.insert(old, found);
                return Err(e);
            }
            found.name = name.to_string();
            edit.document.variables.insert(name.to_string(), found);
            let (from, to): (Rc<str>, Rc<str>) = (Rc::from(old.as_str()), Rc::from(name));
            super::declaration::rewrite_document(&mut edit.document, &mut |node| match node {
                Node::Variable { collection, entry } if *collection == from => {
                    Some(expr(Node::Variable { collection: to.clone(), entry: entry.clone() }))
                }
                Node::TToken { collection } if *collection == from => {
                    Some(expr(Node::TToken { collection: to.clone() }))
                }
                _ => None,
            });
            edit.map.add(identity_of(&old), Some(identity_of(name)));
            edit.map.add(format!("variables/{old}.dsn"), Some(format!("variables/{name}.dsn")));
            edit.written.push(identity_of(name));
            Ok(())
        }
        Some(_) if entry_path.is_some() => {
            let path = entry_path.unwrap_or_default();
            if !crate::syntax::lexer::is_entry_path(name) {
                return Err(Rejection::new(format!("`{name}` is not an entry path.")));
            }
            if name == path {
                return Ok(());
            }
            let found = collection(&mut edit.document, &old, identity)?;
            if found.entries.iter().any(|e| e.name == name) {
                return Err(Rejection::new(format!("The collection `{old}` already has an entry `{name}`.")));
            }
            let entry = found.entries.iter_mut().find(|e| e.name == path).ok_or_else(|| missing(identity))?;
            entry.name = name.to_string();
            let (collection_name, from, to): (Rc<str>, Rc<str>, Rc<str>) =
                (Rc::from(old.as_str()), Rc::from(path), Rc::from(name));
            super::declaration::rewrite_document(&mut edit.document, &mut |node| match node {
                Node::Variable { collection, entry } if *collection == collection_name && *entry == from => {
                    Some(expr(Node::Variable { collection: collection.clone(), entry: to.clone() }))
                }
                _ => None,
            });
            let base = identity_of(&old);
            edit.map.add(format!("{base}/entry:{path}"), Some(format!("{base}/entry:{name}")));
            edit.written.push(format!("{base}/entry:{name}"));
            Ok(())
        }
        Some(_) => Err(Rejection::new("This build renames collections and entries.")),
    }
}

/// The collection and the path of an entry identity.
fn entry(identity: &str) -> Option<(&str, &str)> {
    let at = address(identity)?;
    let path = at.part?.strip_prefix("entry:").filter(|path| !path.contains('/'))?;
    Some((at.collection, path))
}

/// Moves an entry before or after another entry of its own collection
/// (08 §8.3 item 4); entries keep their written order (08 §3).
pub(crate) fn move_entry(
    edit: &mut Edit,
    identity: &str,
    before: bool,
    sibling: &str,
) -> Result<(), Rejection> {
    let (name, path) = entry(identity).ok_or_else(|| missing(identity))?;
    let (_, next) =
        entry(sibling).filter(|(other, next)| *other == name && next != &path).ok_or_else(|| {
            Rejection::new("An entry moves before or after another entry of its own collection.")
        })?;
    let found = collection(&mut edit.document, name, identity)?;
    let from = found.entries.iter().position(|e| e.name == path).ok_or_else(|| missing(identity))?;
    if !found.entries.iter().any(|e| e.name == next) {
        return Err(missing(sibling));
    }
    let moved = found.entries.remove(from);
    let to = found
        .entries
        .iter()
        .position(|e| e.name == next)
        .map_or(found.entries.len(), |at| if before { at } else { at + 1 });
    found.entries.insert(to, moved);
    edit.written.push(format!("{}/entry:{path}", identity_of(name)));
    Ok(())
}
