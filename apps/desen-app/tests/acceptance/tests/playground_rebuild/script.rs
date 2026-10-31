//! The rebuild script: the UI acts that rebuild a package K from a brand-new
//! project in the playground, and the coverage guard that names every node
//! of K no act can build.
//!
//! Each act is one thing the playground's UI offers (apps/desen-app/docs/version-1.md): New
//! project, + Page, + Thing, inline page names, Entry, canvas placement fields,
//! a Pages row, a Layers row with Select
//! or with Add, the Name row, a line row (a fixed, argument or pending row)
//! and a key row. The generator walks K and the playground's state
//! together ([`Ui`]): it writes an act only where the UI shows something
//! other than K, so a line that `create` or `set(structure.instance, T)`
//! already wrote, or a name the engine already gave, has no act. It never
//! reads which package K is.
//!
//! Order:
//! 1. New project with K's identity, then its independent pages.
//! 2. On each page, add every root explicitly and every child in pre-order.
//!    Write names and lines through the same controls as the designer.
//!    A refused forward reference waits until the named declaration exists;
//!    remaining lines are retried after all trees have been built.
//! 3. Write each authored canvas placement, then explicitly choose entry.
//! 4. Insert three refused mistakes before valid leaf commits: a parse
//!    error, a type error and a reference to an undeclared name.

use desen_core::check::check_value;
use desen_core::editor::cover_constant;
use desen_core::schema::{self, Class};
use desen_core::syntax::document::{Content, Package, ThingTree};
use desen_core::syntax::folder::Folder;
use desen_core::syntax::parse_key;
use desen_core::value::Value;

use super::ui::{self, Outcome, Ui};

/// One UI act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Project: New project, its Package identity, then Create.
    NewProject { identity: String },
    /// Pages: the page name field.
    PageName { text: String },
    /// Layers: add a plain top-level thing.
    AddRoot,
    /// Project: explicitly choose the launch screen.
    Entry { text: String },
    /// Properties: the selected root's canvas coordinates.
    Place { x: String, y: String },
    /// Declarations: choose a kind, name and (for a member) its result type.
    CreateDeclaration { kind: String, name: String, result: Option<String> },
    /// Declarations: select a declaration and write one named field or option.
    SetDeclaration { target: String, text: String },
    /// Declarations: remove one named value through its existing control.
    RemoveDeclaration { target: String },
    /// Declarations: select the whole declaration and press Delete declaration.
    DeleteDeclaration { target: String },
    /// Declarations: check and commit the complete staged declaration draft.
    ApplyDeclarations,
    /// Pages: + Page.
    Create { kind: String },
    /// Pages: a page's row.
    Open { file: String },
    /// Pages or Templates: the open row's Delete and confirmation controls.
    DeleteWorkspace { file: String },
    /// Layers selection, followed by the toolbar's Delete control.
    DeleteThing { thing: String },
    /// Layers, with Select: a thing's row.
    Select { thing: String },
    /// Toolbar: Add, then Layers: a thing's row.
    Add { inside: String },
    /// Properties: the Name row.
    Name { text: String },
    /// Properties: a line row, by its key.
    Set { key: String, text: String },
    /// Properties: a key row, by its path and key form.
    Key { path: String, form: String, part: String },
}

/// A deliberate mistake: what the row does with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mistake {
    /// The text does not parse: the row shows the error.
    Parse,
    /// `check-value` finds a type error: the row shows it.
    Type,
    /// The value reads a name nothing declares: `check-value` takes it, and
    /// `run-command` refuses it.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub act: Act,
    pub mistake: Option<Mistake>,
}

impl Act {
    /// Does the act in the playground.
    pub fn perform(&self, ui: &mut Ui) -> Outcome {
        match self {
            Act::NewProject { identity } => ui.new_project(identity),
            Act::CreateDeclaration { kind, name, result } => {
                ui.create_declaration(kind, name, result.as_deref())
            }
            Act::SetDeclaration { target, text } => ui.set_declaration(target, text),
            Act::RemoveDeclaration { target } => ui.remove_declaration(target),
            Act::DeleteDeclaration { target } => ui.delete_declaration(target),
            Act::ApplyDeclarations => ui.apply_declarations(),
            Act::Create { kind } => ui.create(kind),
            Act::PageName { text } => ui.page_name(text),
            Act::AddRoot => ui.add_root(),
            Act::Entry { text } => ui.entry(text),
            Act::Place { x, y } => ui.place(x, y),
            Act::Open { file } => ui.open_page(file),
            Act::DeleteWorkspace { file } => ui.delete_workspace(file),
            Act::DeleteThing { thing } => ui.delete_thing(thing),
            Act::Select { thing } => ui.select(thing),
            Act::Add { inside } => ui.add(inside),
            Act::Name { text } => ui.name(text),
            Act::Set { key, text } => ui.set(key, text),
            Act::Key { path, form, part } => ui.key(path, form, part),
        }
    }

    /// The act as a human does it.
    pub fn describe(&self) -> String {
        let path = |identity: &str| identity.split_once('#').map_or(identity, |(_, p)| p).to_string();
        match self {
            Act::NewProject { identity } => {
                format!(
                    "Project: press New project, write `{identity}` in Package (owner/name), then press Create project."
                )
            }
            Act::CreateDeclaration { kind, name, result } => format!(
                "Declarations: choose `{kind}`, name `{name}`, result `{}`; press Add declaration.",
                result.as_deref().unwrap_or("")
            ),
            Act::SetDeclaration { target, text } => {
                format!("Declarations: select `{target}`, write `{text}`; press Apply declaration value.")
            }
            Act::RemoveDeclaration { target } => {
                format!("Declarations: select `{target}`, press Remove declaration value.")
            }
            Act::DeleteDeclaration { target } => {
                format!("Declarations: select `{target}`, press Delete declaration.")
            }
            Act::ApplyDeclarations => {
                "Declarations: press Apply declarations to check and commit the staged draft.".into()
            }
            Act::Create { kind } if kind == "template" => "Templates: press + Template.".into(),
            Act::Create { .. } => "Pages: press + Page.".into(),
            Act::PageName { text } => {
                format!("Pages: double-click the open page name, write `{text}`, Enter.")
            }
            Act::AddRoot => "Layers: press + Thing.".into(),
            Act::Entry { text } => format!("Project, Entry: write `{text}`, Enter."),
            Act::Place { x, y } => {
                format!("Properties: write `{x}` in Canvas X and `{y}` in Canvas Y, Enter in each.")
            }
            Act::Open { file } => format!(
                "{}: press `{}`.",
                if file.starts_with("templates/") { "Templates" } else { "Pages" },
                file.rsplit('/').next().unwrap().strip_suffix(".dsn").unwrap()
            ),
            Act::DeleteWorkspace { file } => {
                format!("Pages or Templates: open `{file}`, press Delete, then confirm Delete.")
            }
            Act::DeleteThing { thing } => {
                format!("Layers: select `{}`, then press Delete in the toolbar.", path(thing))
            }

            Act::Select { thing } => format!("Layers: press `{}`.", path(thing)),
            Act::Add { inside } => format!("Toolbar: press Add. Layers: press `{}`.", path(inside)),
            Act::Name { text } => format!("Properties, Name: write `{text}`, Enter."),
            Act::Set { key, text } => format!("Properties, `{key}`: write `{text}`, Enter."),
            Act::Key { path, form, part } => format!("Properties, `{path}{form}`: write `{part}`, Enter."),
        }
    }
}

/// The script as a numbered checklist a human can follow.
pub fn checklist(steps: &[Step]) -> String {
    let mut out = String::new();
    for (i, step) in steps.iter().enumerate() {
        let note = match step.mistake {
            None => "",
            Some(Mistake::Parse | Mistake::Type) => " A mistake: the row shows an error and nothing changes.",
            Some(Mistake::Unknown) => {
                " A mistake: the row shows why the command was refused and nothing changes."
            }
        };
        out.push_str(&format!("{}. {}{note}\n", i + 1, step.act.describe()));
    }
    out
}

/// The answer key: K's files, its document and its package.
pub struct AnswerKey {
    pub files: Vec<(String, Content)>,
    pub folder: Folder,
}

impl AnswerKey {
    pub fn new(files: Vec<(String, Content)>) -> AnswerKey {
        let (_, folder) = ui::parsed(files.clone());
        AnswerKey { files, folder }
    }

    pub fn package(&self) -> &Package {
        &self.folder.package
    }
}

/// Whether `text` is the canonical text of a value the row can take:
/// `check-value` reads it without an error, as the same value.
fn enterable(key: &str, value: &Value) -> Result<String, String> {
    let text = ui::shown(key, value);
    if text.is_empty() {
        return Err("it has no one-line text".into());
    }
    let checked = check_value(key, &text);
    if let Some(error) = checked.diagnostics.iter().find(|d| d.is_error()) {
        return Err(format!("`check-value` refuses `{text}`: {}", error.message));
    }
    match checked.value {
        Some(read) if ui::shown(key, &read) == text => Ok(text),
        _ => Err(format!("`{text}` reads back as another value")),
    }
}

/// The key slot whose members `key` is, if any.
fn key_slot<'s>(slots: &'s [ui::Row], key: &str) -> Option<&'s ui::Row> {
    slots.iter().find(|s| s.is_key && ui::member_of(key, &s.key))
}

/// Every node of K that no act builds, by identity.
pub fn uncovered(key: &AnswerKey) -> Vec<String> {
    let mut out = Vec::new();
    let k = key.package();
    let folder = &key.folder;
    // The manifest starts from New project and receives an explicit entry.
    let identity = format!("{}/{}", k.manifest.owner, k.manifest.name);
    let mut fresh = Ui::launch(Vec::new());
    let started = fresh.new_project(&identity);
    if started != Outcome::Done {
        out.push("package.dsn#manifest".into());
    } else {
        let started = fresh.package();
        if k.language != started.language {
            out.push("package.dsn#language".into());
        }
        for (option, member) in &k.manifest.options {
            let offered = started.manifest.options.iter().find(|(o, _)| o == option).map(|(_, m)| &m.value);
            let built = match option.as_str() {
                "entry" => matches!(&member.value, Value::Symbol(name) if k.screen(name).is_some()),
                _ => offered == Some(&member.value),
            };
            if !built {
                out.push(format!("package.dsn#manifest/option:{option}"));
            }
        }
        for (option, _) in &started.manifest.options {
            if !k.manifest.options.iter().any(|(o, _)| o == option) {
                out.push(format!("package.dsn#manifest/option:{option}"));
            }
        }
    }
    if k.manifest.uses.is_some() {
        out.push("package.dsn#manifest/uses".into());
    }
    if k.manifest.renames.is_some() {
        out.push("package.dsn#manifest/renames".into());
    }
    // Declaration rows parse the exact grammar they write, rather than a
    // property grammar. A member's empty sample is made by the real create
    // command; samples with authored options still need their own controls.
    for act in declarations(k) {
        if let Act::SetDeclaration { target, text } = act {
            let typed = declaration_type_target(&target);
            let parsed = if typed {
                desen_core::syntax::parse_type(&text)
            } else {
                desen_core::syntax::parse_value("value", &text)
            };
            if parsed.is_err() {
                out.push(format!("{target}: no declaration value row"));
            }
        }
    }
    out.extend(k.variables.keys().map(|n| format!("variables/{n}.dsn#{n}")));
    for (name, sample) in &k.samples {
        let created =
            k.contract.as_ref().is_some_and(|c| c.data.iter().chain(&c.actions).any(|m| m.name == *name));
        if !created || !sample.options.is_empty() {
            out.push(format!("samples/{name}.dsn#{name}"));
        }
    }
    if let Some(contract) = &k.contract {
        for member in contract.data.iter().chain(&contract.actions) {
            if !k.samples.contains_key(&member.name) {
                out.push(format!(
                    "samples/{}.dsn: create writes an empty sample absent from the answer key",
                    member.name
                ));
            }
        }
    }
    for asset in folder.images.iter().chain(&folder.vectors).chain(&folder.fonts) {
        let variant = asset.variant.as_ref().map_or(String::new(), |v| format!("@{v}"));
        out.push(format!("asset {}{variant}.{}", asset.name, asset.format.extension()));
    }
    out.extend(
        folder.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{}: {}", d.file, d.message)),
    );
    out.extend(folder.dependencies.keys().map(|a| format!("packages/{a}/")));
    out.extend(folder.embedded.keys().map(|e| format!("embedded/{e}/")));
    // Every thing is explicitly added and named. Arguments and lines need
    // a row that accepts their text.
    let slots = ui::slots();
    for (file, tree) in trees(k) {
        for (id, _, thing) in ui::things(tree, &file) {
            let named = match thing.property("structure.instance").map(|m| &m.value) {
                Some(Value::Symbol(t)) => k.template(t).and_then(ThingTree::root).map(ui::parameters),
                _ => None,
            }
            .unwrap_or_default();
            for (name, member) in &thing.arguments {
                let row = named.contains(name);
                match (row, enterable(name, &member.value)) {
                    (true, Ok(_)) => {}
                    (false, _) => out.push(format!("{id}@{name}: no argument row")),
                    (true, Err(why)) => out.push(format!("{id}@{name}: {why}")),
                }
            }
            for (k, member) in &thing.properties {
                let fixed = slots.iter().any(|s| !s.is_key && s.id == *k);
                let keyed = key_slot(&slots, k).is_some_and(|s| {
                    let part = &k[s.key.len()..];
                    parse_key(&format!("{}{part}", s.key)).is_ok_and(|parsed| parsed == *k)
                        && s.form.chars().next().is_some_and(|c| part.starts_with(c))
                });
                let at = format!("{id}@{}", desen_core::syntax::identity::escape(k));
                if !fixed && !keyed {
                    out.push(format!("{at}: no row"));
                } else if let Err(why) = enterable(k, &member.value) {
                    out.push(format!("{at}: {why}"));
                }
            }
        }
    }
    out
}

pub fn declaration_type_target(target: &str) -> bool {
    target.rsplit_once('/').is_some_and(|(_, member)| {
        member.starts_with("field:") || member.starts_with("param:") || matches!(member, "result" | "alias")
    })
}

/// Every declaration is created through its visible form. Ordered fields
/// and parameters are then appended through the selected declaration's row.
fn declarations(k: &Package) -> Vec<Act> {
    let mut out = Vec::new();
    let types = k
        .contract
        .iter()
        .flat_map(|c| c.types.iter().map(|t| ("contract-type", "contract.dsn", t)))
        .chain(k.types.iter().flat_map(|c| c.types.iter().map(|t| ("type", "types.dsn", t))))
        .collect::<Vec<_>>();
    for (kind, _, decl) in &types {
        out.push(Act::CreateDeclaration { kind: (*kind).into(), name: decl.name.clone(), result: None });
    }
    for (_, file, decl) in types {
        let source = format!("{file}#type:{}", decl.name);
        for field in &decl.fields {
            out.push(Act::SetDeclaration {
                target: format!("{source}/field:{}", field.name),
                text: ui::shown("type", &field.ty),
            });
        }
        if let Some(alias) = &decl.alias {
            out.push(Act::SetDeclaration {
                target: format!("{source}/alias"),
                text: ui::shown("type", alias),
            });
        }
        if let Some(key) = &decl.key {
            out.push(Act::SetDeclaration {
                target: format!("{source}/key"),
                text: ui::shown("value", &Value::text(key)),
            });
        }
    }
    if let Some(contract) = &k.contract {
        for (kind, label, member) in contract
            .data
            .iter()
            .map(|m| ("data-member", "data", m))
            .chain(contract.actions.iter().map(|m| ("action-member", "action", m)))
        {
            out.push(Act::CreateDeclaration {
                kind: kind.into(),
                name: member.name.clone(),
                result: Some(ui::shown("type", &member.result)),
            });
            let source = format!("contract.dsn#{label}:{}", member.name);
            for param in &member.params {
                out.push(Act::SetDeclaration {
                    target: format!("{source}/param:{}", param.name),
                    text: ui::shown("type", &param.ty),
                });
            }
            for (option, value) in &member.options {
                out.push(Act::SetDeclaration {
                    target: format!("{source}/option:{option}"),
                    text: ui::shown("value", &value.value),
                });
            }
        }
    }
    out
}

/// Every independent tree, in page and authored order.
fn trees(k: &Package) -> Vec<(String, &ThingTree)> {
    k.source_trees().collect()
}

/// One argument or line of a thing, with the text its row takes.
#[derive(Debug, Clone)]
struct Line {
    key: String,
    text: String,
    /// The keyed path and its key form, for a keyed member.
    slot: Option<(String, String)>,
    /// Its place in the phases.
    order: (u8, u8, usize),
}

/// A thing's arguments and lines in phase order.
fn lines(k: &Package, thing: &desen_core::syntax::document::Thing, slots: &[ui::Row]) -> Vec<Line> {
    let named = match thing.property("structure.instance").map(|m| &m.value) {
        Some(Value::Symbol(t)) => k.template(t).and_then(ThingTree::root).map(ui::parameters),
        _ => None,
    }
    .unwrap_or_default();
    let mut lines: Vec<Line> = Vec::new();
    for (name, member) in &thing.arguments {
        let at = named.iter().position(|n| n == name).unwrap_or(named.len());
        lines.push(Line {
            key: name.clone(),
            text: ui::shown(name, &member.value),
            slot: None,
            order: (4, 0, at),
        });
    }
    for (key, member) in &thing.properties {
        let text = ui::shown(key, &member.value);
        let fixed = slots.iter().position(|s| !s.is_key && s.id == *key);
        let line = match fixed {
            Some(at) => {
                let class = schema::entry(key).map(|e| e.class);
                let phase = match key.as_str() {
                    _ if class == Some(Class::Declaration) => (1, 0),
                    "existence.mounted" => (1, 1),
                    "structure.each" => (2, 0),
                    "structure.instance" => (3, 0),
                    _ => (5, u8::from(cover_constant(&member.value))),
                };
                Line { key: key.clone(), text, slot: None, order: (phase.0, phase.1, at) }
            }
            None => {
                let at =
                    slots.iter().position(|s| s.is_key && ui::member_of(key, &s.key)).unwrap_or(slots.len());
                let slot = slots.get(at).map(|s| (s.key.clone(), s.form.clone()));
                Line { key: key.clone(), text, slot, order: (6, 0, at) }
            }
        };
        lines.push(line);
    }
    lines.sort_by_key(|l| l.order);
    lines
}

struct Generator {
    ui: Ui,
    steps: Vec<Step>,
}

impl Generator {
    /// Does an act; writes it when it changed something.
    fn act(&mut self, act: Act) -> Result<(), String> {
        match act.perform(&mut self.ui) {
            Outcome::Done => {
                self.steps.push(Step { act, mistake: None });
                Ok(())
            }
            Outcome::Unchanged => Ok(()),
            Outcome::Error(why) | Outcome::Refused(why) => Err(format!("{}: {why}", act.describe())),
        }
    }

    /// Opens the page of `file` when another page is open.
    fn open(&mut self, file: &str) -> Result<(), String> {
        let package = self.ui.package();
        if self.ui.open(&package).as_deref() != Some(file) {
            self.act(Act::Open { file: file.to_string() })?;
        }
        Ok(())
    }

    /// The acts that write one line on the selected thing, tried on `ui`.
    fn attempt(ui: &mut Ui, line: &Line) -> Result<Vec<Step>, String> {
        let mut steps = Vec::new();
        let mut run = |ui: &mut Ui, act: Act| -> Result<(), String> {
            match act.perform(ui) {
                Outcome::Done => {
                    steps.push(Step { act, mistake: None });
                    Ok(())
                }
                Outcome::Unchanged => Ok(()),
                Outcome::Error(why) | Outcome::Refused(why) => Err(why),
            }
        };
        if let Some((path, form)) = &line.slot {
            let package = ui.package();
            let row = ui.rows(&package).iter().any(|r| !r.is_key && r.id == line.key);
            if !row {
                let part = line.key[path.len()..].to_string();
                run(ui, Act::Key { path: path.clone(), form: form.clone(), part })?;
            }
        }
        run(ui, Act::Set { key: line.key.clone(), text: line.text.clone() })?;
        Ok(steps)
    }

    /// Writes what it can of a thing's lines, in phase order, after opening
    /// its page and selecting it: a line the editor refuses, or whose row is
    /// not there yet, is tried again after the next line it takes. The
    /// lines left wait for a later round; the result is whether one was
    /// written and why the others were not.
    fn lines(&mut self, file: &str, id: &str, todo: &mut Vec<Line>) -> (bool, Vec<String>) {
        let mut ui = self.ui.clone();
        let mut steps = Vec::new();
        let package = ui.package();
        let mut reach = vec![Act::Select { thing: id.to_string() }];
        if ui.open(&package).as_deref() != Some(file) {
            reach.insert(0, Act::Open { file: file.to_string() });
        }
        for act in reach {
            match act.perform(&mut ui) {
                Outcome::Done => steps.push(Step { act, mistake: None }),
                Outcome::Unchanged => {}
                Outcome::Error(why) | Outcome::Refused(why) => return (false, vec![format!("{id}: {why}")]),
            }
        }
        let reached = steps.len();
        let before = todo.len();
        let mut refusals = Vec::new();
        while !todo.is_empty() {
            refusals.clear();
            let mut taken = None;
            for (i, line) in todo.iter().enumerate() {
                let mut trial = ui.clone();
                match Self::attempt(&mut trial, line) {
                    Ok(written) => {
                        taken = Some((i, trial, written));
                        break;
                    }
                    Err(why) => refusals.push(format!("{id}@{}: {why}", line.key)),
                }
            }
            let Some((i, next, written)) = taken else { break };
            ui = next;
            steps.extend(written);
            todo.remove(i);
        }
        // Opening and selecting are written only for a line that needs an
        // act; a line the row already holds needs none.
        if steps.len() > reached {
            self.ui = ui;
            self.steps.extend(steps);
        }
        (todo.len() < before, refusals)
    }
}

/// The script that rebuilds K from a new project, or the nodes of K that no
/// act builds.
pub fn generate(key: &AnswerKey) -> Result<Vec<Step>, Vec<String>> {
    let uncovered = uncovered(key);
    if !uncovered.is_empty() {
        return Err(uncovered);
    }
    let k = key.package();
    let one = |r: Result<(), String>| r.map_err(|why| vec![why]);
    let mut g = Generator { ui: Ui::launch(key.files.clone()), steps: Vec::new() };
    one(g.act(Act::NewProject { identity: format!("{}/{}", k.manifest.owner, k.manifest.name) }))?;
    let declaration_steps = declarations(k);
    if !declaration_steps.is_empty() {
        for act in declaration_steps {
            one(g.act(act))?;
        }
        one(g.act(Act::ApplyDeclarations))?;
    }
    let slots = ui::slots();
    let mut todo: Vec<(String, String, Vec<Line>)> = Vec::new();
    for (index, (name, page)) in k.pages.iter().enumerate() {
        if index != 0 {
            one(g.act(Act::Create { kind: "page".into() }))?;
        }
        let file = format!("pages/{name}.dsn");
        if g.ui.open(&g.ui.package()).as_deref() != Some(file.as_str()) {
            one(g.act(Act::PageName { text: name.clone() }))?;
        }
        for tree in &page.trees {
            for (id, depth, thing) in ui::things(tree, &file) {
                if depth == 0 {
                    one(g.act(Act::AddRoot))?;
                } else {
                    let parent = id.rsplit_once('/').map_or(id.as_str(), |(p, _)| p).to_string();
                    one(g.act(Act::Add { inside: parent }))?;
                }
                one(g.act(Act::Name { text: thing.name.clone() }))?;
            }
            for (id, _, thing) in ui::things(tree, &file) {
                let mut lines = lines(k, thing, &slots);
                g.lines(&file, &id, &mut lines);
                todo.push((file.clone(), id, lines));
            }
        }
    }
    for (name, tree) in &k.templates {
        one(g.act(Act::Create { kind: "template".into() }))?;
        let created = g.ui.open(&g.ui.package()).ok_or_else(|| vec!["no new template workspace".into()])?;
        let root = ui::page_things(&g.ui.package(), &created)
            .first()
            .map(|(id, _, _)| id.clone())
            .ok_or_else(|| vec!["the new template has no root".into()])?;
        one(g.act(Act::Select { thing: root }))?;
        one(g.act(Act::Name { text: name.clone() }))?;
        let file = format!("templates/{name}.dsn");
        for (id, depth, thing) in ui::things(tree, &file) {
            if depth > 0 {
                let parent = id.rsplit_once('/').map_or(id.as_str(), |(p, _)| p).to_string();
                one(g.act(Act::Add { inside: parent }))?;
                one(g.act(Act::Name { text: thing.name.clone() }))?;
            }
        }
        for (id, _, thing) in ui::things(tree, &file) {
            let mut lines = lines(k, thing, &slots);
            g.lines(&file, &id, &mut lines);
            todo.push((file.clone(), id, lines));
        }
    }
    // Then rounds over every thing, in workspace order: a line waits for a later
    // round while its row is not there or the editor refuses it, for
    // example an argument of an instance whose template, made later, has
    // no parameters yet.
    while todo.iter().any(|(_, _, lines)| !lines.is_empty()) {
        let mut progress = false;
        let mut refusals = Vec::new();
        for (file, id, lines) in todo.iter_mut().filter(|(_, _, lines)| !lines.is_empty()) {
            let (wrote, why) = g.lines(file, id, lines);
            progress |= wrote;
            refusals.extend(why);
        }
        if !progress {
            return Err(refusals);
        }
    }
    for (name, page) in &k.pages {
        let file = format!("pages/{name}.dsn");
        for (root, position) in &page.placements {
            one(g.open(&file))?;
            one(g.act(Act::Select { thing: format!("{file}#{root}") }))?;
            one(g.act(Act::Place {
                x: ui::shown("geometry.position.x", &Value::Number(position.x)),
                y: ui::shown("geometry.position.y", &Value::Number(position.y)),
            }))?;
        }
    }
    if let Some(entry) = ui::launch(k) {
        one(g.act(Act::Entry { text: entry }))?;
    }
    let mut steps = g.steps;
    mistakes(&mut steps, &key.files);
    Ok(steps)
}

/// A deterministic patch from an existing project. Values can be cleared
/// through existing controls; deletion uses the workspace and toolbar controls.
/// Reordering things is unsupported.
#[allow(dead_code)]
pub fn generate_patch(before: &AnswerKey, after: &AnswerKey) -> Result<Vec<Step>, Vec<String>> {
    use std::collections::BTreeMap;
    let old = before.package();
    let wanted = after.package();
    let fail = |why: String| vec![why];
    let one = |result: Result<(), String>| result.map_err(fail);
    let old_files = before.files.iter().map(|(path, content)| (path, content)).collect::<BTreeMap<_, _>>();
    let wanted_files = after.files.iter().map(|(path, content)| (path, content)).collect::<BTreeMap<_, _>>();
    let mut deletions = Vec::new();
    for (path, content) in old_files {
        let Some(next) = wanted_files.get(path) else {
            if ui::pages(old).iter().any(|(_, file)| file == path) {
                deletions.push(Act::DeleteWorkspace { file: path.clone() });
                continue;
            }
            // The ordinary declaration Delete control removes an emptied
            // declaration file and the member's generated sample together.
            if (path == "contract.dsn" && wanted.contract.is_none())
                || (path == "types.dsn" && wanted.types.is_none())
                || (path.starts_with("samples/")
                    && old.samples.keys().any(|name| path == &format!("samples/{name}.dsn"))
                    && !wanted.samples.keys().any(|name| path == &format!("samples/{name}.dsn")))
            {
                continue;
            }
            return Err(fail(format!("deleting {path} requires its own UI control")));
        };
        if !path.ends_with(".dsn") && content != *next {
            return Err(fail(format!("changing asset {path} requires its own UI control")));
        }
    }
    if old.language != wanted.language
        || old.manifest.owner != wanted.manifest.owner
        || old.manifest.name != wanted.manifest.name
        || old.manifest.uses != wanted.manifest.uses
        || old.manifest.renames != wanted.manifest.renames
        || old.variables != wanted.variables
    {
        return Err(fail("the proposed change needs controls outside this runner".into()));
    }
    let mut g = Generator { ui: Ui::launch(before.files.clone()), steps: Vec::new() };
    let old_declarations = declarations(old);
    let next_declarations = declarations(wanted);
    if old_declarations != next_declarations {
        // Old calls may name parameters the new contract removes. Clear only
        // changed handlers through their normal row before the atomic draft.
        for (_, file) in ui::pages(old) {
            let target = ui::page_things(wanted, &file);
            for (id, _, thing) in ui::page_things(old, &file) {
                let Some((_, _, next)) = target.iter().find(|(next, _, _)| next == &id) else { continue };
                for (key, member) in &thing.properties {
                    if schema::handler_for_key(key).is_some()
                        && next.property(key).is_none_or(|next| next.value != member.value)
                    {
                        one(g.open(&file))?;
                        one(g.act(Act::Select { thing: id.clone() }))?;
                        one(g.act(Act::Set { key: key.clone(), text: String::new() }))?;
                    }
                }
            }
        }
    }
    let creations = |acts: &[Act]| {
        acts.iter()
            .filter_map(|act| match act {
                Act::CreateDeclaration { kind, name, result } => {
                    Some(((kind.clone(), name.clone()), result.clone()))
                }
                _ => None,
            })
            .collect::<BTreeMap<_, _>>()
    };
    let old_creations = creations(&old_declarations);
    let next_creations = creations(&next_declarations);
    let values = |acts: &[Act]| {
        acts.iter()
            .filter_map(|act| match act {
                Act::SetDeclaration { target, text } => Some((target.clone(), text.clone())),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>()
    };
    let old_values = values(&old_declarations);
    let next_values = values(&next_declarations);
    let mut deleted = Vec::new();
    for key in old_creations.keys() {
        if !next_creations.contains_key(key) {
            let (file, kind) = match key.0.as_str() {
                "contract-type" => ("contract.dsn", "type"),
                "type" => ("types.dsn", "type"),
                "data-member" => ("contract.dsn", "data"),
                "action-member" => ("contract.dsn", "action"),
                _ => return Err(fail(format!("unknown declaration kind {}", key.0))),
            };
            let target = format!("{file}#{kind}:{}", key.1);
            one(g.act(Act::DeleteDeclaration { target: target.clone() }))?;
            deleted.push(target);
        }
    }
    for target in old_values.keys() {
        if !next_values.contains_key(target)
            && !deleted.iter().any(|subject| target.starts_with(&format!("{subject}/")))
        {
            one(g.act(Act::RemoveDeclaration { target: target.clone() }))?;
        }
    }
    for act in next_declarations {
        match &act {
            Act::CreateDeclaration { kind, name, result } => {
                if let Some(previous) = old_creations.get(&(kind.clone(), name.clone())) {
                    if previous != result
                        && let Some(result) = result
                    {
                        let label = if kind == "data-member" { "data" } else { "action" };
                        one(g.act(Act::SetDeclaration {
                            target: format!("contract.dsn#{label}:{name}/result"),
                            text: result.clone(),
                        }))?;
                    }
                } else {
                    one(g.act(act))?;
                }
            }
            Act::SetDeclaration { target, text } if old_values.get(target) != Some(text) => one(g.act(act))?,
            _ => {}
        }
    }
    if !g.ui.declaration_commands.is_empty() {
        one(g.act(Act::ApplyDeclarations))?;
    }
    let slots = ui::slots();
    let mut pending = Vec::new();
    for (name, file) in ui::pages(wanted) {
        let old_things = ui::page_things(old, &file)
            .into_iter()
            .map(|(id, _, thing)| (id, thing))
            .collect::<BTreeMap<_, _>>();
        let target_things = ui::page_things(wanted, &file);
        for id in old_things.keys() {
            if !target_things.iter().any(|(next, _, _)| next == id)
                && !old_things.keys().any(|parent| {
                    id.starts_with(&format!("{parent}/"))
                        && !target_things.iter().any(|(next, _, _)| next == parent)
                })
            {
                deletions.push(Act::DeleteThing { thing: id.clone() });
            }
        }
        if !ui::pages(old).iter().any(|(_, old)| *old == file) {
            let template = file.starts_with("templates/");
            one(g.act(Act::Create { kind: if template { "template" } else { "page" }.into() }))?;
            if template {
                let created =
                    g.ui.open(&g.ui.package()).ok_or_else(|| fail("new template did not open".into()))?;
                let root = ui::page_things(&g.ui.package(), &created)
                    .first()
                    .map(|(id, _, _)| id.clone())
                    .ok_or_else(|| fail("new template has no root".into()))?;
                one(g.act(Act::Select { thing: root }))?;
                one(g.act(Act::Name { text: name.clone() }))?;
            } else {
                one(g.act(Act::PageName { text: name.clone() }))?;
            }
        }
        one(g.open(&file))?;
        for (id, depth, thing) in &target_things {
            let current = g.ui.package();
            if ui::page_things(&current, &file).iter().any(|(existing, _, _)| existing == id) {
                continue;
            }
            if *depth == 0 {
                one(g.act(Act::AddRoot))?;
            } else {
                let parent = id.rsplit_once('/').ok_or_else(|| fail(format!("{id} has no parent")))?.0;
                one(g.act(Act::Add { inside: parent.into() }))?;
            }
            one(g.act(Act::Name { text: thing.name.clone() }))?;
        }
        for (id, _, thing) in target_things {
            let current = g.ui.package();
            let current_thing = ui::page_things(&current, &file)
                .into_iter()
                .find(|(next, _, _)| next == &id)
                .map(|(_, _, thing)| thing);
            if let Some(previous) = old_things.get(&id) {
                for key in previous.arguments.keys().chain(previous.properties.iter().map(|(key, _)| key)) {
                    if !thing.arguments.contains_key(key)
                        && thing.property(key).is_none()
                        && current_thing.is_some_and(|thing| {
                            thing.arguments.contains_key(key) || thing.property(key).is_some()
                        })
                    {
                        pending.push((
                            file.clone(),
                            id.clone(),
                            Line {
                                key: key.clone(),
                                text: String::new(),
                                slot: key_slot(&slots, key).map(|slot| (slot.key.clone(), slot.form.clone())),
                                order: (0, 0, 0),
                            },
                        ));
                    }
                }
            }
            for line in lines(wanted, thing, &slots) {
                let same = current_thing
                    .and_then(|thing| thing.arguments.get(&line.key).or_else(|| thing.property(&line.key)))
                    .is_some_and(|member| ui::shown(&line.key, &member.value) == line.text);
                if !same {
                    pending.push((file.clone(), id.clone(), line));
                }
            }
        }
    }
    // Remove instances before their obsolete definition workspaces, so the
    // running canvas never expands an already deleted template.
    deletions.sort_by_key(|act| matches!(act, Act::DeleteWorkspace { .. }));
    // Each round visits every remaining changed value once. A successful
    // round removes at least one value, bounding rounds by the patch size.
    while !pending.is_empty() || !deletions.is_empty() {
        let mut remaining = Vec::new();
        let mut remaining_deletions = Vec::new();
        let mut refusals = Vec::new();
        let count = pending.len() + deletions.len();
        for act in deletions {
            let mut trial = Generator { ui: g.ui.clone(), steps: Vec::new() };
            match trial.act(act.clone()) {
                Ok(()) => {
                    g.ui = trial.ui;
                    g.steps.extend(trial.steps);
                }
                Err(why) => {
                    refusals.push(why);
                    remaining_deletions.push(act);
                }
            }
        }
        for (file, id, line) in pending {
            one(g.open(&file))?;
            one(g.act(Act::Select { thing: id.clone() }))?;
            let mut trial = g.ui.clone();
            match Generator::attempt(&mut trial, &line) {
                Ok(steps) => {
                    g.ui = trial;
                    g.steps.extend(steps);
                }
                Err(why) => {
                    refusals.push(format!("{id}@{}: {why}", line.key));
                    remaining.push((file, id, line));
                }
            }
        }
        if remaining.len() + remaining_deletions.len() == count {
            return Err(refusals);
        }
        pending = remaining;
        deletions = remaining_deletions;
    }
    for (name, page) in &wanted.pages {
        let file = format!("pages/{name}.dsn");
        for (root, position) in &page.placements {
            if old.pages.get(name).and_then(|page| page.placements.get(root)) != Some(position) {
                one(g.open(&file))?;
                one(g.act(Act::Select { thing: format!("{file}#{root}") }))?;
                one(g.act(Act::Place {
                    x: ui::shown("geometry.position.x", &Value::Number(position.x)),
                    y: ui::shown("geometry.position.y", &Value::Number(position.y)),
                }))?;
            }
        }
    }
    if ui::launch(old) != ui::launch(wanted) {
        one(g.act(Act::Entry { text: ui::launch(wanted).unwrap_or_default() }))?;
    }
    let expected = canonical_files(&ui::parsed(after.files.clone()).0)?;
    let built = canonical_files(&g.ui.document)?;
    if built != expected {
        let path = expected
            .keys()
            .chain(built.keys())
            .find(|path| built.get(*path) != expected.get(*path))
            .map(String::as_str)
            .unwrap_or("package");
        if let Some(directory) = std::env::var_os("DESEN_AUTHORING_REPLAY") {
            for (path, bytes) in &built {
                let target = std::path::Path::new(&directory).join(path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| fail(error.to_string()))?;
                }
                std::fs::write(target, bytes).map_err(|error| fail(error.to_string()))?;
            }
        }
        return Err(fail(format!(
            "the UI patch does not reproduce {path}; check unsupported reorder, note, sample or manifest edits"
        )));
    }
    Ok(g.steps)
}

#[allow(dead_code)]
pub fn canonical_files(document: &Value) -> Result<std::collections::BTreeMap<String, Vec<u8>>, Vec<String>> {
    let written = ui::written(document);
    let printed = desen_core::syntax::lines::print_package(&written.package)
        .ok_or_else(|| vec!["the document has no canonical form".into()])?;
    let files = written
        .files
        .into_iter()
        .map(|(path, content)| {
            let bytes = content
                .bytes()
                .ok_or_else(|| vec![format!("the package file {path} has no available bytes")])?;
            Ok((path, bytes.to_vec()))
        })
        .collect::<Result<Vec<_>, Vec<String>>>()?;
    Ok(printed.files.into_iter().map(|(path, text)| (path, text.into_bytes())).chain(files).collect())
}

/// Puts the three mistakes before the first line of a leaf that each of them
/// fits: the line's text with an unclosed parenthesis, a constant of
/// another type, and a name nothing declares.
fn mistakes(steps: &mut Vec<Step>, files: &[(String, Content)]) {
    let used = |name: &str| {
        files.iter().any(|(_, c)| {
            let text = String::from_utf8_lossy(c.bytes().expect("the package file has embedded bytes"));
            text.match_indices(name).any(|(at, _)| {
                !text[at + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
            })
        })
    };
    let Some(unknown) = (1..).map(|n| format!("$x{n}")).find(|n| !used(n)) else { return };
    let leaf = |key: &str| key.contains('.') && schema::entry(key).is_some_and(|e| e.class == Class::Leaf);
    let fits = |key: &str, text: &str| -> Option<[String; 3]> {
        let parse = format!("({text}");
        let parse_fails = check_value(key, &parse).value.is_none();
        let wrong = ["\"text\"", "0", "true", "#000000"].into_iter().find(|t| {
            let checked = check_value(key, t);
            checked.value.is_some() && checked.has_errors()
        })?;
        let reads = !check_value(key, &unknown).has_errors();
        (parse_fails && reads).then(|| [parse, wrong.to_string(), unknown.clone()])
    };
    let found = steps.iter().enumerate().find_map(|(i, s)| match &s.act {
        Act::Set { key, text } if leaf(key) => fits(key, text).map(|texts| (i, key.clone(), texts)),
        _ => None,
    });
    let Some((at, key, [parse, wrong, unknown])) = found else { return };
    let mistakes = [(parse, Mistake::Parse), (wrong, Mistake::Type), (unknown, Mistake::Unknown)];
    let inserted = mistakes
        .into_iter()
        .map(|(text, mistake)| Step { act: Act::Set { key: key.clone(), text }, mistake: Some(mistake) });
    steps.splice(at..at, inserted);
}
