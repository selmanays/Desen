//! Playground version 2 stage B1a (apps/desen-app/docs/version-2.md): the structure of the Tasks answer
//! key's screen is built with the editor's commands (spec 08 §8.3), every
//! parameter taken from the option set the editor offers for it (§8.5).
//! Free input is used only for names, literal text, numbers and colors,
//! and every typed value goes through the editor's completion step, which
//! holds it to the options' rule (§8.6 item 4).
//! Lines whose value is an expression, an action or a declaration need the
//! value builder (stage B1b) and are left out of the comparison.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use desen_core::editor::{
    Choice, Command, CreateKind, Editor, InputKind, Level, Page, Pick, Placement, Query, ThingRef,
};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::{DesignPage, File, Package, ThingTree};
use desen_core::syntax::{format_file, format_package, format_value, parse_file, parse_package};
use desen_core::value::Value;

fn answer_key() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tasks.desen")
}

/// The seed: the answer key's manifest and contract (the contract is
/// given in Playground version 2, apps/desen-app/docs/version-2.md).
fn seed() -> Package {
    let files: Vec<(String, Vec<u8>)> = ["package.dsn", "contract.dsn"]
        .iter()
        .map(|p| (p.to_string(), std::fs::read(answer_key().join(p)).unwrap()))
        .collect();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let mut package = package.unwrap();
    // The entry is chosen through the editor after its screen exists.
    package.manifest.options.retain(|(key, _)| key != "entry");
    package
}

fn screen() -> ThingTree {
    let path = "pages/tasks-app.dsn";
    let (file, diagnostics) = parse_file(path, &std::fs::read(answer_key().join(path)).unwrap());
    match file {
        Some(File::Page(mut page)) if page.trees.len() == 1 => page.trees.remove(0),
        _ => panic!("{diagnostics:#?}"),
    }
}

/// A line one choice can set: a constant on a plain key of a line class.
fn structural(key: &str, value: &Value) -> bool {
    value.is_plain()
        && schema::entry(key)
            .is_some_and(|e| matches!(e.class, Class::Leaf | Class::ModeGroup | Class::Alias | Class::Group))
}

/// An editor driven only through its options.
struct Session {
    editor: Editor,
    steps: usize,
    largest: usize,
}

impl Session {
    fn offered(&mut self, query: &Query) -> Vec<Choice> {
        let options = self.editor.options(query);
        self.steps += 1;
        self.largest = self.largest.max(options.len());
        options
    }

    /// The option with `label`; it must be offered.
    fn choose(&mut self, query: &Query, label: &str) -> Pick {
        let options = self.offered(query);
        match options.iter().find(|c| c.label == label) {
            Some(choice) => choice.pick.clone(),
            None => panic!(
                "`{label}` is not offered for {query:?}; offered: {:?}",
                options.iter().map(|c| &c.label).collect::<Vec<_>>()
            ),
        }
    }

    /// Types `text` into the free input option `label`; the editor
    /// completes it to the command (08 §8.6 item 4), which is then applied.
    fn input(&mut self, query: &Query, label: &str, text: &str) {
        let Pick::Input(input) = self.choose(query, label) else { panic!("`{label}` is not an input") };
        let command = self
            .editor
            .complete(query, &input, text)
            .unwrap_or_else(|r| panic!("`{text}` does not complete {query:?}: {r:#?}"));
        self.run(command);
    }

    fn run(&mut self, command: Command) {
        self.editor = self.editor.apply(&command).unwrap_or_else(|r| panic!("{command:?} refused: {r:#?}"));
    }

    fn command(&mut self, label: &str) {
        self.choose(&Query::Command, label);
    }

    fn create_screen(&mut self, name: &str) {
        self.command("create");
        assert_eq!(self.choose(&Query::CreateKind, "page"), Pick::Kind(CreateKind::Page));
        self.input(&Query::CreateName(CreateKind::Page), &InputKind::Name.label(), name);
        assert!(self.editor.document().pages[name].trees.is_empty());
        self.command("add");
        let label = Placement::Area(Page::new(name)).label();
        let Pick::Placement(placement) = self.choose(&Query::AddPlacement, &label) else { panic!() };
        self.run(Command::Add(placement));
        let added = self.editor.selection().unwrap().clone();
        self.command("rename");
        let Pick::Target(target) = self.choose(&Query::RenameTarget, &added.identity()) else { panic!() };
        self.input(&Query::RenameName(target), &InputKind::Name.label(), name);
        self.set("structure.screen", &Value::Boolean(true));
        self.command("set-entry");
        let Pick::Entry(target) = self.choose(&Query::SetEntryTarget, name) else { panic!() };
        self.run(Command::SetEntry(target));
    }

    fn select(&mut self, thing: &ThingRef) {
        if self.editor.selection() == Some(thing) {
            return;
        }
        self.command("select");
        let Pick::Selection(target) = self.choose(&Query::SelectTarget, &thing.identity()) else { panic!() };
        self.run(Command::Select(target));
    }

    /// `add(inside(parent))`, then `rename` to `name`.
    fn add(&mut self, parent: &ThingRef, name: &str) -> ThingRef {
        self.command("add");
        let label = Placement::Inside(parent.clone()).label();
        let Pick::Placement(placement) = self.choose(&Query::AddPlacement, &label) else { panic!() };
        self.run(Command::Add(placement));
        let added = self.editor.selection().unwrap().clone();
        self.command("rename");
        let Pick::Target(target) = self.choose(&Query::RenameTarget, &added.identity()) else { panic!() };
        self.input(&Query::RenameName(target), &InputKind::Name.label(), name);
        let renamed = self.editor.selection().unwrap().clone();
        assert_eq!(renamed, parent.child(name));
        renamed
    }

    /// `set(key, value)` on the selected thing: the key through the
    /// property tree, the value from its options.
    fn set(&mut self, key: &str, value: &Value) {
        self.command("set");
        let mut level: Option<Level> = None;
        let line = loop {
            let query = Query::SetTarget(level.clone());
            let options = self.offered(&query);
            if let Some(choice) = options.iter().find(|c| c.label == key) {
                let Pick::Line(line) = &choice.pick else { panic!() };
                break line.clone();
            }
            let deeper = options.iter().find_map(|c| match &c.pick {
                Pick::Level(Level::Path(path)) if key == path || key.starts_with(&format!("{path}.")) => {
                    Some(path.clone())
                }
                _ => None,
            });
            match deeper {
                Some(path) => level = Some(Level::Path(path)),
                None => panic!(
                    "`{key}` cannot be reached from {query:?}: {:?}",
                    options.iter().map(|c| &c.label).collect::<Vec<_>>()
                ),
            }
        };
        let query = Query::SetValue(line.clone());
        let options = self.offered(&query);
        if options.iter().any(|c| c.pick == Pick::Value(value.clone())) {
            return self.run(Command::Set(line, value.clone()));
        }
        let (kind, text) = match value {
            Value::Text(text) => (InputKind::Text, text.to_string()),
            Value::Color(_) => (InputKind::Color, format_value(key, value, true).unwrap()),
            Value::Number(_) if options.iter().any(|c| c.label == "<length>") => {
                (InputKind::Length, format_value(key, value, true).unwrap())
            }
            Value::Number(_) => (InputKind::Number, format_value(key, value, true).unwrap()),
            other => panic!("no option gives {other:?} for `{key}`"),
        };
        self.input(&query, &kind.label(), &text);
    }
}

#[test]
fn the_tasks_screen_structure_is_built_by_choosing() {
    let key = screen();
    let mut session = Session { editor: Editor::new(&seed()), steps: 0, largest: 0 };
    let root_name = key.root().unwrap().name.clone();
    session.create_screen(&root_name);
    let page = Page::new(&root_name);
    assert_eq!(session.editor.page(), Some(&page));
    let mut left_out = 0;
    let mut built = Vec::new();
    for (index, (id, path)) in preorder(&key).into_iter().enumerate() {
        let thing = key.things.get(id).unwrap();
        let at = ThingRef { page: page.clone(), path: path.clone() };
        if index == 0 {
            session.select(&at);
        } else {
            let parent = at.parent().unwrap();
            session.select(&parent);
            let added = session.add(&parent, &thing.name);
            assert_eq!(added, at);
        }
        for (k, member) in &thing.properties {
            if structural(k, &member.value) {
                // The explicit screen role was already chosen at creation.
                if !(index == 0 && k == "structure.screen") {
                    session.set(k, &member.value);
                }
                built.push(k.clone());
            } else {
                left_out += 1;
            }
        }
    }
    // Every line the editor wrote is the answer key's, and only those.
    let mut expected = key.clone();
    for thing in &mut expected.things {
        thing.properties.retain(|(k, m)| structural(k, &m.value));
    }
    let files = format_package(session.editor.document());
    let text = |path: &str| files.iter().find(|(p, _)| p == path).map(|(_, t)| t.clone());
    let mut expected_page = DesignPage::new(&root_name);
    expected_page.trees.push(expected);
    assert_eq!(text("pages/tasks-app.dsn"), format_file(&File::Page(expected_page)));
    let seed_files = format_package(&seed());
    for (path, seeded) in seed_files {
        if path == "package.dsn" {
            let original = std::fs::read_to_string(answer_key().join(&path)).unwrap();
            assert_eq!(text(&path), Some(original), "explicit entry matches the answer key");
        } else {
            assert_eq!(text(&path), Some(seeded), "{path} changed");
        }
    }
    assert!(session.editor.errors().is_empty(), "{:#?}", session.editor.errors());
    println!(
        "built {} lines, left {left_out}, {} questions, largest set {}",
        built.len(),
        session.steps,
        session.largest
    );
    // The value builder's lines: the declarations and the response handler
    // on the root, the expressions (including the two explicit viewport
    // size reads), the two click handlers and `structure.each`.
    assert_eq!(left_out, 23, "lines left for the value builder");
    assert_eq!(built.len(), 50);
}

/// The things of a tree in document order, each with its path of names.
fn preorder(tree: &ThingTree) -> Vec<(usize, Vec<String>)> {
    let mut out = Vec::new();
    let mut stack = vec![(tree.root.0 as usize, vec![tree.root().unwrap().name.clone()])];
    while let Some((id, path)) = stack.pop() {
        let thing = tree.things.get(id).unwrap();
        for child in thing.children.iter().rev() {
            let mut p = path.clone();
            p.push(tree.things.get(child.0 as usize).unwrap().name.clone());
            stack.push((child.0 as usize, p));
        }
        out.push((id, path));
    }
    out
}
