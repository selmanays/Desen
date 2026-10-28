//! Package → DTCG (readers.json §3–§7, §13 G1): a Format file of the
//! exported collections, and a Resolver document when one of them has a
//! mode axis. Deterministic: collections in name order, entries in their
//! canonical order, members in a fixed order, written by `write_pretty`;
//! no timestamp, host path or random value.

use std::collections::BTreeMap;

use super::format::TokenType;
use super::map::{self, Kind};
use super::{NO_DTCG_FORM, SKIPPED};
use crate::base::json::Json;
use crate::diag::Diagnostic;
use crate::syntax::document::{Collection, Package, TokenMeta};
use crate::syntax::node::Node;
use crate::types::lower::{NameContext, lower};
use crate::value::Value;

/// What an export wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct Exported {
    /// The Format file's text.
    pub tokens: String,
    /// The Resolver document's text, when an exported collection has an
    /// axis.
    pub resolver: Option<String>,
    /// The exported collections, in name order.
    pub collections: Vec<String>,
    /// Warnings (D4613).
    pub diagnostics: Vec<Diagnostic>,
}

/// Mapping diagnostics and a caller-owned output sink failure stay distinct.
#[derive(Debug, Clone)]
pub enum ExportError<E> {
    Diagnostics(Vec<Diagnostic>),
    Write(E),
}

/// Actual borrowed mapping/copy inputs, observed before materialization.
pub enum ExportWork<'a> {
    Step(u64),
    Text(&'a str),
    Value(&'a Value),
    Json(&'a Json),
    Members(&'a [(String, Json)]),
}
/// The caller owns cancellation and text production; the codec has no VM/I/O.
pub trait ExportSink {
    type Error;
    fn before(&mut self, work: ExportWork<'_>) -> Result<(), Self::Error>;
    fn write(&mut self, value: &Json) -> Result<String, Self::Error>;
}
struct CallbackSink<'a, E> {
    write: &'a mut dyn FnMut(&Json) -> Result<String, E>,
}
impl<E> ExportSink for CallbackSink<'_, E> {
    type Error = E;
    fn before(&mut self, _: ExportWork<'_>) -> Result<(), E> {
        Ok(())
    }
    fn write(&mut self, value: &Json) -> Result<String, E> {
        (self.write)(value)
    }
}
enum MapFailure<E> {
    Value(String),
    Work(E),
}
#[cfg(test)]
thread_local! {
    pub(crate) static EXPORT_MAP_STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static EXPORT_VALUES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static EXPORT_COPY_STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static EXPORT_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    pub(crate) static EXPORT_PATH_ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static EXPORT_PATH_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static EXPORT_PATH_MUTATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[cfg(test)]
struct ExportPathScope;
#[cfg(test)]
impl ExportPathScope {
    fn enter() -> Self {
        EXPORT_PATH_ACTIVE.with(|active| active.set(true));
        Self
    }
}
#[cfg(test)]
impl Drop for ExportPathScope {
    fn drop(&mut self) {
        EXPORT_PATH_ACTIVE.with(|active| active.set(false));
    }
}

/// The CSS numbers of the named easings (readers.json §3 cubicBezier):
/// written as the DTCG value, with the Desen source under `run.desen` so
/// an import gives back the symbol.
const EASINGS: [(&str, [f64; 4]); 5] = [
    ("linear", [0.0, 0.0, 1.0, 1.0]),
    ("ease", [0.25, 0.1, 0.25, 1.0]),
    ("ease-in", [0.42, 0.0, 1.0, 1.0]),
    ("ease-out", [0.0, 0.0, 0.58, 1.0]),
    ("ease-in-out", [0.42, 0.0, 0.58, 1.0]),
];

/// The vendor key the codec reads and writes (readers.json §6).
pub const DESEN_EXTENSION: &str = "run.desen";

/// Each mode axis: its modes in order, and per mode the context tree
/// members of the collections that have it.
type Axes = BTreeMap<String, (Vec<String>, BTreeMap<String, Vec<(String, Json)>>)>;

/// Exports `only` (every collection when `None`). A named collection with no
/// DTCG form, or any entry without one, is D4612 and nothing is exported; a
/// collection skipped by an export of all collections is W D4613.
pub fn export(package: &Package, only: Option<&[String]>) -> Result<Exported, Vec<Diagnostic>> {
    let mut write = |value: &Json| Ok::<_, std::convert::Infallible>(value.to_pretty_text());
    match export_with(package, only, &mut write) {
        Ok(exported) => Ok(exported),
        Err(ExportError::Diagnostics(found)) => Err(found),
        Err(ExportError::Write(never)) => match never {},
    }
}

/// The same pure native mapping with a caller-owned source producer. It does
/// not know VM budgets, I/O or accounts; a sink failure is returned unchanged.
pub fn export_with<E>(
    package: &Package,
    only: Option<&[String]>,
    write: &mut dyn FnMut(&Json) -> Result<String, E>,
) -> Result<Exported, ExportError<E>> {
    export_controlled(package, only, &mut CallbackSink { write })
}

pub fn export_controlled<E>(
    package: &Package,
    only: Option<&[String]>,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<Exported, ExportError<E>> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut root: Vec<(String, Json)> = Vec::new();
    let mut names = Vec::new();
    let mut axes: Axes = BTreeMap::new();
    for (name, collection) in &package.variables {
        let named = only.is_none_or(|only| only.iter().any(|n| n == name));
        if !named {
            continue;
        }
        #[cfg(test)]
        EXPORT_MAP_STARTS.with(|n| n.set(n.get() + 1));
        sink.before(ExportWork::Step(1)).map_err(ExportError::Write)?;
        sink.before(ExportWork::Text(name)).map_err(ExportError::Write)?;
        sink.before(ExportWork::Value(&collection.ty)).map_err(ExportError::Write)?;
        let file = format!("variables/{name}.dsn");
        let type_text =
            lower(&collection.ty, NameContext::Package).map(|t| t.to_string()).unwrap_or_default();
        let (ty, kind) = match map::export_type(collection, &type_text) {
            Ok(found) => found,
            Err(message) => {
                let identity = format!("{file}#{name}");
                if only.is_some() {
                    errors.push(Diagnostic::new(NO_DTCG_FORM, message).in_file(file).with_identity(identity));
                } else {
                    let message = format!("{message} It is not exported.");
                    warnings.push(Diagnostic::new(SKIPPED, message).in_file(file).with_identity(identity));
                }
                continue;
            }
        };
        let mut group = vec![("$type".to_string(), Json::String(ty.name().to_string()))];
        meta_members(&collection.meta, &mut group, sink).map_err(ExportError::Write)?;
        let mut per_mode: Vec<(String, Vec<(String, Json)>)> = Vec::new();
        if let Some(axis) = &collection.axis {
            sink.before(ExportWork::Text(&axis.name)).map_err(ExportError::Write)?;
            for mode in &axis.modes {
                sink.before(ExportWork::Step(1)).map_err(ExportError::Write)?;
                sink.before(ExportWork::Text(mode)).map_err(ExportError::Write)?;
            }
            per_mode = axis
                .modes
                .iter()
                .map(|m| (m.clone(), vec![("$type".to_string(), Json::String(ty.name().to_string()))]))
                .collect();
        }
        for entry in &collection.entries {
            sink.before(ExportWork::Step(1)).map_err(ExportError::Write)?;
            sink.before(ExportWork::Text(&entry.name)).map_err(ExportError::Write)?;
            let first = match &entry.modes {
                Some(lines) => lines.first().map_or(&entry.value, |line| &line.value),
                None => &entry.value,
            };
            let mut token = Vec::new();
            match mapped_value(
                package,
                only,
                (kind, ty),
                first,
                collection
                    .axis
                    .as_ref()
                    .filter(|_| entry.modes.is_some())
                    .and_then(|axis| axis.modes.first().map(|mode| (axis.name.as_str(), mode.as_str()))),
                sink,
            ) {
                Ok((value, desen)) => {
                    token.push(("$value".to_string(), value));
                    meta_members(&entry.meta, &mut token, sink).map_err(ExportError::Write)?;
                    if let Some(source) = desen {
                        add_desen(&mut token, source);
                    }
                }
                Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
                Err(MapFailure::Value(message)) => {
                    errors.push(unrepresentable(&file, name, &entry.name, &message));
                    continue;
                }
            }
            match insert(&mut group, &entry.name, Json::Object(token), sink) {
                Ok(()) => {}
                Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
                Err(MapFailure::Value(message)) => {
                    errors.push(unrepresentable(&file, name, &entry.name, &message));
                    continue;
                }
            }
            if let Some(lines) = &entry.modes {
                for (mode, members) in &mut per_mode {
                    let Some(line) = lines.iter().find(|line| &line.mode == mode) else { continue };
                    match mapped_value(
                        package,
                        only,
                        (kind, ty),
                        &line.value,
                        collection.axis.as_ref().map(|axis| (axis.name.as_str(), mode.as_str())),
                        sink,
                    ) {
                        Ok((value, desen)) => {
                            let mut token = vec![("$value".to_string(), value)];
                            if let Some(source) = desen {
                                add_desen(&mut token, source);
                            }
                            match insert(members, &entry.name, Json::Object(token), sink) {
                                Ok(()) => {}
                                Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
                                Err(MapFailure::Value(message)) => {
                                    errors.push(unrepresentable(&file, name, &entry.name, &message));
                                }
                            }
                        }
                        Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
                        Err(MapFailure::Value(message)) => {
                            errors.push(unrepresentable(&file, name, &entry.name, &message))
                        }
                    }
                }
            }
        }
        for g in &collection.groups {
            sink.before(ExportWork::Step(1)).map_err(ExportError::Write)?;
            sink.before(ExportWork::Text(&g.path)).map_err(ExportError::Write)?;
            let mut meta = Vec::new();
            meta_members(&g.meta, &mut meta, sink).map_err(ExportError::Write)?;
            match group_meta(&mut group, &g.path, meta, sink) {
                Ok(()) => {}
                Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
                Err(MapFailure::Value(message)) => {
                    errors.push(
                        Diagnostic::new(NO_DTCG_FORM, message)
                            .in_file(file.clone())
                            .with_identity(format!("{file}#{name}/group:{}", g.path)),
                    );
                }
            }
        }
        if let Some(axis) = &collection.axis {
            let slot = axes.entry(axis.name.clone()).or_insert_with(|| (axis.modes.clone(), BTreeMap::new()));
            if slot.0 != axis.modes {
                let message = format!(
                    "The axis `{}` of `{name}` has other modes than another exported collection's axis of that name.",
                    axis.name
                );
                errors.push(Diagnostic::new(NO_DTCG_FORM, message).in_file(file.clone()));
            }
            for (mode, members) in per_mode {
                slot.1.entry(mode).or_default().push((name.clone(), Json::Object(members)));
            }
        }
        match json_members_depth(&group, 2, sink) {
            Ok(()) => {}
            Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
            Err(MapFailure::Value(message)) => {
                errors.push(
                    Diagnostic::new(NO_DTCG_FORM, message)
                        .in_file(file)
                        .with_identity(format!("variables/{name}.dsn#{name}")),
                );
                continue;
            }
        }
        root.push((name.clone(), Json::Object(group)));
        names.push(name.clone());
    }
    if !errors.is_empty() {
        return Err(ExportError::Diagnostics(errors));
    }
    let format = Json::Object(root);
    let resolver = if axes.is_empty() {
        None
    } else {
        let resolver = match resolver_json(package, &format, &axes, sink) {
            Ok(resolver) => resolver,
            Err(MapFailure::Work(error)) => return Err(ExportError::Write(error)),
            Err(MapFailure::Value(message)) => {
                return Err(ExportError::Diagnostics(vec![Diagnostic::new(NO_DTCG_FORM, message)]));
            }
        };
        Some(sink.write(&resolver).map_err(ExportError::Write)?)
    };
    let tokens = sink.write(&format).map_err(ExportError::Write)?;
    Ok(Exported { tokens, resolver, collections: names, diagnostics: warnings })
}

fn mapped_value<E>(
    package: &Package,
    only: Option<&[String]>,
    (kind, ty): (Kind, TokenType),
    value: &Value,
    mode: Option<(&str, &str)>,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(Json, Option<String>), MapFailure<E>> {
    // Pay the actual mapping operation and source traversal before allocation.
    sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
    sink.before(ExportWork::Value(value)).map_err(MapFailure::Work)?;
    #[cfg(test)]
    EXPORT_VALUES.with(|n| n.set(n.get() + 1));
    if !matches!(kind, Kind::Shadow | Kind::Shadows) {
        return value_json(kind, ty, value).map_err(MapFailure::Value);
    }
    let mut refused = None;
    let normal = super::shadow::export_value_controlled(package, only, value, mode, &mut |work| {
        sink.before(work).map_err(|error| {
            refused = Some(error);
            "The export caller stopped native shadow work.".to_string()
        })
    });
    if let Some(error) = refused {
        return Err(MapFailure::Work(error));
    }
    let normal = normal.map_err(MapFailure::Value)?;
    sink.before(ExportWork::Value(&normal)).map_err(MapFailure::Work)?;
    let (json, source) = value_json(kind, ty, &normal).map_err(MapFailure::Value)?;
    let source = if source.is_some() {
        Some(
            crate::syntax::format_value("value", value, true)
                .ok_or_else(|| MapFailure::Value("a shadow reference has no source form.".into()))?,
        )
    } else {
        None
    };
    Ok((json, source))
}

/// D4612 for an entry, at its identity (10 §2.2): `variables/c.dsn#c/entry:p`.
fn unrepresentable(file: &str, collection: &str, entry: &str, message: &str) -> Diagnostic {
    Diagnostic::new(NO_DTCG_FORM, format!("`{collection}.{entry}`: {message}"))
        .in_file(file.to_string())
        .with_identity(format!("{file}#{collection}/entry:{entry}"))
}

/// `{version, name, sets: {base}, modifiers: {axis: {contexts, default}},
/// resolutionOrder}`, axes in name order and modes in axis order.
fn resolver_json<E>(
    package: &Package,
    format: &Json,
    axes: &Axes,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<Json, MapFailure<E>> {
    sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
    sink.before(ExportWork::Text(&package.manifest.owner)).map_err(MapFailure::Work)?;
    sink.before(ExportWork::Text(&package.manifest.name)).map_err(MapFailure::Work)?;
    let name = format!("{}/{}", package.manifest.owner, package.manifest.name);
    #[cfg(test)]
    EXPORT_COPY_STARTS.with(|n| n.set(n.get() + 1));
    sink.before(ExportWork::Json(format)).map_err(MapFailure::Work)?;
    // Resolver /sets/base/sources adds four containers around Format.
    json_depth(format, 4, sink)?;
    #[cfg(test)]
    EXPORT_COPIES.with(|n| n.set(n.get() + 1));
    let set = Json::Object(vec![("sources".to_string(), Json::Array(vec![format.clone()]))]);
    let mut modifiers = Vec::new();
    let mut order = vec![reference("#/sets/base")];
    for (axis, (modes, contexts)) in axes {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        sink.before(ExportWork::Text(axis)).map_err(MapFailure::Work)?;
        let mut mapped = Vec::new();
        for mode in modes {
            sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
            sink.before(ExportWork::Text(mode)).map_err(MapFailure::Work)?;
            let members = if let Some(members) = contexts.get(mode) {
                #[cfg(test)]
                EXPORT_COPY_STARTS.with(|n| n.set(n.get() + 1));
                sink.before(ExportWork::Members(members)).map_err(MapFailure::Work)?;
                // /modifiers/axis/contexts/mode adds five containers around
                // the virtual Format root; its collection values have six parents.
                json_members_depth(members, 6, sink)?;
                #[cfg(test)]
                EXPORT_COPIES.with(|n| n.set(n.get() + 1));
                members.clone()
            } else {
                Vec::new()
            };
            mapped.push((mode.clone(), Json::Array(vec![Json::Object(members)])));
        }
        let mut modifier = vec![("contexts".to_string(), Json::Object(mapped))];
        if let Some(first) = modes.first() {
            modifier.push(("default".to_string(), Json::String(first.clone())));
        }
        modifiers.push((axis.clone(), Json::Object(modifier)));
        order.push(reference(&format!("#/modifiers/{axis}")));
    }
    Ok(Json::Object(vec![
        ("version".to_string(), Json::String(super::resolver::VERSION.to_string())),
        ("name".to_string(), Json::String(name)),
        ("sets".to_string(), Json::Object(vec![("base".to_string(), set)])),
        ("modifiers".to_string(), Json::Object(modifiers)),
        ("resolutionOrder".to_string(), Json::Array(order)),
    ]))
}

fn reference(pointer: &str) -> Json {
    Json::Object(vec![("$ref".to_string(), Json::String(pointer.to_string()))])
}

/// The generated JSON obeys the same VALUE_NESTING as its native reader.
/// `parents` counts enclosing arrays/objects, exactly as base::json::Parser.
fn json_depth<E>(
    value: &Json,
    parents: usize,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(), MapFailure<E>> {
    let mut pending = vec![(value, parents)];
    while let Some((value, parents)) = pending.pop() {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        match value {
            Json::Array(items) => {
                if parents >= crate::base::json::MAX_DEPTH {
                    return Err(nested_json());
                }
                sink.before(ExportWork::Step(items.len() as u64)).map_err(MapFailure::Work)?;
                pending.extend(items.iter().map(|value| (value, parents + 1)));
            }
            Json::Object(members) => {
                if parents >= crate::base::json::MAX_DEPTH {
                    return Err(nested_json());
                }
                sink.before(ExportWork::Step(members.len() as u64)).map_err(MapFailure::Work)?;
                pending.extend(members.iter().map(|(_, value)| (value, parents + 1)));
            }
            _ => {}
        }
    }
    Ok(())
}

fn nested_json<E>() -> MapFailure<E> {
    MapFailure::Value("The generated JSON exceeds the common nesting limit.".into())
}

fn json_members_depth<E>(
    members: &[(String, Json)],
    depth: usize,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(), MapFailure<E>> {
    if depth > crate::base::json::MAX_DEPTH {
        return Err(nested_json());
    }
    for (_, value) in members {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        json_depth(value, depth, sink)?;
    }
    Ok(())
}

/// A Format root and collection already enclose the dotted path. Count its
/// real segments before allocating a path vector or any synthetic group.
fn path_depth<E>(path: &str, sink: &mut dyn ExportSink<Error = E>) -> Result<usize, MapFailure<E>> {
    let mut depth = 2;
    for _ in path.split('.') {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        depth += 1;
        if depth > crate::base::json::MAX_DEPTH {
            return Err(nested_json());
        }
    }
    Ok(depth)
}

fn group_index<E>(
    members: &[(String, Json)],
    segment: &str,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<Option<usize>, E> {
    for (index, (name, value)) in members.iter().enumerate() {
        #[cfg(test)]
        EXPORT_PATH_WALKS.with(|n| n.set(n.get() + 1));
        sink.before(ExportWork::Step(1))?;
        sink.before(ExportWork::Text(name))?;
        sink.before(ExportWork::Text(segment))?;
        if name == segment && matches!(value, Json::Object(_)) {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

/// Puts `token` at `path`, keeping groups in first-appearance order.
fn insert<E>(
    members: &mut Vec<(String, Json)>,
    path: &str,
    token: Json,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(), MapFailure<E>> {
    #[cfg(test)]
    let _path_scope = ExportPathScope::enter();
    let depth = path_depth(path, sink)?;
    json_depth(&token, depth - 1, sink)?;
    let (groups, last) = path.rsplit_once('.').map_or((None, path), |(groups, last)| (Some(groups), last));
    let mut at = members;
    if let Some(groups) = groups {
        for segment in groups.split('.') {
            sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
            let index = match group_index(at, segment, sink).map_err(MapFailure::Work)? {
                Some(index) => index,
                None => {
                    sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
                    sink.before(ExportWork::Text(segment)).map_err(MapFailure::Work)?;
                    #[cfg(test)]
                    EXPORT_PATH_MUTATIONS.with(|n| n.set(n.get() + 1));
                    at.push((segment.to_string(), Json::Object(Vec::new())));
                    at.len() - 1
                }
            };
            let Some((_, Json::Object(inner))) = at.get_mut(index) else { return Ok(()) };
            at = inner;
        }
    }
    sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
    sink.before(ExportWork::Text(last)).map_err(MapFailure::Work)?;
    #[cfg(test)]
    EXPORT_PATH_MUTATIONS.with(|n| n.set(n.get() + 1));
    at.push((last.to_string(), token));
    Ok(())
}

/// Writes a group's metadata before its children, making missing groups.
fn group_meta<E>(
    members: &mut Vec<(String, Json)>,
    path: &str,
    meta: Vec<(String, Json)>,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(), MapFailure<E>> {
    #[cfg(test)]
    let _path_scope = ExportPathScope::enter();
    if meta.is_empty() {
        return Ok(());
    }
    let depth = path_depth(path, sink)?;
    json_members_depth(&meta, depth, sink)?;
    let mut at = members;
    for segment in path.split('.') {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        let index = match group_index(at, segment, sink).map_err(MapFailure::Work)? {
            Some(index) => index,
            None => {
                sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
                sink.before(ExportWork::Text(segment)).map_err(MapFailure::Work)?;
                #[cfg(test)]
                EXPORT_PATH_MUTATIONS.with(|n| n.set(n.get() + 1));
                at.push((segment.to_string(), Json::Object(Vec::new())));
                at.len() - 1
            }
        };
        let Some((_, Json::Object(inner))) = at.get_mut(index) else { return Ok(()) };
        at = inner;
    }
    let mut first_child = at.len();
    for (index, (name, _)) in at.iter().enumerate() {
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        if !name.starts_with('$') {
            first_child = index;
            break;
        }
    }
    for (offset, member) in meta.into_iter().enumerate() {
        let index = first_child + offset;
        // A Vec insertion moves its actual trailing members, before mutation.
        sink.before(ExportWork::Step((at.len() - index) as u64)).map_err(MapFailure::Work)?;
        sink.before(ExportWork::Step(1)).map_err(MapFailure::Work)?;
        #[cfg(test)]
        EXPORT_PATH_MUTATIONS.with(|n| n.set(n.get() + 1));
        at.insert(index, member);
    }
    Ok(())
}

/// `$description`, `$deprecated`, `$extensions`, in that order.
fn meta_members<E>(
    meta: &TokenMeta,
    out: &mut Vec<(String, Json)>,
    sink: &mut dyn ExportSink<Error = E>,
) -> Result<(), E> {
    for member in meta.description.iter().chain(meta.deprecated.iter()) {
        sink.before(ExportWork::Value(&member.value))?;
    }
    for (key, member) in &meta.extensions {
        sink.before(ExportWork::Text(key))?;
        sink.before(ExportWork::Value(&member.value))?;
    }
    if let Some(Value::Text(text)) = meta.description.as_ref().map(|m| &m.value) {
        out.push(("$description".to_string(), Json::String(text.to_string())));
    }
    match meta.deprecated.as_ref().map(|m| &m.value) {
        Some(Value::Boolean(b)) => out.push(("$deprecated".to_string(), Json::Bool(*b))),
        Some(Value::Text(text)) => out.push(("$deprecated".to_string(), Json::String(text.to_string()))),
        _ => {}
    }
    if !meta.extensions.is_empty() {
        let members = meta
            .extensions
            .iter()
            .filter_map(|(key, m)| Some((key.clone(), plain_json(&m.value)?)))
            .collect();
        out.push(("$extensions".to_string(), Json::Object(members)));
    }
    Ok(())
}

fn add_desen(token: &mut Vec<(String, Json)>, source: String) {
    let desen = Json::Object(vec![("value".to_string(), Json::String(source))]);
    match token.iter_mut().find(|(n, _)| n == "$extensions") {
        Some((_, Json::Object(members))) => members.push((DESEN_EXTENSION.to_string(), desen)),
        _ => {
            token.push(("$extensions".to_string(), Json::Object(vec![(DESEN_EXTENSION.to_string(), desen)])))
        }
    }
}

/// A plain constant's JSON (04 §10 `any`).
fn plain_json(value: &Value) -> Option<Json> {
    Some(match value {
        Value::None => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Number(n) => Json::Number(*n),
        Value::Text(t) | Value::Symbol(t) => Json::String(t.to_string()),
        Value::List(items) => Json::Array(items.iter().map(plain_json).collect::<Option<_>>()?),
        Value::Record(record) => Json::Object(
            record.iter().map(|(k, v)| Some((k.to_string(), plain_json(v)?))).collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}

fn dimension(px: f64) -> Json {
    Json::Object(vec![
        ("value".to_string(), Json::Number(px)),
        ("unit".to_string(), Json::String("px".into())),
    ])
}

/// `{c.e}` for a whole-entry `var(c.e)`.
fn alias(value: &Value) -> Option<Json> {
    match value.as_node()? {
        Node::Variable { collection, entry } if !entry.is_empty() => {
            Some(Json::String(format!("{{{collection}.{entry}}}")))
        }
        _ => None,
    }
}

/// The `$value` of one Desen value of `kind`, and the `run.desen` source
/// when the DTCG value would not import back as it. Import writes a
/// `run.desen` source through it to check it against its `$value`.
pub(super) fn value_json(kind: Kind, ty: TokenType, value: &Value) -> Result<(Json, Option<String>), String> {
    let normalized = literal_containers(value);
    let value = normalized.as_ref();
    if let Some(alias) = alias(value) {
        return Ok((alias, None));
    }
    if kind == Kind::Shadow
        && let Some(pointer) = super::shadow::pointer(value)
    {
        return Ok((pointer, crate::syntax::format_value("value", value, true)));
    }
    if matches!(value, Value::Expr(_)) {
        return Err("an expression that is not a whole `var()` has no DTCG value.".into());
    }
    let plain = |json: Json| Ok((json, None));
    match (kind, value) {
        (Kind::Color, Value::Color(c)) => plain(super::color::to_json(*c)),
        (Kind::Length, Value::Number(px)) => plain(dimension(*px)),
        (Kind::Length, Value::Length { .. }) => Err("a length with a `%` part has no DTCG dimension.".into()),
        (Kind::Font, Value::Symbol(name) | Value::Text(name)) => plain(Json::String(name.to_string())),
        (Kind::Number, Value::Number(n)) => plain(Json::Number(*n)),
        (Kind::Duration, Value::Duration(ms)) => plain(Json::Object(vec![
            ("value".to_string(), Json::Number(*ms)),
            ("unit".to_string(), Json::String("ms".into())),
        ])),
        (Kind::Easing, Value::Symbol(name)) => {
            let (_, points) = EASINGS
                .iter()
                .find(|(n, _)| **n == **name)
                .ok_or_else(|| format!("the easing `{name}` has no cubic Bézier form."))?;
            let json = Json::Array(points.iter().map(|p| Json::Number(*p)).collect());
            Ok((json, Some(name.to_string())))
        }
        (Kind::Easing, Value::Record(r)) => {
            let point = |n: &str| match r.get(n) {
                Some(Value::Number(x)) => Ok(Json::Number(*x)),
                _ => Err(format!("an easing record needs a number `{n}`.")),
            };
            plain(Json::Array(vec![point("x1")?, point("y1")?, point("x2")?, point("y2")?]))
        }
        (Kind::Stroke, Value::Symbol(name)) => plain(Json::String(name.to_string())),
        (Kind::Border, Value::Record(r)) => {
            let field =
                |n: &str| r.get(n).ok_or_else(|| format!("a border needs `{n}` to have a DTCG form."));
            let color = sub(Kind::Color, field("color")?)?;
            let width = sub(Kind::Length, field("width")?)?;
            let style = sub(Kind::Stroke, field("style")?)?;
            plain(Json::Object(vec![
                ("color".to_string(), color),
                ("width".to_string(), width),
                ("style".to_string(), style),
            ]))
        }
        (Kind::Shadow, Value::Record(_)) => plain(shadow(value)?),
        (Kind::Shadows, Value::List(items)) => {
            let json = Json::Array(
                items
                    .iter()
                    .map(|item| {
                        alias(item).or_else(|| super::shadow::pointer(item)).map_or_else(|| shadow(item), Ok)
                    })
                    .collect::<Result<_, _>>()?,
            );
            let source = items
                .iter()
                .any(|item| super::shadow::access(item).is_some())
                .then(|| crate::syntax::format_value("value", value, true))
                .flatten();
            Ok((json, source))
        }
        (Kind::Stops, Value::List(items)) => {
            let stop = |item: &Value| -> Result<Json, String> {
                if let Some(alias) = alias(item) {
                    return Ok(alias);
                }
                let Value::Record(r) = item else { return Err("a stop is a record.".into()) };
                let color = sub(Kind::Color, r.get("color").ok_or("a stop needs `color`.")?)?;
                let at = sub(Kind::Number, r.get("at").ok_or("a stop needs `at`.")?)?;
                Ok(Json::Object(vec![("color".to_string(), color), ("position".to_string(), at)]))
            };
            plain(Json::Array(items.iter().map(stop).collect::<Result<_, _>>()?))
        }
        (Kind::Typography, Value::Record(r)) => {
            let field = |n: &str| {
                r.get(n)
                    .filter(|v| !v.is_none())
                    .ok_or_else(|| format!("a typography needs `{n}` to have a DTCG form."))
            };
            let font = sub(Kind::Font, field("font")?)?;
            let size = sub(Kind::Length, field("size")?)?;
            let weight = sub(Kind::Number, field("weight")?)?;
            let line_height = sub(Kind::Number, field("line-height")?)?;
            // `tracking` is DTCG's `letterSpacing`, a px dimension.
            let tracking = sub(Kind::Length, field("tracking")?)?;
            plain(Json::Object(vec![
                ("fontFamily".to_string(), font),
                ("fontSize".to_string(), size),
                ("fontWeight".to_string(), weight),
                ("letterSpacing".to_string(), tracking),
                ("lineHeight".to_string(), line_height),
            ]))
        }
        (Kind::Transition, Value::Record(r)) => {
            let field = |n: &str| {
                r.get(n)
                    .filter(|v| !v.is_none())
                    .ok_or_else(|| format!("a transition needs `{n}` to have a DTCG form."))
            };
            let duration = sub(Kind::Duration, field("duration")?)?;
            let delay = sub(Kind::Duration, field("delay")?)?;
            // A named easing is written as its cubic Bézier, with the whole
            // Desen value under `run.desen` so it imports back as written.
            let (easing, named) = match field("easing")? {
                easing @ Value::Symbol(_) => {
                    (value_json(Kind::Easing, TokenType::CubicBezier, easing)?.0, true)
                }
                easing => (sub(Kind::Easing, easing)?, false),
            };
            let json = Json::Object(vec![
                ("duration".to_string(), duration),
                ("delay".to_string(), delay),
                ("timingFunction".to_string(), easing),
            ]);
            let source = if named {
                Some(
                    crate::syntax::format_value("value", value, true)
                        .ok_or("this transition has no Desen text.")?,
                )
            } else {
                None
            };
            Ok((json, source))
        }
        _ => Err(format!("this value has no DTCG `{}` form.", ty.name())),
    }
}

/// A sub-value: an alias, or a literal of `kind` without `run.desen`.
fn sub(kind: Kind, value: &Value) -> Result<Json, String> {
    if let Some(alias) = alias(value) {
        return Ok(alias);
    }
    match value_json(kind, TokenType::Number, value)? {
        (json, None) => Ok(json),
        (_, Some(_)) => Err("a sub-value has no exact DTCG form.".into()),
    }
}

fn shadow(value: &Value) -> Result<Json, String> {
    let Value::Record(r) = value else { return Err("a shadow is a record.".into()) };
    let length = |n: &str| match r.get(n) {
        None | Some(Value::None) => Ok(dimension(0.0)),
        Some(v) => sub(Kind::Length, v),
    };
    let color = sub(Kind::Color, r.get("color").ok_or("a shadow needs `color`.")?)?;
    let mut members = vec![
        ("color".to_string(), color),
        ("offsetX".to_string(), length("x")?),
        ("offsetY".to_string(), length("y")?),
        ("blur".to_string(), length("blur")?),
        ("spread".to_string(), length("spread")?),
    ];
    match r.get("inset") {
        Some(Value::Boolean(b)) => members.push(("inset".to_string(), Json::Bool(*b))),
        None | Some(Value::None) => {}
        Some(_) => return Err("a shadow's `inset` is a boolean.".into()),
    }
    Ok(Json::Object(members))
}

/// Whether a collection is exported by an export of all collections.
pub fn exportable(collection: &Collection) -> bool {
    let type_text = lower(&collection.ty, NameContext::Package).map(|t| t.to_string()).unwrap_or_default();
    map::export_type(collection, &type_text).is_ok()
}

/// Authored expression containers and plain containers have the same DTCG
/// shape; references inside them remain expressions, never evaluated here.
fn literal_containers(value: &Value) -> std::borrow::Cow<'_, Value> {
    fn needs(value: &Value) -> bool {
        match value {
            Value::Expr(node) => matches!(&**node, Node::List { .. } | Node::Record { .. }),
            Value::List(items) => items.iter().any(needs),
            Value::Record(fields) => fields.iter().any(|(_, v)| needs(v)),
            _ => false,
        }
    }
    fn convert(value: &Value) -> Value {
        match value {
            Value::Expr(node) => match &**node {
                Node::List { items } => Value::list(items.iter().map(convert).collect()),
                Node::Record { entries } => {
                    Value::record(entries.iter().map(|(k, v)| (k.clone(), convert(v))).collect())
                }
                _ => value.clone(),
            },
            Value::List(items) => Value::list(items.iter().map(convert).collect()),
            Value::Record(fields) => {
                Value::record(fields.iter().map(|(k, v)| (k.clone(), convert(v))).collect())
            }
            _ => value.clone(),
        }
    }
    if needs(value) { std::borrow::Cow::Owned(convert(value)) } else { std::borrow::Cow::Borrowed(value) }
}
