//! `strip-notes`: the document with every `Note`, `LineNote` and
//! `FileNote` set to none, the empty note of 08 §1.5 item 3. No command
//! writes a note (08 §8.3 has no note target), so the rebuilt package is
//! compared with the answer key's notes stripped, and the stripped notes
//! are listed.

use desen_core::syntax::document::{FileNote, LineNote, Member, Note, Package, Section, Thing};
use desen_core::syntax::identity::escape;

/// One stripped note: the node it was on and its comment lines.
pub struct Stripped {
    pub node: String,
    pub lines: usize,
}

/// Sets every note of `package` to none and returns what was there, in
/// document order.
pub fn strip_notes(package: &mut Package) -> Vec<Stripped> {
    let mut out = Out::default();
    let manifest = &mut package.manifest;
    out.note(&mut manifest.note, "package.dsn#manifest");
    out.file(&mut manifest.file, "package.dsn#manifest");
    out.members(&mut manifest.options, "package.dsn#manifest/option:");
    if let Some(uses) = &mut manifest.uses {
        out.section(uses, "package.dsn#manifest/uses", |out, u| {
            out.line(&mut u.note, &format!("package.dsn#manifest/uses:{}", u.alias));
        });
    }
    if let Some(renames) = &mut manifest.renames {
        out.section(renames, "package.dsn#manifest/renames", |out, r| {
            out.line(&mut r.note, &format!("package.dsn#manifest/renames:{}:{}", r.kind, r.from));
        });
    }
    if let Some(contract) = &mut package.contract {
        out.file(&mut contract.file, "contract.dsn#file");
        for ty in &mut contract.types {
            out.type_decl(ty, "contract.dsn");
        }
        for (kind, members) in [("data", &mut contract.data), ("action", &mut contract.actions)] {
            for member in members.iter_mut() {
                let at = format!("contract.dsn#{kind}:{}", member.name);
                out.note(&mut member.note, &at);
                out.members(&mut member.options, &format!("{at}/option:"));
            }
        }
    }
    if let Some(types) = &mut package.types {
        out.file(&mut types.file, "types.dsn#file");
        for ty in &mut types.types {
            out.type_decl(ty, "types.dsn");
        }
    }
    for (name, collection) in &mut package.variables {
        let at = format!("variables/{name}.dsn#{name}");
        out.note(&mut collection.note, &at);
        out.file(&mut collection.file, &at);
        if let Some(axis) = &mut collection.axis {
            out.line(&mut axis.note, &format!("{at}/axis"));
        }
        for entry in &mut collection.entries {
            let entry_at = format!("{at}/entry:{}", entry.name);
            out.note(&mut entry.note, &entry_at);
            for mode in entry.modes.iter_mut().flatten() {
                out.line(&mut mode.note, &format!("{entry_at}/mode:{}", mode.mode));
            }
        }
    }
    for (name, page) in &mut package.pages {
        let file = format!("pages/{name}.dsn");
        let at = format!("{file}#page:{name}");
        out.note(&mut page.note, &at);
        out.file(&mut page.file, &at);
        out.line(&mut page.placements_note, &format!("{at}@placements"));
        for tree in &mut page.trees {
            let paths = paths(&tree.things, tree.root.0 as usize);
            for (thing, path) in tree.things.iter_mut().zip(paths) {
                out.thing(thing, &format!("{file}#{path}"));
            }
        }
    }
    for (name, tree) in &mut package.templates {
        let file = format!("templates/{name}.dsn");
        let paths = paths(&tree.things, tree.root.0 as usize);
        for (thing, path) in tree.things.iter_mut().zip(paths) {
            out.thing(thing, &format!("{file}#{path}"));
        }
    }
    for (name, sample) in &mut package.samples {
        let at = format!("samples/{name}.dsn#{name}");
        out.note(&mut sample.note, &at);
        out.file(&mut sample.file, &at);
        out.members(&mut sample.options, &format!("{at}/option:"));
    }
    out.stripped
}

/// Each thing's path from its tree's root, by index.
fn paths(things: &[Thing], root: usize) -> Vec<String> {
    let mut paths = vec![String::new(); things.len()];
    let mut stack = vec![(root, things.get(root).map_or(String::new(), |t| t.name.clone()))];
    while let Some((at, path)) = stack.pop() {
        if let Some(thing) = things.get(at) {
            for child in &thing.children {
                let index = child.0 as usize;
                if let Some(name) = things.get(index).map(|t| t.name.clone()) {
                    stack.push((index, format!("{path}/{name}")));
                }
            }
        }
        if let Some(slot) = paths.get_mut(at) {
            *slot = path;
        }
    }
    paths
}

#[derive(Default)]
struct Out {
    stripped: Vec<Stripped>,
}

impl Out {
    fn keep(&mut self, node: &str, lines: usize) {
        if lines > 0 {
            self.stripped.push(Stripped { node: node.to_string(), lines });
        }
    }

    fn note(&mut self, note: &mut Option<Note>, node: &str) {
        if let Some(n) = note.take() {
            self.keep(node, n.before.len() + usize::from(n.after.is_some()) + n.end.len());
        }
    }

    fn line(&mut self, note: &mut Option<LineNote>, node: &str) {
        if let Some(n) = note.take() {
            self.keep(node, n.before.len() + usize::from(n.after.is_some()));
        }
    }

    fn file(&mut self, note: &mut Option<FileNote>, node: &str) {
        if let Some(n) = note.take() {
            self.keep(&format!("{node} (file)"), n.head.len() + n.tail.len());
        }
    }

    fn members(&mut self, members: &mut [(String, Member)], prefix: &str) {
        for (key, member) in members {
            self.line(&mut member.note, &format!("{prefix}{key}"));
        }
    }

    fn section<T>(&mut self, section: &mut Section<T>, node: &str, mut entry: impl FnMut(&mut Out, &mut T)) {
        self.note(&mut section.note, node);
        for e in &mut section.entries {
            entry(self, e);
        }
    }

    fn type_decl(&mut self, ty: &mut desen_core::syntax::document::TypeDecl, file: &str) {
        let at = format!("{file}#type:{}", ty.name);
        self.note(&mut ty.note, &at);
        for field in &mut ty.fields {
            self.line(&mut field.note, &format!("{at}/field:{}", field.name));
        }
    }

    fn thing(&mut self, thing: &mut Thing, identity: &str) {
        self.note(&mut thing.note, identity);
        self.file(&mut thing.file, identity);
        for (name, member) in &mut thing.arguments {
            self.line(&mut member.note, &format!("{identity}@{name}"));
        }
        for (key, member) in &mut thing.properties {
            self.line(&mut member.note, &format!("{identity}@{}", escape(key)));
        }
    }
}
