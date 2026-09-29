//! The rebuild script: the UI acts that rebuild a package K from a brand-new
//! project in the playground, and the coverage guard that names every node
//! of K no act can build.
//!
//! Each act is one thing the playground's UI offers (docs/mvp.md): New
//! project, + Screen and + Template, a Pages row, a Layers row with Select
//! or with Add, the Name row, a line row (a fixed, argument or pending row)
//! and a key row. The generator walks K and the playground's state
//! together ([`Ui`]): it writes an act only where the UI shows something
//! other than K, so a line that `create` or `set(structure.instance, T)`
//! already wrote, or a name the engine already gave, has no act. It never
//! reads which package K is.
//!
//! Order:
//! 1. New project with K's identity.
//! 2. The templates in instance-dependency order, each created, then its
//!    root renamed; then the entry screen renamed, which rewrites `entry`;
//!    then any other screen created and renamed.
//! 3. Per page, in that order, every thing in pre-order, added inside its
//!    parent from Layers and named; then per thing, in pre-order, its lines
//!    after selecting it from Layers, in phases: declarations, then
//!    `existence.mounted`, `structure.each`, `structure.instance`, argument
//!    rows, the other fixed rows (a line that is not a constant before the
//!    constants, so the minimal cover of 08 §8.10 item 4 sees the thing's
//!    lines as K has them), then keyed members, each through its key row
//!    and its pending row. A line the editor refuses, because it reads a
//!    name a later line of the thing declares, is tried again after the
//!    next line written; a line whose row is not there yet waits for a
//!    later round over every thing.
//! 4. Three deliberate mistakes before the first line of a leaf: a parse
//!    error, a `check-value` type error and a `set` that reads a name
//!    nothing declares. Each is refused and the line's own act follows.

use std::collections::BTreeSet;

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
    /// Project: the identity in Package, then New project.
    NewProject { identity: String },
    /// Pages: + Screen or + Template.
    Create { kind: String },
    /// Pages: a page's row.
    Open { file: String },
    /// Layers, with Select: the first row, the open page's root.
    SelectRoot,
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
            Act::Create { kind } => ui.create(kind),
            Act::Open { file } => ui.open_page(file),
            Act::SelectRoot => ui.select_root(),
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
                format!("Project: write `{identity}` in Package, then press New project.")
            }
            Act::Create { kind } if kind == "screen" => "Pages: press + Screen.".into(),
            Act::Create { .. } => "Pages: press + Template.".into(),
            Act::Open { file } => format!("Pages: press `{file}`."),
            Act::SelectRoot => "Layers: press the first row, the page's root.".into(),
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
    // The manifest is New project's with the entry screen renamed.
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
                "entry" => matches!(&member.value, Value::Symbol(name) if k.screens.contains_key(&**name)),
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
    if let Some(contract) = &k.contract {
        out.extend(contract.types.iter().map(|t| format!("contract.dsn#type:{}", t.name)));
        out.extend(contract.data.iter().map(|m| format!("contract.dsn#data:{}", m.name)));
        out.extend(contract.actions.iter().map(|m| format!("contract.dsn#action:{}", m.name)));
    }
    if let Some(types) = &k.types {
        out.extend(types.types.iter().map(|t| format!("types.dsn#type:{}", t.name)));
    }
    out.extend(k.variables.keys().map(|n| format!("variables/{n}.dsn#{n}")));
    out.extend(k.samples.keys().map(|n| format!("samples/{n}.dsn#{n}")));
    for asset in folder.images.iter().chain(&folder.vectors).chain(&folder.fonts) {
        let variant = asset.variant.as_ref().map_or(String::new(), |v| format!("@{v}"));
        out.push(format!("asset {}{variant}.{}", asset.name, asset.format.extension()));
    }
    out.extend(
        folder.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("{}: {}", d.file, d.message)),
    );
    out.extend(folder.dependencies.keys().map(|a| format!("packages/{a}/")));
    out.extend(folder.embedded.keys().map(|e| format!("embedded/{e}/")));
    // Things: every thing is added and named, every page's root created and
    // renamed. Their arguments and lines need a row that takes their text.
    let slots = ui::slots();
    for (file, tree) in trees(k) {
        for (id, _, thing) in ui::things(tree, &file) {
            let named = match thing.property("structure.instance").map(|m| &m.value) {
                Some(Value::Symbol(t)) => k.templates.get(&**t).and_then(ThingTree::root).map(ui::parameters),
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

/// Every page's file and tree: screens, then templates.
fn trees(k: &Package) -> Vec<(String, &ThingTree)> {
    k.screens
        .iter()
        .map(|(n, t)| (format!("screens/{n}.dsn"), t))
        .chain(k.templates.iter().map(|(n, t)| (format!("templates/{n}.dsn"), t)))
        .collect()
}

/// The templates, each after every other template it makes instances of;
/// by name otherwise.
fn template_order(k: &Package) -> Vec<String> {
    let uses = |name: &str| -> BTreeSet<String> {
        let file = format!("templates/{name}.dsn");
        k.templates
            .get(name)
            .map(|tree| ui::things(tree, &file))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(_, _, t)| match t.property("structure.instance").map(|m| &m.value) {
                Some(Value::Symbol(used)) if &**used != name && k.templates.contains_key(&**used) => {
                    Some(used.to_string())
                }
                _ => None,
            })
            .collect()
    };
    let mut left: Vec<String> = k.templates.keys().cloned().collect();
    let mut order: Vec<String> = Vec::new();
    while !left.is_empty() {
        // A cycle of templates takes the first by name.
        let next = left.iter().position(|n| uses(n).iter().all(|u| order.contains(u))).unwrap_or(0);
        order.push(left.remove(next));
    }
    order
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
        Some(Value::Symbol(t)) => k.templates.get(&**t).and_then(ThingTree::root).map(ui::parameters),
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

    /// The open page's root, renamed to `name` when it has another name.
    fn name_root(&mut self, name: &str) -> Result<(), String> {
        let package = self.ui.package();
        let root = self.ui.layers(&package).into_iter().next();
        let current = root.as_deref().and_then(|r| r.split_once('#')).map(|(_, n)| n.to_string());
        if current.as_deref() != Some(name) {
            self.act(Act::SelectRoot)?;
            self.act(Act::Name { text: name.to_string() })?;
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
    // The new project's entry screen, as New project named it.
    let started = ui::launch(&g.ui.package()).map(|n| format!("screens/{n}.dsn")).unwrap_or_default();
    let templates = template_order(k);
    for name in &templates {
        one(g.act(Act::Create { kind: "template".into() }))?;
        one(g.name_root(name))?;
    }
    let entry = ui::launch(k).unwrap_or_default();
    one(g.open(&started))?;
    one(g.name_root(&entry))?;
    let screens: Vec<&String> =
        std::iter::once(&entry).chain(k.screens.keys().filter(|n| **n != entry)).collect();
    for name in screens.iter().skip(1) {
        one(g.act(Act::Create { kind: "screen".into() }))?;
        one(g.name_root(name))?;
    }
    let slots = ui::slots();
    let pages = templates
        .iter()
        .map(|n| (format!("templates/{n}.dsn"), &k.templates[n]))
        .chain(screens.iter().map(|n| (format!("screens/{n}.dsn"), &k.screens[*n])));
    let mut todo: Vec<(String, String, Vec<Line>)> = Vec::new();
    for (file, tree) in pages {
        let things = ui::things(tree, &file);
        for (id, _, thing) in things.iter().skip(1) {
            let parent = id.rsplit_once('/').map_or(id.as_str(), |(p, _)| p).to_string();
            one(g.open(&file))?;
            one(g.act(Act::Add { inside: parent }))?;
            one(g.act(Act::Name { text: thing.name.clone() }))?;
        }
        for (id, _, thing) in &things {
            let mut lines = lines(k, thing, &slots);
            g.lines(&file, id, &mut lines);
            todo.push((file.clone(), id.clone(), lines));
        }
    }
    // Then rounds over every thing, in page order: a line waits for a later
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
    let mut steps = g.steps;
    mistakes(&mut steps, &key.files);
    Ok(steps)
}

/// Puts the three mistakes before the first line of a leaf that each of them
/// fits: the line's text with an unclosed parenthesis, a constant of
/// another type, and a name nothing declares.
fn mistakes(steps: &mut Vec<Step>, files: &[(String, Content)]) {
    let used = |name: &str| {
        files.iter().any(|(_, c)| {
            let text = String::from_utf8_lossy(c.bytes());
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
