//! Finding things in the document and the document edits of the commands
//! (08 §8.3): each edit records the identities it moved and the nodes it
//! wrote, which validity needs (08 §8.4).

use std::rc::Rc;

use super::names;
use super::refs;
use super::validity::IdentityMap;
use super::{Command, CreateKind, LineRef, Page, PageKind, Placement, Rejection, Target, ThingRef};
use crate::check::locate::member_identity;
use crate::syntax::document::{Member, Package, Thing, ThingId, ThingTree};
use crate::syntax::node::{DeclEntry, Node};
use crate::types::{Zero, zero_value};
use crate::value::{Color, Record, Value};

/// A page's tree.
pub(crate) fn tree<'d>(document: &'d Package, page: &Page) -> Option<&'d ThingTree> {
    match page.kind {
        PageKind::Screen => document.screens.get(&page.name),
        PageKind::Template => document.templates.get(&page.name),
    }
}

fn tree_mut<'d>(document: &'d mut Package, page: &Page) -> Option<&'d mut ThingTree> {
    match page.kind {
        PageKind::Screen => document.screens.get_mut(&page.name),
        PageKind::Template => document.templates.get_mut(&page.name),
    }
}

/// Every page, by name (08 §8.5 `open.page`).
pub(crate) fn pages(document: &Package) -> Vec<Page> {
    let mut pages: Vec<Page> = document
        .screens
        .keys()
        .map(|name| Page::screen(name))
        .chain(document.templates.keys().map(|name| Page::template(name)))
        .collect();
    pages.sort_by(|a, b| a.name.cmp(&b.name).then(a.kind.cmp(&b.kind)));
    pages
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
    let tree = tree(document, &thing.page)?;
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
pub(crate) fn things_of(document: &Package, page: &Page) -> Vec<ThingRef> {
    tree(document, page)
        .map(|tree| {
            preorder(tree).into_iter().map(|(_, path)| ThingRef { page: page.clone(), path }).collect()
        })
        .unwrap_or_default()
}

/// The tree rebuilt with only its reachable things, in the order the
/// parser makes them (pre-order, root first), so that a document the
/// editor wrote equals the one its text parses to (08 §5.3 item 2).
fn compact(tree: &ThingTree) -> ThingTree {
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
    for tree in out.screens.values_mut().chain(out.templates.values_mut()) {
        *tree = compact(tree);
    }
    out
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
    let tree = tree_mut(&mut out, &line.thing.page)?;
    let id = find(tree, &line.thing.path)?;
    let thing = tree.things.get_mut(id.0 as usize)?;
    take_line(thing, line, &key).then_some(out)
}

/// A command's edit of the document.
pub(crate) struct Edit {
    pub document: Package,
    pub map: IdentityMap,
    pub written: Vec<String>,
    /// The thing `add` made, which becomes the selection.
    pub created: Option<ThingRef>,
    /// The page `create` made, which opens.
    pub opened: Option<Page>,
}

impl Edit {
    pub fn new(document: &Package) -> Self {
        Edit {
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
            Command::Add(placement) => self.add(placement),
            Command::Set(line, value) => self.set(line, value),
            Command::Remove(line) => self.remove(line),
            Command::Move(thing, placement) => self.move_thing(thing, placement),
            Command::Delete(Target::Thing(thing)) => self.delete_thing(thing),
            Command::Delete(Target::Page(page)) => self.delete_page(page),
            Command::Rename(Target::Thing(thing), name) => self.rename_thing(thing, name),
            Command::Rename(Target::Page(page), name) => self.rename_page(page, name),
            Command::Create(kind, name) => self.create(*kind, name),
        }
    }

    /// The parent a placement puts a thing under, and the index there.
    fn place(&self, placement: &Placement) -> Result<(ThingRef, usize), Rejection> {
        let (parent, index) = match placement {
            Placement::Area(page) => (page.root(), None),
            Placement::Inside(thing) => (thing.clone(), None),
            Placement::Before(thing) | Placement::After(thing) => {
                let parent = thing.parent().ok_or_else(|| Rejection::new("A root has no siblings."))?;
                let tree = tree(&self.document, &thing.page).ok_or_else(|| missing("such page"))?;
                let id = find(tree, &thing.path).ok_or_else(|| missing("such thing"))?;
                let parent_id = find(tree, &parent.path).ok_or_else(|| missing("such thing"))?;
                let at = tree
                    .get(parent_id)
                    .and_then(|p| p.children.iter().position(|&c| c == id))
                    .ok_or_else(|| missing("such thing"))?;
                let at = if matches!(placement, Placement::After(_)) { at + 1 } else { at };
                (parent, Some(at))
            }
        };
        let tree = tree(&self.document, &parent.page).ok_or_else(|| missing("such page"))?;
        let parent_thing =
            find(tree, &parent.path).and_then(|id| tree.get(id)).ok_or_else(|| missing("such thing"))?;
        Ok((parent.clone(), index.unwrap_or(parent_thing.children.len())))
    }

    fn add(&mut self, placement: &Placement) -> Result<(), Rejection> {
        let (parent, index) = self.place(placement)?;
        let tree = tree_mut(&mut self.document, &parent.page).ok_or_else(|| missing("such page"))?;
        let parent_id = find(tree, &parent.path).ok_or_else(|| missing("such thing"))?;
        let name = names::thing_name(tree, None, "thing");
        let id = ThingId(tree.things.len() as u32);
        tree.things.push(Thing::new(&name));
        let parent_thing = tree.things.get_mut(parent_id.0 as usize).ok_or_else(|| missing("such thing"))?;
        parent_thing.children.insert(index.min(parent_thing.children.len()), id);
        let created = parent.child(&name);
        self.written.push(created.identity());
        self.created = Some(created);
        Ok(())
    }

    fn thing_mut(&mut self, thing: &ThingRef) -> Result<&mut Thing, Rejection> {
        let tree = tree_mut(&mut self.document, &thing.page).ok_or_else(|| missing("such page"))?;
        let id = find(tree, &thing.path).ok_or_else(|| missing(&format!("thing `{}`", thing.identity())))?;
        tree.things.get_mut(id.0 as usize).ok_or_else(|| missing("such thing"))
    }

    fn set(&mut self, line: &LineRef, value: &Value) -> Result<(), Rejection> {
        let key = canonical(line)?;
        let thing = self.thing_mut(&line.thing)?;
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
        let Some(root) = self.document.templates.get(&**template).and_then(ThingTree::root) else {
            return Ok(());
        };
        let parameters = parameters(root);
        let example =
            root.property("structure.example").map(|m| main_arguments(&m.value)).unwrap_or_default();
        let recursive = thing.page.kind == PageKind::Template
            && names::reaches(&self.document, template, &thing.page.name);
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
        let from = target.parent().ok_or_else(|| Rejection::new("A root cannot move."))?;
        let (parent, mut index) = self.place(placement)?;
        if parent.page != target.page {
            return Err(Rejection::new("A thing moves only inside its own file."));
        }
        if parent.is_within(target) {
            return Err(Rejection::new("A thing cannot move into itself."));
        }
        let page = target.page.clone();
        let tree = tree(&self.document, &page).ok_or_else(|| missing("such page"))?;
        let id = find(tree, &target.path).ok_or_else(|| missing("such thing"))?;
        let from_id = find(tree, &from.path).ok_or_else(|| missing("such thing"))?;
        let to_id = find(tree, &parent.path).ok_or_else(|| missing("such thing"))?;
        let old_index = tree
            .get(from_id)
            .and_then(|p| p.children.iter().position(|&c| c == id))
            .ok_or_else(|| missing("such thing"))?;
        if from_id == to_id && old_index < index {
            index -= 1;
        }
        // A name taken among the new siblings gets the smallest free `-n`
        // (08 §8.3 item 7).
        let siblings: Vec<String> = tree
            .get(to_id)
            .map(|p| {
                p.children
                    .iter()
                    .filter(|&&c| c != id)
                    .filter_map(|&c| tree.get(c).map(|t| t.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let old_name = target.name().to_string();
        let name =
            if siblings.contains(&old_name) { names::suffixed(&old_name, &siblings) } else { old_name };
        let template = page.kind == PageKind::Template;
        let tree = tree_mut(&mut self.document, &page).ok_or_else(|| missing("such page"))?;
        let mut rewritten = if name == target.name() {
            Vec::new()
        } else {
            refs::rename_thing(tree, &page, template, id, &name)
        };
        let moved = parent.child(&name);
        rewritten.extend(refs::rewrite_example_paths(tree, &page, &target.path, &moved.path));
        if let Some(thing) = tree.things.get_mut(id.0 as usize) {
            thing.name = name.clone();
        }
        if let Some(p) = tree.things.get_mut(from_id.0 as usize) {
            p.children.retain(|&c| c != id);
        }
        if let Some(p) = tree.things.get_mut(to_id.0 as usize) {
            p.children.insert(index.min(p.children.len()), id);
        }
        self.map.add(target.identity(), Some(moved.identity()));
        self.written.push(moved.identity());
        self.written
            .extend(rewritten.into_iter().map(|identity| self.map.map(&identity).unwrap_or(identity)));
        Ok(())
    }

    fn delete_thing(&mut self, target: &ThingRef) -> Result<(), Rejection> {
        let parent = target.parent().ok_or_else(|| Rejection::new("A root is deleted with its page."))?;
        let tree = tree_mut(&mut self.document, &target.page).ok_or_else(|| missing("such page"))?;
        let id = find(tree, &target.path).ok_or_else(|| missing("such thing"))?;
        let parent_id = find(tree, &parent.path).ok_or_else(|| missing("such thing"))?;
        if let Some(p) = tree.things.get_mut(parent_id.0 as usize) {
            p.children.retain(|&c| c != id);
        }
        self.map.add(target.identity(), None);
        Ok(())
    }

    fn delete_page(&mut self, page: &Page) -> Result<(), Rejection> {
        let removed = match page.kind {
            PageKind::Screen => self.document.screens.remove(&page.name),
            PageKind::Template => self.document.templates.remove(&page.name),
        };
        if removed.is_none() {
            return Err(missing(&format!("page `{}`", page.file())));
        }
        self.map.add(page.root().identity(), None);
        self.map.add(page.file(), None);
        Ok(())
    }

    fn rename_thing(&mut self, target: &ThingRef, name: &str) -> Result<(), Rejection> {
        let parent = target.parent().ok_or_else(|| Rejection::new("A root is renamed with its page."))?;
        // The name parses (08 §8.4 item 1): a thing's name is a NAME (01 §4.1).
        if !crate::syntax::lexer::is_name(name) {
            return Err(Rejection::new(format!("`{name}` is not a name.")));
        }
        let page = target.page.clone();
        let template = page.kind == PageKind::Template;
        let tree = tree_mut(&mut self.document, &page).ok_or_else(|| missing("such page"))?;
        let id = find(tree, &target.path).ok_or_else(|| missing("such thing"))?;
        if target.name() == name {
            return Ok(());
        }
        let renamed = parent.child(name);
        let mut rewritten = refs::rename_thing(tree, &page, template, id, name);
        rewritten.extend(refs::rewrite_example_paths(tree, &page, &target.path, &renamed.path));
        if let Some(thing) = tree.things.get_mut(id.0 as usize) {
            thing.name = name.to_string();
        }
        self.map.add(target.identity(), Some(renamed.identity()));
        self.written.push(renamed.identity());
        self.written
            .extend(rewritten.into_iter().map(|identity| self.map.map(&identity).unwrap_or(identity)));
        Ok(())
    }

    /// Checks a new page name: a file name (02 §2) that no other page's
    /// file shares, even in letter case.
    fn page_name(&self, kind: PageKind, name: &str, except: Option<&str>) -> Result<(), Rejection> {
        let page = Page { kind, name: name.to_string() };
        if let Some(d) = crate::syntax::stem_error(&page.file(), name) {
            return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
        }
        let folded = name.to_ascii_lowercase();
        let clash = pages(&self.document)
            .into_iter()
            .find(|other| Some(other.name.as_str()) != except && other.name.to_ascii_lowercase() == folded);
        if let Some(other) = clash {
            let message = if other.name == name {
                format!("There is already a page `{name}`.")
            } else {
                format!("`{name}` differs from `{}` only in letter case.", other.name)
            };
            let d = crate::diag::Diagnostic::new("D6005", message).in_file(page.file());
            return Err(Rejection { message: d.message.clone(), diagnostics: vec![d] });
        }
        Ok(())
    }

    fn rename_page(&mut self, page: &Page, name: &str) -> Result<(), Rejection> {
        if tree(&self.document, page).is_none() {
            return Err(missing(&format!("page `{}`", page.file())));
        }
        if page.name == name {
            return Ok(());
        }
        self.page_name(page.kind, name, Some(&page.name))?;
        let renamed = Page { kind: page.kind, name: name.to_string() };
        let mut rewritten = Vec::new();
        // `@old` inside the page itself names its root.
        if let Some(tree) = tree_mut(&mut self.document, page) {
            let root = tree.root;
            rewritten = refs::rename_thing(tree, page, page.kind == PageKind::Template, root, name);
            // The first step of every example path is the root's name.
            let old = tree.get(root).map(|t| t.name.clone()).unwrap_or_default();
            rewritten.extend(refs::rewrite_example_paths(tree, page, &[old], &[name.to_string()]));
            if let Some(thing) = tree.things.get_mut(root.0 as usize) {
                thing.name = name.to_string();
            }
        }
        let moved = match page.kind {
            PageKind::Screen => self.document.screens.remove(&page.name),
            PageKind::Template => self.document.templates.remove(&page.name),
        };
        if let Some(tree) = moved {
            match page.kind {
                PageKind::Screen => self.document.screens.insert(name.to_string(), tree),
                PageKind::Template => self.document.templates.insert(name.to_string(), tree),
            };
        }
        self.map.add(page.root().identity(), Some(renamed.root().identity()));
        self.map.add(page.file(), Some(renamed.file()));
        rewritten.extend(match page.kind {
            PageKind::Screen => refs::rename_screen(&mut self.document, &page.name, name),
            PageKind::Template => refs::rename_template(&mut self.document, &page.name, name),
        });
        self.written.push(renamed.root().identity());
        self.written.push(renamed.file());
        self.written
            .extend(rewritten.into_iter().map(|identity| self.map.map(&identity).unwrap_or(identity)));
        Ok(())
    }

    /// `create` (08 §8.3 item 5): `thing <name>`, and for a template
    /// `structure.template: true`.
    fn create(&mut self, kind: CreateKind, name: &str) -> Result<(), Rejection> {
        let kind = match kind {
            CreateKind::Screen => PageKind::Screen,
            CreateKind::Template => PageKind::Template,
        };
        self.page_name(kind, name, None)?;
        let mut root = Thing::new(name);
        if kind == PageKind::Template {
            root.properties.push(("structure.template".to_string(), Member::new(Value::Boolean(true))));
        }
        let tree = ThingTree { things: vec![root], root: ThingId(0) };
        match kind {
            PageKind::Screen => self.document.screens.insert(name.to_string(), tree),
            PageKind::Template => self.document.templates.insert(name.to_string(), tree),
        };
        let page = Page { kind, name: name.to_string() };
        self.written.push(page.root().identity());
        self.written.push(page.file());
        self.opened = Some(page);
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
fn zero_value_of(zero: &Zero) -> Option<Value> {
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
