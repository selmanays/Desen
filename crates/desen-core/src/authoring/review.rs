//! The structural review of an accepted change set: the basis on which a
//! host accepts an agent's changes (shared agent pipeline, item 6). It
//! compares the document before the change set with the document after
//! it and reads the accepted command records. Every finding is about the
//! structure of commands and documents; none tests a thing's name, role,
//! page or example content.
//!
//! - `unnamed-add`: a record of a [`NAMED_KINDS`] kind (`add`, `create`,
//!   `rename`) without a `name`: its node takes the engine's name. A
//!   session judges only the records still open ([`follow`]): a later
//!   accepted `rename` with a name whose target is the node such a record
//!   named gives that node a name, and a node deleted since takes none.
//!   What a record named is read from the [`Trace`] of the run that
//!   accepted its transaction, under the same validation boundary.
//! - `literal-spread`: a D2113 or D2114 warning the change set added.
//! - `template-match`: a new subtree written out with the structure of a
//!   template root instead of placing that template.
//! - `repeated-structure`: new subtrees that share one structure, which a
//!   template with parameters for their differing leaves would carry.
//!
//! The document before is a [`Provenance`]: it follows the accepted edits'
//! renames and moves, so a baseline node at a new identity is not new.
//! Subtree structures are interned once per thing, bottom up, so the
//! review is linear in the things it reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::rc::Rc;

use crate::base::hash::{WordMap, WordSet};
use crate::diag::Diagnostic;
use crate::editor::{CommandKind, IdentityMap, LineRef, Page, Ran, ThingRef, within};
use crate::syntax::document::{Package, Thing, ThingId, ThingTree};
use crate::syntax::format_value;
use crate::syntax::lines::print_package;
use crate::value::{Record, Value};

/// The checker's warnings for constants written as spread data (03 §9
/// items 9 and 10).
const SPREAD: [&str; 2] = ["D2113", "D2114"];

/// Lines only a template definition carries; a placed copy never does.
const DEFINITION: [&str; 3] = ["structure.template", "structure.parameters", "structure.example"];

/// How many differing leaves a `repeated-structure` message names.
const LEAVES_SHOWN: usize = 8;

/// The command kinds whose missing `name` is the engine's name (08 §8.3,
/// the `name` of `desen::Command`): what an `add` or `create` makes, and
/// what a `rename` renames. An agent names each; a record of one without a
/// name is an `unnamed-add` finding.
pub const NAMED_KINDS: [CommandKind; 3] = [CommandKind::Add, CommandKind::Create, CommandKind::Rename];

/// One finding of [`review`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    /// The node the finding is about; for `unnamed-add`, a `rename`'s
    /// target, an `add`'s placement target, and none for a `create`.
    pub identity: Option<String>,
    /// The other nodes it is about: the rest of a group, or the template.
    pub related: Vec<String>,
    pub message: String,
    /// Whether an agent's change set with this finding is not accepted.
    pub blocking: bool,
}

/// Where the nodes of an accepted document came from: its baseline, the
/// document a session opened, and how every edit accepted since moved the
/// baseline's identities (08 §6.1), composed into one map. A renamed or
/// moved baseline node is the same node at its new identity; a thing no
/// baseline thing became is new. It holds no command, so it stays the same
/// however much of the change journal a host acknowledges.
#[derive(Debug, Clone)]
pub struct Provenance {
    baseline: Rc<Package>,
    context: crate::check::Context,
    moves: IdentityMap,
    /// The baseline's token policy, read once and shared.
    policy: Rc<std::cell::OnceCell<super::scope::Policy>>,
    /// Session-created origins retained across an external-source rebase.
    /// Human-adopted identities are never added to this set.
    retained_owned: Rc<WordSet<String>>,
}

impl Provenance {
    /// A baseline no accepted edit has moved yet.
    pub fn new(baseline: Package) -> Self {
        Provenance {
            baseline: Rc::new(baseline),
            context: crate::check::Context::default(),
            moves: IdentityMap::default(),
            policy: Rc::default(),
            retained_owned: Rc::default(),
        }
    }

    pub(super) fn with_context(mut self, context: crate::check::Context) -> Self {
        self.context = context;
        self
    }

    pub(super) fn source_context(&self) -> &crate::check::Context {
        &self.context
    }

    pub(super) fn retained_owned(&self, identity: &str) -> bool {
        self.retained_owned.contains(identity)
    }

    /// External reconciliation is a new human-reviewed source epoch, not
    /// an ordinary checkpoint acknowledgement. Keep only already owned
    /// origins that survive in the result; new human nodes are baseline.
    pub(super) fn reconciled(
        &self,
        before: &Package,
        after: Package,
        context: crate::check::Context,
    ) -> Provenance {
        let owned = super::scope::retained_owned(self, before, &after);
        let policy = super::scope::Policy::reconciled(self, before, &after, &owned);
        Provenance {
            baseline: Rc::new(after),
            context,
            moves: IdentityMap::default(),
            policy: Rc::new(std::cell::OnceCell::from(policy)),
            retained_owned: Rc::new(owned),
        }
    }

    pub fn baseline(&self) -> &Package {
        &self.baseline
    }

    /// The token policy of the baseline (shared agent pipeline item 5).
    pub(super) fn policy(&self) -> &super::scope::Policy {
        self.policy.get_or_init(|| super::scope::Policy::of(&self.baseline))
    }

    /// This provenance once one more accepted edit, which moved identities
    /// by `moves`, is followed; the baseline is shared.
    pub(crate) fn followed(&self, moves: &IdentityMap) -> Provenance {
        let mut followed = self.moves.clone();
        followed.then(moves);
        Provenance {
            baseline: self.baseline.clone(),
            context: self.context.clone(),
            moves: followed,
            policy: self.policy.clone(),
            retained_owned: Rc::new(
                self.retained_owned.iter().filter_map(|id| image_of(moves, id)).collect(),
            ),
        }
    }

    /// Where the baseline node `identity` is now; `None` once an accepted
    /// edit deleted it.
    pub fn image(&self, identity: &str) -> Option<String> {
        image_of(&self.moves, identity)
    }

    /// The baseline's things, by their identities now; every other thing of
    /// the accepted document is new.
    pub fn mapped_things(&self) -> WordSet<String> {
        self.baseline
            .source_trees()
            .flat_map(|(file, tree)| walk(&file, tree))
            .filter_map(|(_, _, identity)| self.image(&identity))
            .collect()
    }
}

/// Where `moves` take the node `identity`; `None` when they delete it. A
/// node named after its file (08 §6.1: a page, a template root, a
/// collection, a sample) takes the name of the file it moved to.
pub(super) fn image_of(moves: &IdentityMap, identity: &str) -> Option<String> {
    let image = moves.map(identity)?;
    let (Some((from, _)), Some((to, path))) = (identity.split_once('#'), image.split_once('#')) else {
        return Some(image);
    };
    Some(match (file_node(from), file_node(to)) {
        (Some(old), Some(new)) if from != to && within(path, &old) => {
            format!("{to}#{new}{}", path.get(old.len()..).unwrap_or(""))
        }
        _ => image,
    })
}

/// The path, in its file, of the node 08 §6.1 names after the file `file`:
/// `page:<p>` in `pages/<p>.dsn`, the stem in a template, collection or
/// sample file.
fn file_node(file: &str) -> Option<String> {
    let (folder, name) = file.split_once('/')?;
    let stem = name.strip_suffix(".dsn")?;
    match folder {
        "pages" => Some(format!("page:{stem}")),
        "templates" | "variables" | "samples" => Some(stem.to_string()),
        _ => None,
    }
}

/// Reviews the change from `provenance`'s baseline to `after` made by
/// `commands`, the accepted `desen::Command` records it judges in order:
/// `unnamed-add` reads each of them.
pub fn review(
    provenance: &Provenance,
    after: &Package,
    commands: &[Value],
    scope: Option<&super::scope::WorkScope>,
) -> Vec<Finding> {
    let mut findings = unnamed(commands);
    findings.extend(spread(provenance, after));
    findings.extend(structures(provenance, after));
    if let Some(scope) = scope {
        findings.extend(literals(provenance, after, scope));
    }
    findings
}

/// Whether a line value writes a constant where a token could stand: the
/// value, a `?:` branch or a `match` arm that is a literal, not `none` and
/// not `var()`, and admitted by the caller's token value domain.
fn constant_at_value(value: &Value, accepts: &dyn Fn(&Value) -> bool) -> bool {
    use crate::syntax::node::Node as N;
    match value {
        Value::None => false,
        Value::Expr(node) => match &**node {
            N::Variable { .. } => false,
            N::Unary { operand, .. } => constant_at_value(operand, accepts),
            N::Cond { then, otherwise, .. } => {
                constant_at_value(then, accepts) || constant_at_value(otherwise, accepts)
            }
            N::Match { arms, .. } => arms.iter().any(|arm| constant_at_value(&arm.value, accepts)),
            _ => false,
        },
        other => other.is_plain() && accepts(other),
    }
}

/// `token-literal` (plan A): with a work scope, a property line whose
/// source differs from its baseline line and that writes a constant at a
/// value position, when a collection's scope covers the line and its type
/// admits the literal at the normal value boundary or, in new
/// work, the line is of the design-value class derived from `data.schema`
/// ([`crate::check::tokens::token_class`]).
fn literals(provenance: &Provenance, after: &Package, scope: &super::scope::WorkScope) -> Vec<Finding> {
    let class = crate::check::tokens::token_class();
    let types = crate::check::package_types(after);
    let scoped: Vec<_> = after
        .variables
        .values()
        .filter_map(|c| {
            let ty = crate::check::tokens::collection_type(c)?;
            Some((crate::check::tokens::covered(c.scope.as_ref()?, &ty, &types), ty))
        })
        .collect();
    let baseline = provenance.baseline();
    let images: BTreeMap<String, String> = baseline
        .source_trees()
        .flat_map(|(file, tree)| walk(&file, tree))
        .filter_map(|(_, _, identity)| Some((provenance.image(&identity)?, identity)))
        .collect();
    let mut out = Vec::new();
    for (file, tree) in after.source_trees() {
        for (id, _, identity) in walk(&file, tree) {
            let Some(thing) = tree.get(id) else { continue };
            for (key, member) in &thing.properties {
                if !constant_at_value(&member.value, &|_| true) {
                    continue;
                }
                let covered = scoped.iter().any(|(covered, ty)| {
                    crate::check::tokens::covers_line(covered, key)
                        && constant_at_value(&member.value, &|value| {
                            crate::eval::convert(value.clone(), ty, &types).is_ok()
                        })
                });
                let new_work = scope.mode == super::scope::ScopeMode::New && class.contains(&key.as_str());
                if !(covered || new_work) {
                    continue;
                }
                let line = format!("{identity}@{}", crate::syntax::identity::escape(key));
                let before = images
                    .get(&identity)
                    .map(|was| format!("{was}@{}", crate::syntax::identity::escape(key)));
                let unchanged =
                    before.is_some_and(|was| line_source(baseline, &was) == line_source(after, &line));
                if unchanged {
                    continue;
                }
                out.push(Finding {
                    code: "token-literal",
                    identity: Some(line),
                    related: Vec::new(),
                    message: format!(
                        "`{key}` writes a literal design value; use a token of a collection (`var(c.e)`)."
                    ),
                    blocking: true,
                });
            }
        }
    }
    out
}

fn word(record: &Record, field: &str) -> Option<String> {
    match record.get(field) {
        Some(Value::Symbol(word) | Value::Text(word)) if !word.is_empty() => Some(word.to_string()),
        _ => None,
    }
}

/// The [`NAMED_KINDS`] kind of a command record, and whether it gives a
/// `name`.
fn named_kind(command: &Value) -> Option<(CommandKind, bool)> {
    let Value::Record(record) = command else { return None };
    let op = word(record, "op")?;
    let kind = NAMED_KINDS.into_iter().find(|kind| kind.label() == op)?;
    Some((kind, word(record, "name").is_some()))
}

/// An accepted record of a [`NAMED_KINDS`] kind without a `name`, and the
/// nodes it named with the engine's name, at their identities now.
#[derive(Debug, Clone)]
pub(super) struct Unnamed {
    record: Value,
    /// `None` when the run that accepted it named no node of it: then no
    /// later record is known to name them.
    nodes: Option<Vec<String>>,
}

impl Unnamed {
    /// The record, as [`review`] reads it.
    pub(super) fn record(&self) -> Value {
        self.record.clone()
    }

    /// This record with its nodes where `moves` take them; `None` once they
    /// deleted every one, for then no node keeps the engine's name.
    fn moved(self, moves: &IdentityMap) -> Option<Unnamed> {
        let Some(nodes) = &self.nodes else { return Some(self) };
        let nodes: Vec<String> = nodes.iter().filter_map(|node| image_of(moves, node)).collect();
        (!nodes.is_empty()).then_some(Unnamed { record: self.record, nodes: Some(nodes) })
    }

    /// Whether a rename of `target` renames one of its nodes: the node
    /// itself, or the root a file is named after (08 §6.1).
    fn renamed_by(&self, target: &str) -> bool {
        self.nodes.iter().flatten().any(|node| {
            node == target || file_node(node).is_some_and(|root| target == format!("{node}#{root}"))
        })
    }
}

/// What the run that accepted a transaction read of each of its commands,
/// in order ([`Ran`]). That run is the transaction's own acceptance: an
/// atomic one checks only its final candidate (08 §8.4 item 6), so a
/// command that does not run alone, such as a contract type before the
/// member that uses it, is read like any other, and every record of an
/// accepted transaction is followed.
#[derive(Debug, Clone, Default)]
pub(super) struct Trace {
    commands: Vec<Traced>,
}

/// One command of a [`Trace`]: how it moved identities, the target of a
/// `rename` with a name, and a record of a [`NAMED_KINDS`] kind without a
/// name with the nodes it named.
#[derive(Debug, Clone)]
struct Traced {
    moves: IdentityMap,
    renames: Option<String>,
    unnamed: Option<Unnamed>,
}

impl Trace {
    /// Reads `command`, the next command of the transaction, as its run
    /// left it. What a record without a name named is read from the run,
    /// never from a name: the thing an `add` selects (08 §8.2 item 5), the
    /// identity a `rename` moves its target to, and the file a `create`
    /// opens with the nodes it adds to the line map.
    pub(super) fn record(&mut self, command: &Value, ran: &Ran<'_>) {
        let target = match command {
            Value::Record(record) => word(record, "target"),
            _ => None,
        };
        let kind = named_kind(command);
        let renames = match kind {
            Some((CommandKind::Rename, true)) => target.clone(),
            _ => None,
        };
        let unnamed = match kind {
            Some((kind, false)) => {
                let nodes: Vec<String> = match kind {
                    CommandKind::Rename => {
                        target.and_then(|target| image_of(ran.moves, &target)).into_iter().collect()
                    }
                    CommandKind::Add => ran.selection.map(ThingRef::identity).into_iter().collect(),
                    _ => {
                        let before = ran.page_before.map(Page::file);
                        let file = ran.page.map(Page::file).filter(|opened| Some(opened) != before.as_ref());
                        file.into_iter().chain(made(ran.before, ran.after, ran.moves)).collect()
                    }
                };
                Some(Unnamed { record: command.clone(), nodes: (!nodes.is_empty()).then_some(nodes) })
            }
            _ => None,
        };
        self.commands.push(Traced { moves: ran.moves.clone(), renames, unnamed });
    }
}

/// The unnamed records of the pending transactions once one more is
/// accepted: `open` followed through it, its own unnamed records added. The
/// transaction moved identities by `moves`, and `trace` is what the run
/// that accepted it read of its commands. A `rename` with a name whose
/// target is a node an open record named gives that node a name, and that
/// record is no longer open. A transaction with no record that changes
/// this moves `open` by `moves` alone; any other is followed command by
/// command through its trace.
pub(super) fn follow(open: &[Unnamed], trace: &Trace, moves: &IdentityMap) -> Vec<Unnamed> {
    let traced = trace
        .commands
        .iter()
        .any(|command| command.unnamed.is_some() || (command.renames.is_some() && !open.is_empty()));
    if !traced {
        return open.iter().cloned().filter_map(|unnamed| unnamed.moved(moves)).collect();
    }
    let mut open = open.to_vec();
    for command in &trace.commands {
        if let Some(target) = &command.renames {
            open.retain(|unnamed| !unnamed.renamed_by(target));
        }
        open = open.into_iter().filter_map(|unnamed| unnamed.moved(&command.moves)).collect();
        open.extend(command.unnamed.clone());
    }
    open
}

/// The outermost identities of `after`'s line map (08 §6.3) that no node
/// of `before` became by `moves`: the nodes a command added.
fn made(before: &Package, after: &Package, moves: &IdentityMap) -> Vec<String> {
    let lines = |document: &Package| -> Option<Vec<String>> {
        Some(print_package(document)?.lines.into_iter().map(|(identity, _)| identity).collect())
    };
    let (Some(old), Some(new)) = (lines(before), lines(after)) else { return Vec::new() };
    let kept: BTreeSet<String> = old.iter().filter_map(|identity| image_of(moves, identity)).collect();
    let fresh: Vec<String> = new.into_iter().filter(|identity| !kept.contains(identity)).collect();
    fresh
        .iter()
        .filter(|identity| !fresh.iter().any(|outer| outer != *identity && within(identity, outer)))
        .cloned()
        .collect()
}

fn unnamed(commands: &[Value]) -> Vec<Finding> {
    commands
        .iter()
        .filter_map(|command| {
            let Value::Record(record) = command else { return None };
            let op = word(record, "op")?;
            let (kind, named) = named_kind(command)?;
            if named {
                return None;
            }
            // The field the op reads: an `add` or `create` accepts an unused
            // top-level `target`.
            let identity = match kind {
                CommandKind::Rename => word(record, "target"),
                CommandKind::Add => match record.get("placement") {
                    Some(Value::Record(placement)) => word(placement, "target"),
                    _ => None,
                },
                _ => None,
            };
            let what = word(record, "kind").map_or_else(|| op.clone(), |made| format!("{op} of a {made}"));
            Some(Finding {
                code: "unnamed-add",
                message: format!(
                    "This `{what}` gives no `name`, so its node takes the engine's name; give it a meaningful name."
                ),
                identity,
                related: Vec::new(),
                blocking: true,
            })
        })
        .collect()
}

/// Where a diagnostic points: its node, or its file when it has none.
fn place(d: &Diagnostic) -> String {
    d.identity.clone().unwrap_or_else(|| d.file.clone())
}

/// The spread warnings of `after` that the baseline does not have. A
/// baseline warning stays the same warning at its node's identity now,
/// with the same code and message (a D2114 message names its key), only
/// while the line it is about keeps its value: changing, adding or
/// removing an entry of a warned map is a new warning.
fn spread(provenance: &Provenance, after: &Package) -> Vec<Finding> {
    let warnings = |package: &Package| {
        let (diagnostics, _) = crate::check::checked_with(package, &provenance.context);
        diagnostics.iter().filter(|d| SPREAD.contains(&d.code)).cloned().collect::<Vec<_>>()
    };
    let before = provenance.baseline();
    let old: BTreeSet<_> = warnings(before)
        .into_iter()
        .filter_map(|d| {
            let at = place(&d);
            Some((d.code, provenance.image(&at)?, d.message, line_source(before, &at)))
        })
        .collect();
    warnings(after)
        .into_iter()
        .filter(|d| {
            let at = place(d);
            let source = line_source(after, &at);
            !old.contains(&(d.code, at, d.message.clone(), source))
        })
        .map(|d| Finding {
            code: "literal-spread",
            identity: Some(place(&d)),
            related: Vec::new(),
            message: format!(
                "{}: {} Write constants as property lines; `structure.spread` is for data.",
                d.code, d.message
            ),
            blocking: true,
        })
        .collect()
}

/// The canonical source of the value of the property line `identity`
/// names in `package`; `None` when it names none.
fn line_source(package: &Package, identity: &str) -> Option<String> {
    let line = LineRef::from_identity(identity)?;
    let file = line.thing.page.file();
    let (root, path) = line.thing.path.split_first()?;
    let (_, tree) = package
        .source_trees()
        .find(|(at, tree)| *at == file && tree.root().is_some_and(|thing| thing.name == *root))?;
    let mut thing = tree.root()?;
    for name in path {
        thing =
            thing.children.iter().filter_map(|&child| tree.get(child)).find(|child| child.name == *name)?;
    }
    format_value(&line.key, &thing.property(&line.key)?.value, true)
}

/// A thing of `after`, in document order.
struct Node<'a> {
    tree: &'a ThingTree,
    id: ThingId,
    thing: &'a Thing,
    /// Its parent's position among the nodes.
    parent: Option<usize>,
    identity: String,
    /// No baseline thing became it; its descendants are new too.
    fresh: bool,
    /// A template root: its shape leaves out the definition lines.
    definition: bool,
    shape: Option<usize>,
}

impl Node<'_> {
    /// A new subtree that writes some of its structure out: it is no
    /// instance and not a template root, and a child is no instance. A
    /// subtree whose children are all instances already reuses its parts.
    fn candidate(&self) -> bool {
        let instance = |thing: &Thing| thing.property("structure.instance").is_some();
        self.fresh
            && !self.definition
            && !instance(self.thing)
            && self.thing.children.iter().any(|&child| self.tree.get(child).is_some_and(|c| !instance(c)))
    }
}

/// Each thing of `tree` in document order: its arena id, its parent's
/// position in the result and its identity (08 §6.1).
fn walk(file: &str, tree: &ThingTree) -> Vec<(ThingId, Option<usize>, String)> {
    let mut out: Vec<(ThingId, Option<usize>, String)> = Vec::new();
    let mut seen = vec![false; tree.things.len()];
    let mut stack = vec![(tree.root, None)];
    while let Some((id, parent)) = stack.pop() {
        let Some(thing) = tree.get(id) else { continue };
        match seen.get_mut(id.0 as usize) {
            Some(flag) if !*flag => *flag = true,
            _ => continue,
        }
        let identity = match parent.and_then(|at: usize| out.get(at)) {
            Some((_, _, parent)) => format!("{parent}/{}", thing.name),
            None => format!("{file}#{}", thing.name),
        };
        let at = out.len();
        out.push((id, parent, identity));
        stack.extend(thing.children.iter().rev().map(|&child| (child, Some(at))));
    }
    out
}

/// Subtree structures by their key: own lines, with any text as one
/// hole, and the children's structures in order. Names are not part of
/// it.
#[derive(Default)]
struct Shapes {
    ids: WordMap<String, usize>,
    next: usize,
}

impl Shapes {
    fn of(&mut self, thing: &Thing, children: Option<Vec<usize>>, definition: bool) -> usize {
        let next = &mut self.next;
        let mut fresh = || {
            *next += 1;
            *next
        };
        // A value without a source form makes its subtree unlike any other.
        match children.and_then(|children| key(thing, &children, definition)) {
            Some(key) => *self.ids.entry(key).or_insert_with(fresh),
            None => fresh(),
        }
    }
}

fn key(thing: &Thing, children: &[usize], definition: bool) -> Option<String> {
    let mut key = String::new();
    for (name, member) in &thing.arguments {
        line(&mut key, "$", name, "", &member.value)?;
    }
    for (name, member) in &thing.properties {
        if !(definition && DEFINITION.contains(&name.as_str())) {
            line(&mut key, "", name, name, &member.value)?;
        }
    }
    key.push('\u{2}');
    for child in children {
        let _ = write!(key, "{child},");
    }
    Some(key)
}

fn line(key: &mut String, prefix: &str, name: &str, source_key: &str, value: &Value) -> Option<()> {
    key.push_str(prefix);
    key.push_str(name);
    key.push('\u{0}');
    match value {
        // Copies differ in their texts; a template takes them as parameters.
        Value::Text(_) => key.push('\u{1}'),
        value => key.push_str(&format_value(source_key, value, true)?),
    }
    key.push('\n');
    Some(())
}

fn structures(provenance: &Provenance, after: &Package) -> Vec<Finding> {
    let old = provenance.mapped_things();
    let trees = after
        .trees()
        .map(|(page, tree)| (format!("pages/{page}.dsn"), tree, false))
        .chain(after.templates.iter().map(|(name, tree)| (format!("templates/{name}.dsn"), tree, true)));
    let mut nodes: Vec<Node<'_>> = Vec::new();
    let mut shapes = Shapes::default();
    for (file, tree, template) in trees {
        let base = nodes.len();
        for (id, parent, identity) in walk(&file, tree) {
            let Some(thing) = tree.get(id) else { continue };
            nodes.push(Node {
                tree,
                id,
                thing,
                parent: parent.map(|at| base + at),
                fresh: !old.contains(&identity),
                definition: template && parent.is_none(),
                identity,
                shape: None,
            });
        }
        // Children come after their parent, so the reverse order is bottom
        // up. Only new subtrees and templates are compared.
        let mut by_id = vec![None; tree.things.len()];
        for node in nodes.iter_mut().skip(base).rev() {
            if !(node.fresh || template) {
                continue;
            }
            let children = node
                .thing
                .children
                .iter()
                .map(|child| by_id.get(child.0 as usize).copied().flatten())
                .collect::<Option<Vec<usize>>>();
            let shape = shapes.of(node.thing, children, node.definition);
            node.shape = Some(shape);
            if let Some(slot) = by_id.get_mut(node.id.0 as usize) {
                *slot = Some(shape);
            }
        }
    }

    let templates: WordMap<usize, &str> = nodes
        .iter()
        .rev()
        .filter(|node| node.definition)
        .filter_map(|node| Some((node.shape?, node.identity.as_str())))
        .collect();
    let candidates: Vec<usize> =
        (0..nodes.len()).filter(|&at| nodes.get(at).is_some_and(Node::candidate)).collect();
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &at in &candidates {
        if let Some(shape) = nodes.get(at).and_then(|node| node.shape) {
            groups.entry(shape).or_default().push(at);
        }
    }
    let reported = |shape: usize| {
        templates.contains_key(&shape) || groups.get(&shape).is_some_and(|group| group.len() > 1)
    };
    // A finding about a subtree covers the subtrees inside it.
    let mut covered = vec![false; nodes.len()];
    for at in 0..nodes.len() {
        let Some(parent) = nodes.get(at).and_then(|node| node.parent) else { continue };
        let by_parent =
            nodes.get(parent).is_some_and(|node| node.candidate() && node.shape.is_some_and(reported));
        covered[at] = covered.get(parent).copied().unwrap_or(false) || by_parent;
    }

    let mut findings = Vec::new();
    for &at in &candidates {
        let Some(node) = nodes.get(at) else { continue };
        let Some(template) = node.shape.and_then(|shape| templates.get(&shape)) else { continue };
        if covered.get(at).copied().unwrap_or(true) {
            continue;
        }
        findings.push(Finding {
            code: "template-match",
            identity: Some(node.identity.clone()),
            related: vec![template.to_string()],
            message: format!(
                "`{}` writes out the structure of the template `{template}`; place that template with `structure.instance` and give the texts that differ as its arguments.",
                node.identity
            ),
            blocking: true,
        });
    }
    let mut repeated: Vec<&Vec<usize>> = groups
        .iter()
        .filter(|(shape, group)| {
            group.len() > 1
                && !templates.contains_key(shape)
                && group.iter().any(|&at| !covered.get(at).copied().unwrap_or(true))
        })
        .map(|(_, group)| group)
        .collect();
    repeated.sort_by_key(|group| group.first().copied());
    for group in repeated {
        let members: Vec<&Node<'_>> = group.iter().filter_map(|&at| nodes.get(at)).collect();
        let Some((first, rest)) = members.split_first() else { continue };
        let names: Vec<String> = members.iter().map(|node| format!("`{}`", node.identity)).collect();
        let leaves = differing(first, rest);
        let carry = if leaves.is_empty() {
            "Make one template".to_string()
        } else {
            let mut shown: Vec<String> =
                leaves.iter().take(LEAVES_SHOWN).map(|leaf| format!("`{leaf}`")).collect();
            if leaves.len() > LEAVES_SHOWN {
                shown.push(format!("{} more", leaves.len() - LEAVES_SHOWN));
            }
            format!("Make one template whose parameters carry the leaves that differ ({})", shown.join(", "))
        };
        findings.push(Finding {
            code: "repeated-structure",
            identity: Some(first.identity.clone()),
            related: rest.iter().map(|node| node.identity.clone()).collect(),
            message: format!(
                "{} new subtrees have the same structure: {}. {carry}, and place it with `structure.instance` at each.",
                members.len(),
                names.join(", ")
            ),
            blocking: true,
        });
    }
    findings
}

/// The lines, relative to `first`, whose values differ between `first`
/// and any of `rest`. Equal shapes align their lines and children.
fn differing(first: &Node<'_>, rest: &[&Node<'_>]) -> BTreeSet<String> {
    let mut leaves = BTreeSet::new();
    for other in rest {
        let mut stack = vec![(first.id, other.id, String::new())];
        while let Some((a, b, path)) = stack.pop() {
            let (Some(x), Some(y)) = (first.tree.get(a), other.tree.get(b)) else { continue };
            for ((name, m), (_, n)) in x.arguments.iter().zip(&y.arguments) {
                if m.value != n.value {
                    leaves.insert(format!("{path}@{name}"));
                }
            }
            for ((key, m), (_, n)) in x.properties.iter().zip(&y.properties) {
                if m.value != n.value {
                    leaves.insert(format!("{path}@{key}"));
                }
            }
            for (&c, &d) in x.children.iter().zip(&y.children) {
                if let Some(child) = first.tree.get(c) {
                    let child =
                        if path.is_empty() { child.name.clone() } else { format!("{path}/{}", child.name) };
                    stack.push((c, d, child));
                }
            }
        }
    }
    leaves
}
