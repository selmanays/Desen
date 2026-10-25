//! Finding things in the document and the document edits of the commands
//! (08 §8.3): each edit records the identities it moved and the nodes it
//! wrote, which validity needs (08 §8.4).

use std::rc::Rc;

use super::names;
use super::refs;
use super::validity::IdentityMap;
use super::{
    CanvasPlacement, Command, CreateKind, LineRef, Page, PageKind, Placement, Rejection, Target, ThingRef,
};
use crate::check::locate::member_identity;
use crate::syntax::document::{DesignPage, Member, Package, Thing, ThingId, ThingTree};
use crate::syntax::node::{DeclEntry, Node};
use crate::types::{Zero, zero_value};
use crate::value::{Color, Record, Value};

pub(crate) fn page<'d>(document: &'d Package, page: &Page) -> Option<&'d DesignPage> {
    (page.kind == PageKind::Page).then(|| document.pages.get(&page.name)).flatten()
}

pub(crate) fn exists(document: &Package, source: &Page) -> bool {
    match source.kind {
        PageKind::Page => document.pages.contains_key(&source.name),
        PageKind::Template => document.templates.contains_key(&source.name),
    }
}

/// Each root has its own arena and scope, even when it shares a page.
pub(crate) fn tree<'d>(document: &'d Package, thing: &ThingRef) -> Option<&'d ThingTree> {
    match thing.page.kind {
        PageKind::Page => page(document, &thing.page)?.tree(thing.path.first()?),
        PageKind::Template => document.templates.get(&thing.page.name),
    }
}

fn tree_mut<'d>(document: &'d mut Package, thing: &ThingRef) -> Option<&'d mut ThingTree> {
    match thing.page.kind {
        PageKind::Page => document.pages.get_mut(&thing.page.name)?.tree_mut(thing.path.first()?),
        PageKind::Template => document.templates.get_mut(&thing.page.name),
    }
}

pub(crate) fn role(tree: &ThingTree, role: &str) -> bool {
    tree.root()
        .and_then(|root| root.property(&format!("structure.{role}")))
        .is_some_and(|member| member.value == Value::Boolean(true))
}

pub(crate) fn position(document: &Package, thing: &ThingRef) -> CanvasPlacement {
    page(document, &thing.page)
        .and_then(|page| page.placements.get(thing.name()))
        .copied()
        .unwrap_or_default()
}

pub(crate) fn pages(document: &Package) -> Vec<Page> {
    document
        .pages
        .keys()
        .map(|name| Page::new(name))
        .chain(document.templates.keys().map(|name| Page::template(name)))
        .collect()
}

/// The thing at `path` from the root, by names.
pub(crate) fn find(tree: &ThingTree, path: &[String]) -> Option<ThingId> {
    let (first, rest) = path.split_first()?;
    let root = tree.root()?;
    if root.name != *first {
        return None;
    }
    let mut at = tree.root;
    for name in rest {
        let thing = tree.get(at)?;
        at = *thing.children.iter().find(|&&child| tree.get(child).is_some_and(|c| c.name == *name))?;
    }
    Some(at)
}

pub(crate) fn thing<'d>(document: &'d Package, thing: &ThingRef) -> Option<&'d Thing> {
    let tree = tree(document, thing)?;
    tree.get(find(tree, &thing.path)?)
}

/// The thing a document identity names, when it exists.
pub(crate) fn thing_at(document: &Package, identity: &str) -> Option<ThingRef> {
    let thing = ThingRef::from_identity(identity)?;
    self::thing(document, &thing).map(|_| thing)
}

/// Each thing's parent, by arena index.
pub(crate) fn parents(tree: &ThingTree) -> Vec<Option<ThingId>> {
    let mut parents = vec![None; tree.things.len()];
    for (index, thing) in tree.things.iter().enumerate() {
        for child in &thing.children {
            if let Some(slot) = parents.get_mut(child.0 as usize) {
                *slot = Some(ThingId(index as u32));
            }
        }
    }
    parents
}

/// The things reachable from the root in document order (pre-order), each
/// with its path of names.
pub(crate) fn preorder(tree: &ThingTree) -> Vec<(ThingId, Vec<String>)> {
    let mut out = Vec::new();
    let mut seen = vec![false; tree.things.len()];
    let mut stack: Vec<(ThingId, Vec<String>)> = Vec::new();
    if let Some(root) = tree.root() {
        stack.push((tree.root, vec![root.name.clone()]));
    }
    while let Some((id, path)) = stack.pop() {
        match seen.get_mut(id.0 as usize) {
            Some(flag) if !*flag => *flag = true,
            _ => continue,
        }
        if let Some(thing) = tree.get(id) {
            for &child in thing.children.iter().rev() {
                if let Some(c) = tree.get(child) {
                    let mut child_path = path.clone();
                    child_path.push(c.name.clone());
                    stack.push((child, child_path));
                }
            }
        }
        out.push((id, path));
    }
    out
}

/// The page's things in document order.
pub(crate) fn things_of(document: &Package, page_ref: &Page) -> Vec<ThingRef> {
    document
        .source_trees()
        .filter(|(file, _)| *file == page_ref.file())
        .map(|(_, tree)| tree)
        .flat_map(|tree| {
            preorder(tree).into_iter().map(|(_, path)| ThingRef { page: page_ref.clone(), path })
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    pub(super) static COMPACTED_TREES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The tree rebuilt with only its reachable things, in the order the
/// parser makes them (pre-order, root first), so that a document the
/// editor wrote equals the one its text parses to (08 §5.3 item 2).
fn compact(tree: &ThingTree) -> ThingTree {
    #[cfg(test)]
    COMPACTED_TREES.with(|n| n.set(n.get() + 1));
    let order = preorder(tree);
    let mut index = vec![None; tree.things.len()];
    for (new, (id, _)) in order.iter().enumerate() {
        if let Some(slot) = index.get_mut(id.0 as usize) {
            *slot = Some(ThingId(new as u32));
        }
    }
    let things = order
        .iter()
        .filter_map(|(id, _)| tree.get(*id))
        .map(|thing| Thing {
            children: thing
                .children
                .iter()
                .filter_map(|child| index.get(child.0 as usize).copied().flatten())
                .collect(),
            ..thing.clone()
        })
        .collect();
    ThingTree { things, root: ThingId(0) }
}

pub(crate) fn compact_package(document: &Package) -> Package {
    let mut out = document.clone();
    for page in out.pages.values_mut() {
        for tree in &mut page.trees {
            *tree = compact(tree);
        }
    }
    for tree in out.templates.values_mut() {
        *tree = compact(tree);
    }
    out
}

/// An already-compact topology needs no arena rebuilding after a value edit.
pub(super) fn compact_edited(mut document: Package, previous: &Package) -> Package {
    let same_topology = |before: &ThingTree, after: &ThingTree| {
        before.root == after.root
            && before.things.len() == after.things.len()
            && before.things.iter().zip(&after.things).all(|(a, b)| a.children == b.children)
    };
    for (name, page) in &mut document.pages {
        for (index, tree) in page.trees.iter_mut().enumerate() {
            let before = previous.pages.get(name).and_then(|page| page.trees.get(index));
            if before.is_none_or(|before| !same_topology(before, tree)) {
                *tree = compact(tree);
            }
        }
    }
    for (name, tree) in &mut document.templates {
        if previous.templates.get(name).is_none_or(|before| !same_topology(before, tree)) {
            *tree = compact(tree);
        }
    }
    document
}

/// The canonical key text; a property key that does not parse is refused.
fn canonical(line: &LineRef) -> Result<String, Rejection> {
    if line.is_argument() {
        return Ok(line.key.clone());
    }
    crate::syntax::parse_key(&line.key)
        .map_err(|diagnostics| Rejection { message: format!("`{}` is not a key.", line.key), diagnostics })
}

fn missing(what: &str) -> Rejection {
    Rejection::new(format!("There is no {what}."))
}

/// Takes `line`, whose canonical key is `key`, off `thing`; whether it was
/// there.
fn take_line(thing: &mut Thing, line: &LineRef, key: &str) -> bool {
    if line.is_argument() {
        thing.arguments.remove(key).is_some()
    } else {
        let before = thing.properties.len();
        thing.properties.retain(|(k, _)| k != key);
        thing.properties.len() != before
    }
}

/// `document` without `line`, or `None` when it has no such line. No name
/// resolves differently: a line names things but makes none.
pub(crate) fn without_line(document: &Package, line: &LineRef) -> Option<Package> {
    let key = canonical(line).ok()?;
    let mut out = document.clone();
    let tree = tree_mut(&mut out, &line.thing)?;
    let id = find(tree, &line.thing.path)?;
    let thing = tree.things.get_mut(id.0 as usize)?;
    take_line(thing, line, &key).then_some(out)
}

/// A command's edit of the document.
pub(crate) struct Edit {
    pub document: Package,
    pub context: crate::check::Context,
    pub map: IdentityMap,
    pub written: Vec<String>,
    /// The thing `add` made, which becomes the selection.
    pub created: Option<ThingRef>,
    /// The page `create` made, which opens.
    pub opened: Option<Page>,
}

impl Edit {
    #[cfg(test)]
    pub fn new(document: &Package) -> Self {
        Self::with_context(document, crate::check::Context::default())
    }

    pub fn with_context(document: &Package, context: crate::check::Context) -> Self {
        Edit {
            context,
            document: document.clone(),
            map: IdentityMap::default(),
            written: Vec::new(),
            created: None,
            opened: None,
        }
    }

    pub fn run(&mut self, command: &Command) -> Result<(), Rejection> {
        match command {
            Command::Open(_) | Command::Select(_) => Ok(()),
            Command::Add(placement) => self.add(placement, None).map(|_| ()),
            Command::AddPlaced(placement, position) => {
                let created = self.add(placement, None)?;
                self.place_root(&created, *position)
            }
            Command::AddNamed(placement, name, position) => {
                let created = self.add(placement, Some(name))?;
                position.map_or(Ok(()), |position| self.place_root(&created, position))
            }
            Command::Set(line, value) => self.set(line, value),
            Command::Remove(line) => self.remove(line),
            Command::Move(thing, placement) => self.move_thing(thing, placement),
            Command::Delete(Target::Thing(thing)) => self.delete_thing(thing),
            Command::Delete(Target::Page(page)) => self.delete_page(page),
            Command::Rename(Target::Thing(thing), name) => self.rename_thing(thing, name),
            Command::Rename(Target::Page(page), name) => self.rename_page(page, name),
            Command::Create(kind, name) => self.create(*kind, name),
            Command::CreateTyped(CreateKind::Collection, name, ty) => {
                super::collection::create(self, name, ty)
            }
            Command::CreateTyped(kind, name, ty) => super::declaration::create(self, *kind, name, Some(ty)),
            Command::SetDeclaration(target, value) if super::collection::recognizes(target) => {
                super::collection::set(self, target, value)
            }
            Command::RemoveDeclaration(target) | Command::DeleteDeclaration(target)
                if super::collection::recognizes(target) =>
            {
                super::collection::remove(self, target)
            }
            Command::RenameDeclaration(target, name) if super::collection::recognizes(target) => {
                super::collection::rename(self, target, name)
            }
            Command::SetDeclaration(target, value) => super::declaration::set(self, target, value),
            Command::RemoveDeclaration(target) | Command::DeleteDeclaration(target) => {
                super::declaration::remove(self, target)
            }
            Command::RenameDeclaration(target, name) if super::state::recognizes(target) => {
                super::state::rename(self, target, name)
            }
            Command::RenameDeclaration(target, name) => super::declaration::rename(self, target, name),
            Command::MoveDeclaration(target, before, sibling) => {
                super::collection::move_entry(self, target, *before, sibling)
            }
            Command::Place(thing, position) => self.place_root(thing, *position),
            Command::SetEntry(name) => self.set_entry(name.as_deref()),
        }
    }

    /// A destination page, optional parent, and sibling index.
    fn destination(&self, placement: &Placement) -> Result<(Page, Option<ThingRef>, usize), Rejection> {
        match placement {
            Placement::Area(page_ref) if page_ref.kind == PageKind::Template => {
                let tree =
                    self.document.templates.get(&page_ref.name).ok_or_else(|| missing("such template"))?;
                let root = tree.root().ok_or_else(|| missing("the template root"))?;
                Ok((
                    page_ref.clone(),
                    Some(ThingRef { page: page_ref.clone(), path: vec![root.name.clone()] }),
                    root.children.len(),
                ))
            }
            Placement::Area(page_ref) => {
                let p = page(&self.document, page_ref).ok_or_else(|| missing("such page"))?;
                Ok((page_ref.clone(), None, p.trees.len()))
            }
            Placement::Inside(parent) => {
                let p = thing(&self.document, parent).ok_or_else(|| missing("such thing"))?;
                Ok((parent.page.clone(), Some(parent.clone()), p.children.len()))
            }
            Placement::Before(target) | Placement::After(target) => {
                if target.page.kind == PageKind::Template && target.is_root() {
                    return Err(Rejection::new("A template has one definition root."));
                }
                let siblings = self.siblings(&target.page, target.parent().as_ref())?;
                let at = siblings
                    .iter()
                    .position(|name| name == target.name())
                    .ok_or_else(|| missing("such thing"))?;
                Ok((
                    target.page.clone(),
                    target.parent(),
                    at + usize::from(matches!(placement, Placement::After(_))),
                ))
            }
        }
    }

    fn siblings(&self, page_ref: &Page, parent: Option<&ThingRef>) -> Result<Vec<String>, Rejection> {
        if let Some(parent) = parent {
            let t = tree(&self.document, parent).ok_or_else(|| missing("such thing"))?;
            let p = find(t, &parent.path).and_then(|id| t.get(id)).ok_or_else(|| missing("such thing"))?;
            Ok(p.children.iter().filter_map(|&id| t.get(id).map(|t| t.name.clone())).collect())
        } else if page_ref.kind == PageKind::Template {
            self.document
                .templates
                .get(&page_ref.name)
                .and_then(ThingTree::root)
                .map(|r| vec![r.name.clone()])
                .ok_or_else(|| missing("such template"))
        } else {
            Ok(page(&self.document, page_ref)
                .ok_or_else(|| missing("such page"))?
                .trees
                .iter()
                .filter_map(|t| t.root().map(|r| r.name.clone()))
                .collect())
        }
    }

    fn insert_tree(
        &mut self,
        page_ref: &Page,
        parent: Option<&ThingRef>,
        index: usize,
        subtree: ThingTree,
    ) -> Result<(), Rejection> {
        if let Some(parent) = parent {
            let t = tree_mut(&mut self.document, parent).ok_or_else(|| missing("such thing"))?;
            let parent_id = find(t, &parent.path).ok_or_else(|| missing("such thing"))?;
            let offset = t.things.len() as u32;
            let root = ThingId(subtree.root.0 + offset);
            t.things.extend(subtree.things.into_iter().map(|mut thing| {
                thing.children = thing.children.into_iter().map(|id| ThingId(id.0 + offset)).collect();
                thing
            }));
            let p = &mut t.things[parent_id.0 as usize];
            p.children.insert(index.min(p.children.len()), root);
        } else {
            let p = self.document.pages.get_mut(&page_ref.name).ok_or_else(|| missing("such page"))?;
            p.trees.insert(index.min(p.trees.len()), subtree);
        }
        Ok(())
    }

    fn add(&mut self, placement: &Placement, named: Option<&str>) -> Result<ThingRef, Rejection> {
        let (page, parent, index) = self.destination(placement)?;
        let name = if let Some(name) = named {
            // An explicit name follows rename's rules: a NAME, unique among
            // its siblings; a taken name is refused, never suffixed.
            if !crate::syntax::lexer::is_name(name) {
                return Err(Rejection::new(format!("`{name}` is not a name.")));
            }
            if self.siblings(&page, parent.as_ref())?.iter().any(|sibling| sibling == name) {
                return Err(Rejection::new(format!("There is already a sibling named `{name}`.")));
            }
            name.to_string()
        } else if let Some(parent) = &parent {
            names::thing_name(
                tree(&self.document, parent).ok_or_else(|| missing("such thing"))?,
                None,
                "thing",
            )
        } else {
            names::root_name(&self.document, &page, None, "thing")
        };
        let created = parent
            .as_ref()
            .map_or_else(|| ThingRef { page: page.clone(), path: vec![name.clone()] }, |p| p.child(&name));
        self.insert_tree(
            &page,
            parent.as_ref(),
            index,
            ThingTree { root: ThingId(0), things: vec![Thing::new(&name)] },
        )?;
        self.written.push(created.identity());
        self.created = Some(created.clone());
        Ok(created)
    }

    fn thing_mut(&mut self, thing: &ThingRef) -> Result<&mut Thing, Rejection> {
        let tree = tree_mut(&mut self.document, thing).ok_or_else(|| missing("such page"))?;
        let id = find(tree, &thing.path).ok_or_else(|| missing(&format!("thing `{}`", thing.identity())))?;
        tree.things.get_mut(id.0 as usize).ok_or_else(|| missing("such thing"))
    }

    fn set(&mut self, line: &LineRef, value: &Value) -> Result<(), Rejection> {
        let mut key = canonical(line)?;
        let thing = self.thing_mut(&line.thing)?;
        if !line.is_argument()
            && let Some(existing) = super::cover::single_leaf_line(thing, &key)
        {
            key = existing.to_string();
        }
        if line.is_argument() {
            match thing.arguments.get_mut(&key) {
                Some(member) => member.value = value.clone(),
                None => {
                    thing.arguments.insert(key.clone(), Member::new(value.clone()));
                }
            }
        } else {
            match thing.properties.iter_mut().find(|(k, _)| *k == key) {
                Some((_, member)) => member.value = value.clone(),
                None => thing.properties.push((key.clone(), Member::new(value.clone()))),
            }
        }
        let covered = super::cover::rewrite(thing, &key);
        self.written.push(member_identity(&line.thing.identity(), &key));
        self.write_lines(&line.thing, &covered);
        if key == "structure.instance" {
            self.instance_arguments(&line.thing, value)?;
        }
        Ok(())
    }

    fn write_lines(&mut self, thing: &ThingRef, keys: &[String]) {
        let identity = thing.identity();
        self.written.extend(keys.iter().map(|key| member_identity(&identity, key)));
    }

    fn remove(&mut self, line: &LineRef) -> Result<(), Rejection> {
        let key = canonical(line)?;
        let thing = self.thing_mut(&line.thing)?;
        if !take_line(thing, line, &key) {
            return Err(missing(&format!("line `{}`", line.identity())));
        }
        let covered = super::cover::rewrite(thing, &key);
        self.write_lines(&line.thing, &covered);
        Ok(())
    }

    /// `set(structure.instance, T)` also writes an argument for each
    /// required parameter of T that has none (08 §8.3 item 8): the field of
    /// T's main example's arguments, or the type's zero value when there is no
    /// field or the instance is recursive. A `bind` parameter, even one the
    /// example has a field for, and one with neither need the value builder
    /// to make their arguments together with the command's value (item
    /// 8.2). A single value cannot carry them, so the command is refused
    /// rather than leaving the instance without them (D3001, 08 §8.4 item
    /// 6).
    fn instance_arguments(&mut self, thing: &ThingRef, value: &Value) -> Result<(), Rejection> {
        let Value::Symbol(template) = value else { return Ok(()) };
        let Some(root) = self.document.template(template).and_then(ThingTree::root) else {
            return Ok(());
        };
        let parameters = parameters(root);
        let example =
            root.property("structure.example").map(|m| main_arguments(&m.value)).unwrap_or_default();
        let recursive = tree(&self.document, thing).is_some_and(|tree| role(tree, "template"))
            && names::reaches(&self.document, template, &thing.path[0]);
        let types = crate::check::package_types(&self.document);
        let mut written = Vec::new();
        let mut unbuilt = Vec::new();
        {
            let host = self.thing_mut(thing)?;
            for entry in parameters {
                let name = entry.name.to_string();
                if host.arguments.contains_key(&name) || !required(&entry) {
                    continue;
                }
                let field = example
                    .iter()
                    .filter(|_| !recursive)
                    .find(|(field, value)| **field == *name && !value.is_none())
                    .map(|(_, value)| value.clone());
                // A `bind` argument is an lvalue, never the example's field
                // or a zero value (item 8.2).
                let value = if bind(&entry) {
                    None
                } else {
                    field.or_else(|| {
                        entry
                            .ty
                            .as_ref()
                            .and_then(|ty| {
                                crate::types::lower::lower(ty, crate::types::lower::NameContext::Package).ok()
                            })
                            .and_then(|ty| zero_value(&ty, &types))
                            .and_then(|zero| zero_value_of(&zero))
                    })
                };
                match value {
                    Some(value) => {
                        host.arguments.insert(name.clone(), Member::new(value));
                        written.push(name);
                    }
                    None => unbuilt.push(format!("`{name}`")),
                }
            }
        }
        if !unbuilt.is_empty() {
            return Err(Rejection::new(format!(
                "An instance of `{template}` needs arguments only the value builder makes: {}.",
                unbuilt.join(", ")
            )));
        }
        self.write_lines(thing, &written);
        Ok(())
    }

    fn move_thing(&mut self, target: &ThingRef, placement: &Placement) -> Result<(), Rejection> {
        if target.page.kind == PageKind::Template && target.is_root() {
            return Err(Rejection::new(
                "A template definition cannot move; place an instance of it instead.",
            ));
        }
        let (destination_page, parent, mut index) = self.destination(placement)?;
        if parent.as_ref().is_some_and(|parent| parent.is_within(target)) {
            return Err(Rejection::new("A thing cannot move into itself."));
        }
        let from_parent = target.parent();
        let old_siblings = self.siblings(&target.page, from_parent.as_ref())?;
        let old_index = old_siblings
            .iter()
            .position(|name| name == target.name())
            .ok_or_else(|| missing("such thing"))?;
        let same_siblings = destination_page == target.page && parent == from_parent;
        if same_siblings && old_index < index {
            index -= 1;
        }
        let siblings: Vec<String> = self
            .siblings(&destination_page, parent.as_ref())?
            .into_iter()
            .filter(|name| !same_siblings || name != target.name())
            .collect();
        let name = if siblings.iter().any(|name| name == target.name()) {
            names::suffixed(target.name(), &siblings)
        } else {
            target.name().to_string()
        };
        let moved = parent.as_ref().map_or_else(
            || ThingRef { page: destination_page.clone(), path: vec![name.clone()] },
            |p| p.child(&name),
        );
        let original = tree(&self.document, target).ok_or_else(|| missing("such thing"))?;
        let changes_scope = !target.is_root()
            && parent.as_ref().is_none_or(|parent| {
                parent.page != target.page || parent.path.first() != target.path.first()
            });
        if changes_scope && refs::has_example_for(original, &target.path) {
            return Err(Rejection::new(
                "This subtree is used by its root's examples; move it within that root or remove those example overrides first.",
            ));
        }
        let template = role(original, "template");
        let screen = role(original, "screen");
        let canvas_position = page(&self.document, &target.page)
            .and_then(|page| page.placements.get(target.name()))
            .filter(|_| target.is_root())
            .copied();
        let t = tree_mut(&mut self.document, target).ok_or_else(|| missing("such thing"))?;
        let id = find(t, &target.path).ok_or_else(|| missing("such thing"))?;
        let mut rewritten = if name != target.name() {
            refs::rename_thing(t, &target.page, template, id, &name)
        } else {
            Vec::new()
        };
        rewritten.extend(refs::rewrite_example_paths(t, &target.page, &target.path, &moved.path));
        t.things[id.0 as usize].name = name.clone();
        let subtree = compact(&ThingTree { root: id, things: t.things.clone() });
        if let Some(from) = &from_parent {
            let from_id = find(t, &from.path).ok_or_else(|| missing("such parent"))?;
            t.things[from_id.0 as usize].children.retain(|&child| child != id);
        } else {
            let p = self.document.pages.get_mut(&target.page.name).ok_or_else(|| missing("such page"))?;
            p.trees.remove(old_index);
            p.placements.remove(target.name());
        }
        self.insert_tree(&destination_page, parent.as_ref(), index, subtree)?;
        if parent.is_none() {
            if let Some(position) = canvas_position {
                self.document
                    .pages
                    .get_mut(&destination_page.name)
                    .ok_or_else(|| missing("such page"))?
                    .placements
                    .insert(name.clone(), position);
            }
            if target.is_root() && name != target.name() {
                if screen {
                    rewritten.extend(refs::rename_screen(&mut self.document, target.name(), &name));
                }
                if template {
                    rewritten.extend(refs::rename_template(&mut self.document, target.name(), &name));
                }
            }
        }
        self.map.add(target.identity(), Some(moved.identity()));
        self.written.push(moved.identity());
        self.written
            .extend(rewritten.into_iter().map(|identity| self.map.map(&identity).unwrap_or(identity)));
        Ok(())
    }

    fn delete_thing(&mut self, target: &ThingRef) -> Result<(), Rejection> {
        if thing(&self.document, target).is_none() {
            return Err(missing("such thing"));
        }
        if target.page.kind == PageKind::Template && target.is_root() {
            return self.delete_page(&target.page);
        }
        if let Some(parent) = target.parent() {
            let t = tree_mut(&mut self.document, target).ok_or_else(|| missing("such thing"))?;
            let id = find(t, &target.path).ok_or_else(|| missing("such thing"))?;
            let parent_id = find(t, &parent.path).ok_or_else(|| missing("such thing"))?;
            t.things[parent_id.0 as usize].children.retain(|&child| child != id);
        } else {
            let p = self.document.pages.get_mut(&target.page.name).ok_or_else(|| missing("such page"))?;
            let at = p
                .trees
                .iter()
                .position(|tree| tree.root().is_some_and(|root| root.name == target.name()))
                .ok_or_else(|| missing("such thing"))?;
            p.trees.remove(at);
            p.placements.remove(target.name());
        }
        self.map.add(target.identity(), None);
        Ok(())
    }

    fn delete_page(&mut self, page: &Page) -> Result<(), Rejection> {
        let removed = match page.kind {
            PageKind::Page => self.document.pages.remove(&page.name).is_some(),
            PageKind::Template => self.document.templates.remove(&page.name).is_some(),
        };
        if !removed {
            return Err(missing(&format!("page `{}`", page.file())));
        }
        self.map.add(page.file(), None);
        Ok(())
    }

    fn rename_thing(&mut self, target: &ThingRef, name: &str) -> Result<(), Rejection> {
        if thing(&self.document, target).is_none() {
            return Err(missing("such thing"));
        }
        if target.page.kind == PageKind::Template && target.is_root() {
            return self.rename_page(&target.page, name);
        }
        if !crate::syntax::lexer::is_name(name) {
            return Err(Rejection::new(format!("`{name}` is not a name.")));
        }
        let original = tree(&self.document, target).ok_or_else(|| missing("such thing"))?;
        let template = role(original, "template");
        let screen = role(original, "screen");
        if target.name() == name {
            return Ok(());
        }
        if self.siblings(&target.page, target.parent().as_ref())?.iter().any(|sibling| sibling == name) {
            return Err(Rejection::new(format!("There is already a sibling named `{name}`.")));
        }
        let renamed = target.parent().map_or_else(
            || ThingRef { page: target.page.clone(), path: vec![name.to_string()] },
            |p| p.child(name),
        );
        let t = tree_mut(&mut self.document, target).ok_or_else(|| missing("such thing"))?;
        let id = find(t, &target.path).ok_or_else(|| missing("such thing"))?;
        let mut rewritten = refs::rename_thing(t, &target.page, template, id, name);
        rewritten.extend(refs::rewrite_example_paths(t, &target.page, &target.path, &renamed.path));
        t.things[id.0 as usize].name = name.to_string();
        if target.is_root() {
            let p = self.document.pages.get_mut(&target.page.name).ok_or_else(|| missing("such page"))?;
            if let Some(position) = p.placements.remove(target.name()) {
                p.placements.insert(name.to_string(), position);
            }
            if screen {
                rewritten.extend(refs::rename_screen(&mut self.document, target.name(), name));
            }
            if template {
                rewritten.extend(refs::rename_template(&mut self.document, target.name(), name));
            }
        }
        self.map.add(target.identity(), Some(renamed.identity()));
        self.written.push(renamed.identity());
        self.written
            .extend(rewritten.into_iter().map(|identity| self.map.map(&identity).unwrap_or(identity)));
        Ok(())
    }

    fn page_name(&self, kind: PageKind, name: &str, except: Option<&str>) -> Result<(), Rejection> {
        let page = Page { kind, name: name.to_string() };
        if let Some(d) = crate::syntax::stem_error(&page.file(), name) {
            return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
        }
        let folded = name.to_ascii_lowercase();
        if let Some(other) = pages(&self.document).into_iter().find(|other| {
            other.kind == kind
                && Some(other.name.as_str()) != except
                && other.name.to_ascii_lowercase() == folded
        }) {
            let message = if other.name == name {
                format!(
                    "There is already a {} `{name}`.",
                    if kind == PageKind::Template { "template" } else { "page" }
                )
            } else {
                format!("`{name}` differs from `{}` only in letter case.", other.name)
            };
            let d = crate::diag::Diagnostic::new("D6005", message).in_file(page.file());
            return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
        }
        Ok(())
    }

    fn rename_page(&mut self, page: &Page, name: &str) -> Result<(), Rejection> {
        self.page_name(page.kind, name, Some(&page.name))?;
        if page.kind == PageKind::Template {
            let mut moved =
                self.document.templates.remove(&page.name).ok_or_else(|| missing("such template"))?;
            let old = ThingRef { page: page.clone(), path: vec![page.name.clone()] };
            let next = Page::template(name);
            let new = ThingRef { page: next.clone(), path: vec![name.to_string()] };
            let root = moved.root;
            let mut rewritten = refs::rename_thing(&mut moved, page, true, root, name);
            rewritten.extend(refs::rewrite_example_paths(&mut moved, page, &old.path, &new.path));
            moved.things[root.0 as usize].name = name.to_string();
            self.document.templates.insert(name.to_string(), moved);
            rewritten.extend(refs::rename_template(&mut self.document, &page.name, name));
            self.map.add(old.identity(), Some(new.identity()));
            self.map.add(page.file(), Some(next.file()));
            self.written.push(new.identity());
            self.written.extend(rewritten.into_iter().map(|id| self.map.map(&id).unwrap_or(id)));
            return Ok(());
        }
        let mut moved = self.document.pages.remove(&page.name).ok_or_else(|| missing("such page"))?;
        moved.name = name.to_string();
        self.document.pages.insert(name.to_string(), moved);
        self.map.add(page.file(), Some(Page::new(name).file()));
        self.written.push(Page::new(name).file());
        Ok(())
    }

    fn create(&mut self, kind: CreateKind, name: &str) -> Result<(), Rejection> {
        if !matches!(kind, CreateKind::Page | CreateKind::Template) {
            return super::declaration::create(self, kind, name, None);
        }
        if kind == CreateKind::Template {
            self.page_name(PageKind::Template, name, None)?;
            let mut root = Thing::new(name);
            root.properties.push(("structure.template".to_string(), Member::new(Value::Boolean(true))));
            self.document
                .templates
                .insert(name.to_string(), ThingTree { root: ThingId(0), things: vec![root] });
            let source = Page::template(name);
            self.written.push(source.file());
            self.opened = Some(source);
            return Ok(());
        }
        self.page_name(PageKind::Page, name, None)?;
        self.document.pages.insert(name.to_string(), DesignPage::new(name));
        let page = Page::new(name);
        self.written.push(page.file());
        self.opened = Some(page);
        Ok(())
    }

    fn place_root(&mut self, target: &ThingRef, position: CanvasPlacement) -> Result<(), Rejection> {
        if !target.is_root() || target.page.kind != PageKind::Page {
            return Err(Rejection::new("Only independent top-level page things have canvas positions."));
        }
        if !position.x.is_finite() || !position.y.is_finite() {
            return Err(Rejection::new("Page coordinates must be finite numbers."));
        }
        if thing(&self.document, target).is_none() {
            return Err(missing("such thing"));
        }
        let p = self.document.pages.get_mut(&target.page.name).ok_or_else(|| missing("such page"))?;
        p.placements.insert(target.name().to_string(), position);
        self.written.push(target.page.file());
        Ok(())
    }

    fn set_entry(&mut self, name: Option<&str>) -> Result<(), Rejection> {
        if let Some(name) = name {
            if self.document.screen(name).is_none() {
                return Err(Rejection::new(format!("`{name}` is not a screen.")));
            }
            if let Some((_, member)) =
                self.document.manifest.options.iter_mut().find(|(key, _)| key == "entry")
            {
                member.value = Value::symbol(name);
            } else {
                self.document.manifest.options.push(("entry".to_string(), Member::new(Value::symbol(name))));
            }
        } else {
            self.document.manifest.options.retain(|(key, _)| key != "entry");
        }
        self.written.push("package.dsn#manifest/option:entry".to_string());
        Ok(())
    }
}

/// The arguments of a root's main example (03 §6 item 1, 3): the record
/// form's fields, or the `arguments` of a list's first example.
fn main_arguments(value: &Value) -> Vec<(Rc<str>, Value)> {
    use crate::check::{list_items, record_entries};
    let arguments = match list_items(value) {
        Some(items) => items.first().and_then(record_entries).and_then(|fields| {
            fields.into_iter().find(|(field, _)| &**field == "arguments").map(|(_, value)| value)
        }),
        None => Some(value.clone()),
    };
    arguments.as_ref().and_then(record_entries).unwrap_or_default()
}

/// The entries of a template root's `structure.parameters`.
pub(crate) fn parameters(root: &Thing) -> Vec<DeclEntry> {
    match root.property("structure.parameters").and_then(|m| m.value.as_node()) {
        Some(Node::Declarations { entries }) => entries.clone(),
        _ => Vec::new(),
    }
}

/// A `bind` parameter (03 §4.3): `t-bind` stands outermost in its type.
fn bind(entry: &DeclEntry) -> bool {
    matches!(entry.ty.as_ref().and_then(Value::as_node), Some(Node::TBind { .. }))
}

/// A parameter without a default whose type is not optional (03 §4.2
/// item 4, §4.3 item 7).
pub(crate) fn required(entry: &DeclEntry) -> bool {
    if entry.value.is_some() {
        return false;
    }
    let mut ty = entry.ty.as_ref();
    if let Some(Node::TBind { ty: inner }) = ty.and_then(Value::as_node) {
        ty = Some(inner);
    }
    !matches!(ty.and_then(Value::as_node), Some(Node::TOptional { .. }))
        && !matches!(ty.and_then(Value::as_node), Some(Node::TBuiltin { name, .. }) if &**name == "none")
}

/// A zero value as a document value (05 §2.3); a `time` is the constant
/// call that makes it (08 §2.2 item 3). `none` is never a whole argument.
pub(crate) fn zero_value_of(zero: &Zero) -> Option<Value> {
    Some(match zero {
        Zero::False => Value::Boolean(false),
        Zero::Zero => Value::Number(0.0),
        Zero::Duration => Value::Duration(0.0),
        Zero::Angle => Value::Angle(0.0),
        Zero::Flex => Value::Flex(0.0),
        Zero::Color => Value::Color(Color { r: 0, g: 0, b: 0, a: 0 }),
        Zero::Time => crate::syntax::node::expr(Node::Call {
            function: Rc::from("time"),
            args: vec![Value::text("1970-01-01T00:00:00Z")],
        }),
        Zero::EmptyText => Value::text(""),
        Zero::EmptyList => Value::list(Vec::new()),
        Zero::EmptyMap => Value::record(Record::new()),
        Zero::None => return None,
        Zero::Symbol(name) => Value::Symbol(name.clone()),
        Zero::Record(fields) => {
            let mut record = Record::new();
            for (name, field) in fields {
                record.insert(name.clone(), zero_value_of(field).unwrap_or(Value::None));
            }
            Value::record(record)
        }
    })
}
