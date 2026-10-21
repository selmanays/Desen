#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! `expand` (spec 08 §9.1–§9.2): the canvas tree of the playground's and
//! the Tasks trial's pages, and what each field of the scope changes.

use std::path::{Path, PathBuf};

use desen_core::value::Value;
use std::rc::Rc;
fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect())
}
use desen_core::base::archive::archive_folder;
use desen_core::eval::package_map::package_value;
use desen_core::syntax::document::Content;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// The `desen::Package` of a package folder, as `parse-package` reads it.
fn document(path: &str) -> Value {
    let archive = archive_folder(&repo(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let files: Vec<(String, Content)> = archive
        .into_entries()
        .into_iter()
        .map(|entry| {
            let content = Content::from_bytes(&entry.path, entry.bytes);
            (entry.path, content)
        })
        .collect();
    let folder = desen_core::syntax::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    package_value(&folder)
}

const MANIFEST: &str =
    "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// The document of `.dsn` texts by path.
fn texts(files: &[(&str, &str)]) -> Value {
    let mut all: Vec<(String, Content)> =
        vec![("package.dsn".to_string(), Content::Text(Rc::from(MANIFEST)))];
    all.extend(files.iter().map(|(path, text)| (path.to_string(), Content::Text(Rc::from(*text)))));
    let folder = desen_core::syntax::read_folder(all, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    package_value(&folder)
}

/// A scope with every field empty, the clock at 1000 and the seed 7: the
/// headless launch's (`Harness`).
fn scope() -> Scope {
    Scope { now: 1_000.0, seed: 7.0, ..Scope::default() }
}

#[derive(Default)]
struct Scope {
    environment: Vec<(&'static str, Value)>,
    environments: Vec<(String, Value)>,
    modes: Vec<(&'static str, Value)>,
    arguments: Vec<(&'static str, Value)>,
    example: Option<&'static str>,
    states: Vec<(String, Value)>,
    data: Vec<(&'static str, Value)>,
    statuses: Vec<(&'static str, Value)>,
    forced: Vec<(String, Value)>,
    now: f64,
    seed: f64,
}

fn map<K: AsRef<str>>(entries: &[(K, Value)]) -> Value {
    Value::record(entries.iter().map(|(k, v)| (Rc::from(k.as_ref()), v.clone())).collect())
}

impl Scope {
    fn value(&self) -> Value {
        let value = record(&[
            ("environment", map(&self.environment)),
            ("modes", map(&self.modes)),
            ("arguments", map(&self.arguments)),
            ("example", self.example.map_or(Value::None, Value::symbol)),
            ("states", map(&self.states)),
            ("data", map(&self.data)),
            ("statuses", map(&self.statuses)),
            ("forced", map(&self.forced)),
            ("now", Value::Time(self.now)),
            ("seed", Value::Number(self.seed)),
        ]);
        if self.environments.is_empty() {
            value
        } else {
            let Value::Record(fields) = value else { unreachable!() };
            let mut fields = (*fields).clone();
            fields.insert(Rc::from("environments"), map(&self.environments));
            Value::record(fields)
        }
    }
}

fn target(document: &Value, root: &str) -> String {
    let written = desen_core::eval::package_map::written_value(document).unwrap();
    let folder = if written.package.templates.contains_key(root) { "templates" } else { "pages" };
    format!("{folder}/{root}.dsn#{root}")
}

fn expand(document: &Value, root: &str, scope: &Scope) -> Value {
    let target = target(document, root);
    let values =
        desen_core::runtime::expand(document, &target, &scope.value()).unwrap_or_else(|e| panic!("{e:?}")).0;
    let roots = items(&values);
    assert_eq!(roots.len(), 1, "fixture expects one canvas root");
    roots[0].clone()
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(r) => r.get(name).cloned().unwrap_or_else(|| panic!("no field `{name}` in {value:?}")),
        other => panic!("not a record: {other:?}"),
    }
}

fn items(value: &Value) -> Vec<Value> {
    match value {
        Value::List(items) => items.to_vec(),
        other => panic!("not a list: {other:?}"),
    }
}

fn children(node: &Value) -> Vec<Value> {
    items(&field(node, "children"))
}

fn id(node: &Value) -> String {
    match field(node, "id") {
        Value::Text(t) => t.to_string(),
        other => panic!("{other:?}"),
    }
}

/// Every node in pre-order.
fn all(root: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(node) = stack.pop() {
        stack.extend(children(&node).into_iter().rev());
        out.push(node);
    }
    out
}

/// The node with an id.
fn node(root: &Value, identity: &str) -> Value {
    all(root).into_iter().find(|n| id(n) == identity).unwrap_or_else(|| {
        let ids: Vec<String> = all(root).iter().map(id).collect();
        panic!("no node {identity}; nodes: {ids:#?}")
    })
}

fn property(node: &Value, path: &str) -> Option<Value> {
    match field(node, "properties") {
        Value::Record(r) => r.get(path).cloned(),
        other => panic!("{other:?}"),
    }
}

fn diagnostics(node: &Value) -> Vec<String> {
    items(&field(node, "diagnostics"))
        .iter()
        .map(|d| match (field(d, "code"), field(d, "message")) {
            (Value::Text(code), Value::Text(message)) => format!("{code}: {message}"),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// The diagnostics of every node.
fn every_diagnostic(root: &Value) -> Vec<String> {
    all(root).iter().flat_map(|n| diagnostics(n).into_iter().map(move |d| format!("{} {d}", id(n)))).collect()
}

fn tasks() -> Value {
    document("../tasks.desen")
}
fn text(value: &str) -> Value {
    Value::text(value)
}

fn copies(root: &Value, prefix: &str) -> Vec<Value> {
    all(root)
        .into_iter()
        .filter(|n| id(n).strip_prefix(prefix).is_some_and(|rest| !rest.contains('/')))
        .collect()
}

const TASKS: &str = "pages/tasks-app.dsn#tasks-app";

fn mounted_state(root: &Value) -> Vec<(&'static str, bool)> {
    ["loading", "empty", "failed", "list"]
        .into_iter()
        .map(|name| (name, field(&node(root, &format!("{TASKS}/{name}")), "mounted") == Value::Boolean(true)))
        .collect()
}

fn task(id: &str, title: &str) -> Value {
    record(&[("id", text(id)), ("title", text(title))])
}

/// 08 §9.1 item 3: a data source's value and status come from the scope,
/// and `scope.statuses` switches the Tasks list between its four states.
#[test]
fn scope_statuses_switch_the_tasks_list() {
    let document = tasks();
    let only = |name: &str, root: &Value| {
        mounted_state(root).into_iter().filter(|(_, m)| *m).map(|(n, _)| n).collect::<Vec<_>>() == [name]
    };
    // No sample and no data: the empty value, so `empty`.
    let root = expand(&document, "tasks-app", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    assert!(only("empty", &root), "{:?}", mounted_state(&root));
    let status = |s: &str| Scope { statuses: vec![("tasks", Value::symbol(s))], ..scope() };
    assert!(only("loading", &expand(&document, "tasks-app", &status("loading"))));
    let failed = expand(&document, "tasks-app", &status("error"));
    assert!(only("failed", &failed));
    // Without a sample the error is the sample's default, kind `unknown`.
    let reason = node(&failed, &format!("{TASKS}/failed/reason"));
    assert_eq!(property(&reason, "content.text.value"), Some(text("Tasks could not be loaded.")));
    // Data makes the source `ready`; each task is a row.
    let data = Scope {
        data: vec![("tasks", Value::list(vec![task("t1", "Milk"), task("t2", "Bread")]))],
        ..scope()
    };
    let ready = expand(&document, "tasks-app", &data);
    assert!(only("list", &ready));
    let rows = copies(&ready, &format!("{TASKS}/list/row["));
    let titles: Vec<Option<Value>> = rows.iter().map(|n| property(n, "content.text.value")).collect();
    assert_eq!(titles, [Some(text("Milk")), Some(text("Bread"))]);
    assert_eq!(id(&rows[0]), format!("{TASKS}/list/row[\"t1\"]"));
    // A forced status wins over the value.
    let forced = Scope { statuses: vec![("tasks", Value::symbol("empty"))], ..data };
    assert!(only("empty", &expand(&document, "tasks-app", &forced)));
    // Handle states are `none`: the Add button reads "Add".
    let add = node(&ready, &format!("{TASKS}/form/add"));
    assert_eq!(property(&add, "content.text.value"), Some(text("Add")));
}

#[test]
fn handles_and_sources_are_values_of_their_fields() {
    let pending = record(&[
        ("id", text("h1")),
        ("status", Value::symbol("pending")),
        ("progress", Value::None),
        ("result", Value::None),
        ("last", Value::None),
        ("error", Value::None),
    ]);
    let states = Scope { states: vec![(format!("{TASKS}@state.local:$saving"), pending)], ..scope() };
    let root = expand(&tasks(), "tasks-app", &states);
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    let add = node(&root, &format!("{TASKS}/form/add"));
    assert_eq!(property(&add, "content.text.value"), Some(text("Adding…")));
    assert_eq!(property(&add, "existence.enabled"), Some(Value::Boolean(false)));
}
