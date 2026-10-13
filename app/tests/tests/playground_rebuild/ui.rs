//! The playground's editing state and its acts, held the way
//! pages/playground.dsn holds them: the open project's document, the
//! open page, the selection and the pending rows. Every act that changes
//! the document is one 08 §8.3 command run through `run-command`, except
//! New project (08 §8.11); a row's commit is read with `check-value`,
//! `parse-key` and `format-value` as property-row.dsn reads it.
//!
//! The selection is the edited thing's document identity, the `$source`
//! the playground's Name and Properties rows give `run-command`; which
//! canvas node shows it does not change what the commands write. Opening a
//! page and selecting from Layers set the page and the selection, as the
//! playground does, and run no command.

use std::rc::Rc;

use desen_core::check::check_value;
use desen_core::eval::package_map::{Written, package_value, written_value};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::{Content, Package, Thing, ThingTree};
use desen_core::syntax::node::Node;
use desen_core::syntax::{format_value, identity, parse_key, read_folder};
use desen_core::value::{Record, Value};

/// One Properties row (schema/00 §17): a line row, which shows and writes
/// one argument or line, or a key row, which asks for a pending row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The row's key in the panel: the key text; a key row's path and
    /// key form.
    pub id: String,
    pub key: String,
    pub form: String,
    pub is_key: bool,
}

/// What an act did.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// It changed the editor's state.
    Done,
    /// It ran nothing: the row already holds the text, or there is nothing
    /// to open or select.
    Unchanged,
    /// The act could not be done, or a row's own check showed an error; no
    /// command ran.
    Error(String),
    /// The editor refused the command and the row shows why; nothing
    /// changed.
    Refused(String),
}

#[derive(Clone)]
pub struct Ui {
    pub document: Value,
    /// The document as the typed package it holds.
    package: Rc<Package>,
    /// `$page`: the open page's file as the designer opened it or a command
    /// left it; none shows the launch page.
    pub page: Option<String>,
    /// `$source`: the edited thing's document identity.
    pub selection: Option<String>,
    /// `$pending`: the edited thing's pending rows, in the order asked for.
    pub pending: Vec<String>,
    /// How many commands have run through `run-command`.
    pub commands: usize,
    /// Declaration drafts remain separate until the explicit Apply button.
    pub declaration_commands: Vec<Value>,
    pub declaration_draft: Option<Value>,
}

fn field(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}

fn get<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
    match value {
        Value::Record(record) => record.get(name),
        _ => None,
    }
}

fn text_of(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::Text(text)) => Some(text.to_string()),
        _ => None,
    }
}

/// `parse-package(files).document`.
pub fn parsed(files: Vec<(String, Content)>) -> (Value, desen_core::syntax::folder::Folder) {
    let folder = read_folder(files, &[]);
    (package_value(&folder), folder)
}

/// The document as the typed package it holds.
pub fn written(document: &Value) -> Written {
    match written_value(document) {
        Ok(written) => written,
        Err(_) => unreachable_document(),
    }
}

#[allow(clippy::panic)]
fn unreachable_document() -> ! {
    panic!("the editor's document fits `desen::Package`")
}

/// An independent root, by canonical identity; a page names its first root.
pub fn tree_of<'p>(package: &'p Package, identity: &str) -> Option<&'p ThingTree> {
    let (file, root) = identity
        .split_once('#')
        .map_or((identity, None), |(f, r)| (f, Some(r.split('/').next().unwrap_or(r))));
    if let Some(name) = file.strip_prefix("templates/").and_then(|f| f.strip_suffix(".dsn")) {
        return package.templates.get(name);
    }
    let name = file.strip_prefix("pages/")?.strip_suffix(".dsn")?;
    let page = package.pages.get(name)?;
    match root {
        Some(name) => page.trees.iter().find(|tree| tree.root().is_some_and(|t| t.name == name)),
        None => page.trees.first(),
    }
}

/// Pages, then independent template workspaces, by name within each list.
pub fn pages(package: &Package) -> Vec<(String, String)> {
    package
        .pages
        .keys()
        .map(|n| (n.clone(), format!("pages/{n}.dsn")))
        .chain(package.templates.keys().map(|n| (n.clone(), format!("templates/{n}.dsn"))))
        .collect()
}

/// All authored roots and descendants of a page, in source order.
pub fn page_things<'p>(package: &'p Package, file: &str) -> Vec<(String, usize, &'p Thing)> {
    if file.starts_with("templates/") {
        return tree_of(package, file).map(|tree| things(tree, file)).unwrap_or_default();
    }
    let Some(name) = file.strip_prefix("pages/").and_then(|f| f.strip_suffix(".dsn")) else {
        return Vec::new();
    };
    package
        .pages
        .get(name)
        .map(|p| p.trees.iter().flat_map(|tree| things(tree, file)).collect())
        .unwrap_or_default()
}

/// The manifest's `entry`, as its text.
pub fn launch(package: &Package) -> Option<String> {
    package.manifest.options.iter().find(|(k, _)| k == "entry").and_then(|(_, m)| match &m.value {
        Value::Symbol(name) => Some(name.to_string()),
        _ => None,
    })
}

/// Every thing of a tree in pre-order with its document identity and its
/// depth, 0 for the root (`$things`).
pub fn things<'t>(tree: &'t ThingTree, file: &str) -> Vec<(String, usize, &'t Thing)> {
    let mut out = Vec::new();
    let Some(root) = tree.root() else { return out };
    let mut stack = vec![(root, format!("{file}#{}", root.name), 0)];
    while let Some((thing, id, depth)) = stack.pop() {
        for child in thing.children.iter().rev().filter_map(|c| tree.get(*c)) {
            stack.push((child, format!("{id}/{}", child.name), depth + 1));
        }
        out.push((id, depth, thing));
    }
    out
}

/// The Properties slots of `data.schema`, in ontology order (`$slots`): a
/// line row for every assignable entry, where an event stands alone only
/// when none of its filter arguments is required, and a key row for every
/// keyed path.
pub fn slots() -> Vec<Row> {
    let mut slots = Vec::new();
    for e in schema::entries() {
        let assignable = match e.class {
            Class::Leaf | Class::Alias | Class::ModeGroup | Class::Declaration | Class::Handler => true,
            Class::Group => e.shorthand.is_some() || !e.composite.is_empty(),
            Class::Construct => e.path == "structure.each",
            _ => false,
        };
        if !assignable {
            continue;
        }
        let handler = e.class == Class::Handler;
        if !handler || e.key.is_none() && !e.arguments.iter().any(|a| a.required) {
            slots.push(Row { id: e.path.into(), key: e.path.into(), form: String::new(), is_key: false });
        }
        if handler && (e.key.is_some() || !e.arguments.is_empty()) {
            let form = match e.key {
                Some(key) => key.to_string(),
                None => {
                    let names: Vec<String> = e.arguments.iter().map(|a| format!("<{}>", a.name)).collect();
                    format!("({})", names.join(", "))
                }
            };
            slots.push(Row { id: format!("{}{form}", e.path), key: e.path.into(), form, is_key: true });
        }
    }
    slots
}

/// Whether a key text is a member of the keyed path `path`.
pub fn member_of(key: &str, path: &str) -> bool {
    key.strip_prefix(path).is_some_and(|rest| rest.starts_with('.') || rest.starts_with('('))
}

/// A template root's parameter names, `$` dropped.
pub fn parameters(root: &Thing) -> Vec<String> {
    match root.property("structure.parameters").and_then(|m| m.value.as_node()) {
        Some(Node::Declarations { entries }) => {
            entries.iter().map(|e| e.name.trim_start_matches('$').to_string()).collect()
        }
        _ => Vec::new(),
    }
}

/// An argument's or a line's canonical one-line text, as a row shows it.
pub fn shown(key: &str, value: &Value) -> String {
    format_value(key, value, true).unwrap_or_default()
}

impl Ui {
    /// The editor after launch: it has opened its own package (08 §8.11
    /// item 2).
    pub fn launch(files: Vec<(String, Content)>) -> Ui {
        let (document, _) = parsed(files);
        let package = Rc::new(written(&document).package);
        Ui {
            document,
            package,
            page: None,
            selection: None,
            pending: Vec::new(),
            commands: 0,
            declaration_commands: Vec::new(),
            declaration_draft: None,
        }
    }

    pub fn package(&self) -> Rc<Package> {
        self.package.clone()
    }

    fn hold(&mut self, document: Value) {
        self.package = Rc::new(written(&document).package);
        self.document = document;
    }

    /// The open page's file (`$open`): the page opened, else the entry
    /// screen, else the first page by name.
    pub fn open(&self, package: &Package) -> Option<String> {
        let pages = pages(package);
        let launch = launch(package);
        pages
            .iter()
            .find(|(_, file)| Some(file) == self.page.as_ref())
            .or_else(|| {
                pages.iter().find(|(_, file)| {
                    page_things(package, file).iter().any(|(_, depth, thing)| {
                        *depth == 0
                            && launch.as_deref() == Some(thing.name.as_str())
                            && thing
                                .property("structure.screen")
                                .is_some_and(|m| m.value == Value::Boolean(true))
                    })
                })
            })
            .or_else(|| pages.first())
            .map(|(_, file)| file.clone())
    }

    /// The open page's Layers rows: its things' identities in pre-order.
    pub fn layers(&self, package: &Package) -> Vec<String> {
        let Some(open) = self.open(package) else { return Vec::new() };
        page_things(package, &open).into_iter().map(|t| t.0).collect()
    }

    /// The edited thing, its page's file and its depth (`$picked`).
    fn picked<'p>(&self, package: &'p Package) -> Option<(&'p Thing, String, usize)> {
        let source = self.selection.as_ref()?;
        let (file, _) = source.split_once('#')?;
        page_things(package, file)
            .into_iter()
            .find(|(id, _, _)| id == source)
            .map(|(_, depth, t)| (t, file.to_string(), depth))
    }

    /// The rows shown for the edited thing (`$rows`): one argument row per
    /// parameter of its template and one per other written argument, then
    /// the slots, each key row after its path's written members and
    /// pending rows.
    pub fn rows(&self, package: &Package) -> Vec<Row> {
        let Some((edited, _, _)) = self.picked(package) else { return Vec::new() };
        let slots = slots();
        let fixed: Vec<&str> = slots.iter().filter(|s| !s.is_key).map(|s| s.id.as_str()).collect();
        let keyed: Vec<&str> =
            edited.properties.iter().map(|(k, _)| k.as_str()).filter(|k| !fixed.contains(k)).collect();
        let named = match edited.property("structure.instance").map(|m| &m.value) {
            Some(Value::Symbol(t)) => package.template(t).and_then(ThingTree::root).map(parameters),
            _ => None,
        }
        .unwrap_or_default();
        let line = |k: &str| Row { id: k.into(), key: k.into(), form: String::new(), is_key: false };
        let mut rows: Vec<Row> = named
            .iter()
            .map(String::as_str)
            .chain(edited.arguments.keys().map(String::as_str).filter(|a| !named.iter().any(|n| n == a)))
            .map(line)
            .collect();
        for slot in slots {
            if slot.is_key {
                rows.extend(keyed.iter().filter(|k| member_of(k, &slot.key)).map(|k| line(k)));
                rows.extend(self.pending.iter().filter(|k| member_of(k, &slot.key)).map(|k| line(k)));
            }
            rows.push(slot);
        }
        rows
    }

    /// The text a line row shows (`$texts[id] ?? ""`).
    pub fn text(&self, package: &Package, key: &str) -> String {
        let Some((edited, _, _)) = self.picked(package) else { return String::new() };
        edited
            .arguments
            .get(key)
            .or_else(|| edited.properties.iter().find(|(k, _)| k == key).map(|(_, m)| m))
            .map(|m| shown(key, &m.value))
            .unwrap_or_default()
    }

    /// Sets the selection, as a new `$source` does: pending rows drop.
    fn select_thing(&mut self, selection: Option<String>) {
        if selection != self.selection {
            self.pending.clear();
        }
        self.selection = selection;
    }

    /// `run-command(document, command, selection, $open.file)`: the result,
    /// or why it was refused.
    fn run(&mut self, package: &Package, command: Value, selection: Option<&str>) -> Result<Value, String> {
        self.commands += 1;
        let selection = selection.map(Value::text);
        let page = self.open(package).map(|file| Value::text(&file));
        let (result, _) =
            desen_core::editor::run_command(&self.document, &command, selection.as_ref(), page.as_ref())
                .map_err(|e| format!("run-command failed: {}", e.message))?;
        if let Some(refusal) = text_of(get(&result, "refusal")) {
            let first = match get(&result, "diagnostics") {
                Some(Value::List(list)) => list.first().and_then(|d| text_of(get(d, "message"))),
                _ => None,
            };
            return Err(first.unwrap_or(refusal));
        }
        Ok(result)
    }

    /// Takes a command's document and page.
    fn take(&mut self, result: &Value) {
        if let Some(document) = get(result, "document") {
            self.hold(document.clone());
        }
        self.page = text_of(get(result, "page"));
    }

    /// New project (08 §8.11 item 3): the blank draft with `identity`, its
    /// package.dsn and an empty page, `page-1`. It replaces the
    /// document, opens the launch page and clears the selection; files
    /// that do not parse or check, or text read as another identity, start
    /// nothing.
    pub fn new_project(&mut self, identity: &str) -> Outcome {
        let package = format!("desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n");
        let files = vec![
            ("package.dsn".to_string(), Content::Text(Rc::from(package.as_str()))),
            ("pages/page-1.dsn".to_string(), Content::Text(Rc::from("page page-1\n"))),
        ];
        let (document, folder) = parsed(files);
        let checked = desen_core::check::check_package(&folder.package);
        let error = folder.diagnostics.iter().chain(&checked).find(|d| d.is_error());
        let read = format!("{}/{}", folder.package.manifest.owner, folder.package.manifest.name);
        match error {
            Some(d) => Outcome::Error(d.message.clone()),
            None if read != identity => {
                Outcome::Error("Write the package as `owner/name` and nothing else.".into())
            }
            None => {
                self.hold(document);
                self.declaration_commands.clear();
                self.declaration_draft = None;
                self.page = None;
                self.select_thing(None);
                Outcome::Done
            }
        }
    }

    /// Stage one declaration edit using the real atomic command function.
    /// A final-checker refusal exposes its candidate to the draft controls;
    /// a structural refusal keeps the prior draft unchanged.
    fn stage_declaration(&mut self, command: Value) -> Outcome {
        let mut next = self.declaration_commands.clone();
        next.push(command);
        self.commands += 1;
        let result =
            match desen_core::editor::run_commands(&self.document, &Value::list(next.clone()), None, None) {
                Ok((result, _)) => result,
                Err(error) => return Outcome::Error(error.message),
            };
        let draft = get(&result, "draft").filter(|value| **value != Value::None);
        if let Some(refusal) = text_of(get(&result, "refusal"))
            && draft.is_none()
        {
            return Outcome::Refused(refusal);
        }
        self.declaration_draft = draft.or_else(|| get(&result, "document")).cloned();
        self.declaration_commands = next;
        Outcome::Done
    }

    pub fn create_declaration(&mut self, kind: &str, name: &str, result: Option<&str>) -> Outcome {
        let ty = match result {
            Some(text) => match desen_core::syntax::parse_type(text) {
                Ok(value) => value,
                Err(errors) => {
                    return Outcome::Error(
                        errors.first().map_or("The type does not parse.".into(), |d| d.message.clone()),
                    );
                }
            },
            None => Value::None,
        };
        self.stage_declaration(field(vec![
            ("op", Value::symbol("create")),
            ("kind", Value::symbol(kind)),
            ("name", Value::text(name)),
            ("type", ty),
        ]))
    }

    pub fn set_declaration(&mut self, target: &str, text: &str) -> Outcome {
        let parsed = if super::script::declaration_type_target(target) {
            desen_core::syntax::parse_type(text)
        } else {
            desen_core::syntax::parse_value("value", text)
        };
        let value = match parsed {
            Ok(value) => value,
            Err(errors) => {
                return Outcome::Error(
                    errors.first().map_or("The value does not parse.".into(), |d| d.message.clone()),
                );
            }
        };
        self.stage_declaration(field(vec![
            ("op", Value::symbol("set")),
            ("target", Value::text(target)),
            ("value", value),
        ]))
    }

    pub fn remove_declaration(&mut self, target: &str) -> Outcome {
        self.stage_declaration(field(vec![("op", Value::symbol("remove")), ("target", Value::text(target))]))
    }

    pub fn delete_declaration(&mut self, target: &str) -> Outcome {
        self.stage_declaration(field(vec![("op", Value::symbol("delete")), ("target", Value::text(target))]))
    }

    pub fn apply_declarations(&mut self) -> Outcome {
        if self.declaration_commands.is_empty() {
            return Outcome::Unchanged;
        }
        self.commands += 1;
        let result = match desen_core::editor::run_commands(
            &self.document,
            &Value::list(self.declaration_commands.clone()),
            None,
            None,
        ) {
            Ok((result, _)) => result,
            Err(error) => return Outcome::Error(error.message),
        };
        if let Some(refusal) = text_of(get(&result, "refusal")) {
            return Outcome::Refused(refusal);
        }
        self.take(&result);
        self.declaration_commands.clear();
        self.declaration_draft = None;
        Outcome::Done
    }

    pub fn page_name(&mut self, name: &str) -> Outcome {
        let package = self.package();
        let Some(file) = self.open(&package) else { return Outcome::Error("No page is open.".into()) };
        let command = field(vec![
            ("op", Value::symbol("rename")),
            ("target", Value::text(&file)),
            ("name", Value::text(name)),
        ]);
        let selected = self.selection.clone();
        match self.run(&package, command, selected.as_deref()) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(text_of(get(&result, "selection")));
                Outcome::Done
            }
            Err(why) => Outcome::Refused(why),
        }
    }

    pub fn add_root(&mut self) -> Outcome {
        let package = self.package();
        let Some(file) = self.open(&package) else { return Outcome::Error("No page is open.".into()) };
        let placement = field(vec![("at", Value::symbol("area")), ("target", Value::text(&file))]);
        let command = field(vec![("op", Value::symbol("add")), ("placement", placement)]);
        match self.run(&package, command, None) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(text_of(get(&result, "selection")));
                Outcome::Done
            }
            Err(why) => Outcome::Refused(why),
        }
    }

    pub fn entry(&mut self, name: &str) -> Outcome {
        let package = self.package();
        let target = if name.is_empty() { Value::None } else { Value::text(name) };
        let command = field(vec![("op", Value::symbol("set-entry")), ("target", target)]);
        let selected = self.selection.clone();
        match self.run(&package, command, selected.as_deref()) {
            Ok(result) => {
                self.take(&result);
                Outcome::Done
            }
            Err(why) => Outcome::Refused(why),
        }
    }

    pub fn place(&mut self, x: &str, y: &str) -> Outcome {
        let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) else {
            return Outcome::Error("Canvas position is no number.".into());
        };
        let package = self.package();
        let Some(selected) = self.selection.clone() else {
            return Outcome::Error("Nothing is selected.".into());
        };
        let command = field(vec![
            ("op", Value::symbol("place")),
            ("target", Value::text(&selected)),
            ("x", Value::Number(x)),
            ("y", Value::Number(y)),
        ]);
        match self.run(&package, command, Some(&selected)) {
            Ok(result) => {
                self.take(&result);
                Outcome::Done
            }
            Err(why) => Outcome::Refused(why),
        }
    }

    /// The + Page button: `create` with the engine's name;
    /// the new page opens with nothing selected.
    pub fn create(&mut self, kind: &str) -> Outcome {
        let package = self.package();
        let command = field(vec![("op", Value::symbol("create")), ("kind", Value::symbol(kind))]);
        match self.run(&package, command, None) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(None);
                Outcome::Done
            }
            Err(message) => Outcome::Refused(message),
        }
    }

    /// A Pages row: opens its page and clears the selection.
    pub fn open_page(&mut self, file: &str) -> Outcome {
        let package = self.package();
        if !pages(&package).iter().any(|(_, f)| f == file) {
            return Outcome::Error(format!("Pages has no row `{file}`."));
        }
        if self.open(&package).as_deref() == Some(file) && self.page.is_some() && self.selection.is_none() {
            return Outcome::Unchanged;
        }
        self.page = Some(file.to_string());
        self.select_thing(None);
        Outcome::Done
    }

    /// The open workspace row's confirmed Delete action.
    pub fn delete_workspace(&mut self, file: &str) -> Outcome {
        if let Outcome::Error(why) = self.open_page(file) {
            return Outcome::Error(why);
        }
        let package = self.package();
        if file.starts_with("pages/") && package.pages.len() == 1 {
            return Outcome::Error("the last page has no Delete control".into());
        }
        self.delete_target(&package, file, None)
    }

    /// Select a Layers row and press the toolbar's Delete action.
    pub fn delete_thing(&mut self, thing: &str) -> Outcome {
        let Some((file, _)) = thing.split_once('#') else {
            return Outcome::Error("the thing has no workspace file".into());
        };
        if let Outcome::Error(why) = self.open_page(file) {
            return Outcome::Error(why);
        }
        if let Outcome::Error(why) = self.select(thing) {
            return Outcome::Error(why);
        }
        let package = self.package();
        self.delete_target(&package, thing, Some(thing))
    }

    fn delete_target(&mut self, package: &Package, target: &str, selection: Option<&str>) -> Outcome {
        let command = field(vec![("op", Value::symbol("delete")), ("target", Value::text(target))]);
        match self.run(package, command, selection) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(None);
                Outcome::Done
            }
            Err(message) => Outcome::Refused(message),
        }
    }

    /// A Layers row of the open page with Select: selects its thing.
    pub fn select(&mut self, thing: &str) -> Outcome {
        let package = self.package();
        if !self.layers(&package).iter().any(|t| t == thing) {
            return Outcome::Error(format!("Layers has no row `{thing}`."));
        }
        if self.selection.as_deref() == Some(thing) {
            return Outcome::Unchanged;
        }
        self.select_thing(Some(thing.to_string()));
        Outcome::Done
    }

    /// Add, then a Layers row: `add` inside that row's thing; the new thing
    /// is selected.
    pub fn add(&mut self, inside: &str) -> Outcome {
        let package = self.package();
        if !self.layers(&package).iter().any(|t| t == inside) {
            return Outcome::Error(format!("Layers has no row `{inside}`."));
        }
        let placement = field(vec![("at", Value::symbol("inside")), ("target", Value::text(inside))]);
        match self.run(&package, field(vec![("op", Value::symbol("add")), ("placement", placement)]), None) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(text_of(get(&result, "selection")));
                Outcome::Done
            }
            Err(message) => Outcome::Refused(message),
        }
    }

    /// The Name row's commit: `rename` of the edited thing; the selection follows the thing.
    pub fn name(&mut self, text: &str) -> Outcome {
        let package = self.package();
        let Some((edited, _, _)) = self.picked(&package) else {
            return Outcome::Error("Nothing is selected.".into());
        };
        let source = text.trim();
        if source == edited.name || source.is_empty() {
            return Outcome::Unchanged;
        }
        let subject = self.selection.clone().unwrap_or_default();
        let command = field(vec![
            ("op", Value::symbol("rename")),
            ("target", Value::text(&subject)),
            ("name", Value::text(source)),
        ]);
        let edited = self.selection.clone();
        match self.run(&package, command, edited.as_deref()) {
            Ok(result) => {
                self.take(&result);
                self.select_thing(text_of(get(&result, "selection")));
                Outcome::Done
            }
            Err(message) => Outcome::Refused(message),
        }
    }

    /// A line row's commit (a fixed, argument or pending row): `check-value`
    /// reads the text, then `set` writes it; an empty text or `none` runs
    /// `remove`.
    pub fn set(&mut self, key: &str, text: &str) -> Outcome {
        let package = self.package();
        if !self.rows(&package).iter().any(|r| !r.is_key && r.id == key) {
            return Outcome::Error(format!("Properties has no row `{key}`."));
        }
        let shown = self.text(&package, key);
        let source = text.trim();
        let subject = self.selection.clone().unwrap_or_default();
        let target = Value::text(&format!("{subject}@{}", identity::escape(key)));
        if source == shown {
            return Outcome::Unchanged;
        }
        let command = if source.is_empty() || source == "none" {
            if shown.is_empty() {
                return Outcome::Unchanged;
            }
            field(vec![("op", Value::symbol("remove")), ("target", target)])
        } else {
            let checked = check_value(key, source);
            if let Some(error) = checked.diagnostics.iter().find(|d| d.is_error()) {
                return Outcome::Error(error.message.clone());
            }
            let value = checked.value.unwrap_or(Value::None);
            field(vec![("op", Value::symbol("set")), ("target", target), ("value", value)])
        };
        let edited = self.selection.clone();
        match self.run(&package, command, edited.as_deref()) {
            Ok(result) => {
                self.pending.retain(|k| k != key);
                self.take(&result);
                self.select_thing(text_of(get(&result, "selection")));
                Outcome::Done
            }
            Err(message) => Outcome::Refused(message),
        }
    }

    /// A key row's commit: the key part after the path, read with
    /// `parse-key`; a key of the path's form that the thing does not have
    /// yet opens a pending row for it.
    pub fn key(&mut self, path: &str, form: &str, part: &str) -> Outcome {
        let package = self.package();
        let id = format!("{path}{form}");
        if !self.rows(&package).iter().any(|r| r.is_key && r.id == id) {
            return Outcome::Error(format!("Properties has no key row `{id}`."));
        }
        let source = part.trim();
        if source.is_empty() {
            return Outcome::Unchanged;
        }
        let parsed = match parse_key(&format!("{path}{source}")) {
            Ok(key) => key,
            Err(found) => {
                return Outcome::Error(
                    found.first().map_or("The key does not parse.".into(), |d| d.message.clone()),
                );
            }
        };
        let start: String = form.chars().take(1).collect();
        if !parsed.starts_with(&format!("{path}{start}")) {
            return Outcome::Error(format!("Write only the key after `{path}`: `{form}`."));
        }
        let written =
            self.picked(&package).is_some_and(|(t, _, _)| t.properties.iter().any(|(k, _)| *k == parsed));
        let taken = written || self.pending.contains(&parsed);
        if taken {
            return Outcome::Error(format!("`{parsed}` is already a row of this thing."));
        }
        self.pending.push(parsed);
        Outcome::Done
    }
}
