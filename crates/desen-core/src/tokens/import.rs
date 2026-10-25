//! DTCG → package (readers.json §1–§8): a Format file, or a Resolver
//! document with the files it names, read against the destination
//! package into ordinary general editor commands. The caller runs them as
//! one atomic `run-commands`; this module never writes a document.
//!
//! Merge, never delete: a missing collection is created, an existing one
//! gains entries and changed values, and nothing is removed or reordered.
//! A Resolver is flattened per resolution: the default resolution (every
//! modifier at its `default`) gives each token's single value, and a token
//! that a modifier's contexts define becomes a per-mode entry on that
//! modifier's axis.
//!
//! A group's `$extends` (or group `$ref`) is materialized before a
//! resolution is read, as Format §6.4.2 says, so a collection that inherits
//! holds its base's entries.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::color::{self, ColorValue};
use super::format::{
    self, Child, Deprecated, Dimension, DimensionUnit, DurationUnit, FontFamily, Meta, Shadow, Shadows,
    StrokeStyle, Token, TokenType, Typography, Value as Dtcg,
};
use super::map::{self, Kind, WEIGHT_PATH};
use super::resolver::{self, Origin, Step};
use super::{
    CONFLICT, DROPPED, Finding, NAME, Part, REFERENCE, RESOLVER, Reference, STRUCTURE,
    UNREPRESENTED_STRUCTURE, UNREPRESENTED_VALUE,
};
use crate::base::json::{Json, Span};
use crate::base::number::format_number;
use crate::binding::tree::{JsonKind, JsonNode};
use crate::diag::{Diagnostic, Severity, code_info};
use crate::editor::{Command, CreateKind, command_value};
use crate::syntax::document::{Collection, Package};
use crate::types::lower::{NameContext, lower};
use crate::value::{Color, Record, Value};

/// What is imported: a Format file or a Resolver document, by its path in
/// the supplied files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    Tokens(&'a str),
    Resolver(&'a str),
}

/// What an import does to one collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub name: String,
    pub created: bool,
    pub added: usize,
    pub changed: usize,
}

#[derive(Debug, Clone)]
pub struct Imported {
    /// A list of `desen::Command` records, in run order.
    pub commands: Value,
    pub summary: Vec<Summary>,
    /// Warnings only.
    pub diagnostics: Vec<Diagnostic>,
}

/// A collection as the DTCG files give it.
struct Planned {
    name: String,
    dtcg: TokenType,
    type_source: &'static str,
    axis: Option<(String, Vec<String>)>,
    meta: Vec<(String, Value)>,
    /// `(group path, metadata)`.
    groups: Vec<(String, Vec<(String, Value)>)>,
    entries: Vec<PlannedEntry>,
}

struct PlannedEntry {
    path: String,
    value: Value,
    modes: Option<Vec<(String, Value)>>,
    meta: Vec<(String, Value)>,
}

/// The font families a value may name besides the package's (02 §7.6).
const ENGINE_FAMILIES: [&str; 3] = ["sans", "mono", "emoji"];

/// Imports `source` into `package`. `families` are the package's and its
/// dependencies' font families (`alias::name`); `files` the DTCG texts by
/// the paths the caller was given.
pub fn import(
    package: &Package,
    families: &[String],
    files: &[(String, String)],
    source: Source<'_>,
) -> Result<Imported, Vec<Diagnostic>> {
    let (path, is_resolver) = match source {
        Source::Tokens(path) => (path, false),
        Source::Resolver(path) => (path, true),
    };
    let text = files.iter().find(|(p, _)| p == path).map(|(_, t)| t.as_str()).ok_or_else(|| {
        vec![Diagnostic::new(RESOLVER, format!("The file `{path}` was not supplied.")).in_file(path)]
    })?;
    let root = format::parse(text).map_err(|f| vec![f.diagnostic(text, path)])?;
    let mut out =
        Out { file: path.to_string(), text: text.to_string(), errors: Vec::new(), warnings: Vec::new() };
    let outside = |path: &[String]| package_token(package, path);
    let layers = if is_resolver {
        resolver_layers(&root, files, &mut out, &outside)
    } else {
        materialize(Resolved::plain(owned(&root)), &mut out, &outside)
            .map(|default| Layers { default, modifiers: Vec::new() })
    };
    let Some(layers) = layers else { return Err(out.errors) };
    // Every resolution is read as one Format document of its own text,
    // its `$extends` materialized.
    let default_text = layers.default.tree.to_text();
    let default_node = match format::parse(&default_text) {
        Ok(node) => node,
        Err(f) => return Err(vec![f.diagnostic(&default_text, path)]),
    };
    let default_read = format::read_in(&default_node, &outside);
    out.findings(&default_read.findings, &default_text);
    let mut context_texts: Vec<(usize, String, String)> = Vec::new();
    for (index, modifier) in layers.modifiers.iter().enumerate() {
        for (mode, json) in &modifier.contexts {
            context_texts.push((index, mode.clone(), json.tree.to_text()));
        }
    }
    let context_nodes: Vec<(usize, String, JsonNode, String)> = context_texts
        .into_iter()
        .filter_map(|(index, mode, text)| match format::parse(&text) {
            Ok(node) => Some((index, mode, node, text)),
            Err(f) => {
                out.errors.push(f.diagnostic(&text, path));
                None
            }
        })
        .collect();
    let context_reads: Vec<(usize, &str, format::Read<'_>, &str)> = context_nodes
        .iter()
        .map(|(index, mode, node, text)| {
            (*index, mode.as_str(), format::read_in(node, &outside), text.as_str())
        })
        .collect();
    for (_, _, read, text) in &context_reads {
        out.findings(&read.findings, text);
    }
    if !out.errors.is_empty() {
        return Err(out.errors);
    }
    let mut shadow_lists: BTreeSet<String> = package
        .variables
        .iter()
        .filter_map(|(name, collection)| {
            let ty = lower(&collection.ty, NameContext::Package).ok()?.to_string();
            map::export_type(collection, &ty)
                .ok()
                .filter(|(_, kind)| *kind == Kind::Shadows)
                .map(|_| name.clone())
        })
        .collect();
    if let Some(root) = default_read.document.group(format::GroupId(0)) {
        for (name, _) in &root.children {
            shadow_lists.remove(name);
        }
    }
    for token in default_read
        .document
        .tokens
        .iter()
        .chain(context_reads.iter().flat_map(|(_, _, read, _)| read.document.tokens.iter()))
    {
        if token.ty == Some(TokenType::Shadow)
            && token.is_list
            && let Some(name) = token.path.first()
        {
            shadow_lists.insert(name.clone());
        }
    }
    let shadow_indices: BTreeMap<_, _> = std::iter::once(&default_read.document)
        .chain(context_reads.iter().map(|(_, _, read, _)| &read.document))
        .map(|doc| (super::shadow::key(doc), super::shadow::Index::new(doc)))
        .collect();
    let mut cx = Cx {
        families,
        shadow_lists: &shadow_lists,
        shadow_indices: &shadow_indices,
        findings: Vec::new(),
        located: Vec::new(),
    };
    let planned = plan(&default_read.document, &layers, &context_reads, &mut cx);
    out.findings(&cx.findings, &default_text);
    for (finding, text) in &cx.located {
        out.findings(std::slice::from_ref(finding), text);
    }
    if !out.errors.is_empty() {
        return Err(out.errors);
    }
    let (commands, summary) = commands(package, &planned, &mut out);
    if !out.errors.is_empty() {
        return Err(out.errors);
    }
    Ok(Imported { commands: Value::list(commands), summary, diagnostics: out.warnings })
}

struct Out {
    file: String,
    text: String,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
}

impl Out {
    fn findings(&mut self, findings: &[Finding], text: &str) {
        for f in findings {
            let d = f.diagnostic(text, &self.file);
            if f.is_error() { self.errors.push(d) } else { self.warnings.push(d) }
        }
    }

    fn error(&mut self, code: &'static str, message: impl Into<String>) {
        self.errors.push(Diagnostic::new(code, message.into()).in_file(self.file.clone()));
    }

    fn warn(&mut self, code: &'static str, message: impl Into<String>) {
        let d = Diagnostic::new(code, message.into()).in_file(self.file.clone());
        let warning = code_info(code).is_some_and(|i| matches!(i.severity, Severity::Warning));
        if warning { self.warnings.push(d) } else { self.errors.push(d) }
    }
}

// ---- Resolutions ----

struct Layers {
    /// The default resolution, as one Format tree.
    default: Resolved,
    modifiers: Vec<Layer>,
}

/// One modifier as an axis: its modes (`default` first, then document
/// order), each mode's whole resolution, and the token paths its contexts
/// define.
struct Layer {
    name: String,
    contexts: Vec<(String, Resolved)>,
    defines: BTreeSet<String>,
}

type Origins = BTreeMap<Vec<String>, BTreeSet<usize>>;

#[derive(Clone, PartialEq)]
struct Resolved {
    tree: Json,
    owners: Origins,
}

impl Resolved {
    fn plain(tree: Json) -> Self {
        Self { tree, owners: BTreeMap::new() }
    }

    fn merge(&mut self, overlay: Self, span: Span) -> Result<(), Finding> {
        self.merge_with(overlay, span, &mut |_| {})
    }

    fn merge_with(
        &mut self,
        overlay: Self,
        span: Span,
        replaced: &mut impl FnMut(&[String]),
    ) -> Result<(), Finding> {
        let mut pending = vec![(&self.tree, &overlay.tree)];
        while let Some((base, local)) = pending.pop() {
            if is_token(base, None) || is_token(local, None) {
                continue;
            }
            if let (Some(a), Some(b)) = (base.get("$type"), local.get("$type"))
                && a != b
            {
                return Err(Finding::new(
                    REFERENCE,
                    "Local and inherited group type constraints conflict (§6.7.3).",
                    span,
                ));
            }
            if let (Json::Object(base), Json::Object(local)) = (base, local) {
                for (name, value) in local.iter().filter(|(name, _)| !name.starts_with('$')) {
                    if let Some((_, inherited)) = base.iter().find(|(n, _)| n == name) {
                        pending.push((inherited, value));
                    }
                }
            }
        }
        merge(&mut self.tree, overlay.tree, &mut Vec::new(), None, &mut |path, _| {
            self.owners.retain(|p, _| !p.starts_with(path));
            replaced(path);
        });
        self.owners.extend(overlay.owners);
        Ok(())
    }
}

fn resolver_layers(
    root: &JsonNode,
    files: &[(String, String)],
    out: &mut Out,
    outside: format::Outside<'_>,
) -> Option<Layers> {
    let read = resolver::read(root);
    let text = out.text.clone();
    out.findings(&read.findings, &text);
    if !out.errors.is_empty() {
        return None;
    }
    let r = &read.resolver;
    let named: Vec<usize> =
        (0..r.modifiers.len()).filter(|&i| !matches!(r.modifiers[i].origin, Origin::Override(_))).collect();
    let mut default_selection: BTreeMap<String, String> = BTreeMap::new();
    for &i in &named {
        let m = &r.modifiers[i];
        let chosen = match &m.default {
            Some(default) => default.value.clone(),
            None => {
                out.warn(
                    DROPPED,
                    format!(
                        "The modifier `{}` has no default; its first context is the first mode.",
                        m.name.value
                    ),
                );
                m.contexts.first().map(|c| c.name.value.clone()).unwrap_or_default()
            }
        };
        default_selection.insert(m.name.value.clone(), chosen);
    }
    let resolve = |selection: &BTreeMap<String, String>, out: &mut Out| -> Option<Resolved> {
        let mut ordered = Vec::new();
        for step in &r.order {
            let sources: Vec<&resolver::Source<'_>> = match *step {
                Step::Set(i) => r.sets.get(i).map(|s| s.sources.iter().collect()).unwrap_or_default(),
                Step::Modifier(i) => {
                    let Some(m) = r.modifiers.get(i) else { continue };
                    let Some(chosen) = selection.get(&m.name.value) else { continue };
                    m.contexts
                        .iter()
                        .find(|c| &c.name.value == chosen)
                        .map(|c| c.sources.iter().collect())
                        .unwrap_or_default()
                }
            };
            for source in sources {
                if let Some(json) = source_json(source, files, out) {
                    let owner = match *step {
                        Step::Modifier(i) => named.iter().position(|&n| n == i),
                        Step::Set(_) => None,
                    };
                    ordered.push((owner, json));
                }
            }
        }
        let resolved = resolve_sources(&ordered, out, outside)?;
        materialize(resolved, out, outside)
    };
    let default = resolve(&default_selection, out)?;
    let mut modifiers = Vec::new();
    for (layer, &i) in named.iter().enumerate() {
        let m = &r.modifiers[i];
        let first = default_selection.get(&m.name.value).cloned().unwrap_or_default();
        let mut modes: Vec<String> = vec![first.clone()];
        modes.extend(m.contexts.iter().map(|c| c.name.value.clone()).filter(|c| *c != first));
        let mut defines = BTreeSet::new();
        let mut contexts = Vec::new();
        for mode in modes {
            let mut selection = default_selection.clone();
            selection.insert(m.name.value.clone(), mode.clone());
            let resolved = resolve(&selection, out)?;
            defines.extend(
                resolved
                    .owners
                    .iter()
                    .filter(|(_, owners)| owners.contains(&layer))
                    .map(|(path, _)| path.join(".")),
            );
            contexts.push((mode, resolved));
        }
        modifiers.push(Layer { name: m.name.value.clone(), contexts, defines });
    }
    for set in &r.sets {
        out.warn(DROPPED, format!("The set name `{}` is not kept.", set.name.value));
    }
    out.errors.is_empty().then_some(Layers { default, modifiers })
}

/// A source's token content (Resolver §4.1.4, §4.2): written in place,
/// elsewhere in the resolver, or a supplied file beside it, whole or at its
/// pointer; never the file system. The sibling members of a `$ref` object
/// then replace the same-named members of what it names, shallowly
/// (§4.2.2).
fn source_json(source: &resolver::Source<'_>, files: &[(String, String)], out: &mut Out) -> Option<Json> {
    let (mut json, overrides) = match source {
        resolver::Source::Inline(node) => return Some(owned(node)),
        resolver::Source::Local { target, overrides, .. } => (owned(target), overrides),
        resolver::Source::File { path, pointer, overrides, .. } => {
            let name = beside(&out.file, &path.value);
            let Some((_, text)) = files.iter().find(|(p, _)| *p == name) else {
                out.error(RESOLVER, format!("The file `{name}` was not supplied."));
                return None;
            };
            let node = match format::parse(text) {
                Ok(node) => node,
                Err(f) => {
                    out.errors.push(f.diagnostic(text, &name));
                    return None;
                }
            };
            let target = match pointer {
                None => &node,
                Some(pointer) => match pointer.resolve(&node) {
                    Some(target) if target.members().is_some() => target,
                    _ => {
                        let message = format!("`{name}#{}` names no token content (§4.2).", pointer.text());
                        out.error(RESOLVER, message);
                        return None;
                    }
                },
            };
            (owned(target), overrides)
        }
    };
    if let Json::Object(members) = &mut json {
        for o in overrides {
            let value = owned(&o.value);
            match members.iter_mut().find(|(n, _)| *n == o.name) {
                Some((_, existing)) => *existing = value,
                None => members.push((o.name.clone(), value)),
            }
        }
    }
    Some(json)
}

/// A file a resolver names, by its path among the supplied files: relative
/// to the resolver's folder (Resolver §4.2 Example 10), `.` segments
/// dropped. The reader has refused `..`, an absolute path and a URL.
fn beside(resolver: &str, path: &str) -> String {
    let folder = resolver.rsplit_once('/').map(|(folder, _)| folder);
    let segments = folder.into_iter().flat_map(|f| f.split('/')).chain(path.split('/'));
    segments.filter(|s| !s.is_empty() && *s != ".").collect::<Vec<_>>().join("/")
}

/// The owned JSON of a located node.
fn owned(node: &JsonNode) -> Json {
    match &node.kind {
        JsonKind::Null => Json::Null,
        JsonKind::Bool(b) => Json::Bool(*b),
        JsonKind::Number(n) => Json::Number(*n),
        JsonKind::String(s) => Json::String(s.clone()),
        JsonKind::Array(items) => Json::Array(items.iter().map(owned).collect()),
        JsonKind::Object(members) => {
            Json::Object(members.iter().map(|m| (m.name.clone(), owned(&m.value))).collect())
        }
    }
}

/// Expand after resolver ordering, retaining the winning modifier origins.
fn materialize(raw: Resolved, out: &mut Out, outside: format::Outside<'_>) -> Option<Resolved> {
    let mut budget = crate::eval::limits::COLLECTION_ENTRIES;
    materialize_bounded(raw, out, outside, &mut budget)
}

fn materialize_bounded(
    raw: Resolved,
    out: &mut Out,
    outside: format::Outside<'_>,
    budget: &mut usize,
) -> Option<Resolved> {
    let text = raw.tree.to_text();
    let node = match format::parse(&text) {
        Ok(node) => node,
        Err(f) => {
            out.errors.push(f.diagnostic(&text, &out.file));
            return None;
        }
    };
    let initial = format::read_structure(&node, None);
    let errors: Vec<Finding> = initial.findings.iter().filter(|f| f.is_error()).cloned().collect();
    if !errors.is_empty() {
        out.findings(&errors, &text);
        return None;
    }
    // The ordinary raw-group DAG retains its linear topological expansion.
    // Only paths through inherited ancestors need effective-view passes.
    if raw_targets(&initial.document) {
        let read = format::read_groups(&node, outside);
        let errors: Vec<Finding> = read.findings.iter().filter(|f| f.is_error()).cloned().collect();
        if !errors.is_empty() {
            out.findings(&errors, &text);
            return None;
        }
        return match extended(&read.document, &raw.owners, budget) {
            Ok(resolved) => Some(resolved),
            Err(f) => {
                out.errors.push(f.diagnostic(&text, &out.file));
                None
            }
        };
    }
    match effective(&raw, &node, &initial.document, budget) {
        Ok(resolved) => Some(resolved),
        Err(findings) => {
            out.findings(&findings, &text);
            None
        }
    }
}

type GroupOrigins = BTreeMap<Vec<String>, BTreeSet<Vec<String>>>;

/// A view's group provenance is independent of the reader's transient
/// GroupIds. Paths identify the frozen written declarations.
#[derive(Clone, PartialEq)]
struct Expanded {
    value: Resolved,
    groups: GroupOrigins,
}

impl Expanded {
    fn merge(&mut self, overlay: Self, span: Span) -> Result<(), Finding> {
        self.value.merge_with(overlay.value, span, &mut |path| {
            self.groups.retain(|p, _| !p.starts_with(path));
        })?;
        for (path, origins) in overlay.groups {
            self.groups.entry(path).or_default().extend(origins);
        }
        Ok(())
    }

    fn view(&self, path: &[String], span: Span, budget: &mut usize) -> Result<Self, Finding> {
        let tree = path
            .iter()
            .try_fold(&self.value.tree, |node, name| node.get(name))
            .ok_or_else(|| Finding::new(REFERENCE, "The group view is missing.", span))?;
        let under = |p: &&Vec<String>| p.starts_with(path);
        let owners: Origins = self
            .value
            .owners
            .range(path.to_vec()..)
            .take_while(|(p, _)| under(p))
            .map(|(p, ids)| (p[path.len()..].to_vec(), ids.clone()))
            .collect();
        let groups: GroupOrigins = self
            .groups
            .range(path.to_vec()..)
            .take_while(|(p, _)| under(p))
            .map(|(p, ids)| (p[path.len()..].to_vec(), ids.clone()))
            .collect();
        let cost = json_cost(tree, span)?
            .saturating_add(owners.values().map(BTreeSet::len).sum::<usize>())
            .saturating_add(groups.values().map(BTreeSet::len).sum::<usize>());
        spend(budget, cost, span)?;
        Ok(Self { value: Resolved { tree: tree.clone(), owners }, groups })
    }
}

/// An exact written target has no inherited ancestor contribution.
fn raw_targets(doc: &format::Document<'_>) -> bool {
    let groups: BTreeMap<&[String], &format::Group<'_>> =
        doc.groups.iter().map(|g| (g.path.as_slice(), g)).collect();
    let spans: BTreeMap<Span, &[String]> = doc.groups.iter().map(|g| (g.span, g.path.as_slice())).collect();
    for group in &doc.groups {
        let Some(reference) = &group.extends else { continue };
        let Some(path) = group_target(reference, doc.root, &groups, &spans) else { return false };
        for length in 1..path.len() {
            if groups.get(&path[..length]).is_some_and(|g| g.extends.is_some()) {
                return false;
            }
        }
    }
    // A pure `$ref` may become a group once an inherited path exists.
    !doc.tokens.iter().any(|t| matches!(&t.raw, Some(format::Raw::Ref(Reference::Pointer { pointer, .. })) if pointer.resolve(doc.root).is_none()))
}

fn group_target<'a>(
    reference: &Reference,
    root: &JsonNode,
    groups: &BTreeMap<&'a [String], &format::Group<'_>>,
    spans: &BTreeMap<Span, &'a [String]>,
) -> Option<&'a [String]> {
    match reference {
        Reference::Alias { path, .. } => groups.get_key_value(path.as_slice()).map(|(path, _)| *path),
        Reference::Pointer { pointer, .. } => pointer.resolve(root).and_then(|n| spans.get(&n.span)).copied(),
    }
}

/// Rebuild from the frozen declarations, never from an already overridden
/// output. A later parent merge can therefore change a referenced child
/// view without permanently discarding the parent's contribution.
fn effective(
    raw: &Resolved,
    node: &JsonNode,
    initial: &format::Document<'_>,
    budget: &mut usize,
) -> Result<Resolved, Vec<Finding>> {
    let mut previous = Expanded {
        value: raw.clone(),
        groups: initial.groups.iter().map(|g| (g.path.clone(), BTreeSet::from([g.path.clone()]))).collect(),
    };
    let mut references = BTreeSet::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if let Some(reference) = node.get("$ref").and_then(JsonNode::as_str) {
            references.insert(reference.to_string());
        }
        if let Some(members) = node.members() {
            stack.extend(members.iter().map(|m| &m.value));
        }
    }
    let mut previous_classes = format::reference_classes(node, &references);
    loop {
        let text = previous.value.tree.to_text();
        let root = format::parse(&text).map_err(|f| vec![f])?;
        let classes = format::reference_classes(&root, &references);
        let source = format::read_structure(node, Some(&classes));
        let errors: Vec<Finding> = source.findings.iter().filter(|f| f.is_error()).cloned().collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        let current = format::read_structure(&root, None);
        let groups: BTreeMap<&[String], &format::Group<'_>> =
            current.document.groups.iter().map(|g| (g.path.as_slice(), g)).collect();
        let spans: BTreeMap<Span, &[String]> =
            current.document.groups.iter().map(|g| (g.span, g.path.as_slice())).collect();
        let mut targets = Vec::new();
        let mut cycles = Vec::new();
        for group in &source.document.groups {
            let target = group
                .extends
                .as_ref()
                .filter(|_| !group.path.is_empty())
                .and_then(|r| group_target(r, &root, &groups, &spans));
            if let Some(target) = target
                && previous
                    .groups
                    .range(target.to_vec()..)
                    .take_while(|(p, _)| p.starts_with(target))
                    .any(|(_, origins)| origins.contains(&group.path))
            {
                cycles.push(Finding::new(
                    REFERENCE,
                    format!("`{}` contains itself through inheritance.", group.path.join(".")),
                    group.name_span,
                ));
            }
            targets.push(target);
        }
        if !cycles.is_empty() {
            return Err(cycles);
        }
        let mut pending = Vec::new();
        let mut done: Vec<Option<Expanded>> = vec![None; source.document.groups.len()];
        for index in (0..source.document.groups.len()).rev() {
            let group = &source.document.groups[index];
            let target = targets[index];
            let mut result = match target {
                Some(path) => previous.view(path, group.name_span, budget).map_err(|f| vec![f])?,
                None => {
                    Expanded { value: Resolved::plain(Json::Object(Vec::new())), groups: BTreeMap::new() }
                }
            };
            if let Some(reference) = group.extends.as_ref().filter(|_| !group.path.is_empty()) {
                if target.is_none() {
                    pending.push(Finding::new(
                        REFERENCE,
                        format!("`{}` names no resolved group.", reference.text()),
                        reference.span(),
                    ));
                } else {
                    let inherited: BTreeSet<usize> = ["$extends", "$ref"]
                        .iter()
                        .flat_map(|key| {
                            let mut path = group.path.clone();
                            path.push((*key).to_string());
                            raw.owners.get(&path).into_iter().flatten().copied()
                        })
                        .collect();
                    for owners in result.value.owners.values_mut() {
                        owners.extend(&inherited);
                    }
                }
            }
            let written = member_at(node, &group.path).ok_or_else(|| {
                vec![Finding::new(REFERENCE, "A written group is missing.", group.name_span)]
            })?;
            let mut members = Vec::new();
            let mut local_owners = Origins::new();
            let mut local_groups = GroupOrigins::from([(Vec::new(), BTreeSet::from([group.path.clone()]))]);
            for m in written.members().unwrap_or_default() {
                if target.is_some() && matches!(m.name.as_str(), "$extends" | "$ref") {
                    continue;
                }
                let value = match group.children.iter().find(|(n, _)| *n == m.name).map(|(_, c)| *c) {
                    Some(Child::Group(child)) => {
                        let child = done[child.0].take().ok_or_else(|| {
                            vec![Finding::new(REFERENCE, "A child group is missing.", group.name_span)]
                        })?;
                        for (path, owners) in child.value.owners {
                            let mut full = vec![m.name.clone()];
                            full.extend(path);
                            local_owners.insert(full, owners);
                        }
                        for (path, origins) in child.groups {
                            let mut full = vec![m.name.clone()];
                            full.extend(path);
                            local_groups.insert(full, origins);
                        }
                        child.value.tree
                    }
                    child => {
                        spend(budget, node_cost(&m.value), group.name_span).map_err(|f| vec![f])?;
                        if let Some(Child::Token(token)) = child
                            && let Some(token) = source.document.token(token)
                        {
                            local_owners.insert(
                                vec![m.name.clone()],
                                raw.owners.get(&token.path).cloned().unwrap_or_default(),
                            );
                        }
                        owned(&m.value)
                    }
                };
                members.push((m.name.clone(), value));
            }
            result
                .merge(
                    Expanded {
                        value: Resolved { tree: Json::Object(members), owners: local_owners },
                        groups: local_groups,
                    },
                    group.name_span,
                )
                .map_err(|f| vec![f])?;
            json_cost(&result.value.tree, group.name_span).map_err(|f| vec![f])?;
            done[index] = Some(result);
        }
        let next = done[0]
            .take()
            .ok_or_else(|| vec![Finding::new(REFERENCE, "No root group can be materialized.", node.span)])?;
        // A merge must satisfy every original constraint contributing at
        // that group, including constraints hidden by an earlier overlay.
        for origins in next.groups.values() {
            let constraints: BTreeSet<&str> =
                origins.iter().filter_map(|p| member_at(node, p)?.get("$type")?.as_str()).collect();
            if constraints.len() > 1 {
                return Err(vec![Finding::new(
                    REFERENCE,
                    "Local and inherited group type constraints conflict (§6.7.3).",
                    node.span,
                )]);
            }
        }
        if next == previous && classes == previous_classes {
            return if pending.is_empty() { Ok(next.value) } else { Err(pending) };
        }
        previous = next;
        previous_classes = classes;
    }
}

/// Iterative graph expansion: flat, acyclic extends chains cannot exhaust
/// the Rust stack. Every copied JSON node consumes the common collection
/// work budget, and the resulting JSON keeps the reader's nesting bound.
fn extended(doc: &format::Document<'_>, owners: &Origins, budget: &mut usize) -> Result<Resolved, Finding> {
    let mut done: Vec<Option<(Resolved, usize)>> = vec![None; doc.groups.len()];
    let mut active = BTreeSet::new();
    let mut stack = vec![(format::GroupId(0), false)];
    while let Some((id, finish)) = stack.pop() {
        if done.get(id.0).is_some_and(Option::is_some) {
            continue;
        }
        let Some(group) = doc.group(id) else { continue };
        let base = group.base.filter(|_| id.0 != 0);
        if !finish {
            if !active.insert(id) {
                return Err(Finding::new(
                    REFERENCE,
                    "A group contains itself through inheritance and children.",
                    group.name_span,
                ));
            }
            stack.push((id, true));
            for (_, child) in group.children.iter().rev() {
                if let Child::Group(child) = child {
                    stack.push((*child, false));
                }
            }
            if let Some(base) = base {
                stack.push((base, false));
            }
            continue;
        }
        let mut resolved = Resolved::plain(Json::Object(Vec::new()));
        if let Some(base) = base.and_then(|base| done.get(base.0)).and_then(Option::as_ref) {
            spend(budget, base.1, group.name_span)?;
            resolved = base.0.clone();
            let inherited = ["$extends", "$ref"]
                .iter()
                .flat_map(|key| {
                    let mut path = group.path.clone();
                    path.push((*key).to_string());
                    owners.get(&path).into_iter().flatten().copied()
                })
                .collect::<BTreeSet<_>>();
            for origins in resolved.owners.values_mut() {
                origins.extend(&inherited);
            }
        }
        let Some(node) = member_at(doc.root, &group.path) else { continue };
        let mut members = Vec::new();
        let mut local_owners = Origins::new();
        for m in node.members().unwrap_or_default() {
            if base.is_some() && matches!(m.name.as_str(), "$extends" | "$ref") {
                continue;
            }
            let value = match group.children.iter().find(|(n, _)| *n == m.name).map(|(_, c)| *c) {
                Some(Child::Group(child)) => {
                    let Some((child, cost)) = done.get(child.0).and_then(Option::as_ref) else { continue };
                    spend(budget, *cost, group.name_span)?;
                    for (path, origin) in &child.owners {
                        let mut full = vec![m.name.clone()];
                        full.extend_from_slice(path);
                        local_owners.insert(full, origin.clone());
                    }
                    child.tree.clone()
                }
                child => {
                    spend(budget, node_cost(&m.value), group.name_span)?;
                    if let Some(Child::Token(token)) = child
                        && let Some(token) = doc.token(token)
                    {
                        local_owners.insert(
                            vec![m.name.clone()],
                            owners.get(&token.path).cloned().unwrap_or_default(),
                        );
                    }
                    owned(&m.value)
                }
            };
            members.push((m.name.clone(), value));
        }
        resolved.merge(Resolved { tree: Json::Object(members), owners: local_owners }, group.name_span)?;
        let cost = json_cost(&resolved.tree, group.name_span)?;
        done[id.0] = Some((resolved, cost));
        active.remove(&id);
    }
    done.into_iter()
        .next()
        .flatten()
        .map(|(tree, _)| tree)
        .ok_or_else(|| Finding::new(REFERENCE, "No root group can be materialized.", doc.root.span))
}

fn spend(budget: &mut usize, cost: usize, span: Span) -> Result<(), Finding> {
    *budget = budget.checked_sub(cost).ok_or_else(|| {
        Finding::new(
            UNREPRESENTED_STRUCTURE,
            "Materialization exceeds the common collection work limit.",
            span,
        )
    })?;
    Ok(())
}

fn node_cost(root: &JsonNode) -> usize {
    let mut cost = 0usize;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        cost = cost.saturating_add(1);
        match &node.kind {
            JsonKind::Object(members) => stack.extend(members.iter().map(|m| &m.value)),
            JsonKind::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    cost
}

fn json_cost(root: &Json, span: Span) -> Result<usize, Finding> {
    let mut cost = 0usize;
    let mut stack = vec![(root, 0usize)];
    while let Some((node, depth)) = stack.pop() {
        if depth > crate::base::json::MAX_DEPTH {
            return Err(Finding::new(
                UNREPRESENTED_STRUCTURE,
                "The expanded JSON exceeds the common nesting limit.",
                span,
            ));
        }
        cost = cost.saturating_add(1);
        match node {
            Json::Object(members) => stack.extend(members.iter().map(|(_, v)| (v, depth + 1))),
            Json::Array(items) => stack.extend(items.iter().map(|v| (v, depth + 1))),
            _ => {}
        }
    }
    Ok(cost)
}

/// Group/token reference classes depend on the complete ordered result.
/// Rebuild from the original sources until target classes stabilize; a
/// provisional merge's diagnostics are never the final acceptance gate.
fn resolve_sources(
    sources: &[(Option<usize>, Json)],
    out: &mut Out,
    outside: format::Outside<'_>,
) -> Option<Resolved> {
    let mut references = BTreeSet::new();
    let mut cost = 0usize;
    for (_, source) in sources {
        let source_cost = match json_cost(source, (0, 0)) {
            Ok(cost) => cost,
            Err(finding) => {
                out.errors.push(finding.diagnostic(&out.text, &out.file));
                return None;
            }
        };
        cost = cost.saturating_add(source_cost);
        let mut stack = vec![source];
        while let Some(node) = stack.pop() {
            if let Some(Json::String(reference)) = node.get("$ref") {
                references.insert(reference.clone());
            }
            match node {
                Json::Object(members) => stack.extend(members.iter().map(|(_, v)| v)),
                Json::Array(items) => stack.extend(items),
                _ => {}
            }
        }
    }
    let mut classes: BTreeMap<String, bool> = references.iter().map(|r| (r.clone(), false)).collect();
    let mut seen = BTreeSet::new();
    let mut budget = crate::eval::limits::COLLECTION_ENTRIES;
    loop {
        if spend(&mut budget, cost.max(1), (0, 0)).is_err() {
            out.error(
                UNREPRESENTED_STRUCTURE,
                "Resolving source reference classes exceeds the common work limit.",
            );
            return None;
        }
        if !seen.insert(classes.clone()) {
            out.error(REFERENCE, "Source reference classes do not have a stable resolution.");
            return None;
        }
        let mut resolved = Resolved::plain(Json::Object(Vec::new()));
        for (owner, source) in sources {
            merge(&mut resolved.tree, source.clone(), &mut Vec::new(), Some(&classes), &mut |path, value| {
                resolved.owners.retain(|p, _| !p.starts_with(path));
                if let Some(owner) = owner {
                    source_owners(value, &mut path.to_vec(), *owner, &classes, &mut resolved.owners);
                }
            });
        }
        let text = resolved.tree.to_text();
        let node = match format::parse(&text) {
            Ok(node) => node,
            Err(f) => {
                out.errors.push(f.diagnostic(&text, &out.file));
                return None;
            }
        };
        // A source pointer can name an inherited group that is not yet
        // written at that path. Classify against its effective view before
        // deciding whether a later source replaces the whole ref object.
        // Provisional expansion errors never become acceptance or diagnostics:
        // the stabilized ordered source is materialized and checked below.
        let mut provisional =
            Out { file: out.file.clone(), text: text.clone(), errors: Vec::new(), warnings: Vec::new() };
        let unresolved = references
            .iter()
            .any(|text| super::ref_pointer(text).ok().is_some_and(|p| p.resolve(&node).is_none()));
        let expanded = if unresolved {
            materialize_bounded(resolved.clone(), &mut provisional, outside, &mut budget)
                .and_then(|r| format::parse(&r.tree.to_text()).ok())
        } else {
            None
        };
        if provisional.errors.iter().any(|d| d.code == UNREPRESENTED_STRUCTURE) {
            out.errors.extend(provisional.errors);
            return None;
        }
        let next = format::reference_classes(expanded.as_ref().unwrap_or(&node), &references);
        if next == classes {
            return Some(resolved);
        }
        classes = next;
    }
}

/// The node at a group path from the root.
fn member_at<'j>(root: &'j JsonNode, path: &[String]) -> Option<&'j JsonNode> {
    path.iter().try_fold(root, |node, name| node.get(name))
}

fn is_token(json: &Json, classes: Option<&BTreeMap<String, bool>>) -> bool {
    json.get("$value").is_some()
        || (matches!(json, Json::Object(members) if members.iter().all(|(name, _)| name.starts_with('$')))
            && json.get("$ref").is_some_and(|r| match r {
                Json::String(r) => classes.and_then(|c| c.get(r)).copied().unwrap_or(true),
                _ => true,
            }))
}

/// Merges `overlay` into `tree`: groups merge, a token replaces (Resolver
/// §6.2).
fn merge(
    tree: &mut Json,
    overlay: Json,
    path: &mut Vec<String>,
    classes: Option<&BTreeMap<String, bool>>,
    replaced: &mut impl FnMut(&[String], &Json),
) {
    let (Json::Object(base), Json::Object(members)) = (tree, overlay) else { return };
    for (name, value) in members {
        path.push(name.clone());
        match base.iter_mut().find(|(n, _)| *n == name) {
            Some((_, existing))
                if !name.starts_with('$')
                    && matches!(existing, Json::Object(_))
                    && matches!(value, Json::Object(_))
                    && !is_token(existing, classes)
                    && !is_token(&value, classes) =>
            {
                merge(existing, value, path, classes, replaced);
            }
            Some((_, existing)) => {
                *existing = value;
                replaced(path, existing);
            }
            None => {
                replaced(path, &value);
                base.push((name, value));
            }
        }
        path.pop();
    }
}

fn source_owners(
    value: &Json,
    path: &mut Vec<String>,
    owner: usize,
    classes: &BTreeMap<String, bool>,
    owners: &mut Origins,
) {
    if is_token(value, Some(classes))
        || path.last().is_some_and(|p| matches!(p.as_str(), "$extends" | "$ref"))
    {
        owners.entry(path.clone()).or_default().insert(owner);
    }
    let Json::Object(members) = value else { return };
    for (name, child) in members {
        path.push(name.clone());
        if matches!(name.as_str(), "$extends" | "$ref") {
            owners.entry(path.clone()).or_default().insert(owner);
        } else if !name.starts_with('$') || name == "$root" {
            source_owners(child, path, owner, classes, owners);
        }
        path.pop();
    }
}

// ---- Planning ----

struct Cx<'a> {
    families: &'a [String],
    shadow_lists: &'a BTreeSet<String>,
    shadow_indices: &'a BTreeMap<usize, super::shadow::Index>,
    findings: Vec<Finding>,
    located: Vec<(Finding, String)>,
}

impl Cx<'_> {
    fn refuse(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.findings.push(Finding::new(code, message, span));
    }
}

fn plan(
    doc: &format::Document<'_>,
    layers: &Layers,
    contexts: &[(usize, &str, format::Read<'_>, &str)],
    cx: &mut Cx<'_>,
) -> Vec<Planned> {
    let mut planned = Vec::new();
    let paths: BTreeSet<&[String]> = doc.tokens.iter().map(|t| t.path.as_slice()).collect();
    for (_, mode, read, text) in contexts {
        for other in &read.document.tokens {
            if !paths.contains(other.path.as_slice()) {
                cx.located.push((Finding::new(UNREPRESENTED_STRUCTURE, format!("`{}` exists only in the mode `{mode}`; a Desen entry needs a value in every mode.", other.path.join(".")), other.name_span), (*text).to_string()));
            }
        }
    }
    let Some(root) = doc.group(format::GroupId(0)) else { return planned };
    if let Some(d) = &root.meta.description {
        cx.refuse(DROPPED, "The file's root `$description` is not kept.", d.span);
    }
    if root.meta.deprecated.is_some() || root.meta.extensions.is_some() || root.extends.is_some() {
        cx.refuse(UNREPRESENTED_STRUCTURE, "Root metadata has no Desen form.", root.span);
    }
    for (name, child) in &root.children {
        let group_id = match child {
            Child::Group(id) => *id,
            Child::Token(id) => {
                let span = doc.token(*id).map_or(root.span, |t| t.name_span);
                cx.refuse(
                    UNREPRESENTED_STRUCTURE,
                    format!("`{name}` is a token at the top; a top-level member is a collection."),
                    span,
                );
                continue;
            }
        };
        let Some(group) = doc.group(group_id) else { continue };
        if !crate::syntax::lexer::is_name(name)
            || crate::syntax::stem_error(&format!("variables/{name}.dsn"), name).is_some()
        {
            cx.refuse(NAME, format!("`{name}` is not a Desen collection name."), group.name_span);
            continue;
        }
        let tokens: Vec<&Token<'_>> = doc.tokens.iter().filter(|t| t.path.first() == Some(name)).collect();
        // One DTCG type per collection.
        let mut ty: Option<TokenType> = None;
        for token in &tokens {
            match (ty, token.ty) {
                (_, None) => cx.refuse(STRUCTURE, "This token's type cannot be determined.", token.name_span),
                (None, Some(t)) => ty = Some(t),
                (Some(a), Some(b)) if a != b => cx.refuse(
                    UNREPRESENTED_STRUCTURE,
                    format!("The collection `{name}` mixes `{}` and `{}` tokens.", a.name(), b.name()),
                    token.name_span,
                ),
                _ => {}
            }
        }
        let ty = ty.or(group.declared_type.as_ref().map(|t| t.value));
        let Some(ty) = ty else {
            cx.refuse(STRUCTURE, format!("The collection `{name}` has no token type."), group.name_span);
            continue;
        };
        let list = ty == TokenType::Shadow && cx.shadow_lists.contains(name);
        let (kind, type_source) = match map::import_type(ty, list) {
            Ok(found) => found,
            Err((code, message)) => {
                cx.refuse(code, message, group.name_span);
                continue;
            }
        };
        // The one modifier the collection's tokens depend on.
        let mut axis: Option<usize> = None;
        let mut entries = Vec::new();
        for token in &tokens {
            let path = token.path[1..].join(".");
            if token.path.iter().any(|s| s == "$root") {
                cx.refuse(
                    UNREPRESENTED_STRUCTURE,
                    "A group's `$root` token has no Desen form yet.",
                    token.name_span,
                );
                continue;
            }
            if !crate::syntax::lexer::is_entry_path(&path) {
                cx.refuse(NAME, format!("`{path}` is not a Desen entry path."), token.name_span);
                continue;
            }
            let full = token.path.join(".");
            let definers: Vec<usize> = layers
                .modifiers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.defines.contains(&full))
                .map(|(i, _)| i)
                .collect();
            if definers.len() > 1 {
                cx.refuse(
                    UNREPRESENTED_STRUCTURE,
                    format!("`{full}` depends on more than one modifier."),
                    token.name_span,
                );
                continue;
            }
            let Some(value) = entry_value(doc, token, kind, cx) else { continue };
            // A retained source may refer to a token changed by another context,
            // without being one of that modifier's written overrides itself.
            for (modifier, _, read, text) in contexts {
                if definers.contains(modifier) {
                    continue;
                }
                let other = cx
                    .shadow_indices
                    .get(&super::shadow::key(&read.document))
                    .and_then(|index| index.token(&token.path))
                    .and_then(|index| read.document.token(format::TokenId(index)));
                if let Some(other) = other
                    && other.meta.extensions.and_then(|e| e.get(super::export::DESEN_EXTENSION)).is_some()
                {
                    let start = cx.findings.len();
                    entry_value(&read.document, other, kind, cx);
                    cx.located.extend(cx.findings.drain(start..).map(|f| (f, (*text).to_string())));
                }
            }
            let modes = match definers.first() {
                None => None,
                Some(&m) => {
                    if axis.is_some_and(|a| a != m) {
                        cx.refuse(
                            UNREPRESENTED_STRUCTURE,
                            format!("The collection `{name}` depends on more than one modifier."),
                            token.name_span,
                        );
                        continue;
                    }
                    axis = Some(m);
                    let mut lines = Vec::new();
                    for (mode, _) in &layers.modifiers[m].contexts {
                        let read = contexts
                            .iter()
                            .find(|(i, n, _, _)| *i == m && *n == mode.as_str())
                            .map(|(_, _, r, text)| (r, *text));
                        let found = read.and_then(|(r, text)| {
                            r.document.tokens.iter().find(|t| t.path == token.path).map(|t| (r, t, text))
                        });
                        let Some((read, other, text)) = found else {
                            cx.refuse(
                                UNREPRESENTED_STRUCTURE,
                                format!("`{full}` has no value in the mode `{mode}`."),
                                token.name_span,
                            );
                            continue;
                        };
                        let start = cx.findings.len();
                        if other.ty != token.ty {
                            cx.refuse(
                                super::VALUE,
                                format!("`{full}` changes type in the mode `{mode}`."),
                                other.name_span,
                            );
                        } else if let Some(v) = entry_value(&read.document, other, kind, cx) {
                            lines.push((mode.clone(), v));
                        }
                        cx.located.extend(cx.findings.drain(start..).map(|f| (f, text.to_string())));
                    }
                    Some(lines)
                }
            };
            entries.push(PlannedEntry { path, value, modes, meta: meta_values(&token.meta, cx) });
        }
        let axis = axis.map(|m| {
            let layer = &layers.modifiers[m];
            (layer.name.clone(), layer.contexts.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>())
        });
        if let Some((axis_name, modes)) = &axis
            && !(crate::syntax::lexer::is_name(axis_name)
                && modes.iter().all(|m| crate::syntax::lexer::is_name(m)))
        {
            cx.refuse(
                NAME,
                format!(
                    "The modifier `{axis_name}` or one of its contexts is not a Desen axis or mode name."
                ),
                group.name_span,
            );
        }
        let mut groups = Vec::new();
        for g in doc.groups.iter().filter(|g| g.path.len() > 1 && g.path.first() == Some(name)) {
            let path = g.path[1..].join(".");
            if !g.path[1..].iter().all(|s| crate::syntax::lexer::is_name(s)) {
                cx.refuse(NAME, format!("`{path}` is not a Desen group path."), g.name_span);
                continue;
            }
            let meta = meta_values(&g.meta, cx);
            if !meta.is_empty() {
                groups.push((path, meta));
            }
        }
        planned.push(Planned {
            name: name.clone(),
            dtcg: ty,
            type_source,
            axis,
            meta: meta_values(&group.meta, cx),
            groups,
            entries,
        });
    }
    planned
}

/// `description`, `deprecated` and `extension:<key>` values. `run.desen`
/// is consumed by the value, never stored.
fn meta_values(meta: &Meta<'_>, cx: &mut Cx<'_>) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    if let Some(d) = &meta.description {
        out.push(("description".to_string(), Value::text(&crate::unicode::nfc(&d.value))));
    }
    match meta.deprecated.as_ref().map(|d| &d.value) {
        Some(Deprecated::Yes) => out.push(("deprecated".to_string(), Value::Boolean(true))),
        Some(Deprecated::No) => out.push(("deprecated".to_string(), Value::Boolean(false))),
        Some(Deprecated::Because(why)) => out.push(("deprecated".to_string(), Value::text(why))),
        None => {}
    }
    if let Some(members) = meta.extensions.and_then(JsonNode::members) {
        for m in members {
            if m.name == super::export::DESEN_EXTENSION {
                continue;
            }
            match plain(&m.value) {
                Some(value) => {
                    let key = crate::syntax::identity::escape(&crate::unicode::nfc(&m.name));
                    out.push((format!("extension:{key}"), value));
                }
                None => cx.refuse(
                    UNREPRESENTED_VALUE,
                    "This extension value has no Desen constant.",
                    m.value.span,
                ),
            }
        }
    }
    out
}

/// A plain constant (04 §10 `any`); `None` for `null` and unsafe integers.
fn plain(node: &JsonNode) -> Option<Value> {
    Some(match &node.kind {
        JsonKind::Null => return None,
        JsonKind::Bool(b) => Value::Boolean(*b),
        JsonKind::Number(n) => Value::number(*n)?,
        JsonKind::String(s) => Value::text(s),
        JsonKind::Array(items) => Value::list(items.iter().map(plain).collect::<Option<Vec<_>>>()?),
        JsonKind::Object(members) => {
            let mut record = Record::new();
            for m in members {
                record.insert(Rc::from(m.name.as_str()), plain(&m.value)?);
            }
            Value::record(record)
        }
    })
}

/// The Desen value of a token: the mapped `$value`, or its `run.desen`
/// source when it has one that says the same (02 §8.12 item 2): a source
/// that says something else is stale, and refused where it is (D4603).
fn entry_value(doc: &format::Document<'_>, token: &Token<'_>, kind: Kind, cx: &mut Cx<'_>) -> Option<Value> {
    let source = match &token.value {
        Some(value) => value_source(doc, token, kind, value, cx)?,
        None => return None,
    };
    let mapped = match crate::syntax::parse_value("value", &source) {
        Ok(value) => value,
        Err(_) => {
            cx.refuse(UNREPRESENTED_VALUE, format!("`{source}` does not read as a Desen value."), token.span);
            return None;
        }
    };
    let Some(desen) = token.meta.extensions.and_then(|e| e.get(super::export::DESEN_EXTENSION)) else {
        return Some(mapped);
    };
    let Some(text) = desen.get("value").and_then(JsonNode::as_str) else {
        cx.refuse(STRUCTURE, "`run.desen` holds `{\"value\": <Desen source>}`.", desen.span);
        return None;
    };
    let Ok(run) = crate::syntax::parse_value("value", text) else {
        cx.refuse(STRUCTURE, format!("`{text}` is not a Desen value."), desen.span);
        return None;
    };
    if !says_the_same(doc, token, kind, &run, &mapped, cx) {
        let message = format!(
            "`run.desen` `{text}` does not say what the `$value` says (`{source}`); one of them is stale."
        );
        let mut finding = Finding::new(super::VALUE, message, desen.span);
        if let Some(format::Raw::Value(node)) = &token.raw {
            finding.related.push(("The `$value`.".to_string(), node.span));
        }
        cx.findings.push(finding);
        return None;
    }
    Some(run)
}

/// Whether a `run.desen` value says what the token's mapped `$value` says:
/// equal, or written through the table as an export writes it (a named
/// easing as its cubic Bézier) and read back, equal.
fn says_the_same(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    kind: Kind,
    run: &Value,
    mapped: &Value,
    cx: &Cx<'_>,
) -> bool {
    let normal =
        |a: &Value| cx.shadow_indices.get(&super::shadow::key(doc)).and_then(|index| index.canonical(a));
    let same = |a: &Value| normal(a).is_some_and(|a| Some(a) == normal(mapped));
    if same(run) {
        return true;
    }
    if super::shadow::has_reference(run) {
        return false;
    }
    let Some(ty) = token.ty else { return false };
    let Ok((json, _)) = super::export::value_json(kind, ty, run) else { return false };
    let text = json.to_text();
    let Ok(node) = format::parse(&text) else { return false };
    let mut decoded = super::Decoded::default();
    let Some(value) = format::decode(ty, &node, &mut decoded) else { return false };
    let mut scratch = Cx {
        families: cx.families,
        shadow_lists: cx.shadow_lists,
        shadow_indices: cx.shadow_indices,
        findings: Vec::new(),
        located: Vec::new(),
    };
    let back = value_source(doc, token, kind, &value, &mut scratch)
        .and_then(|source| crate::syntax::parse_value("value", &source).ok());
    back.is_some_and(|back| same(&back))
}

fn var(path: &[String], span: Span, cx: &mut Cx<'_>) -> Option<String> {
    if path.len() < 2 || path.iter().any(|s| s == "$root") {
        cx.refuse(UNREPRESENTED_STRUCTURE, "This reference names no Desen entry.", span);
        return None;
    }
    Some(format!("var({}.{})", path[0], path[1..].join(".")))
}

fn whole_alias(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    reference: &Reference,
    cx: &mut Cx<'_>,
) -> Option<String> {
    match (token.alias.and_then(|id| doc.token(id)), reference) {
        (Some(target), _) => var(&target.path, reference.span(), cx),
        // A curly alias the file does not resolve names an entry of the
        // destination package; the read checked it and its type.
        (None, Reference::Alias { path, span }) => var(path, *span, cx),
        (None, Reference::Pointer { pointer, span }) => {
            if let Some(source) = shadow_element(doc, pointer, cx) {
                return Some(source);
            }
            cx.refuse(UNREPRESENTED_VALUE, "This reference to a part of a value has no Desen form.", *span);
            None
        }
    }
}

/// The DTCG type of an entry of the destination package, and whether its
/// value is a list, for an alias to a collection the file does not have
/// (02 §8.12 item 4): the type the package's own export writes.
fn package_token(package: &Package, path: &[String]) -> Option<(TokenType, bool)> {
    let (name, entry) = path.split_first()?;
    let collection = package.variables.get(name.as_str())?;
    let entry = entry.join(".");
    if !collection.entries.iter().any(|e| e.name == entry) {
        return None;
    }
    let type_text = lower(&collection.ty, NameContext::Package).ok()?.to_string();
    let (ty, kind) = map::export_type(collection, &type_text).ok()?;
    Some((ty, kind == Kind::Shadows))
}

/// The `var()` of a reference inside a value: one that names a whole token.
fn part_ref(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    reference: &Reference,
    cx: &mut Cx<'_>,
) -> Option<String> {
    let target = token.references.iter().find(|(r, _)| r == reference).and_then(|(_, id)| *id);
    match target.and_then(|id| doc.token(id)) {
        Some(target) => {
            let source = var(&target.path, reference.span(), cx)?;
            Some(
                if target.ty == Some(TokenType::Shadow)
                    && !target.is_list
                    && target.path.first().is_some_and(|name| cx.shadow_lists.contains(name))
                {
                    format!("{}, [0])", source.strip_suffix(')')?)
                } else {
                    source
                },
            )
        }
        None => match reference {
            Reference::Alias { path, span } => var(path, *span, cx),
            Reference::Pointer { pointer, span } => {
                if let Some(source) = shadow_element(doc, pointer, cx) {
                    return Some(source);
                }
                cx.refuse(
                    UNREPRESENTED_VALUE,
                    "This reference to a part of a value has no Desen form.",
                    *span,
                );
                None
            }
        },
    }
}

fn shadow_element(
    doc: &format::Document<'_>,
    pointer: &crate::binding::Pointer,
    cx: &mut Cx<'_>,
) -> Option<String> {
    let node = pointer.resolve(doc.root)?;
    let (path, index) = cx.shadow_indices.get(&super::shadow::key(doc))?.element(pointer)?.clone();
    let source = var(&path, node.span, cx)?;
    Some(format!("{}, [{index}])", source.strip_suffix(')')?))
}

fn part<T>(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    part: &Part<T>,
    cx: &mut Cx<'_>,
    literal: impl FnOnce(&T, &mut Cx<'_>) -> Option<String>,
) -> Option<String> {
    match part {
        Part::Literal(value) => literal(value, cx),
        Part::Reference(reference) => part_ref(doc, token, reference, cx),
    }
}

fn hex(c: Color) -> String {
    if c.a == 255 {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
    }
}

fn color_source(value: &ColorValue, cx: &mut Cx<'_>) -> Option<String> {
    match color::to_srgb8(value) {
        Ok((c, warnings)) => {
            cx.findings.extend(warnings);
            Some(hex(c))
        }
        Err(f) => {
            cx.findings.push(f);
            None
        }
    }
}

/// A literal number part; Desen keeps references to whole tokens only.
fn number_part(p: &Part<super::Located<f64>>, cx: &mut Cx<'_>) -> Option<String> {
    match p {
        Part::Literal(n) => Some(format_number(n.value)),
        Part::Reference(r) => {
            cx.refuse(UNREPRESENTED_VALUE, "A reference to a part of a value has no Desen form.", r.span());
            None
        }
    }
}

fn dimension(d: &Dimension, cx: &mut Cx<'_>) -> Option<String> {
    match &d.unit {
        Part::Literal(unit) if unit.value == DimensionUnit::Px => {}
        Part::Literal(unit) => {
            cx.refuse(
                UNREPRESENTED_VALUE,
                "A `rem` dimension has no Desen length: no base size is assumed.",
                unit.span,
            );
            return None;
        }
        Part::Reference(r) => {
            cx.refuse(UNREPRESENTED_VALUE, "A referenced unit has no Desen form.", r.span());
            return None;
        }
    }
    number_part(&d.value, cx)
}

fn font(f: &FontFamily, cx: &mut Cx<'_>) -> Option<String> {
    let Some(first) = f.families.first() else {
        cx.refuse(super::VALUE, "A font family names at least one family.", f.span);
        return None;
    };
    let Part::Literal(first) = first else {
        cx.refuse(UNREPRESENTED_VALUE, "A referenced font family has no Desen form.", f.span);
        return None;
    };
    let known = ENGINE_FAMILIES.contains(&first.value.as_str()) || cx.families.contains(&first.value);
    if !known {
        let mut available: Vec<&str> = ENGINE_FAMILIES.to_vec();
        available.extend(cx.families.iter().map(String::as_str));
        let message = format!(
            "The font family `{}` is not one of this package's families ({}).",
            first.value,
            available.join(", ")
        );
        cx.refuse(UNREPRESENTED_VALUE, message, first.span);
        return None;
    }
    if f.families.len() > 1 {
        cx.refuse(DROPPED, "Fallback font families are not kept (02 §7.6).", f.span);
    }
    Some(first.value.clone())
}

fn duration_part(d: &format::Duration, cx: &mut Cx<'_>) -> Option<String> {
    let (Part::Literal(value), Part::Literal(unit)) = (&d.value, &d.unit) else {
        cx.refuse(UNREPRESENTED_VALUE, "A referenced part of a duration has no Desen form.", d.span);
        return None;
    };
    let ms = if unit.value == DurationUnit::S { value.value * 1000.0 } else { value.value };
    Some(format!("{}ms", format_number(ms)))
}

fn shadow_source(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    s: &Shadow,
    cx: &mut Cx<'_>,
) -> Option<String> {
    let color = part(doc, token, &s.color, cx, color_source)?;
    let x = part(doc, token, &s.offset_x, cx, dimension)?;
    let y = part(doc, token, &s.offset_y, cx, dimension)?;
    let blur = part(doc, token, &s.blur, cx, dimension)?;
    let spread = part(doc, token, &s.spread, cx, dimension)?;
    let mut fields = format!("{{ color: {color}, x: {x}, y: {y}, blur: {blur}, spread: {spread}");
    if let Some(inset) = &s.inset {
        let inset = part(doc, token, inset, cx, |b, _| Some(b.value.to_string()))?;
        fields.push_str(&format!(", inset: {inset}"));
    }
    fields.push_str(" }");
    Some(fields)
}

/// The Desen source of a decoded `$value` of a collection of `kind`.
fn value_source(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    kind: Kind,
    value: &Dtcg,
    cx: &mut Cx<'_>,
) -> Option<String> {
    match value {
        Dtcg::Alias(r) => {
            let source = whole_alias(doc, token, r, cx)?;
            let target =
                token.alias.and_then(|id| doc.token(id)).and_then(|t| t.path.first()).or_else(|| match r {
                    Reference::Alias { path, .. } => path.first(),
                    _ => None,
                });
            Some(if kind == Kind::Shadows && !target.is_some_and(|name| cx.shadow_lists.contains(name)) {
                format!("[{source}]")
            } else {
                source
            })
        }
        Dtcg::Color(c) => color_source(c, cx),
        Dtcg::Dimension(d) => dimension(d, cx),
        Dtcg::FontFamily(f) => font(f, cx),
        Dtcg::FontWeight(w) => Some(format_number(w.weight)),
        Dtcg::Duration(d) => duration_part(d, cx),
        Dtcg::CubicBezier(b) => bezier(b, cx),
        Dtcg::Number(n) => Some(format_number(n.value)),
        Dtcg::StrokeStyle(StrokeStyle::Keyword(k)) if matches!(k.value, "solid" | "dashed" | "dotted") => {
            Some(k.value.to_string())
        }
        Dtcg::StrokeStyle(StrokeStyle::Keyword(k)) => {
            cx.refuse(
                UNREPRESENTED_VALUE,
                format!("The stroke style `{}` has no Desen form.", k.value),
                k.span,
            );
            None
        }
        Dtcg::StrokeStyle(StrokeStyle::Dashes { span, .. }) => {
            cx.refuse(UNREPRESENTED_VALUE, "A dash-array stroke style has no Desen form.", *span);
            None
        }
        Dtcg::Border(b) => {
            let width = part(doc, token, &b.width, cx, dimension)?;
            let color = part(doc, token, &b.color, cx, color_source)?;
            let style = part(doc, token, &b.style, cx, |s, cx| match s {
                StrokeStyle::Keyword(k) if matches!(k.value, "solid" | "dashed" | "dotted") => {
                    Some(k.value.to_string())
                }
                _ => {
                    cx.refuse(UNREPRESENTED_VALUE, "This border style has no Desen form.", b.span);
                    None
                }
            })?;
            Some(format!("{{ width: {width}, color: {color}, style: {style} }}"))
        }
        Dtcg::Transition(t) => {
            let duration = part(doc, token, &t.duration, cx, duration_part)?;
            let delay = part(doc, token, &t.delay, cx, duration_part)?;
            let easing = part(doc, token, &t.timing_function, cx, bezier)?;
            Some(format!("{{ duration: {duration}, delay: {delay}, easing: {easing} }}"))
        }
        Dtcg::Shadow(Shadows::One(s)) => {
            let one = shadow_source(doc, token, s, cx)?;
            Some(if kind == Kind::Shadows { format!("[{one}]") } else { one })
        }
        Dtcg::Shadow(Shadows::List(items)) => {
            let items: Vec<String> = items
                .iter()
                .map(|item| part(doc, token, item, cx, |s, cx| shadow_source(doc, token, s, cx)))
                .collect::<Option<_>>()?;
            Some(format!("[{}]", items.join(", ")))
        }
        Dtcg::Gradient(stops) => {
            let mut items = Vec::new();
            for stop in stops {
                let item = part(doc, token, stop, cx, |s, cx| {
                    let color = part(doc, token, &s.color, cx, color_source)?;
                    let at = match &s.position {
                        Part::Literal(p) => {
                            let clamped = s.clamped_position().unwrap_or(p.value);
                            if clamped != p.value {
                                cx.refuse(
                                    DROPPED,
                                    "A stop position outside 0..1 is clamped (Format §9.7).",
                                    p.span,
                                );
                            }
                            format_number(clamped)
                        }
                        Part::Reference(r) => part_ref(doc, token, r, cx)?,
                    };
                    Some(format!("{{ at: {at}, color: {color} }}"))
                })?;
                items.push(item);
            }
            Some(format!("[{}]", items.join(", ")))
        }
        Dtcg::Typography(t) => typography(doc, token, t, cx),
    }
}

fn typography(
    doc: &format::Document<'_>,
    token: &Token<'_>,
    t: &Typography,
    cx: &mut Cx<'_>,
) -> Option<String> {
    let font = part(doc, token, &t.font_family, cx, font)?;
    let size = part(doc, token, &t.font_size, cx, dimension)?;
    let weight = part(doc, token, &t.font_weight, cx, |w, _| Some(format_number(w.weight)))?;
    let line_height = part(doc, token, &t.line_height, cx, |n, _| Some(format_number(n.value)))?;
    // `letterSpacing` is the px length `tracking`; `rem` is refused.
    let tracking = part(doc, token, &t.letter_spacing, cx, dimension)?;
    Some(format!(
        "{{ font: {font}, weight: {weight}, size: {size}, line-height: {line_height}, tracking: {tracking} }}"
    ))
}

/// A cubic Bézier as a `desen::Easing` record.
fn bezier(b: &format::CubicBezier, cx: &mut Cx<'_>) -> Option<String> {
    let p: Vec<String> = b.points.iter().map(|p| number_part(p, cx)).collect::<Option<_>>()?;
    Some(format!("{{ x1: {}, y1: {}, x2: {}, y2: {} }}", p[0], p[1], p[2], p[3]))
}

// ---- Commands ----

fn identity(collection: &str, part: &str) -> String {
    if part.is_empty() {
        format!("variables/{collection}.dsn#{collection}")
    } else {
        format!("variables/{collection}.dsn#{collection}/{part}")
    }
}

fn set(target: String, value: Value) -> Value {
    command_value(&Command::SetDeclaration(target, value))
}

fn canonical(value: &Value) -> Option<String> {
    crate::syntax::format_value("value", value, true)
}

fn commands(package: &Package, planned: &[Planned], out: &mut Out) -> (Vec<Value>, Vec<Summary>) {
    let mut commands = Vec::new();
    let mut summary = Vec::new();
    for p in planned {
        let existing = package.variables.get(&p.name);
        let mut s = Summary { name: p.name.clone(), created: existing.is_none(), added: 0, changed: 0 };
        let base = |part: &str| identity(&p.name, part);
        let Ok(ty) = crate::syntax::parse_type(p.type_source) else {
            out.error(UNREPRESENTED_STRUCTURE, format!("`{}` is not a type.", p.type_source));
            continue;
        };
        match existing {
            None => {
                commands.push(command_value(&Command::CreateTyped(
                    CreateKind::Collection,
                    p.name.clone(),
                    ty.clone(),
                )));
                if crate::editor::zero_entry(package, &ty).is_some()
                    && !p.entries.iter().any(|e| e.path == "entry-1")
                {
                    commands.push(command_value(&Command::RemoveDeclaration(base("entry:entry-1"))));
                }
                if let Some((axis, modes)) = &p.axis {
                    commands.push(set(base("axis"), axis_value(axis, modes)));
                }
                if is_weight(p) {
                    let scope = crate::syntax::parse_value(
                        "value",
                        &format!("{{ strict: false, paths: [{WEIGHT_PATH}] }}"),
                    );
                    if let Ok(scope) = scope {
                        commands.push(set(base("scope"), scope));
                    }
                }
            }
            Some(c) => {
                if !same_type(c, &ty) {
                    out.error(
                        CONFLICT,
                        format!(
                            "The collection `{}` has another type than the imported `{}`.",
                            p.name, p.type_source
                        ),
                    );
                    continue;
                }
                match (&c.axis, &p.axis) {
                    (None, Some((axis, modes))) => commands.push(set(base("axis"), axis_value(axis, modes))),
                    (Some(a), Some((axis, modes))) if a.name != *axis || a.modes != *modes => {
                        out.error(
                            CONFLICT,
                            format!(
                                "The collection `{}` has another axis than the imported `{axis}`.",
                                p.name
                            ),
                        );
                        continue;
                    }
                    _ => {}
                }
            }
        }
        for (key, value) in &p.meta {
            let current = existing.and_then(|c| meta_value(&c.meta, key));
            if current.as_ref().and_then(canonical) != canonical(value) {
                commands.push(set(base(key), value.clone()));
            }
        }
        for (path, meta) in &p.groups {
            let current = existing.and_then(|c| c.groups.iter().find(|g| &g.path == path));
            for (key, value) in meta {
                if current.and_then(|g| meta_value(&g.meta, key)).as_ref().and_then(canonical)
                    != canonical(value)
                {
                    commands.push(set(base(&format!("group:{path}/{key}")), value.clone()));
                }
            }
        }
        for e in &p.entries {
            let target = base(&format!("entry:{}", e.path));
            let current = existing.and_then(|c| c.entries.iter().find(|x| x.name == e.path));
            match (&e.modes, current) {
                (None, Some(x)) if x.modes.is_some() => {
                    out.error(
                        CONFLICT,
                        format!("A single value of `{}.{}` would collapse its modes.", p.name, e.path),
                    );
                    continue;
                }
                (None, Some(x)) => {
                    if canonical(&x.value) != canonical(&e.value) {
                        commands.push(set(target.clone(), e.value.clone()));
                        s.changed += 1;
                    }
                }
                (None, None) => {
                    commands.push(set(target.clone(), e.value.clone()));
                    s.added += 1;
                }
                (Some(lines), current) => {
                    let mut changed = false;
                    if current.is_none() {
                        let first = lines.first().map_or(&e.value, |(_, v)| v);
                        commands.push(set(target.clone(), first.clone()));
                        s.added += 1;
                    }
                    for (mode, value) in lines {
                        let now = current
                            .and_then(|x| x.modes.as_ref())
                            .and_then(|m| m.iter().find(|l| &l.mode == mode));
                        if now.map(|l| canonical(&l.value)) != Some(canonical(value)) {
                            commands.push(set(format!("{target}/mode:{mode}"), value.clone()));
                            changed = true;
                        }
                    }
                    if changed && current.is_some() {
                        s.changed += 1;
                    }
                }
            }
            for (key, value) in &e.meta {
                if current.and_then(|x| meta_value(&x.meta, key)).as_ref().and_then(canonical)
                    != canonical(value)
                {
                    commands.push(set(format!("{target}/{key}"), value.clone()));
                }
            }
        }
        summary.push(s);
    }
    (commands, summary)
}

/// A new fontWeight collection is scoped to the weight path (readers.json
/// §3), so its export writes `fontWeight` again.
fn is_weight(p: &Planned) -> bool {
    p.dtcg == TokenType::FontWeight
}

fn axis_value(axis: &str, modes: &[String]) -> Value {
    let mut record = Record::new();
    record.insert(Rc::from("name"), Value::symbol(axis));
    record.insert(Rc::from("modes"), Value::list(modes.iter().map(|m| Value::symbol(m)).collect()));
    Value::record(record)
}

fn meta_value(meta: &crate::syntax::document::TokenMeta, key: &str) -> Option<Value> {
    match key {
        "description" => meta.description.as_ref().map(|m| m.value.clone()),
        "deprecated" => meta.deprecated.as_ref().map(|m| m.value.clone()),
        _ => {
            let wanted = key.strip_prefix("extension:")?;
            meta.extensions
                .iter()
                .find(|(k, _)| crate::syntax::identity::escape(k) == wanted)
                .map(|(_, m)| m.value.clone())
        }
    }
}

fn same_type(collection: &Collection, ty: &Value) -> bool {
    let a = lower(&collection.ty, NameContext::Package).map(|t| t.to_string());
    let b = lower(ty, NameContext::Package).map(|t| t.to_string());
    matches!((a, b), (Ok(a), Ok(b)) if a == b)
}
