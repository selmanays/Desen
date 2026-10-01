//! Complete application replay through the shared editor choices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "../../../tests/support/tasks_acceptance.rs"]
mod tasks_runtime;

use super::{FakeEnv, run_in};
pub(super) use crate::test_design as test_host;
use std::path::Path;

pub(super) use crate::editor::{
    Choice, Command, CreateKind, Editor, InputKind, Level, LineRef, Page, Pick, Placement, Query, ThingRef,
    ValueDraft,
};
use crate::schema::{self, Class};
pub(super) use crate::syntax::document::{File, Package, ThingTree};
pub(super) use crate::syntax::{format_package, format_value, parse_file, parse_package};
pub(super) use crate::value::Value;

fn answer_key() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks/tasks.desen")
}

/// The seed: the answer key's manifest and contract (the contract is
/// given in MVP 2, docs/mvp-2.md).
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
pub(super) struct Session {
    pub(super) editor: Editor,
    steps: usize,
    largest: usize,
    sizes: Vec<usize>,
    option_time: std::time::Duration,
    pub(super) literals: usize,
    pub(super) names: usize,
}

impl Session {
    pub(super) fn offered(&mut self, query: &Query) -> Vec<Choice> {
        let started = std::time::Instant::now();
        let options = self.editor.options(query);
        self.option_time += started.elapsed();
        self.steps += 1;
        self.largest = self.largest.max(options.len());
        self.sizes.push(options.len());
        options
    }

    /// The option with `label`; it must be offered.
    pub(super) fn choose(&mut self, query: &Query, label: &str) -> Pick {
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
    /// completes it to the command (08 §8.6 item 12), which is then applied.
    pub(super) fn input(&mut self, query: &Query, label: &str, text: &str) {
        let Pick::Input(input) = self.choose(query, label) else { panic!("`{label}` is not an input") };
        if input.kind == InputKind::Name {
            self.names += 1;
        } else {
            self.literals += 1;
        }
        let command = self
            .editor
            .complete(query, &input, text)
            .unwrap_or_else(|r| panic!("`{text}` does not complete {query:?}: {r:#?}"));
        self.run(command);
    }

    pub(super) fn run(&mut self, command: Command) {
        self.editor = self.editor.apply(&command).unwrap_or_else(|r| panic!("{command:?} refused: {r:#?}"));
    }

    pub(super) fn command(&mut self, label: &str) {
        self.choose(&Query::Command, label);
    }

    pub(super) fn create_screen(&mut self, name: &str) {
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

    pub(super) fn select(&mut self, thing: &ThingRef) {
        if self.editor.selection() == Some(thing) {
            return;
        }
        self.command("select");
        let Pick::Selection(target) = self.choose(&Query::SelectTarget, &thing.identity()) else { panic!() };
        self.run(Command::Select(target));
    }

    /// `add(inside(parent))`, then `rename` to `name`.
    pub(super) fn add(&mut self, parent: &ThingRef, name: &str) -> ThingRef {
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
    pub(super) fn set(&mut self, key: &str, value: &Value) {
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

/// The replay's only freely entered values are literal values and names.
/// Expression and action forms always come from a displayed choice.
#[derive(Clone, Copy)]
pub(super) enum Step<'a> {
    Choose(&'a str),
    Text(&'a str),
    Name(&'a str),
    Color(&'a str),
    Number(&'a str),
}
pub(super) use Step::{Choose as C, Color as K, Name as N, Number as B, Text as T};

impl Session {
    pub(super) fn part(&mut self, draft: &ValueDraft, step: Step<'_>) -> ValueDraft {
        let before = format_package(self.editor.document());
        let (label, input) = match step {
            C(label) => (label, None),
            T(text) => ("<text>", Some(text)),
            N(name) => ("<name>", Some(name)),
            K(color) => ("<color>", Some(color)),
            B(number) => ("<number>", Some(number)),
        };
        let pick = self.choose(&Query::ValuePart(draft.clone()), label);
        let result = match input {
            Some(text) => {
                let Pick::Input(input) = pick else { panic!("{label} is not an input") };
                if input.kind == InputKind::Name {
                    self.names += 1;
                } else {
                    self.literals += 1;
                }
                self.editor.complete_value_input(draft, &input, text).unwrap_or_else(|rejection| {
                    panic!(
                        "`{text}` is refused for `{label}`: {rejection:?}; the draft is {:?}",
                        draft.value()
                    )
                })
            }
            None => self.editor.choose_value(draft, &pick).unwrap_or_else(|rejection| {
                panic!("`{label}` is refused: {rejection:?}; the draft is {:?}", draft.value())
            }),
        };
        assert_eq!(format_package(self.editor.document()), before, "a choice wrote early");
        result
    }

    pub(super) fn value(&mut self, key: &str, steps: &[Step<'_>]) {
        self.command("set");
        let at = self.editor.selection().unwrap().clone();
        let mut level = None;
        let line = loop {
            let query = Query::SetTarget(level.clone());
            let options = self.offered(&query);
            if let Some(choice) = options.iter().find(|c| c.label == key) {
                let Pick::Line(line) = &choice.pick else { panic!("{key} is not a line") };
                break line.clone();
            }
            level = Some(
                options
                    .iter()
                    .find_map(|c| match &c.pick {
                        Pick::Level(Level::Path(path)) if key.starts_with(&format!("{path}.")) => {
                            Some(Level::Path(path.clone()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{key} is missing in {options:?}")),
            );
        };
        assert_eq!(line.thing, at);
        self.built_value(line, steps);
    }

    pub(super) fn built_value(&mut self, line: LineRef, steps: &[Step<'_>]) {
        let mut draft = self.editor.begin_value(&line).unwrap();
        for step in steps {
            draft = self.part(&draft, *step);
        }
        assert!(draft.is_complete(), "{line:?}: {draft:?}");
        self.run(self.editor.finish_value(&draft).unwrap());
    }

    pub(super) fn report(&mut self, name: &str) {
        self.sizes.sort_unstable();
        println!(
            "{name}: {} questions; {} literal inputs; {} names; 0 code inputs; median set {}; largest {}; options {:.1} ms",
            self.steps,
            self.literals,
            self.names,
            self.sizes[self.sizes.len() / 2],
            self.largest,
            self.option_time.as_secs_f64() * 1000.0
        );
    }
}

pub(super) fn session(package: &Package) -> Session {
    Session {
        editor: Editor::new(package),
        steps: 0,
        largest: 0,
        sizes: Vec::new(),
        option_time: std::time::Duration::ZERO,
        literals: 0,
        names: 0,
    }
}

fn root_values(session: &mut Session) {
    session.value(
        "state.local",
        &[
            C("<declarations>"),
            C("add entry"),
            N("title"),
            C("<inferred type>"),
            T(""),
            C("add entry"),
            N("tried"),
            C("<inferred type>"),
            C("false"),
            C("add entry"),
            N("saving"),
            C("handle<none>?"),
            C("without initializer"),
            C("add entry"),
            N("failure"),
            C("text?"),
            C("without initializer"),
            C("finish"),
        ],
    );
    session.value(
        "state.derived",
        &[
            C("<declarations>"),
            C("add entry"),
            N("problem"),
            C("<inferred type>"),
            C("<conditional>"),
            C("<==>"),
            C("<call>"),
            C("trim"),
            C("add item"),
            C("$title"),
            C("finish"),
            T(""),
            T("Enter a title."),
            C("none"),
            C("add entry"),
            N("message"),
            C("<inferred type>"),
            C("<conditional>"),
            C("<and>"),
            C("$tried"),
            C("<!=>"),
            C("$problem"),
            C("none"),
            C("$problem"),
            C("$failure"),
            C("finish"),
        ],
    );
    session.value(
        "data.binding",
        &[C("<declarations>"), C("add entry"), N("tasks"), C("tasks"), C("finish arguments"), C("finish")],
    );
}

fn eval(vars: &[(&str, Value)], source: &str) -> Value {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source).unwrap_or_else(|error| panic!("{source}: {error:?}"))
}

fn field(value: &Value, name: &str) -> Value {
    let Value::Record(record) = value else { panic!("expected a record: {value:?}") };
    record.get(name).unwrap_or_else(|| panic!("missing {name}: {value:?}")).clone()
}

fn response_handler(session: &mut Session) {
    let Pick::Level(level) = session.choose(&Query::SetTarget(None), "network.*") else { panic!() };
    let query = Query::SetTarget(Some(level));
    let choices = session.offered(&query);
    let handler = &choices
        .iter()
        .find(|choice| choice.label == "network.response")
        .unwrap_or_else(|| panic!("network.response missing: {choices:?}"))
        .label;
    let root = session.editor.selection().unwrap();
    let folder = crate::syntax::folder::read_folder(
        format_package(session.editor.document())
            .into_iter()
            .map(|(path, text)| {
                let content = crate::syntax::document::Content::from_bytes(&path, text.into_bytes());
                (path, content)
            })
            .collect(),
        &[],
    );
    let document = crate::eval::package_map::package_value(&folder);
    let result = eval(
        &[
            ("doc", document.clone()),
            ("target", Value::text(&root.identity())),
            ("handler", Value::text(handler)),
        ],
        "begin-key($doc, $target, $handler)",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    let draft = field(&result, "draft");
    let started = std::time::Instant::now();
    let result = eval(&[("doc", document.clone()), ("draft", draft.clone())], "key-options($doc, $draft)");
    session.option_time += started.elapsed();
    assert_eq!(field(&result, "refusal"), Value::None);
    let Value::List(choices) = field(&result, "choices") else { panic!() };
    session.steps += 1;
    session.largest = session.largest.max(choices.len());
    session.sizes.push(choices.len());
    let choice = choices
        .iter()
        .find(|choice| field(choice, "label") == Value::text("$saving"))
        .unwrap_or_else(|| panic!("$saving missing: {choices:?}"));
    let result = eval(
        &[("doc", document.clone()), ("draft", draft), ("choice", choice.clone())],
        "choose-key($doc, $draft, $choice)",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    let result = eval(&[("doc", document), ("draft", field(&result, "draft"))], "finish-key($doc, $draft)");
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    let Value::Text(target) = field(&result, "target") else { panic!() };
    let line = LineRef::from_identity(&target).unwrap();
    session.built_value(
        line,
        &[
            C("<list>"),
            C("add item"),
            C("<match>"),
            C("<read>"),
            C("<event>"),
            C("event.status"),
            C("add item"),
            C("success"),
            C("<list>"),
            C("add item"),
            C("<set>"),
            C("$title"),
            T(""),
            C("add item"),
            C("<set>"),
            C("$tried"),
            C("false"),
            C("finish"),
            C("add item"),
            C("error"),
            C("<set>"),
            C("$failure"),
            C("<match>"),
            C("<read>"),
            C("<event>"),
            C("<event.error>"),
            C("event.error.kind"),
            C("add item"),
            C("<symbol>"),
            N("duplicate"),
            T("This task is already on the list."),
            C("add item"),
            C("_"),
            T("The task could not be added."),
            C("finish"),
            C("add item"),
            C("cancelled"),
            C("<list>"),
            C("finish"),
            C("finish"),
            C("add item"),
            C("<set>"),
            C("$saving"),
            C("none"),
            C("finish"),
        ],
    );
}

fn behavior(session: &mut Session, path: &[String], key: &str) {
    match (path.last().unwrap().as_str(), key) {
        ("title", "appearance.border.color") => session.value(
            key,
            &[C("<conditional>"), C("<==>"), C("$message"), C("none"), K("#D0D0D0"), K("#F24822")],
        ),
        ("title", "input.value") => session.value(key, &[C("$title")]),
        ("title", "input.readonly") => session.value(key, &[C("<!=>"), C("$saving"), C("none")]),
        ("title", "input.validation.error") => session.value(key, &[C("$message")]),
        ("add", "existence.enabled") => session.value(key, &[C("<==>"), C("$saving"), C("none")]),
        ("add", "content.text.value") => session
            .value(key, &[C("<conditional>"), C("<==>"), C("$saving"), C("none"), T("Add"), T("Adding…")]),
        ("add", "interaction.pointer.click") => session.value(
            key,
            &[
                C("<list>"),
                C("add item"),
                C("<set>"),
                C("$tried"),
                C("true"),
                C("add item"),
                C("<set>"),
                C("$failure"),
                C("none"),
                C("add item"),
                C("<if>"),
                C("<==>"),
                C("$problem"),
                C("none"),
                C("<set>"),
                C("$saving"),
                C("<invoke>"),
                C("createTask"),
                C("title"),
                C("<call>"),
                C("trim"),
                C("add item"),
                C("$title"),
                C("finish"),
                C("finish"),
                C("finish"),
                C("finish"),
            ],
        ),
        ("message", "existence.mounted") => session.value(key, &[C("<!=>"), C("$message"), C("none")]),
        ("message", "content.text.value") => session.value(key, &[C("<??>"), C("$message"), T("")]),
        (name @ ("loading" | "empty" | "failed" | "list"), "existence.mounted") => {
            let status = match name {
                "failed" => "error",
                "list" => "ready",
                other => other,
            };
            session.value(key, &[C("<==>"), C("<read>"), C("<$tasks>"), C("$tasks.status"), C(status)]);
        }
        ("reason", "content.text.value") => session.value(
            key,
            &[
                C("<match>"),
                C("<read>"),
                C("<$tasks>"),
                C("<$tasks.error>"),
                C("$tasks.error.kind"),
                C("add item"),
                C("<symbol>"),
                N("network"),
                T("The server could not be reached."),
                C("add item"),
                C("_"),
                T("Tasks could not be loaded."),
                C("finish"),
            ],
        ),
        ("retry", "interaction.pointer.click") => session.value(key, &[C("<reload>"), C("$tasks")]),
        ("row", "content.text.value") => session.value(key, &[C("<read>"), C("<$task>"), C("$task.title")]),
        ("row", "structure.each") => {} // The alias is explicitly built before its consumers.
        ("tasks-app", "state.local" | "state.derived" | "data.binding") => {}
        ("tasks-app", "network.response($saving)") => {} // The filtered key was explicitly built.
        other => panic!("unreplayed behavior: {other:?}"),
    }
}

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

#[test]
fn tasks_structure_and_behavior_are_replayed_from_the_same_choices() {
    let key = screen();
    let mut session = session(&seed());
    session.create_screen("tasks-app");
    root_values(&mut session);
    response_handler(&mut session);
    let page = Page::new("tasks-app");
    for (index, (id, path)) in preorder(&key).into_iter().enumerate() {
        let thing = key.things.get(id).unwrap();
        let at = ThingRef { page: page.clone(), path: path.clone() };
        if index != 0 {
            session.select(&at.parent().unwrap());
            assert_eq!(session.add(&at.parent().unwrap(), &thing.name), at);
        }
        if thing.name == "row" {
            session.value(
                "structure.each",
                &[
                    C("<repeat>"),
                    C("<read>"),
                    C("<$tasks>"),
                    C("$tasks.value"),
                    C("item"),
                    N("task"),
                    C("finish"),
                ],
            );
        }
        for (key, member) in &thing.properties {
            if structural(key, &member.value) {
                if !(index == 0 && key == "structure.screen") {
                    session.set(key, &member.value);
                }
            } else {
                behavior(&mut session, &path, key);
            }
        }
    }
    let got = format_package(session.editor.document());
    let files: Vec<_> = ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"]
        .into_iter()
        .map(|path| {
            (
                path.to_string(),
                if path == "pages/tasks-app.dsn" {
                    include_bytes!("fixtures/tasks-canonical.dsn").to_vec()
                } else {
                    std::fs::read(answer_key().join(path)).unwrap()
                },
            )
        })
        .collect();
    let (expected, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(got, format_package(&expected.unwrap()));
    assert!(session.editor.errors().is_empty(), "{:?}", session.editor.errors());
    let original_files = ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"]
        .into_iter()
        .map(|path| (path.to_string(), std::fs::read(answer_key().join(path)).unwrap()))
        .collect::<Vec<_>>();
    let (original, diagnostics) = parse_package(&original_files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    for binding in ["bindings.json", "bindings-alt.json"] {
        let expected = tasks_runtime::run_case(original.as_ref().unwrap(), binding, test_host::environment());
        let actual = tasks_runtime::run_case(session.editor.document(), binding, test_host::environment());
        assert_eq!(actual.len(), expected.len());
        for (index, (actual, expected)) in actual.iter().zip(expected.iter()).enumerate() {
            assert!(
                actual.output == expected.output,
                "replayed Tasks TickOutput differs for {binding} at step {index}"
            );
            assert!(
                actual.pixels == expected.pixels,
                "replayed Tasks CPU pixels differ for {binding} at step {index}"
            );
        }
    }
    session.report("full Tasks");
}

#[test]
fn an_unrelated_scorecard_uses_the_same_declaration_and_action_choices() {
    let manifest = "desen 1\n\npackage acme/scorecard\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
    let (package, diagnostics) = parse_package(&[("package.dsn".into(), manifest.as_bytes().to_vec())]);
    assert!(diagnostics.is_empty());
    let mut session = session(&package.unwrap());
    session.create_screen("summary");
    session.value(
        "state.local",
        &[
            C("<declarations>"),
            C("add entry"),
            N("visits"),
            C("<inferred type>"),
            B("0"),
            C("add entry"),
            N("expanded"),
            C("<inferred type>"),
            C("false"),
            C("finish"),
        ],
    );
    session.value(
        "state.derived",
        &[
            C("<declarations>"),
            C("add entry"),
            N("caption"),
            C("<inferred type>"),
            C("<conditional>"),
            C("$expanded"),
            T("Expanded"),
            T("Collapsed"),
            C("finish"),
        ],
    );
    let source = include_str!("fixtures/editor-scorecard.dsn");
    let (file, diagnostics) = parse_file("pages/summary.dsn", source.as_bytes());
    assert!(diagnostics.is_empty());
    let Some(File::Page(page)) = file else { panic!() };
    let tree = &page.trees[0];
    let root_properties = &tree.root().unwrap().properties;
    for (key, member) in root_properties {
        if structural(key, &member.value) && key != "structure.screen" {
            session.set(key, &member.value);
        }
    }
    session.value(
        "interaction.pointer.click",
        &[
            C("<list>"),
            C("add item"),
            C("<increment>"),
            C("$visits"),
            B("1"),
            C("add item"),
            C("<toggle>"),
            C("$expanded"),
            C("finish"),
        ],
    );
    let root = session.editor.selection().unwrap().clone();
    session.add(&root, "caption");
    let caption = tree.things.iter().find(|thing| thing.name == "caption").unwrap();
    for (key, member) in &caption.properties {
        if structural(key, &member.value) {
            session.set(key, &member.value);
        }
    }
    session.value(
        "content.text.value",
        &[
            C("<text template>"),
            C("add item"),
            T("Visits: "),
            C("add item"),
            C("$visits"),
            C("add item"),
            T(" · "),
            C("add item"),
            C("$caption"),
            C("finish"),
        ],
    );
    let expected = format!("{manifest}  entry: summary\n");
    let (expected, diagnostics) = parse_package(&[
        ("package.dsn".into(), expected.into_bytes()),
        ("pages/summary.dsn".into(), source.as_bytes().to_vec()),
    ]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(format_package(session.editor.document()), format_package(&expected.unwrap()));
    scorecard_runs_and_paints(session.editor.document());
    session.report("scorecard");
}

struct ReplayRuntime {
    engine: crate::engine::Engine,
    renderer: desen_render_cpu::Renderer,
    pixels: Vec<u8>,
    time: f64,
    input: u64,
}

impl ReplayRuntime {
    pub(super) fn start(package: &Package, bindings: Option<Vec<u8>>) -> (Self, desen_frame::TickOutput) {
        use crate::base::archive::{Archive, Entry};
        use crate::engine::{Engine, Reply};
        use desen_frame::{Launch, Load, Message, MessageBody};
        let archive = Archive::from_entries(
            format_package(package)
                .into_iter()
                .map(|(path, text)| Entry { path, bytes: text.into_bytes() })
                .collect(),
        )
        .unwrap()
        .to_bytes();
        let mut app = Self {
            engine: Engine::new(),
            renderer: desen_render_cpu::Renderer::new(),
            pixels: Vec::new(),
            time: 0.0,
            input: 0,
        };
        let Reply::Load(result) = app
            .engine
            .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings }) })
        else {
            panic!()
        };
        assert!(result.ok, "{:?}", result.diagnostics);
        app.send(MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }));
        let out = app.tick();
        assert!(out.frame.is_some());
        assert!(app.renderer.glyph_count() > 0, "the chosen typography paints real glyph resources");
        (app, out)
    }

    pub(super) fn send(&mut self, body: desen_frame::MessageBody) {
        self.time += 1.0;
        self.engine.send(desen_frame::Message { t: self.time, body });
    }

    pub(super) fn tick(&mut self) -> desen_frame::TickOutput {
        self.time += 1.0;
        let crate::engine::Reply::Tick(out) =
            self.engine.send(desen_frame::Message { t: self.time, body: desen_frame::MessageBody::Tick })
        else {
            panic!()
        };
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        if let Some(frame) = &out.frame {
            self.pixels.resize(frame.size.width as usize * frame.size.height as usize * 4, 0);
            let report = self.renderer.render(frame, &mut self.pixels).unwrap();
            assert!(report.skipped.is_empty(), "{report:?}");
        }
        *out
    }

    pub(super) fn input(&mut self, kind: desen_frame::InputKind) {
        self.input += 1;
        self.send(desen_frame::MessageBody::Input(desen_frame::Input { id: self.input, kind }));
    }

    pub(super) fn click(&mut self, identity: &str) -> desen_frame::TickOutput {
        use desen_frame::{
            InputKind, Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType,
        };
        let thing = self.engine.find(identity).unwrap();
        let bounds = self.engine.bounds(thing).unwrap();
        assert!(bounds.width > 0.0 && bounds.height > 0.0, "actual hit geometry: {bounds:?}");
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            self.input(InputKind::Pointer(PointerInput {
                kind: phase,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: Some(PointerButton::Primary),
                buttons: if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() },
                position: Point {
                    x: (bounds.x + bounds.width / 2.0) as f32,
                    y: (bounds.y + bounds.height / 2.0) as f32,
                },
                pressure: if phase == PointerPhase::Down { 1.0 } else { 0.0 },
                modifiers: Modifiers::default(),
            }));
            if phase == PointerPhase::Down {
                self.tick();
            }
        }
        self.tick()
    }
}

fn scorecard_runs_and_paints(package: &Package) {
    let (mut app, initial) = ReplayRuntime::start(package, None);
    let root = "screens/summary.dsn#summary";
    let caption = format!("{root}/caption");
    let initial_name =
        initial.semantics.as_ref().unwrap().add.iter().find(|node| node.id == caption).unwrap();
    assert_eq!(initial_name.name, "Visits: 0 · Collapsed");
    assert_eq!(app.engine.state(root, "visits"), Value::number(0.0));
    assert_eq!(app.engine.state(root, "expanded"), Some(Value::Boolean(false)));
    let before = app.pixels.clone();
    let clicked = app.click(root);
    assert_eq!(app.engine.state(root, "visits"), Value::number(1.0));
    assert_eq!(app.engine.state(root, "expanded"), Some(Value::Boolean(true)));
    assert_eq!(app.engine.state(root, "caption"), Some(Value::text("Expanded")));
    let changed_name =
        clicked.semantics.as_ref().unwrap().update.iter().find(|node| node.id == caption).unwrap();
    assert_eq!(changed_name.name, "Visits: 1 · Expanded");
    assert_ne!(app.pixels, before, "the replay's authored behavior changes actual CPU pixels");
}
