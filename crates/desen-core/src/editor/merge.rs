//! Identity-based three-way document merge (08 §6–§7). Hosts own disk I/O.
//! All parsing, normalization and printing use the native syntax model.

use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::node::{Node, expr};
use crate::syntax::{
    self,
    document::*,
    identity::{entry_identity, escape, member_identity},
};
use crate::value::Value;

pub type Files = BTreeMap<String, Vec<u8>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Ours,
    Theirs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Content,
    DeleteModify,
    AddAdd,
    Order,
    Unparsed,
    WholeFile,
}

/// A visible conflict at its real source identity. The full three file
/// versions remain in the host's merge preview; resolution is explicit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub identity: String,
    pub reason: Reason,
}

/// `files` is provisional while `conflicts` is nonempty. A host must never
/// save it until the exact reviewed conflicts have been resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub files: Files,
    pub conflicts: Vec<Conflict>,
}

/// Merge exact file snapshots. Vendored and embedded bytes and assets are
/// indivisible; ordinary `.dsn` files merge by native document identity.
/// Unrelated file bytes stay untouched, including noncanonical whitespace.
pub fn merge(base: &Files, ours: &Files, theirs: &Files, choices: &BTreeMap<String, Side>) -> Merged {
    match merge_metered(base, ours, theirs, choices, &mut |_| Ok::<_, std::convert::Infallible>(())) {
        Ok(merged) => merged,
        Err(never) => match never {},
    }
}

/// Actual native work boundaries. Collection counts describe each real
/// result map/list, never a flattened arena or a multiplied estimate.
pub(crate) enum MergeWork<'a> {
    Bytes(&'a [u8]),
    Collection(usize),
}

pub(crate) fn merge_metered<E>(
    base: &Files,
    ours: &Files,
    theirs: &Files,
    choices: &BTreeMap<String, Side>,
    meter: &mut dyn FnMut(usize) -> Result<(), E>,
) -> Result<Merged, E> {
    merge_guarded(base, ours, theirs, choices, &mut |work: MergeWork<'_>| match work {
        MergeWork::Bytes(bytes) => meter(bytes.len()),
        MergeWork::Collection(_) => Ok(()),
    })
}

pub(crate) fn merge_guarded<E>(
    base: &Files,
    ours: &Files,
    theirs: &Files,
    choices: &BTreeMap<String, Side>,
    observe: &mut dyn for<'chunk> FnMut(MergeWork<'chunk>) -> Result<(), E>,
) -> Result<Merged, E> {
    let mut cx = Context { choices, conflicts: Vec::new(), observe, failure: None };
    let mut files = Files::new();
    for path in keys(base, ours, theirs) {
        let (b, o, t) = (base.get(path), ours.get(path), theirs.get(path));
        let native =
            path.ends_with(".dsn") && !path.starts_with("packages/") && !path.starts_with("embedded/");
        let invalid = native
            && (b != o || b != t)
            && [b, o, t].into_iter().flatten().any(|bytes| parsed(path, bytes).is_none());
        // Parsing alone does not guarantee identity uniqueness (for example
        // duplicate Thing siblings are checker diagnostics). Never build a
        // merge index that would overwrite one of their real subtrees.
        let ambiguous = native
            && !invalid
            && [b, o, t]
                .into_iter()
                .flatten()
                .filter_map(|bytes| parsed(path, bytes))
                .any(|file| ambiguous_identities(path, &file, &mut cx));
        if let Some(error) = cx.failure.take() {
            return Err(error);
        }
        let bytes = if invalid {
            raw_conflict(&mut cx, path, Reason::Unparsed, o, t)
        } else if ambiguous {
            raw_conflict(&mut cx, path, Reason::WholeFile, o, t)
        } else if o == t || t == b {
            copy_bytes(&mut cx, o)
        } else if o == b {
            copy_bytes(&mut cx, t)
        } else if let (Some(b), Some(o), Some(t)) = (b, o, t) {
            if native {
                match (parsed(path, b), parsed(path, o), parsed(path, t)) {
                    (Some(bf), Some(of), Some(tf)) => {
                        let merged = cx.file(path, &bf, &of, &tf);
                        if let Some(error) = cx.failure.take() {
                            return Err(error);
                        }
                        let text = syntax::printer::format_file_with(&merged, &mut |chunk| {
                            cx.observe(MergeWork::Bytes(chunk.as_bytes()))
                        });
                        if let Some(error) = cx.failure.take() {
                            return Err(error);
                        }
                        match text {
                            Some(text) => Some(text.into_bytes()),
                            None => raw_conflict(&mut cx, path, Reason::WholeFile, Some(o), Some(t)),
                        }
                    }
                    _ => raw_conflict(&mut cx, path, Reason::Unparsed, Some(o), Some(t)),
                }
            } else {
                raw_conflict(&mut cx, path, Reason::WholeFile, Some(o), Some(t))
            }
        } else {
            let reason = if b.is_none() { Reason::AddAdd } else { Reason::DeleteModify };
            raw_conflict(&mut cx, path, reason, o, t)
        };
        if let Some(error) = cx.failure.take() {
            return Err(error);
        }
        if let Some(bytes) = bytes {
            files.insert(path.clone(), bytes);
        }
    }
    Ok(Merged { files, conflicts: cx.conflicts })
}

fn parsed(path: &str, bytes: &[u8]) -> Option<File> {
    let (file, diagnostics) = syntax::parse_file(path, bytes);
    diagnostics.is_empty().then_some(file).flatten().map(|file| syntax::normal::normalize_file(&file))
}

/// The existing native line map visits every independently identified node.
/// Duplicate identities are a visible whole-file conflict with raw versions;
/// they are not a license to discard a later or earlier node in a map.
fn ambiguous_identities<E>(path: &str, file: &File, cx: &mut Context<'_, E>) -> bool {
    let Some(printed) = syntax::lines::print_file_with(path, file, &mut |chunk| {
        cx.observe(MergeWork::Bytes(chunk.as_bytes()))
    }) else {
        return true;
    };
    let mut seen = BTreeSet::new();
    printed.lines.into_iter().any(|(identity, _)| !seen.insert(identity))
}

/// Three borrowed sorted key streams, without allocating a union before
/// the native collection observer can refuse the next result entry.
fn keys<'a, T>(
    b: &'a BTreeMap<String, T>,
    o: &'a BTreeMap<String, T>,
    t: &'a BTreeMap<String, T>,
) -> impl Iterator<Item = &'a String> {
    let (mut b, mut o, mut t) = (b.keys().peekable(), o.keys().peekable(), t.keys().peekable());
    std::iter::from_fn(move || {
        let key = [b.peek().copied(), o.peek().copied(), t.peek().copied()].into_iter().flatten().min()?;
        if b.peek().is_some_and(|next| *next == key) {
            let _ = b.next();
        }
        if o.peek().is_some_and(|next| *next == key) {
            let _ = o.next();
        }
        if t.peek().is_some_and(|next| *next == key) {
            let _ = t.next();
        }
        Some(key)
    })
}

struct Context<'a, E> {
    choices: &'a BTreeMap<String, Side>,
    conflicts: Vec<Conflict>,
    observe: &'a mut dyn for<'chunk> FnMut(MergeWork<'chunk>) -> Result<(), E>,
    failure: Option<E>,
}

impl<E> Context<'_, E> {
    fn observe(&mut self, work: MergeWork<'_>) -> bool {
        if self.failure.is_some() {
            return false;
        }
        match (self.observe)(work) {
            Ok(()) => true,
            Err(error) => {
                self.failure = Some(error);
                false
            }
        }
    }

    fn record_conflict(&mut self, id: &str, reason: Reason) {
        if self.observe(MergeWork::Collection(self.conflicts.len() + 1)) {
            self.conflicts.push(Conflict { identity: id.to_string(), reason });
        }
    }

    fn conflict<T: Clone>(&mut self, id: &str, reason: Reason, o: Option<&T>, t: Option<&T>) -> Option<T> {
        match self.choices.get(id) {
            Some(Side::Ours) => o.cloned(),
            Some(Side::Theirs) => t.cloned(),
            None => {
                self.record_conflict(id, reason);
                o.cloned()
            }
        }
    }

    fn atomic<T: Clone + PartialEq>(&mut self, id: &str, b: &T, o: &T, t: &T) -> T {
        if o == t || t == b {
            o.clone()
        } else if o == b {
            t.clone()
        } else {
            self.conflict(id, Reason::Content, Some(o), Some(t)).unwrap_or_else(|| o.clone())
        }
    }

    fn item<T: Clone + PartialEq>(
        &mut self,
        id: &str,
        b: Option<&T>,
        o: Option<&T>,
        t: Option<&T>,
        combine: impl FnOnce(&mut Self, &str, &T, &T, &T) -> T,
    ) -> Option<T> {
        if o == t || t == b {
            return o.cloned();
        }
        if o == b {
            return t.cloned();
        }
        match (b, o, t) {
            (Some(b), Some(o), Some(t)) => Some(combine(self, id, b, o, t)),
            _ => self.conflict(id, if b.is_none() { Reason::AddAdd } else { Reason::DeleteModify }, o, t),
        }
    }

    /// A node's content is atomic. Its independently identified children
    /// merge only after its own content is known not to conflict. A list
    /// order conflict is on the owner and suppresses its inner conflicts.
    fn node<T: Clone + PartialEq, H: PartialEq>(
        &mut self,
        id: &str,
        b: &T,
        o: &T,
        t: &T,
        header: impl Fn(&T) -> H,
        combine: impl FnOnce(&mut Self, &str, &T, &T, &T, T) -> T,
    ) -> T {
        if o == t || t == b {
            return o.clone();
        }
        if o == b {
            return t.clone();
        }
        let (bh, oh, th) = (header(b), header(o), header(t));
        if oh != th && oh != bh && th != bh {
            return self.atomic(id, b, o, t);
        }
        // Explicit owner choices select its entire subtree, including an
        // order conflict that would otherwise be found below.
        if let Some(side) = self.choices.get(id) {
            return if *side == Side::Ours { o.clone() } else { t.clone() };
        }
        let seed = if oh == bh { t.clone() } else { o.clone() };
        let mark = self.conflicts.len();
        let result = combine(self, id, b, o, t, seed);
        if self.conflicts[mark..].iter().any(|conflict| conflict.identity == id) {
            let reason = self.conflicts[mark..]
                .iter()
                .find(|c| c.identity == id)
                .map(|c| c.reason.clone())
                .unwrap_or(Reason::Content);
            self.conflicts.truncate(mark);
            self.record_conflict(id, reason);
            o.clone()
        } else {
            result
        }
    }

    fn map<T: Clone + PartialEq>(
        &mut self,
        owner: &str,
        b: &BTreeMap<String, T>,
        o: &BTreeMap<String, T>,
        t: &BTreeMap<String, T>,
        identity: impl Fn(&str, &str) -> String,
        combine: impl Fn(&mut Self, &str, &T, &T, &T) -> T,
    ) -> BTreeMap<String, T> {
        let mut result = BTreeMap::new();
        for key in keys(b, o, t) {
            if self.failure.is_some() {
                break;
            }
            let id = identity(owner, key);
            if let Some(value) = self.item(&id, b.get(key), o.get(key), t.get(key), &combine) {
                if !self.observe(MergeWork::Collection(result.len() + 1)) {
                    break;
                }
                result.insert(key.clone(), value);
            }
        }
        result
    }

    fn ordered<T: Clone + PartialEq>(
        &mut self,
        owner: &str,
        versions: (&[T], &[T], &[T]),
        key: impl Fn(&T) -> Option<String>,
        identity: impl Fn(&str, &str) -> String,
        combine: impl Fn(&mut Self, &str, &T, &T, &T) -> T,
    ) -> Vec<T> {
        let (b, o, t) = versions;
        let (bm, om, tm) = (borrowed_index(b, &key), borrowed_index(o, &key), borrowed_index(t, &key));
        let surviving: BTreeSet<_> =
            bm.keys().filter(|k| om.contains_key(*k) && tm.contains_key(*k)).cloned().collect();
        let order =
            |items: &[T]| items.iter().filter_map(&key).filter(|k| surviving.contains(k)).collect::<Vec<_>>();
        let (bs, os, ts) = (order(b), order(o), order(t));
        if os != ts && os != bs && ts != bs {
            return self
                .conflict(owner, Reason::Order, Some(&o.to_vec()), Some(&t.to_vec()))
                .unwrap_or_default();
        }
        let mut result = BTreeMap::new();
        for name in keys(&bm, &om, &tm) {
            if self.failure.is_some() {
                break;
            }
            let id = identity(owner, name);
            if let Some(value) =
                self.item(&id, bm.get(name).copied(), om.get(name).copied(), tm.get(name).copied(), &combine)
            {
                if !self.observe(MergeWork::Collection(result.len() + 1)) {
                    break;
                }
                result.insert(name.clone(), value);
            }
        }
        if self.failure.is_some() {
            return Vec::new();
        }
        let mut names: Vec<_> = o.iter().filter_map(&key).filter(|name| result.contains_key(name)).collect();
        if os == bs && ts != bs {
            let mut reordered = ts.into_iter();
            for name in &mut names {
                if surviving.contains(name)
                    && let Some(next) = reordered.next()
                {
                    *name = next;
                }
            }
        }
        // Linked successors avoid shifting the entire sequence for each
        // insertion from theirs. All links name real list identities.
        let mut head = names.first().cloned();
        let mut next = BTreeMap::new();
        for (at, name) in names.iter().enumerate() {
            next.insert(name.clone(), names.get(at + 1).cloned());
        }
        let mut previous: Option<String> = None;
        for value in t {
            let Some(name) = key(value) else {
                continue;
            };
            if !result.contains_key(&name) {
                continue;
            }
            if !next.contains_key(&name) {
                let following = match previous.as_ref() {
                    Some(previous) => next.get(previous).cloned().flatten(),
                    None => head.clone(),
                };
                next.insert(name.clone(), following);
                if let Some(previous) = previous.as_ref() {
                    next.insert(previous.clone(), Some(name.clone()));
                } else {
                    head = Some(name.clone());
                }
            }
            previous = Some(name);
        }
        let mut merged = Vec::with_capacity(result.len());
        while let Some(name) = head {
            if let Some(value) = result.remove(&name) {
                merged.push(value);
            }
            head = next.remove(&name).flatten();
        }
        merged
    }

    fn members(
        &mut self,
        id: &str,
        b: &[(String, Member)],
        o: &[(String, Member)],
        t: &[(String, Member)],
        identity: impl Fn(&str, &str) -> String,
    ) -> Vec<(String, Member)> {
        let map = |m: &[(String, Member)]| m.iter().cloned().collect();
        self.map(id, &map(b), &map(o), &map(t), identity, Self::member).into_iter().collect()
    }

    fn member(&mut self, id: &str, b: &Member, o: &Member, t: &Member) -> Member {
        let (bm, om, tm) = (b, o, t);
        let declaration = |m: &Member| matches!(&m.value, Value::Expr(n) if matches!(&**n, Node::Declarations {..} | Node::EventDeclarations {..}));
        if !(declaration(b) && declaration(o) && declaration(t)) {
            return self.atomic(id, b, o, t);
        }
        self.node(
            id,
            b,
            o,
            t,
            |m| m.note.clone(),
            |cx, id, b, o, t, mut out| {
                match (&b.value, &o.value, &t.value) {
                    (Value::Expr(b), Value::Expr(o), Value::Expr(t)) => match (&**b, &**o, &**t) {
                        (
                            Node::Declarations { entries: b },
                            Node::Declarations { entries: o },
                            Node::Declarations { entries: t },
                        ) => {
                            out.value = expr(Node::Declarations {
                                entries: cx.ordered(
                                    id,
                                    (b, o, t),
                                    |e| Some(e.name.to_string()),
                                    |owner, name| entry_identity(owner, name, true),
                                    |cx, id, b, o, t| cx.atomic(id, b, o, t),
                                ),
                            });
                        }
                        (
                            Node::EventDeclarations { entries: b },
                            Node::EventDeclarations { entries: o },
                            Node::EventDeclarations { entries: t },
                        ) => {
                            out.value = expr(Node::EventDeclarations {
                                entries: cx.ordered(
                                    id,
                                    (b, o, t),
                                    |e| Some(e.name.to_string()),
                                    |owner, name| entry_identity(owner, name, false),
                                    |cx, id, b, o, t| cx.atomic(id, b, o, t),
                                ),
                            });
                        }
                        _ => return cx.atomic(id, bm, om, tm),
                    },
                    _ => return cx.atomic(id, b, o, t),
                }
                out
            },
        )
    }

    fn file(&mut self, path: &str, b: &File, o: &File, t: &File) -> File {
        let original = (b, o, t);
        match (b, o, t) {
            (File::Page(b), File::Page(o), File::Page(t)) => {
                File::Page(self.page(&format!("{path}#page:{}", b.name), b, o, t))
            }
            (File::Thing(b), File::Thing(o), File::Thing(t)) => {
                let Some(root) = b.root() else {
                    return self.atomic(path, original.0, original.1, original.2);
                };
                File::Thing(self.tree(&format!("{path}#{}", root.name), b, o, t))
            }
            (
                File::Package { language: bl, manifest: b },
                File::Package { language: ol, manifest: o },
                File::Package { language: tl, manifest: t },
            ) => {
                let id = format!("{path}#manifest");
                let language = self.atomic(&id, bl, ol, tl);
                File::Package { language, manifest: self.manifest(&id, b, o, t) }
            }
            (File::Variables(b), File::Variables(o), File::Variables(t)) => {
                File::Variables(self.collection(&format!("{path}#{}", b.name), b, o, t))
            }
            (File::Types(b), File::Types(o), File::Types(t)) => File::Types(TypeFile {
                file: self.atomic(&format!("{path}#file"), &b.file, &o.file, &t.file),
                types: self.types(path, &b.types, &o.types, &t.types),
            }),
            (File::Contract(b), File::Contract(o), File::Contract(t)) => File::Contract(Contract {
                file: self.atomic(&format!("{path}#file"), &b.file, &o.file, &t.file),
                types: self.types(path, &b.types, &o.types, &t.types),
                data: self.declarations(path, "data", &b.data, &o.data, &t.data),
                actions: self.declarations(path, "action", &b.actions, &o.actions, &t.actions),
            }),
            (File::Sample(b), File::Sample(o), File::Sample(t)) => {
                File::Sample(self.sample(&format!("{path}#{}", b.name), b, o, t))
            }
            _ => self.atomic(path, b, o, t),
        }
    }

    fn page(&mut self, id: &str, b: &DesignPage, o: &DesignPage, t: &DesignPage) -> DesignPage {
        self.node(
            id,
            b,
            o,
            t,
            |p| (p.name.clone(), p.note.clone(), p.file.clone(), p.placements_note.clone()),
            |cx, id, b, o, t, mut out| {
                out.placements = cx.map(
                    id,
                    &b.placements,
                    &o.placements,
                    &t.placements,
                    |owner, key| format!("{owner}@placements:{}", escape(key)),
                    |cx, id, b, o, t| cx.atomic(id, b, o, t),
                );
                out.trees = cx.ordered(
                    id,
                    (&b.trees, &o.trees, &t.trees),
                    |tree| tree.root().map(|n| n.name.clone()),
                    |owner, key| format!("{}#{key}", owner.split('#').next().unwrap_or(owner)),
                    Self::tree,
                );
                out
            },
        )
    }

    fn tree(&mut self, id: &str, b: &ThingTree, o: &ThingTree, t: &ThingTree) -> ThingTree {
        let mut compare = TreeCompare::default();
        let mut out = Vec::new();
        let mut tasks = vec![TreeTask {
            identity: id.to_string(),
            b: Some(Cursor::root(b)),
            o: Some(Cursor::root(o)),
            t: Some(Cursor::root(t)),
            parent: None,
        }];
        while let Some(task) = tasks.pop() {
            if self.failure.is_some() {
                break;
            }
            let TreeTask { identity, b, o, t, parent } = task;
            let selected = if compare.same(o, t) || compare.same(t, b) {
                Some(o)
            } else if compare.same(o, b) {
                Some(t)
            } else if b.is_none() || o.is_none() || t.is_none() {
                Some(self.cursor_conflict(
                    &identity,
                    if b.is_none() { Reason::AddAdd } else { Reason::DeleteModify },
                    o,
                    t,
                ))
            } else {
                None
            };
            if let Some(selected) = selected {
                if let Some(selected) = selected {
                    copy_tree(&mut out, selected, parent);
                }
                continue;
            }
            let (Some(b), Some(o), Some(t)) = (b, o, t) else {
                continue;
            };
            let (bn, on, tn) = (b.node(), o.node(), t.node());
            let (bh, oh, th) = (
                (bn.name.as_str(), &bn.note, &bn.file),
                (on.name.as_str(), &on.note, &on.file),
                (tn.name.as_str(), &tn.note, &tn.file),
            );
            if oh != th && oh != bh && th != bh {
                if let Some(chosen) = self.cursor_conflict(&identity, Reason::Content, Some(o), Some(t)) {
                    copy_tree(&mut out, chosen, parent);
                }
                continue;
            }
            if let Some(side) = self.choices.get(&identity) {
                copy_tree(&mut out, if *side == Side::Ours { o } else { t }, parent);
                continue;
            }
            let (bm, om, tm) = (b.children(), o.children(), t.children());
            let surviving: BTreeSet<_> =
                bm.keys().filter(|key| om.contains_key(*key) && tm.contains_key(*key)).cloned().collect();
            let order = |c: Cursor<'_>| {
                c.node()
                    .children
                    .iter()
                    .map(|child| c.at(*child).node().name.clone())
                    .filter(|key| surviving.contains(key))
                    .collect::<Vec<_>>()
            };
            let (bs, os, ts) = (order(b), order(o), order(t));
            if os != ts && os != bs && ts != bs {
                if let Some(chosen) = self.cursor_conflict(&identity, Reason::Order, Some(o), Some(t)) {
                    copy_tree(&mut out, chosen, parent);
                }
                continue;
            }
            // Decide inclusion without emitting child conflicts. An owner order
            // conflict selects its subtree before any descendant is visited.
            let mut included = BTreeSet::new();
            for name in keys(&bm, &om, &tm) {
                let (b, o, t) = (bm.get(name).copied(), om.get(name).copied(), tm.get(name).copied());
                let keep = if compare.same(o, t) || compare.same(t, b) {
                    o.is_some()
                } else if compare.same(o, b) {
                    t.is_some()
                } else {
                    let child = format!("{identity}/{name}");
                    match self.choices.get(&child) {
                        Some(Side::Theirs) => t.is_some(),
                        _ => o.is_some(),
                    }
                };
                if keep {
                    if !self.observe(MergeWork::Collection(included.len() + 1)) {
                        break;
                    }
                    included.insert(name.clone());
                }
            }
            if self.failure.is_some() {
                break;
            }
            let mut names: Vec<_> = on
                .children
                .iter()
                .map(|child| o.at(*child).node().name.clone())
                .filter(|name| included.contains(name))
                .collect();
            if os == bs && ts != bs {
                let mut reordered = ts.into_iter();
                for name in &mut names {
                    if surviving.contains(name)
                        && let Some(next) = reordered.next()
                    {
                        *name = next;
                    }
                }
            }
            let mut head = names.first().cloned();
            let mut links = BTreeMap::new();
            for (at, name) in names.iter().enumerate() {
                links.insert(name.clone(), names.get(at + 1).cloned());
            }
            let mut previous: Option<String> = None;
            for child in &tn.children {
                let name = t.at(*child).node().name.clone();
                if !included.contains(&name) {
                    continue;
                }
                if !links.contains_key(&name) {
                    let following = previous.as_ref().and_then(|p| links.get(p)).cloned().flatten();
                    let following = if previous.is_some() { following } else { head.clone() };
                    links.insert(name.clone(), following);
                    if let Some(previous) = &previous {
                        links.insert(previous.clone(), Some(name.clone()));
                    } else {
                        head = Some(name.clone());
                    }
                }
                previous = Some(name);
            }
            names.clear();
            while let Some(name) = head {
                head = links.remove(&name).flatten();
                names.push(name);
            }
            let seed = if oh == bh { tn } else { on };
            let node = Thing {
                name: seed.name.clone(),
                note: seed.note.clone(),
                file: seed.file.clone(),
                children: Vec::new(),
                arguments: self.map(
                    &identity,
                    &bn.arguments,
                    &on.arguments,
                    &tn.arguments,
                    member_identity,
                    Self::member,
                ),
                properties: self.members(
                    &identity,
                    &bn.properties,
                    &on.properties,
                    &tn.properties,
                    member_identity,
                ),
            };
            let next = push_tree_node(&mut out, node, parent);
            // Deleted provisional sides still emit their visible delete/modify conflict.
            for name in keys(&bm, &om, &tm).filter(|name| !included.contains(*name)) {
                tasks.push(TreeTask {
                    identity: format!("{identity}/{name}"),
                    b: bm.get(name).copied(),
                    o: om.get(name).copied(),
                    t: tm.get(name).copied(),
                    parent: Some(next),
                });
            }
            for name in names.into_iter().rev() {
                tasks.push(TreeTask {
                    identity: format!("{identity}/{name}"),
                    b: bm.get(&name).copied(),
                    o: om.get(&name).copied(),
                    t: tm.get(&name).copied(),
                    parent: Some(next),
                });
            }
        }
        ThingTree { things: out, root: ThingId(0) }
    }

    fn cursor_conflict<'a>(
        &mut self,
        id: &str,
        reason: Reason,
        o: Option<Cursor<'a>>,
        t: Option<Cursor<'a>>,
    ) -> Option<Cursor<'a>> {
        match self.choices.get(id) {
            Some(Side::Ours) => o,
            Some(Side::Theirs) => t,
            None => {
                self.record_conflict(id, reason);
                o
            }
        }
    }

    fn manifest(&mut self, id: &str, b: &Manifest, o: &Manifest, t: &Manifest) -> Manifest {
        self.node(
            id,
            b,
            o,
            t,
            |m| (m.owner.clone(), m.name.clone(), m.note.clone(), m.file.clone()),
            |cx, id, b, o, t, mut out| {
                out.options = cx.members(id, &b.options, &o.options, &t.options, |owner, key| {
                    format!("{owner}/option:{key}")
                });
                out.uses = cx.item(
                    &format!("{id}/uses"),
                    b.uses.as_ref(),
                    o.uses.as_ref(),
                    t.uses.as_ref(),
                    |cx, id, b, o, t| {
                        cx.node(
                            id,
                            b,
                            o,
                            t,
                            |s| s.note.clone(),
                            |cx, id, b, o, t, mut out| {
                                let map = |s: &Section<Use>| {
                                    s.entries.iter().map(|e| (e.alias.clone(), e.clone())).collect()
                                };
                                out.entries = cx
                                    .map(
                                        id,
                                        &map(b),
                                        &map(o),
                                        &map(t),
                                        |id, key| format!("{id}:{}", escape(key)),
                                        |cx, id, b, o, t| cx.atomic(id, b, o, t),
                                    )
                                    .into_values()
                                    .collect();
                                out
                            },
                        )
                    },
                );
                out.renames = cx.item(
                    &format!("{id}/renames"),
                    b.renames.as_ref(),
                    o.renames.as_ref(),
                    t.renames.as_ref(),
                    |cx, id, b, o, t| {
                        cx.node(
                            id,
                            b,
                            o,
                            t,
                            |s| s.note.clone(),
                            |cx, id, b, o, t, mut out| {
                                out.entries = cx.ordered(
                                    id,
                                    (&b.entries, &o.entries, &t.entries),
                                    |e| Some(format!("{}:{}", e.kind, escape(&e.from))),
                                    |owner, key| format!("{owner}:{key}"),
                                    |cx, id, b, o, t| cx.atomic(id, b, o, t),
                                );
                                out
                            },
                        )
                    },
                );
                out
            },
        )
    }

    fn types(&mut self, file: &str, b: &[TypeDecl], o: &[TypeDecl], t: &[TypeDecl]) -> Vec<TypeDecl> {
        let map = |items: &[TypeDecl]| items.iter().map(|d| (d.name.clone(), d.clone())).collect();
        self.map(
            file,
            &map(b),
            &map(o),
            &map(t),
            |file, key| format!("{file}#type:{}", escape(key)),
            |cx, id, b, o, t| {
                // An alias excludes both a record key and its fields in native grammar.
                // A representation change racing a key/body edit conflicts at
                // this TypeDecl, so either resolution has a complete normal form.
                let changed = |x: &TypeDecl| x.alias != b.alias || x.key != b.key || x.fields != b.fields;
                if o.alias.is_some() != t.alias.is_some() && changed(o) && changed(t) {
                    return cx.atomic(id, b, o, t);
                }
                cx.node(
                    id,
                    b,
                    o,
                    t,
                    |d| (d.name.clone(), d.note.clone()),
                    |cx, id, b, o, t, mut out| {
                        out.key = cx.atomic(&format!("{id}/key"), &b.key, &o.key, &t.key);
                        out.alias = cx.atomic(&format!("{id}/alias"), &b.alias, &o.alias, &t.alias);
                        out.fields = cx.ordered(
                            id,
                            (&b.fields, &o.fields, &t.fields),
                            |f| Some(f.name.clone()),
                            |id, name| format!("{id}/field:{}", escape(name)),
                            |cx, id, b, o, t| cx.atomic(id, b, o, t),
                        );
                        out
                    },
                )
            },
        )
        .into_values()
        .collect()
    }

    fn declarations(
        &mut self,
        file: &str,
        kind: &str,
        b: &[MemberDecl],
        o: &[MemberDecl],
        t: &[MemberDecl],
    ) -> Vec<MemberDecl> {
        let map = |items: &[MemberDecl]| items.iter().map(|d| (d.name.clone(), d.clone())).collect();
        self.map(
            file,
            &map(b),
            &map(o),
            &map(t),
            |file, key| format!("{file}#{kind}:{}", escape(key)),
            |cx, id, b, o, t| {
                cx.node(
                    id,
                    b,
                    o,
                    t,
                    |d| (d.name.clone(), d.note.clone()),
                    |cx, id, b, o, t, mut out| {
                        out.result = cx.atomic(&format!("{id}/result"), &b.result, &o.result, &t.result);
                        out.params = cx.ordered(
                            id,
                            (&b.params, &o.params, &t.params),
                            |p| Some(p.name.clone()),
                            |id, name| format!("{id}/param:{}", escape(name)),
                            |cx, id, b, o, t| cx.atomic(id, b, o, t),
                        );
                        out.options = cx.members(id, &b.options, &o.options, &t.options, |id, name| {
                            format!("{id}/option:{}", escape(name))
                        });
                        out
                    },
                )
            },
        )
        .into_values()
        .collect()
    }

    fn meta(&mut self, id: &str, b: &TokenMeta, o: &TokenMeta, t: &TokenMeta) -> TokenMeta {
        TokenMeta {
            description: self.atomic(
                &format!("{id}/description"),
                &b.description,
                &o.description,
                &t.description,
            ),
            deprecated: self.atomic(&format!("{id}/deprecated"), &b.deprecated, &o.deprecated, &t.deprecated),
            extensions: self.members(id, &b.extensions, &o.extensions, &t.extensions, |id, name| {
                format!("{id}/extension:{}", escape(name))
            }),
        }
    }

    fn collection(&mut self, id: &str, b: &Collection, o: &Collection, t: &Collection) -> Collection {
        self.node(
            id,
            b,
            o,
            t,
            |c| (c.name.clone(), c.note.clone(), c.file.clone()),
            |cx, id, b, o, t, mut out| {
                out.ty = cx.atomic(&format!("{id}/type"), &b.ty, &o.ty, &t.ty);
                out.axis = cx.atomic(&format!("{id}/axis"), &b.axis, &o.axis, &t.axis);
                out.scope = cx.atomic(&format!("{id}/scope"), &b.scope, &o.scope, &t.scope);
                out.meta = cx.meta(id, &b.meta, &o.meta, &t.meta);
                let groups = |c: &Collection| c.groups.iter().map(|g| (g.path.clone(), g.clone())).collect();
                out.groups = cx
                    .map(
                        id,
                        &groups(b),
                        &groups(o),
                        &groups(t),
                        |id, name| format!("{id}/group:{}", escape(name)),
                        |cx, id, b, o, t| {
                            cx.node(
                                id,
                                b,
                                o,
                                t,
                                |g| (g.path.clone(), g.note.clone()),
                                |cx, id, b, o, t, mut out| {
                                    out.meta = cx.meta(id, &b.meta, &o.meta, &t.meta);
                                    out
                                },
                            )
                        },
                    )
                    .into_values()
                    .collect();
                out.entries = cx.ordered(
                    id,
                    (&b.entries, &o.entries, &t.entries),
                    |e| Some(e.name.clone()),
                    |id, name| format!("{id}/entry:{}", escape(name)),
                    |cx, id, b, o, t| {
                        cx.node(
                            id,
                            b,
                            o,
                            t,
                            |e| (e.name.clone(), e.value.clone(), e.note.clone(), e.modes.is_some()),
                            |cx, id, b, o, t, mut out| {
                                out.meta = cx.meta(id, &b.meta, &o.meta, &t.meta);
                                if let (Some(bm), Some(om), Some(tm)) = (&b.modes, &o.modes, &t.modes) {
                                    // These native rows are authored in axis order;
                                    // a name-sorted map would invent a different order.
                                    out.modes = Some(cx.ordered(
                                        id,
                                        (bm, om, tm),
                                        |v| Some(v.mode.clone()),
                                        |id, name| format!("{id}/mode:{}", escape(name)),
                                        |cx, id, b, o, t| cx.atomic(id, b, o, t),
                                    ));
                                }
                                out
                            },
                        )
                    },
                );
                out
            },
        )
    }

    fn sample(&mut self, id: &str, b: &Sample, o: &Sample, t: &Sample) -> Sample {
        self.node(
            id,
            b,
            o,
            t,
            |s| (s.name.clone(), s.note.clone(), s.file.clone()),
            |cx, id, b, o, t, mut out| {
                out.options = cx.members(id, &b.options, &o.options, &t.options, |id, name| {
                    format!("{id}/option:{}", escape(name))
                });
                out
            },
        )
    }
}

/// A borrowed address in the existing native arena, never a copied subtree.
#[derive(Clone, Copy)]
struct Cursor<'a> {
    tree: &'a ThingTree,
    id: ThingId,
}
impl<'a> Cursor<'a> {
    fn root(tree: &'a ThingTree) -> Self {
        Self { tree, id: tree.root }
    }
    fn at(self, id: ThingId) -> Self {
        Self { tree: self.tree, id }
    }
    fn node(self) -> &'a Thing {
        &self.tree.things[self.id.0 as usize]
    }
    fn children(self) -> BTreeMap<String, Self> {
        self.node()
            .children
            .iter()
            .map(|id| {
                let c = self.at(*id);
                (c.node().name.clone(), c)
            })
            .collect()
    }
    fn address(self) -> (usize, u32) {
        (self.tree as *const ThingTree as usize, self.id.0)
    }
}

struct TreeTask<'a> {
    identity: String,
    b: Option<Cursor<'a>>,
    o: Option<Cursor<'a>>,
    t: Option<Cursor<'a>>,
    parent: Option<ThingId>,
}

type TreePair = ((usize, u32), (usize, u32));
#[derive(Default)]
struct TreeCompare {
    known: BTreeMap<TreePair, bool>,
}
impl TreeCompare {
    fn same(&mut self, a: Option<Cursor<'_>>, b: Option<Cursor<'_>>) -> bool {
        let (a, b) = match (a, b) {
            (Some(a), Some(b)) => (a, b),
            (None, None) => return true,
            _ => return false,
        };
        let mut pending = vec![(a, b, false)];
        while let Some((a, b, ready)) = pending.pop() {
            let pair = (a.address(), b.address());
            if self.known.contains_key(&pair) {
                continue;
            }
            if pair.0 == pair.1 {
                self.known.insert(pair, true);
                continue;
            }
            let (an, bn) = (a.node(), b.node());
            if ready {
                let same = an.children.iter().zip(&bn.children).all(|(x, y)| {
                    self.known.get(&(a.at(*x).address(), b.at(*y).address())).copied().unwrap_or(false)
                });
                self.known.insert(pair, same);
                continue;
            }
            #[cfg(test)]
            TREE_COMPARISONS.with(|n| n.set(n.get() + 1));
            let same = an.name == bn.name
                && an.note == bn.note
                && an.file == bn.file
                && an.arguments == bn.arguments
                && an.properties == bn.properties
                && an.children.len() == bn.children.len();
            if !same {
                self.known.insert(pair, false);
                continue;
            }
            pending.push((a, b, true));
            for (x, y) in an.children.iter().zip(&bn.children).rev() {
                pending.push((a.at(*x), b.at(*y), false));
            }
        }
        self.known.get(&(a.address(), b.address())).copied().unwrap_or(false)
    }
}

#[cfg(test)]
thread_local! {
    static TREE_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static TREE_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn push_tree_node(out: &mut Vec<Thing>, node: Thing, parent: Option<ThingId>) -> ThingId {
    let id = ThingId(out.len() as u32);
    out.push(node);
    #[cfg(test)]
    TREE_COPIES.with(|n| n.set(n.get() + 1));
    if let Some(parent) = parent {
        out[parent.0 as usize].children.push(id);
    }
    id
}

fn copy_tree(out: &mut Vec<Thing>, source: Cursor<'_>, parent: Option<ThingId>) {
    let mut pending = vec![(source, parent)];
    while let Some((source, parent)) = pending.pop() {
        let node = source.node();
        let own = Thing {
            name: node.name.clone(),
            arguments: node.arguments.clone(),
            properties: node.properties.clone(),
            children: Vec::new(),
            note: node.note.clone(),
            file: node.file.clone(),
        };
        let id = push_tree_node(out, own, parent);
        pending.extend(node.children.iter().rev().map(|child| (source.at(*child), Some(id))));
    }
}

fn borrowed_index<'a, T>(items: &'a [T], key: &impl Fn(&T) -> Option<String>) -> BTreeMap<String, &'a T> {
    items.iter().filter_map(|item| key(item).map(|key| (key, item))).collect()
}

fn copy_bytes<E>(cx: &mut Context<'_, E>, bytes: Option<&Vec<u8>>) -> Option<Vec<u8>> {
    let bytes = bytes?;
    if !cx.observe(MergeWork::Bytes(bytes)) {
        return None;
    }
    Some(bytes.clone())
}

fn raw_conflict<E>(
    cx: &mut Context<'_, E>,
    id: &str,
    reason: Reason,
    o: Option<&Vec<u8>>,
    t: Option<&Vec<u8>>,
) -> Option<Vec<u8>> {
    let selected = match cx.choices.get(id) {
        Some(Side::Ours) => o,
        Some(Side::Theirs) => t,
        None => {
            cx.record_conflict(id, reason);
            o
        }
    };
    copy_bytes(cx, selected)
}

// Native flat-arena work counts; public API absence and semantic prefix
// evidence are recorded separately from these native controls.
#[cfg(test)]
mod a3_work_tests {
    use super::*;

    fn chain(count: usize) -> ThingTree {
        let mut things = (0..count).map(|n| Thing::new(&format!("n{n}"))).collect::<Vec<_>>();
        for (n, thing) in things.iter_mut().enumerate().take(count - 1) {
            thing.children.push(ThingId((n + 1) as u32));
        }
        things[count - 1]
            .properties
            .push(("content.text.value".to_string(), Member::new(Value::text("Base"))));
        ThingTree { things, root: ThingId(0) }
    }

    fn measured(count: usize) -> (usize, usize) {
        let base = chain(count);
        let mut ours = base.clone();
        let mut theirs = base.clone();
        ours.things[count - 1].properties[0].1 = Member::new(Value::text("Ours"));
        theirs.things[count - 1]
            .properties
            .push(("geometry.size.width".to_string(), Member::new(Value::Number(20.0))));
        let choices = BTreeMap::new();
        let mut observe = |_: MergeWork<'_>| Ok::<_, std::convert::Infallible>(());
        let mut cx =
            Context { choices: &choices, conflicts: Vec::new(), observe: &mut observe, failure: None };
        TREE_COPIES.with(|n| n.set(0));
        TREE_COMPARISONS.with(|n| n.set(0));
        let merged = cx.tree("pages/home.dsn#n0", &base, &ours, &theirs);
        assert!(cx.conflicts.is_empty());
        assert_eq!(merged.things.len(), count);
        let leaf = &merged.things[count - 1];
        assert_eq!(leaf.property("content.text.value").unwrap().value, Value::text("Ours"));
        assert_eq!(leaf.property("geometry.size.width").unwrap().value, Value::Number(20.0));
        (TREE_COPIES.with(|n| n.get()), TREE_COMPARISONS.with(|n| n.get()))
    }

    #[test]
    fn a3_native_arena_copies_each_node_once_and_compares_pairs_once() {
        let small = measured(32);
        let large = measured(64);
        assert_eq!(small.0, 32);
        assert_eq!(large.0, 64);
        assert!(small.1 <= 4 * 32 && large.1 <= 4 * 64, "{small:?} {large:?}");
        assert!(large.1 <= 2 * small.1 + 4, "{small:?} {large:?}");
    }

    fn children(names: &[&str]) -> ThingTree {
        let mut root = Thing::new("root");
        root.children = (1..=names.len()).map(|n| ThingId(n as u32)).collect();
        let mut things = vec![root];
        things.extend(names.iter().map(|name| Thing::new(name)));
        ThingTree { things, root: ThingId(0) }
    }

    #[test]
    fn a3_native_union_observes_the_actual_child_list_before_output_allocation() {
        let (base, ours, theirs) = (children(&["a"]), children(&["a", "b", "c"]), children(&["a", "d", "e"]));
        let choices = BTreeMap::new();
        let mut seen = Vec::new();
        let mut observe = |event: MergeWork<'_>| {
            if let MergeWork::Collection(count) = event {
                seen.push(count);
                // Observer cancellation, not a substituted product limit.
                if count == 5 {
                    return Err("observed the actual union");
                }
            }
            Ok(())
        };
        let mut cx =
            Context { choices: &choices, conflicts: Vec::new(), observe: &mut observe, failure: None };
        TREE_COPIES.with(|n| n.set(0));
        let merged = cx.tree("pages/home.dsn#root", &base, &ours, &theirs);
        assert_eq!(cx.failure, Some("observed the actual union"));
        assert!(merged.things.is_empty());
        assert_eq!(TREE_COPIES.with(|n| n.get()), 0);
        drop(cx);
        assert_eq!(
            seen,
            [1, 2, 3, 4, 5],
            "each actual insertion must be observed before the next allocation"
        );
    }
}
