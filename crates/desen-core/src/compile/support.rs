//! What this engine build runs. Language 1 is larger than the build: a
//! package whose own code uses a construct the build does not implement is
//! rejected while it compiles (09 §7.3 item 5), with an R7403 at each use,
//! so the runtime and the evaluator never meet one. `desen check` reports
//! the same uses (09 §11, `Program::unimplemented`). A design's values in
//! the editor are data (`any`) and never compiled, so they are not held to
//! this.
//!
//! The constructs, from what the runtime and the evaluator carry:
//! - the actions `scroll`, overlay `open`, `close`, deferred `copy`,
//!   unimplemented system `invoke` requests and the timers
//!   (`runtime::actions` runs the others);
//! - navigation transitions other than literal `instant`;
//! - the manifest item `uses` when no resolved folders were supplied;
//! - the calls `eval::unimplemented_call` names.
//!
//! Uses are located like check diagnostics, on the canonical text of the
//! normal form (10 §2.2 item 3); a use in a key's own arguments (a
//! `logic.when` test) is placed on the key. `structure.example` is left
//! out: this engine never evaluates it.

use std::cell::OnceCell;

use super::{CaptureTarget, HandlerKind, handler_kind};
use crate::check::locate::{TextMap, member_identity, thing_identity};
use crate::diag::{Diagnostic, Location, sort_and_dedup};
use crate::eval::{EvalError, unimplemented_call};
use crate::syntax::document::{File, Member, Package, ThingTree};
use crate::syntax::node::{MatchSubject, Node};
use crate::syntax::normal::{for_each_child, normalize_package};
use crate::syntax::{SpanKind, format_file_spans};
use crate::value::Value;

/// Every use in `package` of a construct this engine build does not
/// implement, as an R7403 in its file, sorted (10 §2.5).
pub(crate) fn unimplemented(package: &Package) -> Vec<Diagnostic> {
    if let Some(prepared) = crate::check::prepared_check(package) {
        return unimplemented_with_statics(&prepared.checked.normal, Some(prepared.checked.typing.statics()));
    }
    unimplemented_with_statics(package, None)
}

pub(crate) fn unimplemented_with_statics(
    package: &Package,
    provided: Option<&crate::eval::Statics>,
) -> Vec<Diagnostic> {
    unimplemented_resolved(package, provided, false)
}

pub(super) fn unimplemented_resolved(
    package: &Package,
    provided: Option<&crate::eval::Statics>,
    resolved: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if !resolved && package.manifest.uses.is_some() {
        // The printer gives the `uses` item no place, as for D6107.
        out.push(diagnostic("The manifest item `uses`").in_file("package.dsn"));
    }
    let empty = TextMap::empty();
    let support = Support { package, provided, statics: OnceCell::new() };
    let mut found = Vec::new();
    for (path, tree) in thing_files(package) {
        things(&path, tree, &empty, &support, &mut found);
    }
    if !found.is_empty() {
        // Locate the uses on the normal form, as `check` does.
        let normal = normalize_package(package);
        let support = Support { package: &normal, provided: None, statics: OnceCell::new() };
        for (name, page) in &normal.pages {
            let path = format!("pages/{name}.dsn");
            let file = File::Page(page.clone());
            let File::Page(page) = &file else { continue };
            let text = format_file_spans(&file)
                .map_or_else(TextMap::empty, |(text, spans)| TextMap::new(text, spans));
            for tree in &page.trees {
                things(&path, tree, &text, &support, &mut out);
            }
        }
        for (name, tree) in &normal.templates {
            let path = format!("templates/{name}.dsn");
            let file = File::Thing(tree.clone());
            let File::Thing(tree) = &file else { continue };
            let text = format_file_spans(&file)
                .map_or_else(TextMap::empty, |(text, spans)| TextMap::new(text, spans));
            things(&path, tree, &text, &support, &mut out);
        }
    }
    sort_and_dedup(&mut out);
    out
}

impl super::Program {
    /// Native runtime support analysis with actual source folders. Bare
    /// unimplemented(Package) deliberately retains its context-free rule.
    pub fn unimplemented_folder(folder: &crate::syntax::folder::Folder) -> Vec<Diagnostic> {
        let context = crate::check::Context::from_folder(folder);
        let typing = crate::check::type_package_in(&folder.package, &context);
        let mut out = unimplemented_resolved(&folder.package, Some(typing.statics()), true);
        for (alias, package) in crate::runtime::library_sources::dependency_packages(folder) {
            let typing = context.at_path(&alias).map_or_else(
                || crate::check::type_package(&package),
                |context| crate::check::type_package_in(&package, context),
            );
            let prefix = alias.split('/').map(|part| format!("packages/{part}/")).collect::<String>();
            out.extend(unimplemented_resolved(&package, Some(typing.statics()), true).into_iter().map(
                |mut diagnostic| {
                    if !diagnostic.file.is_empty() {
                        diagnostic.file = format!("{prefix}{}", diagnostic.file);
                    }
                    diagnostic.identity = diagnostic.identity.map(|identity| format!("{prefix}{identity}"));
                    for related in &mut diagnostic.related {
                        if !related.file.is_empty() {
                            related.file = format!("{prefix}{}", related.file);
                        }
                        related.identity =
                            related.identity.take().map(|identity| format!("{prefix}{identity}"));
                    }
                    diagnostic
                },
            ));
        }
        sort_and_dedup(&mut out);
        out
    }

    /// Every use in `package`'s own code of a construct this engine build
    /// does not implement, as an R7403 in its file, sorted (10 §2.5): what
    /// `Program::new` refuses the package for. The walk reads the document
    /// only, so a package with check errors has its uses too.
    pub fn unimplemented(package: &Package) -> Vec<Diagnostic> {
        unimplemented(package)
    }
}

fn diagnostic(construct: &str) -> Diagnostic {
    let error = EvalError::not_implemented(construct);
    Diagnostic::new(error.code, error.message)
}

fn thing_files(package: &Package) -> impl Iterator<Item = (String, &ThingTree)> {
    package.source_trees()
}

struct Support<'p> {
    package: &'p Package,
    provided: Option<&'p crate::eval::Statics>,
    statics: OnceCell<crate::eval::Statics>,
}

impl Support<'_> {
    fn copy_handle(&self, node: &Node) -> bool {
        self.provided
            .unwrap_or_else(|| {
                self.statics.get_or_init(|| crate::check::type_package(self.package).into_statics())
            })
            .get(node)
            .is_some_and(|fact| fact.copy_handle)
    }
}

fn things(file: &str, tree: &ThingTree, text: &TextMap, support: &Support<'_>, out: &mut Vec<Diagnostic>) {
    // Pre-order with an explicit stack, as the program's lowering walks.
    let mut stack = vec![(tree.root, Vec::new())];
    while let Some((id, parent_path)) = stack.pop() {
        let Some(thing) = tree.get(id) else { continue };
        let mut path: Vec<&str> = parent_path;
        path.push(&thing.name);
        if id == tree.root && thing.property("navigation.route").is_some() && !instant(tree) {
            out.push(
                diagnostic("Navigation with a transition other than literal `instant`")
                    .in_file(file)
                    .with_identity(member_identity(&thing_identity(file, &path), "navigation.route")),
            );
        }
        let members = thing.arguments.iter().map(|(name, member)| (name.as_str(), member, false));
        let lines = thing.properties.iter().map(|(key, member)| (key.as_str(), member, true));
        for (key, member, property) in members.chain(lines) {
            let mut finder = Finder {
                text,
                support,
                key: text.find(SpanKind::Key, member),
                instant: back_instant(tree, support.package),
                found: Vec::new(),
            };
            if property {
                finder.property(key, member);
            } else {
                finder.value(&member.value, false);
            }
            if finder.found.is_empty() {
                continue;
            }
            let identity = member_identity(&thing_identity(file, &path), key);
            for (location, construct) in finder.found {
                let mut d = diagnostic(&construct).in_file(file).with_identity(identity.clone());
                if let Some(location) = location {
                    d = d.at(location);
                }
                out.push(d);
            }
        }
        for child in thing.children.iter().rev() {
            stack.push((*child, path.clone()));
        }
    }
}

fn instant(tree: &ThingTree) -> bool {
    tree.root()
        .and_then(|r| r.property("navigation.transition"))
        .is_some_and(|m| matches!(&m.value, Value::Symbol(s) if s.as_ref() == "instant"))
}

fn back_instant(tree: &ThingTree, package: &Package) -> bool {
    if !package.templates.values().any(|template| std::ptr::eq(tree, template)) {
        return instant(tree);
    }
    package
        .pages
        .values()
        .flat_map(|page| &page.trees)
        .filter(|tree| {
            tree.root()
                .and_then(|root| root.property("structure.screen"))
                .is_some_and(|member| matches!(member.value, Value::Boolean(true)))
        })
        .all(instant)
}

/// The uses in one member line.
struct Finder<'t> {
    text: &'t TextMap,
    support: &'t Support<'t>,
    /// Where the line's key is: the place of a use that has none of its own.
    key: Option<Location>,
    instant: bool,
    found: Vec<(Option<Location>, String)>,
}

impl Finder<'_> {
    fn property(&mut self, key: &str, member: &Member) {
        match key {
            "data.binding" => self.value(&member.value, false),
            "structure.example" => {}
            _ => match handler_kind(key) {
                Some(kind) => {
                    for argument in key_arguments(&kind) {
                        self.value(argument, true);
                    }
                    self.slot(&member.value);
                }
                None => self.value(&member.value, false),
            },
        }
    }

    fn place(&self, value: &Value, on_key: bool) -> Option<Location> {
        if on_key { self.key } else { self.text.find(SpanKind::Value, value).or(self.key) }
    }

    /// An action slot (06 §2.1), walked as the runtime runs it.
    fn slot(&mut self, value: &Value) {
        match value {
            Value::Symbol(word) if &**word == "close" => {
                self.found.push((self.place(value, false), "The action `close`".to_string()));
            }
            Value::List(items) => items.iter().for_each(|item| self.slot(item)),
            Value::Expr(node) => match &**node {
                Node::List { items } => items.iter().for_each(|item| self.slot(item)),
                Node::If { test, then, otherwise } => {
                    self.value(test, false);
                    self.slot(then);
                    otherwise.iter().for_each(|otherwise| self.slot(otherwise));
                }
                Node::Match { subject, arms } => {
                    match subject {
                        MatchSubject::Subject(subject) => self.value(subject, false),
                        MatchSubject::Tuple(items) => items.iter().for_each(|item| self.value(item, false)),
                        MatchSubject::Guard => {}
                    }
                    for arm in arms {
                        self.value(&arm.pattern, false);
                        self.slot(&arm.value);
                    }
                }
                Node::Each { source, body, .. } => {
                    self.value(source, false);
                    self.slot(body);
                }
                Node::Timer { delay, body, .. } => {
                    self.node(value, node, false);
                    self.value(delay, false);
                    self.slot(body);
                }
                _ => self.value(value, false),
            },
            _ => {}
        }
    }

    /// Any other value: every node in it.
    fn value(&mut self, value: &Value, on_key: bool) {
        match value {
            Value::List(items) => items.iter().for_each(|item| self.value(item, on_key)),
            Value::Record(record) => record.iter().for_each(|(_, item)| self.value(item, on_key)),
            Value::Expr(node) => {
                self.node(value, node, on_key);
                for_each_child(node, &mut |child| self.value(child, on_key));
            }
            _ => {}
        }
    }

    fn node(&mut self, value: &Value, node: &Node, on_key: bool) {
        let construct = match node {
            Node::Navigate { screen, back, .. }
                if (*back && !self.instant)
                    || screen.as_ref().is_some_and(|name| match name {
                        crate::syntax::node::NameOrHole::Name(name) => !self
                            .support
                            .package
                            .pages
                            .values()
                            .flat_map(|p| p.trees.iter())
                            .any(|t| t.root().is_some_and(|r| r.name == name.as_ref()) && instant(t)),
                        _ => false,
                    }) =>
            {
                Some("Navigation with a transition other than literal `instant`".into())
            }
            Node::Scroll { .. } | Node::Open { url: false, .. } | Node::Timer { .. } => {
                Some(format!("The action `{}`", node.op()))
            }
            Node::Copy { .. } if self.support.copy_handle(node) => {
                Some("The action `copy` with a handle operand".to_string())
            }
            Node::Invoke { target, .. } if !crate::runtime::requests::supported(target) => {
                Some("The action `invoke`".to_string())
            }
            Node::Call { function, args } => unimplemented_call(function, args),
            _ => None,
        };
        if let Some(construct) = construct {
            self.found.push((self.place(value, on_key), construct));
        }
    }
}

/// The values a handler key carries in its own text: a `logic.when` test
/// and event filter arguments (06 §3.2, §3.5).
fn key_arguments(kind: &HandlerKind) -> Vec<&Value> {
    match kind {
        HandlerKind::Event { filters, .. }
        | HandlerKind::Capture(CaptureTarget::Event { filters, .. })
        | HandlerKind::Listen { target: CaptureTarget::Event { filters, .. }, .. } => {
            filters.iter().map(|(_, value)| value).collect()
        }
        HandlerKind::When { test, .. } => vec![test],
        HandlerKind::Capture(CaptureTarget::Custom { .. })
        | HandlerKind::Listen { target: CaptureTarget::Custom { .. }, .. }
        | HandlerKind::On { .. }
        | HandlerKind::Handle { .. } => Vec::new(),
    }
}
