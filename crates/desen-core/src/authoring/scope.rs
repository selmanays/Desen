//! The work scope of an agent's session (shared agent pipeline, item 5):
//! one typed value a host gives at `open`, and the one function that judges
//! a candidate against it.
//!
//! [`scope_allows`] reads the structural identity difference (08 §6.1)
//! between the accepted document and a candidate, never the commands that
//! made it. The difference is taken in the candidate's identity space: each
//! accepted node is where the candidate's transaction put it. A node the
//! transaction deleted or moved is removed where it was and added where it
//! is, and a node no accepted node became is added, even one that reads
//! like a node it replaced. A rename's reference rewrites, a move's
//! destination, a delete and every command of a batch are in that
//! difference. A node's content is its fields but the nodes inside it that
//! have identities of their own (08 §7 item 2), and the order of those
//! nodes where it is authored, compared where the transaction put them: a
//! renamed child keeps its parent's order, a child moved away or in changes
//! it, and a node that only gains new or loses deleted ones keeps its
//! content. Only files that are not provably unchanged, or that the
//! transaction moved a node out of or into, are compared.
//!
//! A difference is allowed when its node is within a root, by the prefix
//! test of read-only nodes, with each root where the accepted edits put it
//! and, for an added node, where the transaction put it then; when the node
//! or an ancestor is owned by the session; or when it belongs to a new
//! declaration of a kind the scope may add. The session owns the nodes of
//! the accepted document that are not where a baseline node is now
//! ([`Provenance`]). Nobody declares them, and a refused candidate leaves
//! the accepted document and its provenance as they were, so a refusal
//! never widens the scope. No thing name, role or page is tested.
//!
//! The same function keeps an editor's options to the scope ([`admission`]):
//! every option whose candidate it refuses is left out.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Debug, Write};
use std::ops::Range;
use std::rc::Rc;

use super::review::{Provenance, image_of};
use super::wire::{self, Error, object, text};
use crate::base::hash::{WordMap, WordSet};
use crate::base::json::Json;
use crate::editor::{Admission, IdentityMap, within};
use crate::syntax::document::{
    Collection, Content, Contract, DesignPage, Manifest, Member, MemberDecl, Package, Sample, ThingId,
    ThingTree, TypeDecl, TypeFile,
};
use crate::syntax::identity::{entry_identity, escape, member_identity, thing_identity};
use crate::syntax::node::Node;
use crate::syntax::source::unchanged;
use crate::syntax::{format_value, normal};
use crate::types::{Field, Type, TypeEnv, TypeName};
use crate::value::Value;

/// What a session works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeMode {
    /// New work: its roots are what the host opened for it, and it adds
    /// declarations.
    New,
    /// The whole package.
    Existing,
    /// The selected nodes.
    Selection,
}

impl ScopeMode {
    pub const ALL: [ScopeMode; 3] = [ScopeMode::New, ScopeMode::Existing, ScopeMode::Selection];

    pub fn label(self) -> &'static str {
        match self {
            ScopeMode::New => "new",
            ScopeMode::Existing => "existing",
            ScopeMode::Selection => "selection",
        }
    }

    /// The kinds a scope of this mode may add when `open` lists none: every
    /// kind for new work, every kind but a page for a selection. An
    /// `existing` scope's root is the whole package, so its additions never
    /// decide a change.
    pub fn default_additions(self) -> Vec<DeclarationKind> {
        match self {
            ScopeMode::Selection => {
                DeclarationKind::ALL.into_iter().filter(|kind| *kind != DeclarationKind::Page).collect()
            }
            ScopeMode::New | ScopeMode::Existing => DeclarationKind::ALL.to_vec(),
        }
    }
}

/// The kinds of new declaration a scope may add outside its roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeclarationKind {
    /// A new `pages/<p>.dsn` file.
    Page,
    /// A new `templates/<t>.dsn` file.
    Template,
    /// A new type of `types.dsn` or of the contract.
    Type,
    /// A new `variables/<c>.dsn` file.
    Collection,
    /// A new entry of a collection the accepted document has; the
    /// collection's other nodes keep their content.
    Token,
}

impl DeclarationKind {
    pub const ALL: [DeclarationKind; 5] = [
        DeclarationKind::Page,
        DeclarationKind::Template,
        DeclarationKind::Type,
        DeclarationKind::Collection,
        DeclarationKind::Token,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DeclarationKind::Page => "page",
            DeclarationKind::Template => "template",
            DeclarationKind::Type => "type",
            DeclarationKind::Collection => "collection",
            DeclarationKind::Token => "token",
        }
    }
}

/// The scope a host gives a session at `open`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkScope {
    pub mode: ScopeMode,
    /// The nodes the session may change, by their identities in the
    /// document `open` read (08 §6.1); a page is named by its file, as
    /// commands name it. An `existing` scope's root is the whole package,
    /// which no identity names, so it lists none.
    pub roots: Vec<String>,
    /// The new declarations the session may add outside its roots.
    pub additions: Vec<DeclarationKind>,
}

impl WorkScope {
    /// Reads a scope as `open` takes it, `{mode, roots?, additions?}`, with
    /// the same defaults and refusals; the error is the `invalid-scope`
    /// message. Whether each root names a node is `open`'s to judge.
    pub fn read(value: &Json) -> std::result::Result<WorkScope, String> {
        read(value).map_err(|error| error.message)
    }
}

/// How a node differs from the accepted document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    Added,
    Removed,
    Changed,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Change::Added => "added",
            Change::Removed => "removed",
            Change::Changed => "changed",
        }
    }
}

/// The class of a [`ScopeFinding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeCode {
    /// A change the scope does not allow.
    OutOfScope,
    /// A change that weakens the token policy of the baseline: a strict or
    /// scope given up or narrowed, a collection deleted or retyped, a used
    /// entry deleted, a parameter range or `var(c)` limit loosened.
    PolicyWeakened,
}

impl ScopeCode {
    pub fn label(self) -> &'static str {
        match self {
            ScopeCode::OutOfScope => "out-of-scope",
            ScopeCode::PolicyWeakened => "policy-weakened",
        }
    }
}

/// One change of a candidate that its session's scope refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeFinding {
    pub code: ScopeCode,
    pub identity: String,
    pub change: Change,
    pub reason: String,
}

/// The changes of `candidate` from `accepted` that `scope` refuses, in
/// file order. `provenance` is the session's: its baseline is the document
/// `open` read, and it follows every edit accepted since. `moves` is how
/// the candidate's transaction moved the accepted document's identities.
/// An `existing` scope's root is the whole package, so it allows every
/// change.
pub(crate) fn scope_allows(
    provenance: &Provenance,
    accepted: &Package,
    candidate: &Package,
    moves: &IdentityMap,
    scope: &WorkScope,
) -> Vec<ScopeFinding> {
    judged(provenance, accepted, candidate, moves, scope, &OnceCell::new())
}

/// Asset files are whole source nodes (08 §7). The current scope contract
/// has no asset addition kind; an import outside explicit roots therefore
/// needs an existing whole-package scope. It never inherits a page's scope.
pub(super) fn asset_files_allows(
    accepted: &[(String, Content)],
    candidate: &[(String, Content)],
    scope: &WorkScope,
) -> Vec<ScopeFinding> {
    if scope.mode == ScopeMode::Existing {
        return Vec::new();
    }
    fn assets(files: &[(String, Content)]) -> BTreeMap<&str, &Content> {
        files
            .iter()
            .filter(|(path, _)| path.starts_with("assets/"))
            .map(|(path, file)| (path.as_str(), file))
            .collect()
    }
    let (before, after) = (assets(accepted), assets(candidate));
    let paths: BTreeSet<&str> = before.keys().chain(after.keys()).copied().collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let (old, new) = (before.get(path), after.get(path));
            let equal = old == new
                || old.zip(new).is_some_and(|(old, new)| {
                    old.bytes().zip(new.bytes()).is_some_and(|(old, new)| old == new)
                });
            if equal || scope.roots.iter().any(|root| within(path, root)) {
                return None;
            }
            let change = if old.is_none() {
                Change::Added
            } else if new.is_none() {
                Change::Removed
            } else {
                Change::Changed
            };
            Some(ScopeFinding {
                code: ScopeCode::OutOfScope,
                identity: path.to_string(),
                change,
                reason:
                    "The asset file is outside this scope's roots; this scope declares no asset additions."
                        .into(),
            })
        })
        .collect()
}

/// The rule of [`scope_allows`] for an editor's options: it admits the
/// candidates the function finds nothing in. The baseline's nodes are read
/// once for all of them; the provenance does not change while the editor
/// asks.
pub(super) fn admission(scope: &WorkScope, provenance: &Rc<Provenance>) -> Admission {
    let (scope, provenance, baseline) = (scope.clone(), provenance.clone(), OnceCell::new());
    Admission::new(move |accepted, candidate, moves| {
        judged(&provenance, accepted, candidate, moves, &scope, &baseline).is_empty()
    })
}

/// The baseline's identities, and where those nodes are now.
type BaselineNodes = (WordSet<String>, WordSet<String>);

/// [`scope_allows`], reading the baseline's nodes into `baseline` when a
/// change is outside every root, or from it.
fn judged(
    provenance: &Provenance,
    accepted: &Package,
    candidate: &Package,
    moves: &IdentityMap,
    scope: &WorkScope,
    baseline: &OnceCell<BaselineNodes>,
) -> Vec<ScopeFinding> {
    // The baseline's token policy holds in every mode (pipeline item 5).
    let policy = policy_findings(provenance, accepted, candidate, moves);
    if scope.mode == ScopeMode::Existing {
        return policy;
    }
    let difference = Difference::new(accepted, candidate, moves);
    let roots: Vec<String> = scope.roots.iter().filter_map(|root| provenance.image(root)).collect();
    let judge = Judge {
        provenance,
        scope,
        old: &difference.old,
        new: &difference.new,
        mapped: &difference.mapped,
        moved_roots: roots.iter().filter_map(|root| image_of(moves, root)).collect(),
        roots,
        baseline,
    };
    let mut findings = Vec::new();
    // Engine is derived metadata, not a grant to change the manifest.
    // The exact native calculation must match; every other manifest or
    // source change still passes the ordinary scope judgment below.
    let derived_engine =
        candidate.manifest.options.iter().find(|(k, _)| k == "engine").is_some_and(|(_, m)| {
            m.value
                == Value::text(&crate::editor::requirements::required_engine(
                    candidate,
                    provenance.source_context(),
                ))
        });
    for (change, identity) in difference.changes() {
        if derived_engine && change != Change::Removed && identity == "package.dsn#manifest/option:engine" {
            continue;
        }
        if let Some(reason) = judge.refusal(change, identity) {
            let identity = identity.to_string();
            findings.push(ScopeFinding { code: ScopeCode::OutOfScope, identity, change, reason });
        }
    }
    findings.extend(policy);
    findings
}

/// The token policy of a baseline (shared agent pipeline item 5, plan B):
/// its collections with their types, strictness and what their scopes
/// cover, the entries some `var()` of it reads, and its limited and
/// ranged template parameters. Nodes a session makes are never in it.
#[derive(Debug)]
pub(crate) struct Policy {
    collections: Vec<CollectionPolicy>,
    /// `variables/c.dsn#c/entry:e` identities that a `var()` reads.
    used: Vec<String>,
    parameters: Vec<ParameterPolicy>,
}

#[derive(Debug)]
struct CollectionPolicy {
    identity: String,
    ty: Option<crate::types::Type>,
    strict: bool,
    covered: BTreeSet<&'static str>,
}

#[derive(Debug)]
struct ParameterPolicy {
    /// `<file>#<root>@structure.parameters:$<name>`.
    identity: String,
    range: Option<crate::check::Range>,
    /// The identity of the collection a `var(c)` type names.
    limit: Option<String>,
}

fn collection_identity(name: &str) -> String {
    format!("variables/{name}.dsn#{name}")
}

/// Every `var(c.e)` in a value.
fn variables_in(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| variables_in(item, out)),
        Value::Record(record) => record.iter().for_each(|(_, v)| variables_in(v, out)),
        Value::Expr(node) => {
            if let Node::Variable { collection, entry } = &**node {
                out.push(format!("{}/entry:{entry}", collection_identity(collection)));
                return;
            }
            crate::syntax::normal::for_each_child(node, &mut |child| variables_in(child, out));
        }
        _ => {}
    }
}

/// A template's parameter declarations.
fn parameters(tree: &ThingTree) -> Vec<&crate::syntax::node::DeclEntry> {
    match tree.root().and_then(|root| root.property("structure.parameters")).and_then(|m| m.value.as_node()) {
        Some(Node::Declarations { entries }) => entries.iter().collect(),
        _ => Vec::new(),
    }
}

impl Policy {
    /// Human-adopted policy is fresh at the new source epoch. Unchanged
    /// session-owned policy remains free; a human modification or reference
    /// protects it, including across later unrelated reconciliations.
    pub(super) fn reconciled(
        provenance: &Provenance,
        before: &Package,
        after: &Package,
        owned: &WordSet<String>,
    ) -> Policy {
        let inherited = provenance.policy();
        let protected_collections: WordSet<String> =
            inherited.collections.iter().filter_map(|p| provenance.image(&p.identity)).collect();
        let protected_parameters: WordSet<String> =
            inherited.parameters.iter().filter_map(|p| provenance.image(&p.identity)).collect();
        let protected_used: WordSet<String> =
            inherited.used.iter().filter_map(|id| provenance.image(id)).collect();
        let previous = Self::of(before);
        let mut policy = Self::of(after);
        let collections: BTreeMap<_, _> =
            previous.collections.iter().map(|p| (p.identity.as_str(), p)).collect();
        policy.collections.retain(|p| {
            !owned.contains(&p.identity)
                || protected_collections.contains(&p.identity)
                || collections
                    .get(p.identity.as_str())
                    .is_none_or(|old| old.ty != p.ty || old.strict != p.strict || old.covered != p.covered)
        });
        let protected: WordSet<String> = policy.collections.iter().map(|p| p.identity.clone()).collect();
        policy.used.retain(|id| {
            !owned.contains(id)
                || protected_used.contains(id)
                || previous.used.binary_search(id).is_err()
                || id.split_once("/entry:").is_some_and(|(collection, _)| protected.contains(collection))
        });
        let parameters: BTreeMap<_, _> =
            previous.parameters.iter().map(|p| (p.identity.as_str(), p)).collect();
        policy.parameters.retain(|p| {
            !owned.contains(&p.identity)
                || protected_parameters.contains(&p.identity)
                || parameters
                    .get(p.identity.as_str())
                    .is_none_or(|old| old.range != p.range || old.limit != p.limit)
        });
        policy
    }

    pub(crate) fn of(baseline: &Package) -> Policy {
        let types = crate::check::package_types(baseline);
        let collections = baseline
            .variables
            .values()
            .map(|c| {
                let ty = crate::check::tokens::collection_type(c);
                let (strict, covered) = match (&c.scope, &ty) {
                    (Some(scope), Some(ty)) => {
                        (scope.strict, crate::check::tokens::covered(scope, ty, &types))
                    }
                    (Some(scope), None) => (scope.strict, BTreeSet::new()),
                    _ => (false, BTreeSet::new()),
                };
                let ty = ty.map(|ty| expanded(&ty, &types, &mut Vec::new()));
                CollectionPolicy { identity: collection_identity(&c.name), ty, strict, covered }
            })
            .collect();
        let mut used = Vec::new();
        for (_, tree) in baseline.source_trees() {
            for thing in &tree.things {
                for member in thing.arguments.values().chain(thing.properties.iter().map(|(_, m)| m)) {
                    variables_in(&member.value, &mut used);
                }
            }
        }
        for c in baseline.variables.values() {
            for entry in &c.entries {
                variables_in(&entry.value, &mut used);
                for mode in entry.modes.iter().flatten() {
                    variables_in(&mode.value, &mut used);
                }
            }
        }
        used.sort();
        used.dedup();
        let mut parameters = Vec::new();
        for (name, tree) in baseline.templates() {
            let Some(root) = tree.root() else { continue };
            for entry in self::parameters(tree) {
                let range = entry.range.as_deref().and_then(crate::check::parameter_range);
                let limit = entry.ty.as_ref().and_then(crate::check::tokens::limit).map(collection_identity);
                if range.is_some() || limit.is_some() {
                    parameters.push(ParameterPolicy {
                        identity: format!(
                            "templates/{name}.dsn#{}@structure.parameters:${}",
                            root.name, entry.name
                        ),
                        range,
                        limit,
                    });
                }
            }
        }
        Policy { collections, used, parameters }
    }
}

/// `ty` with each named type replaced by its definition in `env`: what
/// the type means apart from the names it is written with, so a type of
/// the baseline and one of a candidate compare. A name met again inside
/// its own definition stays a name.
fn expanded(ty: &Type, env: &dyn TypeEnv, open: &mut Vec<TypeName>) -> Type {
    match ty {
        Type::Named(name) if !open.contains(name) => match env.named(name) {
            Some(named) => {
                open.push(name.clone());
                let out = expanded(&named.definition, env, open);
                open.pop();
                out
            }
            None => ty.clone(),
        },
        Type::List(t) => Type::List(Box::new(expanded(t, env, open))),
        Type::Map(t) => Type::Map(Box::new(expanded(t, env, open))),
        Type::Source(t) => Type::Source(Box::new(expanded(t, env, open))),
        Type::Handle(t) => Type::Handle(Box::new(expanded(t, env, open))),
        Type::Stream(t) => Type::Stream(Box::new(expanded(t, env, open))),
        Type::Optional(t) => Type::optional(expanded(t, env, open)),
        Type::Record(fields) => Type::Record(
            fields.iter().map(|f| Field { name: f.name.clone(), ty: expanded(&f.ty, env, open) }).collect(),
        ),
        Type::Union(members) => {
            let members: Vec<Type> = members.iter().map(|m| expanded(m, env, open)).collect();
            Type::union(members).unwrap_or_else(|_| ty.clone())
        }
        other => other.clone(),
    }
}

/// Whether the range `inner` lies within `outer` (both clamping ranges).
fn within_range(inner: &crate::check::Range, outer: &crate::check::Range) -> bool {
    let low = outer.min.is_none_or(|(m, _)| inner.min.is_some_and(|(n, _)| n >= m));
    let high = outer.max.is_none_or(|(m, _)| inner.max.is_some_and(|(n, _)| n <= m));
    low && high && (!outer.integer || inner.integer) && (!outer.px_only || inner.px_only)
}

/// The changes of `candidate` that weaken the baseline's token policy, in
/// the policy's order. Parts the candidate provably did not change from
/// the accepted document, which held the policy, are not read again.
fn policy_findings(
    provenance: &Provenance,
    accepted: &Package,
    candidate: &Package,
    moves: &IdentityMap,
) -> Vec<ScopeFinding> {
    let policy = provenance.policy();
    let declarations_unchanged = accepted.variables.len() == candidate.variables.len()
        && accepted
            .variables
            .iter()
            .zip(&candidate.variables)
            .all(|((a, x), (b, y))| a == b && unchanged(x, y))
        && match (&accepted.types, &candidate.types) {
            (Some(a), Some(b)) => unchanged(a, b),
            (None, None) => true,
            _ => false,
        }
        && match (&accepted.contract, &candidate.contract) {
            (Some(a), Some(b)) => unchanged(a, b),
            (None, None) => true,
            _ => false,
        };
    let templates_unchanged = accepted.templates.len() == candidate.templates.len()
        && accepted
            .templates
            .iter()
            .zip(&candidate.templates)
            .all(|((a, x), (b, y))| a == b && unchanged(x, y));
    let image = |identity: &str| provenance.image(identity).and_then(|at| image_of(moves, &at));
    let mut findings = Vec::new();
    let mut weakened = |identity: String, change: Change, reason: &str| {
        findings.push(ScopeFinding {
            code: ScopeCode::PolicyWeakened,
            identity,
            change,
            reason: reason.to_string(),
        })
    };
    let mut removed_collections: Vec<&str> = Vec::new();
    if !declarations_unchanged {
        let types = crate::check::package_types(candidate);
        for c in &policy.collections {
            let now = image(&c.identity);
            let found = now
                .as_deref()
                .and_then(|at| at.rsplit_once('#'))
                .and_then(|(_, name)| candidate.variables.get(name));
            let (Some(now), Some(found)) = (now, found) else {
                removed_collections.push(&c.identity);
                let at = provenance.image(&c.identity).unwrap_or_else(|| c.identity.clone());
                weakened(at, Change::Removed, "It deletes a collection of the baseline.");
                continue;
            };
            let ty = crate::check::tokens::collection_type(found);
            let same = match (&c.ty, &ty) {
                (Some(before), Some(after)) => {
                    crate::types::equivalent(before, &expanded(after, &types, &mut Vec::new()), &types)
                }
                (None, None) => true,
                _ => false,
            };
            if !same {
                weakened(
                    format!("{now}/type"),
                    Change::Changed,
                    "It changes the type of a collection of the baseline.",
                );
            }
            if c.strict || !c.covered.is_empty() {
                match &found.scope {
                    None => weakened(
                        format!("{now}/scope"),
                        Change::Removed,
                        "It removes the scope of a collection of the baseline.",
                    ),
                    Some(scope) => {
                        let covered = ty
                            .as_ref()
                            .map(|ty| crate::check::tokens::covered(scope, ty, &types))
                            .unwrap_or_default();
                        if (c.strict && !scope.strict) || !c.covered.is_subset(&covered) {
                            weakened(
                                format!("{now}/scope"),
                                Change::Changed,
                                "It gives up `strict` or narrows what the scope of a collection of the baseline covers.",
                            );
                        }
                    }
                }
            }
        }
        for entry in &policy.used {
            if removed_collections.iter().any(|c| within(entry, c)) {
                continue;
            }
            let found = image(entry).filter(|at| {
                let Some((collection, name)) = at.split_once("/entry:") else { return false };
                collection
                    .rsplit_once('#')
                    .and_then(|(_, c)| candidate.variables.get(c))
                    .is_some_and(|c| c.entries.iter().any(|e| e.name == name))
            });
            if found.is_none() {
                let at = provenance.image(entry).unwrap_or_else(|| entry.clone());
                weakened(at, Change::Removed, "It deletes an entry that the baseline reads with `var()`.");
            }
        }
    }
    if !templates_unchanged || !declarations_unchanged {
        for p in &policy.parameters {
            let Some(now) = image(&p.identity) else { continue };
            let Some((line, name)) = now.split_once("@structure.parameters:$") else { continue };
            let template = line
                .split_once('#')
                .and_then(|(file, _)| file.strip_prefix("templates/")?.strip_suffix(".dsn"));
            let Some(tree) = template.and_then(|t| candidate.template(t)) else { continue };
            let Some(entry) = parameters(tree).into_iter().find(|e| &*e.name == name) else {
                weakened(
                    now,
                    Change::Removed,
                    "It deletes a limited or ranged parameter of a baseline template.",
                );
                continue;
            };
            if let Some(before) = &p.range {
                let after = entry.range.as_deref().and_then(crate::check::parameter_range);
                if !after.is_some_and(|after| within_range(&after, before)) {
                    weakened(
                        now.clone(),
                        Change::Changed,
                        "It loosens or removes the range of a baseline parameter.",
                    );
                    continue;
                }
            }
            if let Some(before) = &p.limit {
                let after = entry.ty.as_ref().and_then(crate::check::tokens::limit).map(collection_identity);
                if after.as_deref() != image(before).as_deref() {
                    weakened(
                        now,
                        Change::Changed,
                        "It removes or changes the `var(c)` limit of a baseline parameter.",
                    );
                }
            }
        }
    }
    findings
}

/// The nodes that `candidate` adds, removes and changes from `accepted`,
/// by the difference `scope_allows` reads, in file order. `moves` is how
/// the edits from `accepted` to `candidate` moved identities.
pub(super) fn difference(
    accepted: &Package,
    candidate: &Package,
    moves: &IdentityMap,
) -> Vec<(Change, String)> {
    let difference = Difference::new(accepted, candidate, moves);
    difference.changes().map(|(change, identity)| (change, identity.to_string())).collect()
}

/// The structural identity difference of a candidate from the accepted
/// document: the nodes of the files compared, where the transaction put
/// the accepted ones, and each compared file's nodes in the two indexes.
struct Difference {
    old: Index,
    new: Index,
    mapped: Mapped,
    files: Vec<(Range<usize>, Range<usize>)>,
}

impl Difference {
    fn new(accepted: &Package, candidate: &Package, moves: &IdentityMap) -> Self {
        let before = sources(accepted);
        let after = sources(candidate);
        // A file reads the same when the transaction deleted nodes of it and
        // added the same ones again, so the files it moved nodes out of or
        // into are compared too.
        let moved: BTreeSet<&str> = moves
            .identities()
            .map(|identity| identity.split_once('#').map_or(identity, |(file, _)| file))
            .collect();
        let paths: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
        let (mut old, mut new) = (Index::default(), Index::default());
        let mut files = Vec::new();
        for path in paths {
            let (from, to) = (before.get(path), after.get(path));
            if let (Some(from), Some(to)) = (from, to)
                && from.unchanged(to)
                && !moved.contains(path.as_str())
            {
                continue;
            }
            let (olds, news) = (old.parts.len(), new.parts.len());
            if let Some(file) = from {
                file.index(path, true, &mut old);
            }
            if let Some(file) = to {
                file.index(path, true, &mut new);
            }
            files.push((olds..old.parts.len(), news..new.parts.len()));
        }
        let mapped = Mapped::new(&old, &new, moves);
        Difference { old, new, mapped, files }
    }

    /// Each different identity of the compared files, file by file.
    fn changes(&self) -> impl Iterator<Item = (Change, &str)> {
        self.files
            .iter()
            .flat_map(|(olds, news)| self.mapped.difference(&self.old, &self.new, olds.clone(), news.clone()))
    }
}

/// The accepted nodes of the compared files, where the candidate's
/// transaction put them (08 §6.1).
struct Mapped {
    /// Each accepted node's identity in the candidate, by its position in
    /// the accepted index; `None` once the transaction deleted it.
    images: Vec<Option<String>>,
    /// The candidate nodes that accepted nodes became, and which ones.
    sources: WordMap<String, usize>,
}

impl Mapped {
    fn new(old: &Index, new: &Index, moves: &IdentityMap) -> Self {
        let images: Vec<Option<String>> =
            old.parts.iter().map(|part| image_of(moves, &part.identity)).collect();
        let mut sources = WordMap::default();
        for (at, image) in images.iter().enumerate() {
            if let Some(image) = image
                && new.get(image).is_some()
            {
                sources.entry(image.clone()).or_insert(at);
            }
        }
        Mapped { images, sources }
    }

    /// Whether the transaction left the accepted node at `at` at its own
    /// identity.
    fn kept(&self, old: &Index, at: usize) -> bool {
        matches!(
            (self.images.get(at), old.parts.get(at)),
            (Some(Some(image)), Some(part)) if *image == part.identity
        )
    }

    /// The identities that differ in one compared file, by the positions
    /// of its nodes in the two indexes: removed and changed in `old`'s
    /// order, then added in `new`'s. An accepted node the transaction
    /// deleted or moved is removed, and a node that is not an accepted node
    /// kept at its identity is added.
    fn difference<'a>(
        &self,
        old: &'a Index,
        new: &'a Index,
        olds: Range<usize>,
        news: Range<usize>,
    ) -> Vec<(Change, &'a str)> {
        let mut out = Vec::new();
        for at in olds {
            let Some(part) = old.parts.get(at) else { continue };
            match new.get(&part.identity).filter(|_| self.kept(old, at)) {
                None if part.empty_section() => {}
                None => out.push((Change::Removed, part.identity.as_str())),
                Some(other)
                    if part.content != other.content
                        || self.old_order(part, new) != self.new_order(new, other) =>
                {
                    out.push((Change::Changed, part.identity.as_str()));
                }
                Some(_) => {}
            }
        }
        for part in new.parts.get(news).unwrap_or_default() {
            let kept = old.at.get(&part.identity).is_some_and(|&at| self.kept(old, at));
            if !kept && !part.empty_section() {
                out.push((Change::Added, part.identity.as_str()));
            }
        }
        out
    }

    /// The ordered nodes of the accepted `part` that the candidate has,
    /// where it has them, in order.
    fn old_order(&self, part: &Part, new: &Index) -> Vec<&str> {
        part.order
            .iter()
            .filter_map(|&at| self.images.get(at)?.as_deref())
            .filter(|image| new.get(image).is_some())
            .collect()
    }

    /// The ordered nodes of the candidate `part` that accepted nodes
    /// became, in order.
    fn new_order<'a>(&self, new: &'a Index, part: &Part) -> Vec<&'a str> {
        part.order
            .iter()
            .filter_map(|&at| new.parts.get(at))
            .map(|child| child.identity.as_str())
            .filter(|identity| self.sources.contains_key(*identity))
            .collect()
    }
}

/// What `scope_allows` reads besides the difference.
struct Judge<'a> {
    provenance: &'a Provenance,
    scope: &'a WorkScope,
    old: &'a Index,
    new: &'a Index,
    mapped: &'a Mapped,
    /// The roots, where they are in the accepted document.
    roots: Vec<String>,
    /// The roots, where they are in the candidate.
    moved_roots: Vec<String>,
    /// The baseline's identities, and where those nodes are now; read when
    /// a change is outside every root.
    baseline: &'a OnceCell<BaselineNodes>,
}

impl<'a> Judge<'a> {
    fn baseline(&self) -> &'a BaselineNodes {
        let provenance = self.provenance;
        self.baseline.get_or_init(|| {
            let mut index = Index::default();
            for (path, file) in sources(provenance.baseline()) {
                file.index(&path, false, &mut index);
            }
            let identities: WordSet<String> = index.parts.into_iter().map(|part| part.identity).collect();
            let images = identities.iter().filter_map(|identity| provenance.image(identity)).collect();
            (identities, images)
        })
    }

    /// Why the scope refuses the change of `identity`, or `None` when it
    /// allows it. A removed or changed node is judged where it is in the
    /// accepted document, an added one where it is in the candidate.
    fn refusal(&self, change: Change, identity: &str) -> Option<String> {
        let roots = if change == Change::Added { &self.moved_roots } else { &self.roots };
        if roots.iter().any(|root| within(identity, root)) {
            return None;
        }
        // The accepted node and its ancestors; for an added node, the
        // accepted nodes that it and its ancestors in the candidate are,
        // nearest first. The session owns one of them, or it is not the
        // session's.
        let (old, new, mapped) = (self.old, self.new, self.mapped);
        let lineage: Vec<&str> = match change {
            Change::Added => std::iter::once(identity)
                .chain(ancestors(new, identity))
                .filter_map(|node| mapped.sources.get(node).and_then(|&at| old.parts.get(at)))
                .map(|part| part.identity.as_str())
                .collect(),
            Change::Removed | Change::Changed => {
                std::iter::once(identity).chain(ancestors(old, identity)).collect()
            }
        };
        if !lineage.is_empty() {
            let (_, images) = self.baseline();
            if lineage.iter().any(|node| self.provenance.retained_owned(node) || !images.contains(*node)) {
                return None;
            }
        }
        if change == Change::Added
            && let Some((kind, declaration)) = declaration(identity, |node| mapped.sources.contains_key(node))
            && !mapped.sources.contains_key(&declaration)
            && !self.baseline().0.contains(&declaration)
        {
            if self.scope.additions.contains(&kind) {
                return None;
            }
            return Some(format!("It adds a new {}, which this work scope does not add.", kind.label()));
        }
        // A node no accepted node became is placed in its nearest one.
        let nearest = match change {
            Change::Added if !mapped.sources.contains_key(identity) => lineage.first(),
            _ => None,
        };
        Some(match nearest {
            Some(start) => format!(
                "Its nearest node in the accepted document, `{start}`, is outside the work scope's roots and was not made in this session."
            ),
            None => "It is outside the work scope's roots and was not made in this session.".to_string(),
        })
    }
}

/// The new top-level declaration an added node would belong to, by its
/// kind and identity: its page, template or collection file, its type, or
/// its entry of a collection that an accepted node became (`accepted`).
fn declaration(identity: &str, accepted: impl Fn(&str) -> bool) -> Option<(DeclarationKind, String)> {
    let (file, path) = identity.split_once('#')?;
    let (folder, stem) = match file.split_once('/') {
        Some((folder, name)) => (folder, name.strip_suffix(".dsn")?),
        None => (file, ""),
    };
    match folder {
        "pages" => Some((DeclarationKind::Page, format!("{file}#page:{stem}"))),
        "templates" => Some((DeclarationKind::Template, format!("{file}#{stem}"))),
        "variables" => {
            let collection = format!("{file}#{stem}");
            if !accepted(&collection) {
                return Some((DeclarationKind::Collection, collection));
            }
            let entry = path.strip_prefix(stem)?.strip_prefix("/entry:")?.split('/').next()?;
            Some((DeclarationKind::Token, format!("{collection}/entry:{entry}")))
        }
        "types.dsn" | "contract.dsn" => {
            let name = path.strip_prefix("type:")?.split('/').next()?;
            Some((DeclarationKind::Type, format!("{file}#type:{name}")))
        }
        _ => None,
    }
}

/// The identities of the ancestors of `identity` in `index`, nearest first.
fn ancestors<'a>(index: &'a Index, identity: &str) -> impl Iterator<Item = &'a str> {
    let mut at = index.get(identity).and_then(|part| part.parent);
    std::iter::from_fn(move || {
        let part = index.parts.get(at?)?;
        at = part.parent;
        Some(part.identity.as_str())
    })
}

/// A node of a file.
struct Part {
    identity: String,
    parent: Option<usize>,
    content: String,
    /// The nodes inside it whose order is authored, in order.
    order: Vec<usize>,
    /// A section that holds its parent's entries: the file node of
    /// `contract.dsn` and `types.dsn`, a page's placements, a manifest's
    /// `uses` and `renames`. Without content of its own it comes and goes
    /// with its entries and is no change.
    section: bool,
}

impl Part {
    fn empty_section(&self) -> bool {
        self.section && self.content.is_empty()
    }
}

/// A structural index of the real native document, without materializing
/// runtime nodes or consulting another application's state.
fn indexed(package: &Package) -> Index {
    let mut index = Index::default();
    for (path, source) in sources(package) {
        source.index(&path, false, &mut index);
    }
    index
}

/// Preserve previous agent-created origins, including their descendants,
/// while making every independently introduced human identity baseline.
/// The set is bounded by the current document, not by past merge history.
pub(super) fn retained_owned(provenance: &Provenance, before: &Package, after: &Package) -> WordSet<String> {
    let baseline = indexed(provenance.baseline());
    let protected: WordSet<String> = baseline
        .parts
        .iter()
        .filter_map(|p| provenance.image(&p.identity))
        .filter(|id| !provenance.retained_owned(id))
        .collect();
    let before = indexed(before);
    let mut inherited = Vec::with_capacity(before.parts.len());
    let mut owned = WordSet::default();
    // The native index appends a parent before its children. Propagate
    // ownership once, without rescanning every ancestor of a deep tree.
    for part in &before.parts {
        let is_owned = provenance.retained_owned(&part.identity)
            || !protected.contains(&part.identity)
            || part.parent.and_then(|at| inherited.get(at)).copied().unwrap_or(false);
        inherited.push(is_owned);
        if is_owned {
            owned.insert(part.identity.clone());
        }
    }
    let after = indexed(after);
    let mut inherited = Vec::with_capacity(after.parts.len());
    let mut retained = WordSet::default();
    for part in &after.parts {
        let is_owned = owned.contains(&part.identity)
            || part.parent.and_then(|at| inherited.get(at)).copied().unwrap_or(false);
        inherited.push(is_owned);
        if is_owned {
            retained.insert(part.identity.clone());
        }
    }
    retained
}

/// Carry the same grants into the new provenance epoch. A disappeared
/// root is revoked rather than retargeted to a different human object.
/// Mode and declaration additions are copied exactly, with no widening.
pub(super) fn reconciled_scope(
    scope: &WorkScope,
    provenance: &Provenance,
    lines: &[(String, String)],
    files: &BTreeMap<String, Vec<u8>>,
) -> WorkScope {
    // The same native line map that open accepts is the identity authority.
    // The narrower structural-difference index is not a root catalogue.
    let nodes: WordSet<&str> = lines.iter().map(|(identity, _)| identity.as_str()).collect();
    let mut result = scope.clone();
    result.roots = scope
        .roots
        .iter()
        .filter_map(|root| provenance.image(root))
        .filter(|root| nodes.contains(root.as_str()) || (!root.contains('#') && files.contains_key(root)))
        .collect();
    result
}

/// The nodes of some files, file by file in the order the printer writes
/// them; their identities name their files.
#[derive(Default)]
struct Index {
    parts: Vec<Part>,
    at: WordMap<String, usize>,
}

impl Index {
    fn get(&self, identity: &str) -> Option<&Part> {
        self.at.get(identity).and_then(|&at| self.parts.get(at))
    }
}

/// A `.dsn` file of a document.
enum Source<'a> {
    Manifest(u32, &'a Manifest),
    Contract(&'a Contract),
    Types(&'a TypeFile),
    Collection(&'a Collection),
    Page(&'a DesignPage),
    Template(&'a ThingTree),
    Sample(&'a Sample),
}

/// The `.dsn` files of `package`, by their paths (08 §1.2).
fn sources(package: &Package) -> BTreeMap<String, Source<'_>> {
    let mut files = BTreeMap::new();
    files.insert("package.dsn".to_string(), Source::Manifest(package.language, &package.manifest));
    if let Some(contract) = &package.contract {
        files.insert("contract.dsn".to_string(), Source::Contract(contract));
    }
    if let Some(types) = &package.types {
        files.insert("types.dsn".to_string(), Source::Types(types));
    }
    for (name, collection) in &package.variables {
        files.insert(format!("variables/{name}.dsn"), Source::Collection(collection));
    }
    for (name, page) in &package.pages {
        files.insert(format!("pages/{name}.dsn"), Source::Page(page));
    }
    for (name, tree) in &package.templates {
        files.insert(format!("templates/{name}.dsn"), Source::Template(tree));
    }
    for (name, sample) in &package.samples {
        files.insert(format!("samples/{name}.dsn"), Source::Sample(sample));
    }
    files
}

impl Source<'_> {
    /// Whether `other` is provably the same file; `false` when unsure.
    fn unchanged(&self, other: &Source<'_>) -> bool {
        match (self, other) {
            (Source::Manifest(a, x), Source::Manifest(b, y)) => a == b && unchanged(*x, *y),
            (Source::Contract(x), Source::Contract(y)) => unchanged(*x, *y),
            (Source::Types(x), Source::Types(y)) => unchanged(*x, *y),
            (Source::Collection(x), Source::Collection(y)) => unchanged(*x, *y),
            (Source::Page(x), Source::Page(y)) => unchanged(*x, *y),
            (Source::Template(x), Source::Template(y)) => unchanged(*x, *y),
            (Source::Sample(x), Source::Sample(y)) => unchanged(*x, *y),
            _ => false,
        }
    }

    /// Adds the nodes of the file's normal form (08 §5.1) to `index`; with
    /// `contents`, also what each holds.
    fn index(&self, path: &str, contents: bool, index: &mut Index) {
        let mut walk = Walk { path, contents, index: std::mem::take(index) };
        match self {
            Source::Manifest(language, manifest) => {
                walk.manifest(*language, &normal::normalize_manifest(manifest));
            }
            Source::Contract(contract) => walk.contract(&normal::normalize_contract(contract)),
            Source::Types(types) => {
                let types = normal::normalize_types(types);
                let file =
                    walk.part(format!("{path}#file"), None, true, |out| section_note(out, &types.file));
                walk.types(&types.types, file);
            }
            Source::Collection(collection) => walk.collection(&normal::normalize_collection(collection)),
            Source::Page(page) => walk.page(&normal::normalize_page(page)),
            Source::Template(tree) => {
                let tree = normal::normalize_tree(tree);
                walk.thing(&tree, tree.root, None, &mut Vec::new());
            }
            Source::Sample(sample) => walk.sample(&normal::normalize_sample(sample)),
        }
        *index = walk.index;
    }
}

/// Appends a value's canonical one-line source.
fn value(out: &mut String, key: &str, value: &Value) {
    match format_value(key, value, true) {
        Some(source) => out.push_str(&source),
        None => {
            let _ = write!(out, "{value:?}");
        }
    }
}

/// Appends comments, which are content too (08 §7 item 2), after a
/// separator that keeps each field in its place.
fn note<T: Debug>(out: &mut String, note: &Option<T>) {
    out.push('\u{0}');
    if let Some(note) = note {
        let _ = write!(out, "{note:?}");
    }
}

/// A section's content: its comments, and nothing without them.
fn section_note<T: Debug>(out: &mut String, comments: &Option<T>) {
    if comments.is_some() {
        note(out, comments);
    }
}

fn member(out: &mut String, key: &str, member: &Member) {
    value(out, key, &member.value);
    note(out, &member.note);
}

/// Indexes the nodes of one file as the line map names them (08 §6.3).
struct Walk<'a> {
    path: &'a str,
    contents: bool,
    index: Index,
}

impl Walk<'_> {
    fn part(
        &mut self,
        identity: String,
        parent: Option<usize>,
        section: bool,
        content: impl FnOnce(&mut String),
    ) -> usize {
        let mut text = String::new();
        if self.contents {
            content(&mut text);
        }
        let at = self.index.parts.len();
        self.index.at.insert(identity.clone(), at);
        self.index.parts.push(Part { identity, parent, content: text, order: Vec::new(), section });
        at
    }

    fn order(&mut self, at: usize, order: Vec<usize>) {
        if let Some(part) = self.index.parts.get_mut(at) {
            part.order = order;
        }
    }

    fn options(&mut self, base: &str, parent: usize, options: &[(String, Member)]) {
        for (name, value) in options {
            self.part(format!("{base}/option:{name}"), Some(parent), false, |out| member(out, name, value));
        }
    }

    fn manifest(&mut self, language: u32, manifest: &Manifest) {
        let base = format!("{}#manifest", self.path);
        let at = self.part(base.clone(), None, false, |out| {
            let _ = write!(out, "{language} {}/{}", manifest.owner, manifest.name);
            note(out, &manifest.note);
            note(out, &manifest.file);
        });
        self.options(&base, at, &manifest.options);
        if let Some(uses) = &manifest.uses {
            let section =
                self.part(format!("{base}/uses"), Some(at), true, |out| section_note(out, &uses.note));
            for entry in &uses.entries {
                self.part(format!("{base}/uses:{}", entry.alias), Some(section), false, |out| {
                    out.push_str(&entry.pin);
                    note(out, &entry.note);
                });
            }
        }
        if let Some(renames) = &manifest.renames {
            let section =
                self.part(format!("{base}/renames"), Some(at), true, |out| section_note(out, &renames.note));
            let mut order = Vec::new();
            for entry in &renames.entries {
                let identity = format!("{base}/renames:{}:{}", entry.kind, escape(&entry.from));
                order.push(self.part(identity, Some(section), false, |out| {
                    out.push_str(&entry.to);
                    note(out, &entry.note);
                }));
            }
            self.order(section, order);
        }
    }

    fn contract(&mut self, contract: &Contract) {
        let file =
            self.part(format!("{}#file", self.path), None, true, |out| section_note(out, &contract.file));
        self.types(&contract.types, file);
        for (word, declarations) in [("data", &contract.data), ("action", &contract.actions)] {
            for declaration in declarations {
                self.member_decl(word, declaration, file);
            }
        }
    }

    fn types(&mut self, types: &[TypeDecl], file: usize) {
        for declaration in types {
            let base = format!("{}#type:{}", self.path, declaration.name);
            let at = self.part(base.clone(), Some(file), false, |out| note(out, &declaration.note));
            if let Some(key) = &declaration.key {
                self.part(format!("{base}/key"), Some(at), false, |out| out.push_str(key));
            }
            if let Some(alias) = &declaration.alias {
                self.part(format!("{base}/alias"), Some(at), false, |out| value(out, "", alias));
            }
            let mut order = Vec::new();
            for field in &declaration.fields {
                order.push(self.part(format!("{base}/field:{}", field.name), Some(at), false, |out| {
                    value(out, "", &field.ty);
                    note(out, &field.note);
                }));
            }
            self.order(at, order);
        }
    }

    fn member_decl(&mut self, word: &str, declaration: &MemberDecl, file: usize) {
        let base = format!("{}#{word}:{}", self.path, declaration.name);
        let at = self.part(base.clone(), Some(file), false, |out| note(out, &declaration.note));
        let mut order = Vec::new();
        for param in &declaration.params {
            let identity = format!("{base}/param:{}", param.name);
            order.push(self.part(identity, Some(at), false, |out| value(out, "", &param.ty)));
        }
        self.order(at, order);
        self.part(format!("{base}/result"), Some(at), false, |out| value(out, "", &declaration.result));
        self.options(&base, at, &declaration.options);
    }

    fn collection(&mut self, collection: &Collection) {
        let base = format!("{}#{}", self.path, collection.name);
        let at = self.part(base.clone(), None, false, |out| {
            note(out, &collection.note);
            note(out, &collection.file);
        });
        self.part(format!("{base}/type"), Some(at), false, |out| value(out, "", &collection.ty));
        if let Some(axis) = &collection.axis {
            self.part(format!("{base}/axis"), Some(at), false, |out| {
                let _ = write!(out, "{} {:?}", axis.name, axis.modes);
                note(out, &axis.note);
            });
        }
        let mut entries = Vec::new();
        for entry in &collection.entries {
            let identity = format!("{base}/entry:{}", entry.name);
            let entry_at = self.part(identity.clone(), Some(at), false, |out| {
                value(out, "", &entry.value);
                let _ = write!(out, "\u{0}{}", entry.modes.is_some());
                note(out, &entry.note);
            });
            let mut modes = Vec::new();
            for mode in entry.modes.iter().flatten() {
                modes.push(self.part(
                    format!("{identity}/mode:{}", mode.mode),
                    Some(entry_at),
                    false,
                    |out| {
                        value(out, "", &mode.value);
                        note(out, &mode.note);
                    },
                ));
            }
            self.order(entry_at, modes);
            entries.push(entry_at);
        }
        self.order(at, entries);
    }

    fn sample(&mut self, sample: &Sample) {
        let base = format!("{}#{}", self.path, sample.name);
        let at = self.part(base.clone(), None, false, |out| {
            note(out, &sample.note);
            note(out, &sample.file);
        });
        self.options(&base, at, &sample.options);
    }

    fn page(&mut self, page: &DesignPage) {
        let identity = format!("{}#page:{}", self.path, page.name);
        let at = self.part(identity.clone(), None, false, |out| {
            note(out, &page.note);
            note(out, &page.file);
        });
        let placements = self.part(format!("{identity}@placements"), Some(at), true, |out| {
            section_note(out, &page.placements_note)
        });
        for (name, point) in &page.placements {
            self.part(format!("{identity}@placements:{name}"), Some(placements), false, |out| {
                let _ = write!(out, "{} {}", point.x, point.y);
            });
        }
        let mut roots = Vec::new();
        for tree in &page.trees {
            roots.extend(self.thing(tree, tree.root, Some(at), &mut Vec::new()));
        }
        self.order(at, roots);
    }

    fn thing(
        &mut self,
        tree: &ThingTree,
        id: ThingId,
        parent: Option<usize>,
        path: &mut Vec<String>,
    ) -> Option<usize> {
        let thing = tree.get(id)?;
        path.push(thing.name.clone());
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        let identity = thing_identity(self.path, &names);
        let at = self.part(identity.clone(), parent, false, |out| {
            note(out, &thing.note);
            note(out, &thing.file);
        });
        let arguments = thing.arguments.iter().map(|(name, member)| (name.as_str(), member));
        let properties = thing.properties.iter().map(|(key, member)| (key.as_str(), member));
        for (key, line) in arguments.chain(properties) {
            self.line(&identity, at, key, line);
        }
        let mut children = Vec::new();
        for &child in &thing.children {
            children.extend(self.thing(tree, child, Some(at), path));
        }
        self.order(at, children);
        path.pop();
        Some(at)
    }

    /// An argument or property line; a declaration's entries are nodes of
    /// their own (08 §6.1 item 2).
    fn line(&mut self, thing: &str, parent: usize, key: &str, line: &Member) {
        let identity = member_identity(thing, key);
        let entries: Vec<(String, Value)> = match line.value.as_node() {
            Some(Node::Declarations { entries }) => entries
                .iter()
                .map(|entry| {
                    let single = Value::expr(Node::Declarations { entries: vec![entry.clone()] });
                    (entry_identity(&identity, &entry.name, true), single)
                })
                .collect(),
            Some(Node::EventDeclarations { entries }) => entries
                .iter()
                .map(|entry| {
                    let single = Value::expr(Node::EventDeclarations { entries: vec![entry.clone()] });
                    (entry_identity(&identity, &entry.name, false), single)
                })
                .collect(),
            _ => {
                self.part(identity, Some(parent), false, |out| member(out, key, line));
                return;
            }
        };
        let at = self.part(identity, Some(parent), false, |out| note(out, &line.note));
        let mut order = Vec::new();
        for (entry, single) in entries {
            order.push(self.part(entry, Some(at), false, |out| value(out, key, &single)));
        }
        self.order(at, order);
    }
}

/// Reads the `scope` of `open`: `{mode, roots?, additions?}`, where an
/// absent or null list is the mode's default.
pub(super) fn read(value: &Json) -> wire::Result<WorkScope> {
    let invalid = |message: String| Error::new("invalid-scope", message);
    let Json::Object(members) = value else {
        return Err(invalid("A work scope is an object.".to_string()));
    };
    let mut seen = BTreeSet::new();
    for (name, _) in members {
        if !seen.insert(name.as_str()) || !matches!(name.as_str(), "mode" | "roots" | "additions") {
            return Err(invalid(format!("`{name}` is repeated or is not a field of a work scope.")));
        }
    }
    let mode = match value.get("mode") {
        Some(Json::String(mode)) => ScopeMode::ALL.into_iter().find(|known| known.label() == mode),
        _ => None,
    }
    .ok_or_else(|| invalid("A work scope's `mode` is `new`, `existing` or `selection`.".to_string()))?;
    let list = |field: &str| -> wire::Result<Option<Vec<String>>> {
        match value.get(field) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::Array(items)) => {
                let mut seen = BTreeSet::new();
                items
                    .iter()
                    .map(|item| match item {
                        Json::String(item) if seen.insert(item.as_str()) => Ok(item.clone()),
                        _ => Err(invalid(format!("`{field}` lists distinct texts."))),
                    })
                    .collect::<wire::Result<Vec<_>>>()
                    .map(Some)
            }
            Some(_) => Err(invalid(format!("`{field}` is a list or null."))),
        }
    };
    let roots = list("roots")?;
    let additions = list("additions")?
        .map(|kinds| {
            kinds
                .iter()
                .map(|kind| {
                    DeclarationKind::ALL.into_iter().find(|known| known.label() == kind).ok_or_else(|| {
                        invalid(format!("`{kind}` is not a kind of declaration a work scope adds."))
                    })
                })
                .collect::<wire::Result<Vec<_>>>()
        })
        .transpose()?;
    match mode {
        ScopeMode::Existing => {
            if roots.is_some() || additions.is_some() {
                return Err(invalid(
                    "An `existing` scope is the whole package; it takes no `roots` or `additions`."
                        .to_string(),
                ));
            }
            Ok(WorkScope { mode, roots: Vec::new(), additions: mode.default_additions() })
        }
        ScopeMode::New => Ok(WorkScope {
            mode,
            roots: roots.unwrap_or_default(),
            additions: additions.unwrap_or_else(|| mode.default_additions()),
        }),
        ScopeMode::Selection => {
            let roots = roots
                .filter(|roots| !roots.is_empty())
                .ok_or_else(|| invalid("A `selection` scope needs at least one root.".to_string()))?;
            let additions = additions.unwrap_or_else(|| mode.default_additions());
            if additions.contains(&DeclarationKind::Page) {
                return Err(invalid("A `selection` scope adds no page; a new page is new work.".to_string()));
            }
            Ok(WorkScope { mode, roots, additions })
        }
    }
}

/// The scope as `open` and `inspect` report it; an `existing` scope's
/// lists are null: its root is the whole package.
pub(super) fn json(scope: &WorkScope) -> Json {
    let (roots, additions) = match scope.mode {
        ScopeMode::Existing => (Json::Null, Json::Null),
        _ => (
            Json::Array(scope.roots.iter().map(|root| text(root)).collect()),
            Json::Array(scope.additions.iter().map(|kind| text(kind.label())).collect()),
        ),
    };
    object(vec![("mode", text(scope.mode.label())), ("roots", roots), ("additions", additions)])
}

/// The scopes `open` takes, for `capabilities`.
pub(super) fn capabilities() -> Json {
    object(vec![
        ("modes", Json::Array(ScopeMode::ALL.iter().map(|mode| text(mode.label())).collect())),
        ("additions", Json::Array(DeclarationKind::ALL.iter().map(|kind| text(kind.label())).collect())),
    ])
}

/// The first root that names no node of the opened document: no identity
/// of its line map (08 §6.3) and no path of its files.
pub(super) fn missing_root<'a>(
    scope: &'a WorkScope,
    snapshot: &Json,
    hidden: &BTreeMap<String, Content>,
) -> Option<&'a str> {
    let has = |field: &str, root: &str| snapshot.get(field).and_then(|map| map.get(root)).is_some();
    scope
        .roots
        .iter()
        .map(String::as_str)
        .find(|root| !has("lines", root) && (hidden.contains_key(*root) || !has("files", root)))
}

/// The refusal of a candidate with these findings.
pub(super) fn refusal(findings: &[ScopeFinding]) -> Error {
    let (code, message) = if findings.iter().any(|finding| finding.code == ScopeCode::OutOfScope) {
        (ScopeCode::OutOfScope, "The candidate changes nodes outside this session's work scope.")
    } else {
        (ScopeCode::PolicyWeakened, "The candidate weakens the token policy this session opened with.")
    };
    let finding = |finding: &ScopeFinding| {
        object(vec![
            ("code", text(finding.code.label())),
            ("identity", text(&finding.identity)),
            ("change", text(finding.change.label())),
            ("reason", text(&finding.reason)),
        ])
    };
    Error {
        code: code.label(),
        message: message.to_string(),
        diagnostics: Json::Array(findings.iter().map(finding).collect()),
        draft: None,
    }
}
