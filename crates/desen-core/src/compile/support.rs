//! What this engine build runs. Language 1 is larger than the build: a
//! package whose own code uses a construct the build does not implement is
//! rejected while it compiles (09 §7.3 item 5), with an R7403 at each use,
//! so the runtime and the evaluator never meet one. `desen check` reports
//! the same uses (09 §11, `Program::unimplemented`). A design's values in
//! the editor are data (`any`) and never compiled, so they are not held to
//! this.
//!
//! The constructs, from what the runtime and the evaluator carry:
//! - the actions `focus`, `scroll`, `navigate`, `open`, `close`, `copy`,
//!   `invoke`, `cancel`, `undo`, `redo` and the timers
//!   (`runtime::actions` runs the others);
//! - optimistic source writes, the key `state.history` (history)
//!   and property coverage assigning authored `geometry.transform` leaves;
//! - the manifest item `uses` (dependencies);
//! - the calls `eval::unimplemented_call` names.
//!
//! Uses are located like check diagnostics, on the canonical text of the
//! normal form (10 §2.2 item 3); a use in a key's own arguments (a
//! `logic.when` test) is placed on the key. `structure.example` is left
//! out: this engine never evaluates it.

use super::{CaptureTarget, HandlerKind, handler_kind, prop_line};
use crate::check::Typing;
use crate::check::locate::{TextMap, member_identity, thing_identity};
use crate::diag::{Diagnostic, Location, sort_and_dedup};
use crate::eval::{EvalError, unimplemented_call};
use crate::schema::Leaf;
use crate::syntax::document::{File, Member, Package, ThingTree};
use crate::syntax::node::{MatchSubject, Node};
use crate::syntax::normal::{for_each_child, normalize_package};
use crate::syntax::{SpanKind, format_file_spans};
use crate::value::Value;

/// Every use in `package` of a construct this engine build does not
/// implement, as an R7403 in its file, sorted (10 §2.5).
pub(crate) fn unimplemented(package: &Package, typing: &Typing) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if package.manifest.uses.is_some() {
        // The printer gives the `uses` item no place, as for D6107.
        out.push(diagnostic("The manifest item `uses`").in_file("package.dsn"));
    }
    let contract = crate::binding::Contract::of(package);
    let types = super::ProgramTypes::new(package);
    let unsupported: std::collections::BTreeSet<_> = contract
        .members()
        .iter()
        .filter(|m| matches!(types.unfold(&m.result), crate::types::Type::Stream(_)))
        .map(|m| m.name.clone())
        .collect();
    let empty = TextMap::empty();
    let mut found = Vec::new();
    for (path, tree) in thing_files(package) {
        things(&path, tree, &empty, typing, &unsupported, &mut found);
    }
    if !found.is_empty() {
        // Locate the uses on the normal form, as `check` does.
        for (name, page) in &package.pages {
            let path = format!("pages/{name}.dsn");
            let file = File::Page(page.clone());
            let File::Page(page) = &file else { continue };
            let text = format_file_spans(&file)
                .map_or_else(TextMap::empty, |(text, spans)| TextMap::new(text, spans));
            for tree in &page.trees {
                things(&path, tree, &text, typing, &unsupported, &mut out);
            }
        }
        for (name, tree) in &package.templates {
            let path = format!("templates/{name}.dsn");
            let file = File::Thing(tree.clone());
            let File::Thing(tree) = &file else { continue };
            let text = format_file_spans(&file)
                .map_or_else(TextMap::empty, |(text, spans)| TextMap::new(text, spans));
            things(&path, tree, &text, typing, &unsupported, &mut out);
        }
    }
    sort_and_dedup(&mut out);
    out
}

impl super::Program {
    /// Every use in `package`'s own code of a construct this engine build
    /// does not implement, as an R7403 in its file, sorted (10 §2.5): what
    /// `Program::new` refuses the package for. The walk reads the document
    /// only, so a package with check errors has its uses too.
    pub fn unimplemented(package: &Package) -> Vec<Diagnostic> {
        let package = normalize_package(package);
        let typing = crate::check::type_package(&package);
        unimplemented(&package, &typing)
    }
}

fn diagnostic(construct: &str) -> Diagnostic {
    let error = EvalError::not_implemented(construct);
    Diagnostic::new(error.code, error.message)
}

fn thing_files(package: &Package) -> impl Iterator<Item = (String, &ThingTree)> {
    package.source_trees()
}

/// The uses in every argument and property line of a file's things.
fn things(
    file: &str,
    tree: &ThingTree,
    text: &TextMap,
    typing: &Typing,
    unsupported: &std::collections::BTreeSet<std::rc::Rc<str>>,
    out: &mut Vec<Diagnostic>,
) {
    // Pre-order with an explicit stack, as the program's lowering walks.
    let mut stack = vec![(tree.root, Vec::new())];
    while let Some((id, parent_path)) = stack.pop() {
        let Some(thing) = tree.get(id) else { continue };
        let mut path: Vec<&str> = parent_path;
        path.push(&thing.name);
        let members = thing.arguments.iter().map(|(name, member)| (name.as_str(), member, false));
        let lines = thing.properties.iter().map(|(key, member)| (key.as_str(), member, true));
        let identity = thing_identity(file, &path);
        for (key, member, property) in members.chain(lines) {
            let mut finder = Finder {
                text,
                typing,
                unsupported,
                identity: &identity,
                key: text.find(SpanKind::Key, member),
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
            let identity = member_identity(&identity, key);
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

/// The uses in one member line.
struct Finder<'t> {
    text: &'t TextMap,
    typing: &'t Typing,
    unsupported: &'t std::collections::BTreeSet<std::rc::Rc<str>>,
    identity: &'t str,
    /// Where the line's key is: the place of a use that has none of its own.
    key: Option<Location>,
    found: Vec<(Option<Location>, String)>,
}

impl Finder<'_> {
    fn property(&mut self, key: &str, member: &Member) {
        if prop_line(key, &member.value).is_some_and(|line| {
            UNSUPPORTED_TRANSFORM_LEAVES
                .iter()
                .chain(UNSUPPORTED_PACKAGE_LEAVES.iter())
                .any(|leaf| line.covers(*leaf))
        }) {
            self.found.push((self.key, format!("The key `{key}`")));
        }
        match key {
            "state.history" => self.found.push((self.key, format!("The key `{key}`"))),
            "structure.example" => {}
            _ => match handler_kind(key) {
                Some(kind) => {
                    let embedded = match &kind {
                        HandlerKind::Event { path, .. }
                        | HandlerKind::Capture(CaptureTarget::Event { path, .. })
                        | HandlerKind::Listen { target: CaptureTarget::Event { path, .. }, .. } => {
                            path.starts_with("structure.package.")
                        }
                        _ => false,
                    };
                    if embedded {
                        self.found.push((self.key, format!("The key `{key}`")));
                    }
                    if matches!(kind, HandlerKind::Handle { path: "network.stream", .. }) {
                        self.found.push((self.key, "Stream subscriptions".to_string()));
                    }
                    if let Some(condition) = self.typing.condition(self.identity, key).cloned() {
                        self.value(&condition, true);
                    } else {
                        for argument in key_arguments(&kind) {
                            self.value(argument, true);
                        }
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
        if self.typing.source_write(value) {
            self.found.push((self.place(value, on_key), "Optimistic source writes".to_string()));
        }
        for path in self.typing.readouts(value) {
            if !supports_readout(path) {
                self.found.push((self.place(value, on_key), format!("The readout `{path}`")));
            }
        }
        let construct = match node {
            Node::Focus { .. }
            | Node::Scroll { .. }
            | Node::Navigate { .. }
            | Node::Open { .. }
            | Node::Copy { .. }
            | Node::Undo { .. }
            | Node::Redo { .. }
            | Node::Timer { .. } => Some(format!("The action `{}`", node.op())),
            Node::Invoke { target: crate::syntax::node::NameOrHole::Name(name), .. }
                if name.starts_with("system.")
                    && !matches!(&**name, "system.file.open" | "system.file.save") =>
            {
                Some("System requests".to_string())
            }
            Node::Invoke { target: crate::syntax::node::NameOrHole::Name(name), .. }
                if self.unsupported.contains(name) =>
            {
                Some("Streaming contract actions".to_string())
            }
            Node::Call { function, args } => unimplemented_call(function, args),
            _ => None,
        };
        if let Some(construct) = construct {
            self.found.push((self.place(value, on_key), construct));
        }
    }
}

/// Authored transforms have no projection in this build. Static property
/// coverage and resolved spread values use the same unsupported leaves.
pub(crate) const UNSUPPORTED_TRANSFORM_LEAVES: [Leaf; 12] = [
    crate::leaf!("geometry.transform.translate.x"),
    crate::leaf!("geometry.transform.translate.y"),
    crate::leaf!("geometry.transform.rotate.x"),
    crate::leaf!("geometry.transform.rotate.y"),
    crate::leaf!("geometry.transform.rotate.z"),
    crate::leaf!("geometry.transform.scale.x"),
    crate::leaf!("geometry.transform.scale.y"),
    crate::leaf!("geometry.transform.skew.x"),
    crate::leaf!("geometry.transform.skew.y"),
    crate::leaf!("geometry.transform.origin.x"),
    crate::leaf!("geometry.transform.origin.y"),
    crate::leaf!("geometry.transform.perspective"),
];

/// Embedded packages have no sub-engine producer in this build.
pub(crate) const UNSUPPORTED_PACKAGE_LEAVES: [Leaf; 8] = [
    crate::leaf!("structure.package.source"),
    crate::leaf!("structure.package.entry"),
    crate::leaf!("structure.package.parameters"),
    crate::leaf!("structure.package.environment"),
    crate::leaf!("structure.package.modes"),
    crate::leaf!("structure.package.data"),
    crate::leaf!("structure.package.statuses"),
    crate::leaf!("structure.package.system"),
];

/// Readouts with actual producers in this engine build. Lack of an observation
/// is separate from lack of an implementation.
pub(crate) fn supports_readout(path: &str) -> bool {
    matches!(
        path,
        // Runtime data and the running screen's initial navigation stack.
        "data.schema.entries"
            | "data.schema.diagnostics"
            | "data.package.files"
            | "navigation.history"
            // Layout and parameterized geometry observations.
            | "geometry.position.sticky.stuck"
            | "geometry.space.bounds"
            | "geometry.space.content"
            | "geometry.space.convert"
            | "appearance.overflow"
            | "content.text.metrics"
            | "content.text.truncated"
            | "scroll.extent"
            | "responsive.container.width"
            | "responsive.container.height"
            | "input.caret.bounds"
            // Input controller observations.
            | "content.text.editing"
            | "interaction.pointer.position"
            | "interaction.pointer.delta"
            | "interaction.pointer.type"
            | "interaction.pointer.pressure"
            | "interaction.pointer.hovered"
            | "interaction.pointer.pressed"
            | "interaction.pointer.captured"
            | "interaction.keyboard.modifiers"
            | "interaction.keyboard.held"
            | "interaction.focus.focus-visible"
            | "interaction.focus.focus-within"
            | "input.caret.position"
            // The shell's actual environment values.
            | "responsive.viewport.width"
            | "responsive.viewport.height"
            | "responsive.viewport.safe-area"
            | "responsive.orientation"
            | "responsive.density"
            | "responsive.pointer"
            | "responsive.input.touch"
            | "responsive.input.hover"
            | "responsive.input.keyboard"
            | "responsive.input.modality"
            | "responsive.platform.os"
            | "responsive.platform.shell"
            | "responsive.preference.color-scheme"
            | "responsive.preference.locale"
            | "responsive.preference.direction"
            | "responsive.preference.time-zone"
            | "responsive.preference.reduced-motion"
            | "responsive.preference.reduced-transparency"
            | "responsive.preference.contrast"
            | "responsive.preference.text-scale"
            | "system.clipboard.formats"
            | "system.window.focused"
            | "system.window.fullscreen"
            | "system.permissions.camera"
            | "system.permissions.microphone"
            | "system.permissions.notifications"
    )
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
