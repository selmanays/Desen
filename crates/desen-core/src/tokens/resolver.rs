//! The DTCG Resolver (2025.10): a resolver document read into its sets,
//! modifiers and resolution order (§4), and the inputs of one resolution
//! checked and turned into the sources it merges, in order (§5, §6.1,
//! §6.2).
//!
//! [`read`] reports every finding of the document at once (D4605; a
//! modifier with one context is the D4611 warning, since §4.1.5.1 says
//! tools SHOULD, not MUST, refuse it). A `$ref` is a same-document RFC 6901
//! pointer or a relative file path without `..`; this module only names a
//! file, and the caller supplies it, so a URL or an absolute path is
//! refused rather than fetched (§4.2 makes other URI types optional).
//! Merging the token documents of a resolution is the caller's: the last
//! occurrence of a token wins (§6.2), and the sibling members of a `$ref`
//! object replace the same-named members of what it names, shallowly
//! (§4.2.2).

use std::collections::{BTreeMap, BTreeSet};

use super::{DROPPED, Finding, Located, RESOLVER, ref_pointer, repeated_names};
use crate::base::json::Span;
use crate::binding::Pointer;
use crate::binding::tree::{JsonKind, JsonMember, JsonNode};

/// The one `version` of this report (§4.1.2).
pub const VERSION: &str = "2025.10";

/// Where a set or modifier of [`Resolver`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The root `sets` or `modifiers` map.
    Root,
    /// Written inside `resolutionOrder` (§4.1.6.1).
    Inline,
    /// A `resolutionOrder` reference with sibling members: the root set or
    /// modifier at this index, with those members replacing its own.
    Override(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Set<'j> {
    pub name: Located<String>,
    pub description: Option<Located<String>>,
    /// In merge order (§4.1.4).
    pub sources: Vec<Source<'j>>,
    pub extensions: Option<&'j JsonNode>,
    pub span: Span,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Modifier<'j> {
    pub name: Located<String>,
    pub description: Option<Located<String>>,
    /// In document order; never empty.
    pub contexts: Vec<Context<'j>>,
    /// A context name of `contexts`.
    pub default: Option<Located<String>>,
    pub extensions: Option<&'j JsonNode>,
    pub span: Span,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Context<'j> {
    pub name: Located<String>,
    pub sources: Vec<Source<'j>>,
}

/// A source of tokens (§4.1.4, §4.1.5.1).
#[derive(Debug, Clone, PartialEq)]
pub enum Source<'j> {
    /// Token content written in place: a Format document.
    Inline(&'j JsonNode),
    /// Token content elsewhere in this document, as written there.
    Local { pointer: Pointer, target: &'j JsonNode, overrides: Vec<&'j JsonMember>, span: Span },
    /// A token file beside the resolver, by relative path, and a pointer
    /// into it when the reference has a fragment.
    File { path: Located<String>, pointer: Option<Pointer>, overrides: Vec<&'j JsonMember>, span: Span },
}

/// A step of the resolution order: an index into `sets` or `modifiers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Set(usize),
    Modifier(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolver<'j> {
    pub root: &'j JsonNode,
    pub name: Option<Located<String>>,
    pub description: Option<Located<String>>,
    /// `$schema`, kept and not read (§4.4); `$defs` is ignored (§4.5).
    pub schema: Option<Located<String>>,
    pub sets: Vec<Set<'j>>,
    pub modifiers: Vec<Modifier<'j>>,
    pub order: Vec<Step>,
}

/// A read resolver document and every finding about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Read<'j> {
    pub resolver: Resolver<'j>,
    pub findings: Vec<Finding>,
}

impl Read<'_> {
    pub fn is_valid(&self) -> bool {
        !self.findings.iter().any(Finding::is_error)
    }
}

/// The chosen context of every modifier, by name: one resolution (§5).
pub type Selection = BTreeMap<String, String>;

/// Reads a parsed resolver document (parse it with [`super::format::parse`],
/// which gives D4601).
pub fn read(root: &JsonNode) -> Read<'_> {
    let mut findings = Vec::new();
    repeated_names(root, &mut findings);
    let mut reader = Reader {
        root,
        findings,
        resolver: Resolver {
            root,
            name: None,
            description: None,
            schema: None,
            sets: Vec::new(),
            modifiers: Vec::new(),
            order: Vec::new(),
        },
    };
    reader.document();
    let Reader { resolver, findings, .. } = reader;
    Read { resolver, findings }
}

struct Reader<'j> {
    root: &'j JsonNode,
    resolver: Resolver<'j>,
    findings: Vec<Finding>,
}

impl<'j> Reader<'j> {
    fn refuse(&mut self, message: impl Into<String>, span: Span) {
        self.findings.push(Finding::new(RESOLVER, message, span));
    }

    fn text(&mut self, node: &JsonNode, what: &str) -> Option<Located<String>> {
        match &node.kind {
            JsonKind::String(text) => Some(Located { value: text.clone(), span: node.span }),
            _ => {
                self.refuse(format!("`{what}` is a text."), node.span);
                None
            }
        }
    }

    fn document(&mut self) {
        let root = self.root;
        let Some(members) = root.members() else {
            self.refuse("A resolver document is a JSON object (§4.1).", root.span);
            return;
        };
        for member in members {
            let value = &member.value;
            match member.name.as_str() {
                "version" => match value.as_str() {
                    Some(VERSION) => {}
                    _ => self.refuse(format!("`version` is \"{VERSION}\" (§4.1.2)."), value.span),
                },
                "name" => self.resolver.name = self.text(value, "name"),
                "description" => self.resolver.description = self.text(value, "description"),
                "$schema" => self.resolver.schema = self.text(value, "$schema"),
                "$defs" | "sets" | "modifiers" | "resolutionOrder" => {}
                name => self.refuse(
                    format!("`{name}` is not a property of a resolver document (§4.1)."),
                    member.name_span,
                ),
            }
        }
        if root.get("version").is_none() {
            self.refuse(format!("A resolver document has `version`: \"{VERSION}\" (§4.1.2)."), root.span);
        }
        // Root sets and modifiers first, so references into them resolve
        // whatever their order in the text.
        if let Some(sets) = root.get("sets") {
            match sets.members() {
                Some(members) => {
                    for member in members {
                        if let Some(set) = self.set(member, Origin::Root) {
                            self.resolver.sets.push(set);
                        }
                    }
                }
                None => self.refuse("`sets` is an object of named sets (§4.1.4).", sets.span),
            }
        }
        if let Some(modifiers) = root.get("modifiers") {
            match modifiers.members() {
                Some(members) => {
                    for member in members {
                        if let Some(modifier) = self.modifier(member, Origin::Root) {
                            self.resolver.modifiers.push(modifier);
                        }
                    }
                }
                None => self.refuse("`modifiers` is an object of named modifiers (§4.1.5).", modifiers.span),
            }
        }
        match root.get("resolutionOrder").map(|order| (order, order.items())) {
            Some((_, Some(items))) => self.order(items),
            Some((order, None)) => self.refuse("`resolutionOrder` is a list (§4.1.6).", order.span),
            None => self.refuse("A resolver document has `resolutionOrder` (§4.1.6).", root.span),
        }
        self.modifier_names();
    }

    /// Reads a set from its object's members: `sources`, and optional
    /// `description` and `$extensions`; `extra` names the members an
    /// inline item also has.
    fn set_members(
        &mut self,
        name: Located<String>,
        members: &[&'j JsonMember],
        span: Span,
        origin: Origin,
        extra: &[&str],
    ) -> Option<Set<'j>> {
        let mut set = Set { name, description: None, sources: Vec::new(), extensions: None, span, origin };
        let mut has_sources = false;
        for member in members {
            let value = &member.value;
            match member.name.as_str() {
                "sources" => {
                    has_sources = true;
                    set.sources = self.sources(value);
                }
                "description" => set.description = self.text(value, "description"),
                "$extensions" => set.extensions = self.extensions(value),
                name if extra.contains(&name) => {}
                name => {
                    self.refuse(format!("`{name}` is not a property of a set (§4.1.4)."), member.name_span)
                }
            }
        }
        if !has_sources {
            self.refuse(format!("The set `{}` has `sources` (§4.1.4).", set.name.value), span);
            return None;
        }
        Some(set)
    }

    fn modifier_members(
        &mut self,
        name: Located<String>,
        members: &[&'j JsonMember],
        span: Span,
        origin: Origin,
        extra: &[&str],
    ) -> Option<Modifier<'j>> {
        let mut modifier = Modifier {
            name,
            description: None,
            contexts: Vec::new(),
            default: None,
            extensions: None,
            span,
            origin,
        };
        let mut contexts_node = None;
        for member in members {
            let value = &member.value;
            match member.name.as_str() {
                "contexts" => contexts_node = Some(value),
                "default" => modifier.default = self.text(value, "default"),
                "description" => modifier.description = self.text(value, "description"),
                "$extensions" => modifier.extensions = self.extensions(value),
                name if extra.contains(&name) => {}
                name => self
                    .refuse(format!("`{name}` is not a property of a modifier (§4.1.5)."), member.name_span),
            }
        }
        let label = modifier.name.value.clone();
        let Some(contexts) = contexts_node else {
            self.refuse(format!("The modifier `{label}` has `contexts` (§4.1.5.1)."), span);
            return None;
        };
        let Some(entries) = contexts.members() else {
            self.refuse("`contexts` is an object from context name to sources (§4.1.5.1).", contexts.span);
            return None;
        };
        for entry in entries {
            match entry.value.items() {
                Some(_) => {
                    let sources = self.sources(&entry.value);
                    let name = Located { value: entry.name.clone(), span: entry.name_span };
                    modifier.contexts.push(Context { name, sources });
                }
                None => self.refuse("A context is a list of sources (§4.1.5.1).", entry.value.span),
            }
        }
        match entries.len() {
            0 => {
                self.refuse(format!("The modifier `{label}` has no context (§4.1.5.1)."), contexts.span);
                return None;
            }
            1 => self.findings.push(Finding::new(
                DROPPED,
                format!("The modifier `{label}` has one context, so it chooses nothing (§4.1.5.1)."),
                contexts.span,
            )),
            _ => {}
        }
        if let Some(default) = &modifier.default
            && !modifier.contexts.iter().any(|context| context.name.value == default.value)
        {
            let message =
                format!("`default` \"{}\" is not a context of `{label}` (§4.1.5.3).", default.value);
            self.refuse(message, default.span);
            return None;
        }
        Some(modifier)
    }

    fn extensions(&mut self, value: &'j JsonNode) -> Option<&'j JsonNode> {
        if value.members().is_some() {
            return Some(value);
        }
        self.refuse("`$extensions` is an object of vendor data (§4.3).", value.span);
        None
    }

    fn set(&mut self, member: &'j JsonMember, origin: Origin) -> Option<Set<'j>> {
        let name = Located { value: member.name.clone(), span: member.name_span };
        let Some(members) = member.value.members() else {
            self.refuse(format!("The set `{}` is an object.", member.name), member.value.span);
            return None;
        };
        let members: Vec<&JsonMember> = members.iter().collect();
        self.set_members(name, &members, member.value.span, origin, &[])
    }

    fn modifier(&mut self, member: &'j JsonMember, origin: Origin) -> Option<Modifier<'j>> {
        let name = Located { value: member.name.clone(), span: member.name_span };
        let Some(members) = member.value.members() else {
            self.refuse(format!("The modifier `{}` is an object.", member.name), member.value.span);
            return None;
        };
        let members: Vec<&JsonMember> = members.iter().collect();
        self.modifier_members(name, &members, member.value.span, origin, &[])
    }

    /// The resolution order: references to root sets and modifiers, with
    /// any sibling members as overrides, and inline items with `type` and
    /// a `name` unique among them (§4.1.6).
    fn order(&mut self, items: &'j [JsonNode]) {
        let mut inline_names = BTreeSet::new();
        for item in items {
            let Some(members) = item.members() else {
                self.refuse(
                    "A resolution order item is a `$ref` object, a set or a modifier (§4.1.6).",
                    item.span,
                );
                continue;
            };
            if let Some(reference) = item.get("$ref") {
                let overrides: Vec<&JsonMember> = members.iter().filter(|m| m.name != "$ref").collect();
                if let Some(step) = self.order_reference(reference, &overrides) {
                    self.resolver.order.push(step);
                }
                continue;
            }
            let kind = item.get("type").and_then(JsonNode::as_str);
            let name = item
                .get("name")
                .and_then(|n| n.as_str().map(|text| Located { value: text.to_string(), span: n.span }));
            let (Some(kind), Some(name)) = (kind, name) else {
                self.refuse("An inline set or modifier has `type` and `name` (§4.1.6.1).", item.span);
                continue;
            };
            if !inline_names.insert(name.value.clone()) {
                self.refuse(
                    format!("`{}` names two items of the resolution order (§4.1.6.1).", name.value),
                    name.span,
                );
                continue;
            }
            let members: Vec<&JsonMember> = members.iter().collect();
            let extra = ["type", "name"];
            match kind {
                "set" => {
                    if let Some(set) = self.set_members(name, &members, item.span, Origin::Inline, &extra) {
                        self.resolver.order.push(Step::Set(self.resolver.sets.len()));
                        self.resolver.sets.push(set);
                    }
                }
                "modifier" => {
                    if let Some(modifier) =
                        self.modifier_members(name, &members, item.span, Origin::Inline, &extra)
                    {
                        self.resolver.order.push(Step::Modifier(self.resolver.modifiers.len()));
                        self.resolver.modifiers.push(modifier);
                    }
                }
                _ => self.refuse("`type` is \"set\" or \"modifier\" (§4.1.6.1).", item.span),
            }
        }
    }

    /// A resolution order `$ref`: `#/sets/x` or `#/modifiers/y` exactly.
    fn order_reference(&mut self, reference: &'j JsonNode, overrides: &[&'j JsonMember]) -> Option<Step> {
        let Some(text) = reference.as_str() else {
            self.refuse("`$ref` is a text.", reference.span);
            return None;
        };
        let target = match ref_pointer(text).ok().and_then(|pointer| pointer.resolve(self.root)) {
            Some(target) => target,
            None => {
                self.refuse(format!("`{text}` names nothing in this document (§4.2.1)."), reference.span);
                return None;
            }
        };
        let set = self.resolver.sets.iter().position(|s| s.origin == Origin::Root && s.span == target.span);
        let modifier =
            self.resolver.modifiers.iter().position(|m| m.origin == Origin::Root && m.span == target.span);
        let step = match (set, modifier) {
            (Some(index), _) => Step::Set(index),
            (None, Some(index)) => Step::Modifier(index),
            (None, None) => {
                self.refuse(format!("`{text}` names neither a set nor a modifier (§4.1.6)."), reference.span);
                return None;
            }
        };
        if overrides.is_empty() {
            return Some(step);
        }
        // Sibling members replace the target's own, shallowly (§4.2.2).
        let mut members: Vec<&JsonMember> = target
            .members()
            .unwrap_or_default()
            .iter()
            .filter(|m| !overrides.iter().any(|o| o.name == m.name))
            .collect();
        members.extend(overrides.iter().copied());
        match step {
            Step::Set(index) => {
                let name = self.resolver.sets.get(index)?.name.clone();
                let set = self.set_members(name, &members, target.span, Origin::Override(index), &[])?;
                self.resolver.sets.push(set);
                Some(Step::Set(self.resolver.sets.len() - 1))
            }
            Step::Modifier(index) => {
                let name = self.resolver.modifiers.get(index)?.name.clone();
                let modifier =
                    self.modifier_members(name, &members, target.span, Origin::Override(index), &[])?;
                self.resolver.modifiers.push(modifier);
                Some(Step::Modifier(self.resolver.modifiers.len() - 1))
            }
        }
    }

    /// A list of sources: token content, or `$ref` objects (§4.1.4).
    fn sources(&mut self, node: &'j JsonNode) -> Vec<Source<'j>> {
        let Some(items) = node.items() else {
            self.refuse("`sources` is a list (§4.1.4).", node.span);
            return Vec::new();
        };
        let mut sources = Vec::new();
        for item in items {
            let Some(members) = item.members() else {
                self.refuse("A source is token content or a `$ref` object (§4.1.4).", item.span);
                continue;
            };
            let Some(reference) = item.get("$ref") else {
                sources.push(Source::Inline(item));
                continue;
            };
            let overrides: Vec<&JsonMember> = members.iter().filter(|m| m.name != "$ref").collect();
            if let Some(source) = self.source_reference(item, reference, overrides) {
                sources.push(source);
            }
        }
        sources
    }

    fn source_reference(
        &mut self,
        item: &'j JsonNode,
        reference: &'j JsonNode,
        overrides: Vec<&'j JsonMember>,
    ) -> Option<Source<'j>> {
        let Some(text) = reference.as_str() else {
            self.refuse("`$ref` is a text.", reference.span);
            return None;
        };
        if text.starts_with('#') {
            let pointer = match ref_pointer(text) {
                Ok(pointer) => pointer,
                Err(message) => {
                    self.refuse(message, reference.span);
                    return None;
                }
            };
            let target = self.local_target(item, text)?;
            return Some(Source::Local { pointer, target, overrides, span: item.span });
        }
        let (path, fragment) = match text.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment)),
            None => (text, None),
        };
        let scheme = path.split_once(':').is_some_and(|(scheme, _)| {
            scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        });
        if scheme || path.starts_with('/') || path.is_empty() {
            self.refuse(
                format!("`{text}` is not a relative file path; Desen reads no URL or absolute path (§4.2)."),
                reference.span,
            );
            return None;
        }
        if path.split('/').any(|segment| segment == "..") {
            self.refuse(format!("`{text}` leaves the resolver's folder with `..`."), reference.span);
            return None;
        }
        let pointer = match fragment.map(|fragment| ref_pointer(&format!("#{fragment}"))) {
            None => None,
            Some(Ok(pointer)) => Some(pointer),
            Some(Err(message)) => {
                self.refuse(message, reference.span);
                return None;
            }
        };
        let path = Located { value: path.to_string(), span: reference.span };
        Some(Source::File { path, pointer, overrides, span: item.span })
    }

    /// The token content a same-document source pointer names, through
    /// any chain of `$ref` objects: never inside `modifiers` or
    /// `resolutionOrder` (§4.2.1), and never the reference itself or a
    /// place around it (§4.2: no cycle, no reference to a parent).
    fn local_target(&mut self, item: &'j JsonNode, text: &str) -> Option<&'j JsonNode> {
        let within = |outer: Span, inner: Span| outer.0 <= inner.0 && inner.1 <= outer.1;
        let modifiers = self.root.get("modifiers").map(|n| n.span);
        let order = self.root.get("resolutionOrder").map(|n| n.span);
        let mut visited = BTreeSet::from([item.span]);
        let mut current = text.to_string();
        loop {
            let Some(target) = ref_pointer(&current).ok().and_then(|pointer| pointer.resolve(self.root))
            else {
                self.refuse(format!("`{current}` names nothing in this document (§4.2.1)."), item.span);
                return None;
            };
            if order.is_some_and(|order| within(order, target.span)) {
                self.refuse(format!("`{current}` points into `resolutionOrder` (§4.2.1)."), item.span);
                return None;
            }
            if modifiers.is_some_and(|modifiers| within(modifiers, target.span)) {
                self.refuse(
                    format!("`{current}` names a modifier; only the resolution order does (§4.2.1)."),
                    item.span,
                );
                return None;
            }
            if within(target.span, item.span) || !visited.insert(target.span) {
                self.refuse(format!("`{text}` is circular (§4.2)."), item.span);
                return None;
            }
            match target.get("$ref").and_then(JsonNode::as_str) {
                Some(next) if next.starts_with('#') => current = next.to_string(),
                _ => return Some(target),
            }
        }
    }

    /// Two modifiers with one name would make an input ambiguous (§5).
    fn modifier_names(&mut self) {
        let mut seen = BTreeMap::new();
        let mut twice = Vec::new();
        for modifier in self.resolver.modifiers.iter().filter(|m| !matches!(m.origin, Origin::Override(_))) {
            if seen.insert(modifier.name.value.clone(), modifier.name.span).is_some() {
                twice.push((modifier.name.value.clone(), modifier.name.span));
            }
        }
        for (name, span) in twice {
            self.refuse(
                format!("Two modifiers are named `{name}`, so an input cannot choose one (§5)."),
                span,
            );
        }
    }
}

impl<'j> Resolver<'j> {
    /// The modifiers inputs choose from: each name once, overrides being
    /// the modifier they override.
    fn named_modifiers(&self) -> impl Iterator<Item = &Modifier<'j>> {
        self.modifiers.iter().filter(|m| !matches!(m.origin, Origin::Override(_)))
    }

    /// Checks the inputs of one resolution (§5, §6.1): an object from
    /// modifier name to context name, every value a text. A modifier
    /// without input takes its `default`; one with neither, an unknown
    /// modifier and an unknown context are D4605, located in the input's
    /// own text. Names match exactly: §5.1 lets a tool decide, and Desen
    /// names are case-sensitive. No input is an empty object.
    pub fn select(&self, inputs: Option<&JsonNode>) -> Result<Selection, Vec<Finding>> {
        let mut findings = Vec::new();
        let mut selection = Selection::new();
        let members = match inputs {
            None => &[][..],
            Some(node) => match node.members() {
                Some(members) => members,
                None => {
                    return Err(vec![Finding::new(
                        RESOLVER,
                        "Inputs are an object from modifier to context (§5).",
                        node.span,
                    )]);
                }
            },
        };
        for member in members {
            let Some(modifier) = self.named_modifiers().find(|m| m.name.value == member.name) else {
                let message = format!("`{}` is not a modifier of this resolver (§6.1).", member.name);
                findings.push(Finding::new(RESOLVER, message, member.name_span));
                continue;
            };
            let Some(context) = member.value.as_str() else {
                findings.push(Finding::new(RESOLVER, "An input value is a text (§5.2).", member.value.span));
                continue;
            };
            if !modifier.contexts.iter().any(|c| c.name.value == context) {
                let message = format!("\"{context}\" is not a context of `{}` (§6.1).", member.name);
                findings.push(Finding::new(RESOLVER, message, member.value.span));
                continue;
            }
            selection.insert(member.name.clone(), context.to_string());
        }
        for modifier in self.named_modifiers() {
            if members.iter().any(|m| m.name == modifier.name.value) {
                continue;
            }
            match &modifier.default {
                Some(default) => {
                    selection.insert(modifier.name.value.clone(), default.value.clone());
                }
                None => {
                    let span = inputs.map_or(modifier.name.span, |node| node.span);
                    let message = format!(
                        "The modifier `{}` has no default, so the inputs choose its context (§6.1).",
                        modifier.name.value
                    );
                    findings.push(Finding::new(RESOLVER, message, span));
                }
            }
        }
        if findings.is_empty() { Ok(selection) } else { Err(findings) }
    }

    /// The sources of one resolution in merge order (§6.2): each set's
    /// sources, and for each modifier the sources of its chosen context,
    /// as the resolution order lists them.
    pub fn sources(&self, selection: &Selection) -> Vec<&Source<'j>> {
        let mut out = Vec::new();
        for step in &self.order {
            match *step {
                Step::Set(index) => {
                    out.extend(self.sets.get(index).into_iter().flat_map(|set| set.sources.iter()))
                }
                Step::Modifier(index) => {
                    let Some(modifier) = self.modifiers.get(index) else { continue };
                    let Some(chosen) = selection.get(&modifier.name.value) else { continue };
                    let context = modifier.contexts.iter().find(|c| &c.name.value == chosen);
                    out.extend(context.into_iter().flat_map(|c| c.sources.iter()));
                }
            }
        }
        out
    }
}
