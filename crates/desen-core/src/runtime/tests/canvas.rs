//! `expand` (spec 08 §9.1–§9.2): the canvas tree of the playground's and
//! the Tasks trial's pages, and what each field of the scope changes.

use std::path::{Path, PathBuf};

use super::*;
use crate::base::archive::archive_folder;
use crate::eval::package_map::package_value;
use crate::syntax::document::Content;
use crate::value::Record;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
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
    let folder = crate::syntax::read_folder(files, &[]);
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
    let folder = crate::syntax::read_folder(all, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    package_value(&folder)
}

fn playground() -> Value {
    document("app/project/desen.package")
}

fn tasks() -> Value {
    document("trials/tasks/tasks.desen")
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
    let written = crate::eval::package_map::written_value(document).unwrap();
    let folder = if written.package.templates.contains_key(root) { "templates" } else { "pages" };
    format!("{folder}/{root}.dsn#{root}")
}

fn expand(document: &Value, root: &str, scope: &Scope) -> Value {
    let target = target(document, root);
    let values =
        crate::runtime::expand(document, &target, &scope.value()).unwrap_or_else(|e| panic!("{e:?}")).0;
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

const PLAYGROUND: &str = "pages/playground.dsn#playground";
const WORKSPACE: &str = "templates/editor-workspace.dsn#editor-workspace";

/// The playground's root as a canvas draws its main example, `empty`: its
/// identity carries the example's name (08 §6.2 item 2).
const EMPTY: &str = "pages/playground.dsn#playground[empty]";
const EDITOR: &str = "pages/playground.dsn#playground[in-use]";

fn editor_path(root: &str, path: &str) -> String {
    format!("{root}/editor/.{path}")
}

fn text(value: &str) -> Value {
    Value::text(value)
}

/// The nodes whose id starts with `prefix` and has no further `/`.
fn copies(root: &Value, prefix: &str) -> Vec<Value> {
    all(root)
        .into_iter()
        .filter(|n| id(n).strip_prefix(prefix).is_some_and(|rest| !rest.contains('/')))
        .collect()
}

/// The scope with the playground's own document in its `$document`: no
/// canvas opens a project itself (08 §9.1 item 3), so a test gives it one.
fn opened() -> Scope {
    Scope {
        example: Some("in-use"),
        states: vec![
            (format!("{EDITOR}@state.local:$document"), playground()),
            (format!("{EDITOR}/editor@state.local:$page"), text("templates/editor-workspace.dsn")),
        ],
        ..scope()
    }
}

/// Opening a project is an act of the running editor (08 §8.11), and
/// nothing runs on a canvas (08 §9.1 item 3): the playground screen opened
/// with its defaults, as the viewer's canvas opens it, has the empty
/// document. Its Pages and Layers list nothing and its board draws
/// nothing, so it nests no canvas and no node reports R7213
/// (07 §16 EMBED_DEPTH); its own design still draws.
#[test]
fn the_playground_on_a_canvas_opens_no_project() {
    let root = expand(&playground(), "playground", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    for rows in ["sidebar/pages-panel/page[", "sidebar/layers-panel/layer[", "stage/workspace/board["] {
        assert!(copies(&root, &editor_path(EMPTY, rows)).is_empty(), "no {rows}…]");
    }
    let no_account = Scope {
        example: Some("empty"),
        states: vec![(format!("{EMPTY}@state.local:$account"), Value::None)],
        ..scope()
    };
    let root = expand(&playground(), "playground", &no_account);
    assert_eq!(
        property(&node(&root, &format!("{EMPTY}/session-status/message")), "content.text.value"),
        Some(text("Open a project from your account."))
    );
}

/// 08 §8.2 item 1: the playground screen, opened with its own document in
/// its state, has every value its expressions, instances and `each` lines
/// give, and no diagnostic.
#[test]
fn the_playground_screen_expands() {
    let root = expand(&playground(), "playground", &opened());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    assert_eq!(field(&root, "source"), text(PLAYGROUND));
    assert_eq!(field(&root, "template"), Value::None);
    // The toolbar's `tool-button` instance.
    let select = node(&root, &editor_path(EDITOR, "stage/toolbar/.select"));
    assert_eq!(field(&select, "template"), text("tool-button"));
    assert_eq!(
        property(&node(&root, &editor_path(EDITOR, "stage/toolbar/.select/.label")), "content.text.value"),
        Some(text("Select"))
    );
    assert_eq!(property(&select, "accessibility.state.pressed"), Some(Value::Boolean(true)));
    // Authoring pages and reusable definitions have separate lists; the
    // explicitly selected shared editor definition is open.
    let pages = copies(&root, &editor_path(EDITOR, "sidebar/pages-panel/page["));
    let names: Vec<Value> = pages.iter().map(|n| node(&root, &format!("{}/.body/name", id(n)))).collect();
    let labels: Vec<Option<Value>> = names.iter().map(|n| property(n, "accessibility.label")).collect();
    assert_eq!(labels, ["demo", "login", "playground", "projects"].map(|name| Some(text(name))));
    assert_eq!(field(&pages[0], "source"), text(&format!("{WORKSPACE}/sidebar/pages-panel/page")));
    assert_eq!(field(&names[0], "source"), text("templates/page-item.dsn#page-item/body/name"));
    for name in &names {
        assert_eq!(property(name, "accessibility.state.current"), Some(Value::Boolean(false)));
    }
    let templates = copies(&root, &editor_path(EDITOR, "sidebar/templates-panel/template["));
    assert_eq!(templates.len(), 17);
    for template in templates {
        let name = node(&root, &format!("{}/.body/name", id(&template)));
        assert_eq!(
            property(&name, "accessibility.state.current"),
            Some(Value::Boolean(id(&template).ends_with("[\"editor-workspace\"]")))
        );
    }
    // Nothing is selected: the Properties panel is not mounted and has
    // neither properties nor children.
    let panel = node(&root, &editor_path(EDITOR, "properties-panel"));
    assert_eq!(field(&panel, "mounted"), Value::Boolean(false));
    assert!(children(&panel).is_empty());
    assert_eq!(field(&panel, "properties"), Value::record(Record::new()));
    // The board draws the shared editor definition from a nested
    // `expand` for each of its examples: each id is that canvas's root,
    // with the width and height authored in the example's arguments.
    let boards = copies(&root, &editor_path(EDITOR, "stage/workspace/board["));
    let ids: Vec<Option<Value>> = boards.iter().map(|b| property(b, "identity.id")).collect();
    assert_eq!(
        ids,
        [Some(text(&format!("{WORKSPACE}[empty]"))), Some(text(&format!("{WORKSPACE}[in-use]")))]
    );
    for board in &boards {
        assert_eq!(field(board, "template"), text("node-view"));
        assert_eq!(property(board, "geometry.size.width"), Some(Value::Number(1440.0)));
        assert_eq!(property(board, "geometry.size.height"), Some(Value::Number(900.0)));
    }
    // Groups open into their leaves.
    let sidebar = node(&root, &editor_path(EDITOR, "sidebar/pages-panel"));
    assert_eq!(property(&sidebar, "layout.distribution.padding.start"), Some(Value::Number(8.0)));
    assert_eq!(property(&sidebar, "layout.distribution.padding"), None);
}

/// 08 §8.2 item 1, 03 §6: each template opens alone, from its main
/// example, whose name is its root's step (08 §6.2 item 2).
#[test]
fn each_playground_template_expands_from_its_example() {
    let document = playground();
    for (template, step, child, path, value) in [
        ("page-item", "[page]", Some("body/name/label"), "input.value", text("home")),
        ("layer-row", "[thing]", Some("name"), "input.value", text("sidebar")),
        ("property-row", "[written]", Some("name"), "content.text.value", text("appearance.fill.color")),
        ("properties-panel", "[selected]", Some("title"), "content.text.value", text("Properties")),
        ("tool-button", "[inactive]", Some("label"), "content.text.value", text("Button")),
        ("node-view", "", None, "identity.id", text("example")),
    ] {
        let root = expand(&document, template, &scope());
        assert_eq!(every_diagnostic(&root), Vec::<String>::new(), "{template}");
        let identity = format!("templates/{template}.dsn#{template}{step}");
        assert_eq!(id(&root), identity);
        assert_eq!(field(&root, "mounted"), Value::Boolean(true), "{template}");
        let at = match child {
            Some(child) => node(&root, &format!("{identity}/{child}")),
            None => root.clone(),
        };
        assert_eq!(property(&at, path), Some(value), "{template}");
    }
    let view = expand(&document, "node-view", &scope());
    assert_eq!(property(&view, "geometry.size.width"), Some(Value::Number(100.0)));
    assert_eq!(
        property(&view, "appearance.fill.color"),
        Some(Value::Color(crate::value::Color { r: 0xD9, g: 0xD9, b: 0xD9, a: 255 }))
    );
}

/// 03 §6, 08 §9.5: every page of the playground names the states a
/// designer needs to see as examples, in this order, and each one draws
/// without a diagnostic. The node-view keeps its one unnamed example: its
/// recursive instance draws each node once.
#[test]
fn every_playground_page_draws_each_of_its_examples() {
    let document = playground();
    for (page, names) in [
        ("layer-row", &["thing", "selected", "nested", "instance", "undrawn", "collapsed", "expanded"][..]),
        ("node-view", &[][..]),
        ("example-editor", &["parameters", "hover"][..]),
        ("page-item", &["page", "current", "deleting"][..]),
        ("playground", &["empty", "in-use"][..]),
        ("editor-workspace", &["empty", "in-use"][..]),
        ("properties-panel", &["selected"][..]),
        ("property-group", &["closed", "open"][..]),
        (
            "property-row",
            &[
                "written",
                "empty",
                "read-only",
                "invalid",
                "refused",
                "name",
                "key",
                "boolean",
                "options",
                "options-hover",
                "color",
                "color-empty",
            ][..],
        ),
        (
            "selection-mark",
            &["frame", "hover", "point", "template", "instance", "instance-child", "instance-child-hover"][..],
        ),
        ("tool-button", &["inactive", "active", "disabled"][..]),
        ("toolbar", &["select", "add", "deletable"][..]),
    ] {
        let (examples, _) = crate::runtime::canvas::examples(&document, &target(&document, page)).unwrap();
        let expected: Vec<Value> = if names.is_empty() {
            vec![Value::None]
        } else {
            names.iter().map(|n| Value::symbol(n)).collect()
        };
        assert_eq!(examples, Value::list(expected), "{page}");
        for name in names {
            let root = expand(&document, page, &Scope { example: Some(name), ..scope() });
            assert_eq!(every_diagnostic(&root), Vec::<String>::new(), "{page}[{name}]");
            assert!(id(&root).ends_with(&format!("#{page}[{name}]")), "{}", id(&root));
        }
    }
}

/// 03 §6 item 5: the property-row page shows what the editor says, not
/// made-up text. `invalid` holds its text and the first error `check-value`
/// gives for it; `refused` holds its text and the reason `run-command`
/// gives for it on a thing that is not a template file's root, as the
/// playground shows it (its first diagnostic's message). Both show it in
/// red under a red field.
#[test]
fn the_property_row_examples_hold_the_editors_own_messages() {
    let document = playground();
    let checked = crate::check::check_value("appearance.fill.color", "#0D99FZ");
    let error = checked.diagnostics.iter().find(|d| d.is_error()).unwrap().message.clone();
    let command = record(&[
        ("op", Value::symbol("set")),
        ("target", text(&format!("{WORKSPACE}/sidebar@structure.template"))),
        ("value", Value::Boolean(true)),
    ]);
    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
    assert_ne!(field(&done, "refusal"), Value::None);
    let refusal = field(&items(&field(&done, "diagnostics"))[0], "message");
    let red = Value::Color(crate::value::Color { r: 0xF2, g: 0x48, b: 0x22, a: 255 });
    for (name, shown, message) in [("invalid", "#0D99FZ", text(&error)), ("refused", "true", refusal)] {
        let root = expand(&document, "property-row", &Scope { example: Some(name), ..scope() });
        let at =
            |child: &str| node(&root, &format!("templates/property-row.dsn#property-row[{name}]/{child}"));
        assert_eq!(property(&at("field/text"), "input.value"), Some(text(shown)), "{name}");
        assert_eq!(property(&at("field"), "appearance.border.color"), Some(red.clone()), "{name}");
        assert_eq!(field(&at("error"), "mounted"), Value::Boolean(true), "{name}");
        assert_eq!(property(&at("error"), "content.text.value"), Some(message), "{name}");
    }
}

/// 03 §6: the tool-button page shows a disabled button as the toolbar's
/// Delete is with nothing to delete: not enabled, and its text muted,
/// beside the dark text of an enabled one.
#[test]
fn the_disabled_tool_button_example_is_muted() {
    let document = playground();
    let color = |r: u8, g: u8, b: u8| Value::Color(crate::value::Color { r, g, b, a: 255 });
    for (name, label, enabled, fill) in [
        ("inactive", "Button", true, color(0x1E, 0x1E, 0x1E)),
        ("active", "Button", true, color(0xFF, 0xFF, 0xFF)),
        ("disabled", "Button", false, color(0xB3, 0xB3, 0xB3)),
    ] {
        let root = expand(&document, "tool-button", &Scope { example: Some(name), ..scope() });
        let text_node = node(&root, &format!("{}/label", id(&root)));
        assert_eq!(property(&text_node, "content.text.value"), Some(text(label)), "{name}");
        assert_eq!(property(&root, "existence.enabled"), Some(Value::Boolean(enabled)), "{name}");
        assert_eq!(property(&text_node, "content.text.fill"), Some(fill), "{name}");
    }
}

/// 03 §6: the properties-panel page draws its one example, `selected`: the
/// title, the Name row with the thing's name, then its rows in order, each
/// a property-row showing its text; the refused row shows the reason
/// `run-command` gives for making a thing that is not a template file's
/// root a template, in red under a red field, and no other row shows one.
#[test]
fn the_properties_panel_example_shows_a_selected_things_rows() {
    let document = playground();
    let command = record(&[
        ("op", Value::symbol("set")),
        ("target", text(&format!("{WORKSPACE}/sidebar@structure.template"))),
        ("value", Value::Boolean(true)),
    ]);
    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
    let refusal = field(&items(&field(&done, "diagnostics"))[0], "message");
    let root = expand(&document, "properties-panel", &Scope { example: Some("selected"), ..scope() });
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    let panel = "templates/properties-panel.dsn#properties-panel[selected]";
    assert_eq!(property(&root, "geometry.size.width"), Some(Value::Number(320.0)));
    let name = node(&root, &format!("{panel}/name/.field/text"));
    assert_eq!(property(&name, "input.value"), Some(text("featured")));
    let groups = copies(&root, &format!("{panel}/group["));
    assert_eq!(
        groups.iter().map(id).collect::<Vec<_>>(),
        [
            format!("{panel}/group[\"arguments\"]"),
            format!("{panel}/group[\"geometry\"]"),
            format!("{panel}/group[\"appearance\"]"),
            format!("{panel}/group[\"events\"]"),
            format!("{panel}/group[\"structure\"]"),
        ]
    );
    let mut rows = Vec::new();
    for group in &groups {
        let expanded = id(group).ends_with("[\"arguments\"]") || id(group).ends_with("[\"structure\"]");
        assert_eq!(
            property(&node(&root, &format!("{}/.header", id(group))), "accessibility.state.expanded"),
            Some(Value::Boolean(expanded))
        );
        rows.extend(
            copies(&root, &format!("{}/.row[", id(group)))
                .into_iter()
                .filter(|r| property(r, "existence.visible") == Some(Value::Boolean(true))),
        );
    }
    let labels: Vec<Option<Value>> = rows
        .iter()
        .map(|r| property(&node(&root, &format!("{}/.name", id(r))), "content.text.value"))
        .collect();
    let expected = ["title", "structure.template", "structure.instance"];
    assert_eq!(labels, expected.map(|l| Some(text(l))));
    let shown: Vec<Option<Value>> = rows
        .iter()
        .map(|r| property(&node(&root, &format!("{}/.field/text", id(r))), "input.value"))
        .collect();
    let values = ["\"Featured\"", "true", "card"];
    assert_eq!(shown, values.map(|v| Some(text(v))));
    let red = Value::Color(crate::value::Color { r: 0xF2, g: 0x48, b: 0x22, a: 255 });
    for row in &rows {
        let refused = id(row).ends_with("[\"structure.template\"]");
        let error = node(&root, &format!("{}/.error", id(row)));
        assert_eq!(field(&error, "mounted"), Value::Boolean(refused), "{}", id(row));
        let border = property(&node(&root, &format!("{}/.field", id(row))), "appearance.border.color");
        assert_eq!(border == Some(red.clone()), refused, "{}", id(row));
        if refused {
            assert_eq!(property(&error, "content.text.value"), Some(refusal.clone()));
        }
    }
}

/// 08 §6.2, §9.2: node ids are the runtime identities the engine gives the
/// same things when it runs the package, the drawn root's example step
/// aside. The running app explicitly chooses its package through Open
/// project, which a canvas never does; given that document in its state, the canvas
/// mounts the same things, down to the editor its board draws once for
/// each example.
#[test]
fn node_ids_are_the_runtime_identities() {
    let mut h = super::playground::launch();
    let owner = h.rt.root().expect("the active Editor destination");
    assert_eq!(h.rt.identity(owner).as_deref(), Some("screens/playground.dsn#playground"));
    let under_owner = |mut thing| loop {
        if thing == owner {
            return true;
        }
        let Some(parent) = h.rt.parent(thing) else { return false };
        thing = parent;
    };
    let things = h.rt.things();
    assert!(
        things.iter().any(|thing| {
            thing.parent.is_none()
                && thing.identity.as_ref() == "screens/projects.dsn#projects"
                && !under_owner(thing.thing)
        }),
        "the project list remains mounted below the Editor"
    );
    let running: Vec<String> = things
        .iter()
        .filter(|thing| under_owner(thing.thing))
        .map(|thing| thing.identity.to_string())
        .collect();
    let mut preview = opened();
    preview.states.push((format!("{EDITOR}@state.local:$cloud"), h.state(owner, "cloud")));
    let root = expand(&playground(), "playground", &preview);
    let mounted: Vec<String> =
        all(&root).iter().filter(|n| field(n, "mounted") == Value::Boolean(true)).map(id).collect();
    let stepless: Vec<String> = mounted
        .iter()
        .map(|id| format!("screens/playground.dsn#playground{}", id.strip_prefix(EDITOR).unwrap()))
        .collect();
    assert_eq!(stepless, running);
    // Each of the board's copies draws the root of one example and a thing
    // under it each other mounted node of that example as a canvas opens
    // it.
    for example in ["empty", "in-use"] {
        let key = format!("[\"templates%2Feditor-workspace.dsn%23editor-workspace%5B{example}%5D\"]");
        let board = format!("{}{key}/", editor_path(EDITOR, "stage/workspace/board"));
        let drawn = mounted.iter().filter(|id| id.starts_with(&board)).count();
        let page = expand(&playground(), "editor-workspace", &Scope { example: Some(example), ..scope() });
        let nodes = all(&page).iter().filter(|n| field(n, "mounted") == Value::Boolean(true)).count();
        assert_eq!(drawn + 1, nodes, "{example}");
    }
}

#[test]
fn borrowed_canvas_enumeration_keeps_every_occurrence_without_traversal_copies() {
    use crate::runtime::canvas::{take_tree_clones, with_owned_tree};

    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  uses\n    ui: \"acme/ui@1.0.0\"\n",
        ),
        (
            "pages/home.dsn",
            r#"page home

thing home
  content.text.value: "{$rootIndex} {$stamp} {$seen}"
  existence.mounted: $rootIndex != 3
  state.local: { $stamp: text = uid(), $seen: number = 0 }
  lifecycle.mount: set $seen = 1
  structure.each: range(0, 64) as $rootIndex key "root/{$rootIndex}]"

  thing row
    label: "{$rootIndex}:{$childIndex}"
    existence.mounted: $childIndex != 5
    structure.instance: ui::badge
    structure.each: range(0, 8) as $childIndex key "cell/[{$childIndex}]"
"#,
        ),
        ("packages/ui/package.dsn", "desen 1\n\npackage acme/ui\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        (
            "packages/ui/templates/badge.dsn",
            r#"thing badge
  content.text.value: $label
  state.local: { $zero: number = 0 }
  structure.template: true
  structure.parameters: { $label: text }

  thing first
    content.text.value: "{1 / $zero}"

  thing second
    geometry.size.width: 1 / $zero
"#,
        ),
    ];
    let files =
        files.into_iter().map(|(path, text)| (path.to_string(), Content::Text(Rc::from(text)))).collect();
    let folder = crate::syntax::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    let document = package_value(&folder);
    let written = crate::eval::package_map::written_value(&document).unwrap();
    assert_eq!(crate::check::check_package(&written.package), Vec::new());
    let draw = || {
        crate::runtime::canvas::expand(&document, "pages/home.dsn#home", &scope().value(), None, None)
            .unwrap()
    };
    let cold = draw();
    assert!(cold.1 > 0);
    take_tree_clones();
    let actual = draw();
    let borrowed_clones = take_tree_clones();
    let reference = with_owned_tree(draw);
    let owned_clones = take_tree_clones();
    assert_eq!(actual, reference, "every value, diagnostic, byte cost and environment read");
    assert_eq!(format!("{:?}", actual.0), format!("{:?}", reference.0), "record and diagnostic order");
    assert_eq!(actual.0, cold.0);
    assert_eq!(actual.1, 0);

    let roots = items(&actual.0);
    assert_eq!(roots.len(), 64);
    let mut rng = crate::base::rng::SplitMix64::new(7);
    let mut expected_ids = Vec::new();
    let mut expected_diagnostics = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        let root_id = format!("pages/home.dsn#home[\"root%2F{i}%5D\"]");
        assert_eq!(id(root), root_id);
        expected_ids.push(root_id.clone());
        assert_eq!(field(root, "mounted"), Value::Boolean(i != 3));
        assert!(diagnostics(root).is_empty());
        let rows = children(root);
        if i == 3 {
            assert!(rows.is_empty());
            assert_eq!(field(root, "properties"), map::<&str>(&[]));
            continue;
        }
        let stamp = rng.next_uid();
        assert_eq!(property(root, "content.text.value"), Some(text(&format!("{i} {stamp} 0"))));
        assert_eq!(rows.len(), 8);
        for (j, row) in rows.iter().enumerate() {
            let row_id = format!("{root_id}/row[\"cell%2F%5B{j}%5D\"]");
            assert_eq!(id(row), row_id);
            expected_ids.push(row_id.clone());
            assert_eq!(field(row, "source"), text("pages/home.dsn#home/row"));
            assert_eq!(field(row, "template"), text("ui::badge"));
            assert_eq!(field(row, "mounted"), Value::Boolean(j != 5));
            assert!(diagnostics(row).is_empty());
            let descendants = children(row);
            if j == 5 {
                assert!(descendants.is_empty());
                assert_eq!(field(row, "properties"), map::<&str>(&[]));
                continue;
            }
            assert_eq!(property(row, "content.text.value"), Some(text(&format!("{i}:{j}"))));
            assert_eq!(descendants.len(), 2);
            for (name, descendant) in ["first", "second"].into_iter().zip(descendants) {
                let descendant_id = format!("{row_id}/.{name}");
                assert_eq!(id(&descendant), descendant_id);
                expected_ids.push(descendant_id.clone());
                assert_eq!(field(&descendant, "source"), text("packages/ui/templates/badge.dsn"));
                let codes = diagnostics(&descendant);
                assert_eq!(codes.len(), 1, "{codes:?}");
                assert!(codes[0].starts_with("R7004:"), "{codes:?}");
                expected_diagnostics.push(format!("{descendant_id} {}", codes[0]));
            }
        }
    }
    let actual_ids: Vec<_> = roots.iter().flat_map(all).map(|node| id(&node)).collect();
    assert_eq!(actual_ids, expected_ids, "every root and child occurrence in pre-order");
    let actual_diagnostics: Vec<_> = roots.iter().flat_map(every_diagnostic).collect();
    assert_eq!(actual_diagnostics, expected_diagnostics, "diagnostic owners and order");
    assert_eq!(actual_ids.len(), 64 + 63 * (8 + 7 * 2));
    assert_eq!(owned_clones, [64 * 65 + 63 * (8 * 9 + 7 * 4), 63 * 8, 63 * (1 + 7 * 2)]);
    assert_eq!(borrowed_clones, [0; 3], "no copied sibling IDs, parameter IDs or child slot IDs");
}

/// The same document, root and scope give the same node; the second call
/// compiles nothing (05 §14.8 item 1).
#[test]
fn expand_is_pure_and_caches_what_it_compiled() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"cached\"\n")]);
    let first = crate::runtime::expand(&document, "pages/home.dsn#home", &scope().value()).unwrap();
    let second = crate::runtime::expand(&document, "pages/home.dsn#home", &scope().value()).unwrap();
    assert_eq!(first.0, second.0);
    assert!(first.1 > 0);
    assert_eq!(second.1, 0);
}

#[test]
fn copied_canvas_inputs_skip_printing() {
    let source = "thing home\n  geometry.size.width: self.responsive.viewport.width\n  content.text.value: format-json([{ outer: { first: 1, second: 2 } }])\n";
    let document = texts(&[("screens/home.dsn", source)]);
    let copied = texts(&[("screens/home.dsn", source)]);
    let root = "pages/home.dsn#home";
    let environment = crate::runtime::globals::default_environment();
    let draw = |document: &Value| {
        crate::runtime::canvas::expand(document, root, &scope().value(), Some(&environment), None).unwrap()
    };
    let before = crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get);
    let first = draw(&document);
    let printed = crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get);
    assert_eq!(printed, before + 1);
    let written = crate::eval::package_map::written_value(&document).unwrap();
    let bytes: u64 = crate::syntax::lines::print_package(&written.package)
        .unwrap()
        .files
        .iter()
        .map(|(_, text)| text.len() as u64)
        .sum();
    assert_eq!(first.1, bytes);
    let second = draw(&copied);
    assert_eq!(first.0, second.0);
    assert_eq!(first.2, second.2);
    assert_eq!(second.2, ["responsive.viewport.width"]);
    assert_eq!(second.1, 0);
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed);
    assert_eq!(crate::runtime::examples(&document, root).unwrap(), (Value::list(vec![Value::None]), 0));
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed);

    let mut resized = environment.clone();
    resized.viewport.width += 10.0;
    let resized =
        crate::runtime::canvas::expand(&copied, root, &scope().value(), Some(&resized), None).unwrap();
    assert_eq!(resized.1, 0);
    assert_eq!(resized.2, second.2);
    assert_eq!(
        property(&items(&resized.0).remove(0), "geometry.size.width"),
        Some(Value::Number(environment.viewport.width + 10.0))
    );
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed);

    let Value::Record(record) = &document else { panic!("a record") };
    let mut invalid = (**record).clone();
    invalid.insert(Rc::from("language"), Value::Length { px: 1.0, pct: 0.0 });
    let invalid = Value::record(invalid);
    assert_eq!(invalid, document, "language equality permits zero-percent lengths");
    assert_eq!(crate::runtime::expand(&invalid, root, &scope().value()).unwrap_err().code, "R7006");
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed);

    let reordered = texts(&[(
        "screens/home.dsn",
        "thing home\n  geometry.size.width: self.responsive.viewport.width\n  content.text.value: format-json([{ outer: { second: 2, first: 1 } }])\n",
    )]);
    assert_eq!(document, reordered, "language equality ignores plain record order");
    let changed = draw(&reordered);
    assert!(changed.1 > 0);
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed + 1);
    let first = items(&first.0).remove(0);
    let changed = items(&changed.0).remove(0);
    assert_eq!(
        property(&first, "content.text.value"),
        Some(text("[{\"outer\":{\"first\":1,\"second\":2}}]"))
    );
    assert_eq!(
        property(&changed, "content.text.value"),
        Some(text("[{\"outer\":{\"second\":2,\"first\":1}}]"))
    );
    assert_eq!(every_diagnostic(&first), Vec::<String>::new());
    assert_eq!(every_diagnostic(&changed), Vec::<String>::new());

    let edited = texts(&[(
        "screens/home.dsn",
        "thing home\n  geometry.size.width: self.responsive.viewport.width\n  content.text.value: format-json([{ outer: { first: 7, second: 2 } }])\n",
    )]);
    let changed = draw(&edited);
    assert!(changed.1 > 0);
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), printed + 2);
    assert_eq!(
        property(&items(&changed.0).remove(0), "content.text.value"),
        Some(text("[{\"outer\":{\"first\":7,\"second\":2}}]"))
    );

    // Unknown fields are ignored by document conversion. Their depth must
    // not introduce an unbounded equality walk in the new cache lookup.
    let plain = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"bounded raw input\"\n")]);
    let raw = || {
        let mut extra = Value::None;
        for _ in 0..=crate::eval::limits::VALUE_NESTING {
            extra = Value::list(vec![extra]);
        }
        let Value::Record(record) = &plain else { panic!("a record") };
        let mut record = (**record).clone();
        record.insert(Rc::from("extra"), extra);
        Value::record(record)
    };
    let deep = raw();
    let copied = raw();
    assert!(crate::syntax::normal::depth_exceeds(&deep, crate::eval::limits::VALUE_NESTING));
    let before = crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get);
    let first = draw(&deep);
    let second = draw(&copied);
    assert_eq!(first.0, second.0);
    assert_eq!(first.2, second.2);
    assert!(first.1 > 0);
    assert_eq!(second.1, 0);
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), before + 2);
    assert_eq!(every_diagnostic(&items(&second.0).remove(0)), Vec::<String>::new());
}

#[test]
fn checked_canvas_inputs_reuse_canonical_files() {
    let clean = texts(&[(
        "screens/home.dsn",
        "thing home // canonical prefix\n  state.local: { $n: any = 5 }\n  geometry.size.width: self.responsive.viewport.width\n  content.text.value: \"{($n ?? 7) + 1} {format-json([{ beta: 2, alpha: 1 }])}\"\n  identity.tags: [prefix-proof]\n",
    )]);
    let Value::Record(original) = &clean else { panic!("document") };
    let mut package = crate::eval::package_map::written_value(&clean).unwrap().package;
    let tree = package.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.root.0 as usize;
    for (key, member) in &mut tree.things[root].properties {
        if key == "identity.tags" {
            member.value =
                Value::expr(crate::syntax::node::Node::List { items: vec![Value::symbol("prefix-proof")] });
        }
    }
    let nonnormal = crate::eval::package_map::with_package(original, &package);
    let faulty = texts(&[(
        "screens/home.dsn",
        "thing home // faulty canonical prefix\n  content.text.value: \"kept prefix\"\n  geometry.size.width: \"wide\"\n",
    )]);
    let reordered = texts(&[(
        "screens/home.dsn",
        "thing home // canonical prefix\n  state.local: { $n: any = 5 }\n  geometry.size.width: self.responsive.viewport.width\n  content.text.value: \"{($n ?? 7) + 1} {format-json([{ alpha: 1, beta: 2 }])}\"\n  identity.tags: [prefix-proof]\n",
    )]);
    assert_eq!(clean, reordered, "plain record equality omits source order");
    let environment = globals::default_environment();
    let draw = |document: &Value| {
        crate::runtime::canvas::expand(
            document,
            "pages/home.dsn#home",
            &scope().value(),
            Some(&environment),
            None,
        )
        .unwrap()
    };
    let mut work = Vec::new();
    for (case, document) in [clean, nonnormal, faulty, reordered].iter().enumerate() {
        crate::check::clear_cache();
        let reference = draw(document);
        assert!(reference.1 > 0);
        let written = crate::eval::package_map::written_value(document).unwrap();
        let printed = crate::syntax::lines::print_package(&written.package).unwrap();
        let bytes: u64 = printed.files.iter().map(|(_, text)| text.len() as u64).sum();
        assert_eq!(reference.1, bytes);
        // More than eight other documents remove the compiled reference.
        for index in 0..9 {
            let source = format!("thing home\n  content.text.value: \"prefix eviction {case}/{index}\"\n");
            draw(&texts(&[("screens/home.dsn", &source)]));
        }
        crate::check::clear_cache();
        let checked = crate::check::checked(&written.package);
        assert_eq!(&*checked.0, crate::check::check_package(&written.package).as_slice());
        assert_eq!(checked.1, Some(bytes));
        let before = crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get);
        let actual = draw(document);
        assert_eq!(actual, reference, "same public values, diagnostics, byte cost and environment reads");

        // A different raw record with the same written document reaches the
        // digest lookup. The prefix from FileDocs must equal the original hash.
        let Value::Record(record) = document else { panic!("document") };
        let mut copied = (**record).clone();
        copied.insert(Rc::from("ignored-prefix-proof"), Value::Boolean(true));
        let repeated = draw(&Value::record(copied));
        assert_eq!(repeated.0, actual.0);
        assert_eq!(repeated.2, actual.2);
        assert_eq!(repeated.1, 0, "the canonical prefix reaches the same compiled digest");
        work.push(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get) - before);
    }
    // All public output/hash/byte oracles run before the actual print bound.
    assert_eq!(work, [0, 0, 0, 0], "an existing check already prepared canonical files");
}

#[test]
fn canvas_cache_keeps_dependency_inputs() {
    fn replace(input: &Value, name: &str, value: Value) -> Value {
        let Value::Record(record) = input else { panic!("a record") };
        let mut record = (**record).clone();
        record.insert(Rc::from(name), value);
        Value::record(record)
    }
    fn vendored_input(label: &str) -> Value {
        let template =
            format!("thing badge\n  structure.template: true\n  content.text.value: \"{label}\"\n");
        let files = [
            (
                "package.dsn",
                "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@1.0.0\"\n",
            ),
            (
                "screens/home.dsn",
                "thing home\n  content.text.value: \"dependency cache\"\n\n  thing badge\n    structure.instance: ui::badge\n",
            ),
            (
                "packages/ui/package.dsn",
                "desen 1\n\npackage acme/ui\n  version: \"1.0.0\"\n  engine: \"1.0\"\n",
            ),
            ("packages/ui/templates/badge.dsn", template.as_str()),
        ]
        .into_iter()
        .map(|(path, text)| (path.to_string(), Content::Text(Rc::from(text))))
        .collect();
        let folder = crate::syntax::read_folder(files, &[]);
        assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
        let document = package_value(&folder);
        let dependencies = field(&document, "dependencies");
        let ui = field(&dependencies, "ui");
        let files = replace(
            &field(&ui, "files"),
            "templates/badge.dsn",
            Value::File(crate::value::FileRef::new("badge.dsn", "text/plain", template.into_bytes())),
        );
        replace(&document, "dependencies", replace(&dependencies, "ui", replace(&ui, "files", files)))
    }
    let document = vendored_input("before");
    let copied = replace(&document, "language", field(&document, "language"));
    let root = "pages/home.dsn#home";
    let draw = |document: &Value| {
        crate::runtime::canvas::expand(document, root, &scope().value(), None, None).unwrap()
    };
    let before = crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get);
    let first = draw(&document);
    assert!(first.1 > 0);
    let second = draw(&copied);
    assert_eq!(first.0, second.0);
    assert_eq!(first.2, second.2);
    assert_eq!(second.1, 0);
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), before + 1);

    // Rebuild the check's canonical prefix from FileDocs rather than the
    // canvas printer, then require an identical digest with vendored bytes.
    crate::check::clear_cache();
    let written = crate::eval::package_map::written_value(&document).unwrap();
    let checked = crate::check::checked(&written.package);
    assert_eq!(checked.1, Some(first.1));
    assert_eq!(&*checked.0, crate::check::check_package(&written.package).as_slice());
    let copied = replace(&copied, "ignored-prefix-proof", Value::Boolean(true));
    let repeated = draw(&copied);
    assert_eq!(repeated.0, first.0);
    assert_eq!(repeated.2, first.2);
    assert_eq!(repeated.1, 0, "same canonical prefix plus exact vendored bytes");

    let changed = vendored_input("after");
    let old_file =
        field(&field(&field(&field(&document, "dependencies"), "ui"), "files"), "templates/badge.dsn");
    let new_file =
        field(&field(&field(&field(&changed, "dependencies"), "ui"), "files"), "templates/badge.dsn");
    let (Value::File(a), Value::File(b)) = (old_file, new_file) else { panic!("vendor files") };
    assert_eq!(a.name(), b.name());
    assert_eq!(a.mime_type(), b.mime_type());
    assert_ne!(a.bytes(), b.bytes());
    let changed = draw(&changed);
    assert_eq!(changed.1, first.1, "a dependency miss counts the same root's canonical bytes");
    let first = items(&first.0).remove(0);
    let changed = items(&changed.0).remove(0);
    let badge = "pages/home.dsn#home/badge";
    assert_eq!(property(&node(&first, badge), "content.text.value"), Some(text("before")));
    assert_eq!(property(&node(&changed, badge), "content.text.value"), Some(text("after")));
    assert_eq!(every_diagnostic(&first), Vec::<String>::new());
    assert_eq!(every_diagnostic(&changed), Vec::<String>::new());
    assert_eq!(crate::runtime::canvas::COMPILE_PRINTS.with(std::cell::Cell::get), before + 1);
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

const SOURCED: &[(&str, &str)] = &[
    (
        "contract.dsn",
        "type Item key id\n  id: text\n  name: text\n\ndata items(folder: text): list<Item>\n\ndata pages(): list<Item>\n",
    ),
    (
        "samples/items.dsn",
        "sample items\n  value: [{ id: \"a\", name: $arguments.folder }]\n  delay: 300ms\n  error: { kind: network, message: \"Offline\" }\n",
    ),
    (
        "samples/pages.dsn",
        "sample pages\n  pages: [[{ id: \"p1\", name: \"first\" }], [{ id: \"p2\", name: \"second\" }]]\n",
    ),
    (
        "screens/home.dsn",
        "thing home\n  state.local: { $folder = \"inbox\" }\n  data.binding: { $items = items(folder: $folder), $pages = pages() }\n\n  \
         thing first\n    content.text.value: $items.value[0].name ?? \"none\"\n\n  \
         thing status\n    content.text.value: \"{$items.status}\"\n\n  \
         thing error\n    content.text.value: $items.error.message ?? \"no error\"\n\n  \
         thing page\n    content.text.value: $pages.value[0].name ?? \"none\"\n    \
         accessibility.label: \"{count($pages.value)}\"\n",
    ),
];

/// 08 §9.1 item 3, 04 §9: sample values read `$arguments`, a paginated
/// sample gives its first page, a forced `error` gives the sample's error,
/// and `scope.data` replaces the sample.
#[test]
fn sources_take_their_samples() {
    let document = texts(SOURCED);
    let root = expand(&document, "home", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    let value = |root: &Value, name: &str, path: &str| {
        property(&node(root, &format!("pages/home.dsn#home/{name}")), path)
    };
    assert_eq!(value(&root, "first", "content.text.value"), Some(text("inbox")));
    assert_eq!(value(&root, "status", "content.text.value"), Some(text("ready")));
    assert_eq!(value(&root, "error", "content.text.value"), Some(text("no error")));
    assert_eq!(value(&root, "page", "content.text.value"), Some(text("first")));
    assert_eq!(value(&root, "page", "accessibility.label"), Some(text("1")));
    // The argument follows the local state it reads.
    let states = Scope {
        states: vec![("pages/home.dsn#home@state.local:$folder".to_string(), text("sent"))],
        ..scope()
    };
    assert_eq!(value(&expand(&document, "home", &states), "first", "content.text.value"), Some(text("sent")));
    let failed = Scope { statuses: vec![("items", Value::symbol("error"))], ..scope() };
    let root = expand(&document, "home", &failed);
    assert_eq!(value(&root, "status", "content.text.value"), Some(text("error")));
    assert_eq!(value(&root, "error", "content.text.value"), Some(text("Offline")));
    let data = Scope { data: vec![("items", Value::list(Vec::new()))], ..scope() };
    let root = expand(&document, "home", &data);
    assert_eq!(value(&root, "first", "content.text.value"), Some(text("none")));
    assert_eq!(value(&root, "status", "content.text.value"), Some(text("empty")));
}

/// 08 §9.1 item 1: `scope.arguments` gives the root's parameters before
/// `structure.example`.
#[test]
fn scope_arguments_come_before_the_example() {
    let arguments = Scope { arguments: vec![("label", text("Drafts"))], ..scope() };
    let root = expand(&playground(), "page-item", &arguments);
    let name = node(&root, "templates/page-item.dsn#page-item[page]/body/name/label");
    assert_eq!(property(&name, "input.value"), Some(text("Drafts")));
}

/// A tab template with two named examples: `inactive`, the main one, and
/// `active`, which sets parameters, a state and readouts of its child.
const TAB: &str = "thing tab\n  content.text.value: $active ? \"{$label} *\" : $label\n  \
     state.local: { $open: boolean = false }\n  structure.template: true\n  \
     structure.parameters: { $label: text = \"Tab\", $active: boolean = false }\n  \
     structure.example: [\n    { name: inactive },\n    {\n      name: active,\n      \
     arguments: { active: true, label: \"Active\" },\n      \
     states: { \"tab@state.local:$open\": true },\n      \
     forced: { \"tab/mark\": { interaction.pointer.hovered: true, interaction.pointer.pressed: true } },\n    },\n  ]\n\n  \
     thing mark\n    content.text.value: join([$open ? \"open\" : \"shut\", \
     self.interaction.pointer.hovered ? \"hovered\" : \"rest\", \
     self.interaction.pointer.pressed ? \"pressed\" : \"up\"], \" \")\n";

fn tab() -> Value {
    texts(&[("templates/tab.dsn", TAB)])
}

/// 08 §9.1 item 1, §6.2 item 2: `scope.example` draws the named example.
/// Its name is the root's identity step, which every node under it
/// carries and `source` never does; its arguments give the parameters,
/// under `scope.arguments`.
#[test]
fn expand_draws_the_named_example_under_its_identity_step() {
    let document = tab();
    let active = Scope { example: Some("active"), ..scope() };
    let root = expand(&document, "tab", &active);
    assert_eq!(id(&root), "templates/tab.dsn#tab[active]");
    assert_eq!(field(&root, "source"), text("templates/tab.dsn#tab"));
    assert_eq!(property(&root, "content.text.value"), Some(text("Active *")));
    let mark = node(&root, "templates/tab.dsn#tab[active]/mark");
    assert_eq!(field(&mark, "source"), text("templates/tab.dsn#tab/mark"));
    assert!(every_diagnostic(&root).is_empty(), "{:?}", every_diagnostic(&root));
    let given = Scope { example: Some("active"), arguments: vec![("label", text("Given"))], ..scope() };
    assert_eq!(property(&expand(&document, "tab", &given), "content.text.value"), Some(text("Given *")));
}

/// 08 §9.1 item 1: `none` draws the main example, the first written, under
/// its name; its missing fields take the defaults.
#[test]
fn none_draws_the_main_example() {
    let root = expand(&tab(), "tab", &scope());
    assert_eq!(id(&root), "templates/tab.dsn#tab[inactive]");
    assert_eq!(property(&root, "content.text.value"), Some(text("Tab")));
    let mark = node(&root, "templates/tab.dsn#tab[inactive]/mark");
    assert_eq!(property(&mark, "content.text.value"), Some(text("shut rest up")));
}

/// 08 §9.1 item 1: the example's `states` and `forced` come under the
/// scope's own. Its paths become runtime identities under the drawn root;
/// a key the scope gives, in `forced` an (id, path) pair, wins.
#[test]
fn an_examples_states_and_forced_readouts_apply_under_the_scopes_own() {
    let document = tab();
    let active = Scope { example: Some("active"), ..scope() };
    let root = expand(&document, "tab", &active);
    let mark = node(&root, "templates/tab.dsn#tab[active]/mark");
    assert_eq!(property(&mark, "content.text.value"), Some(text("open hovered pressed")));
    // The scope's state and its (id, `pressed`) pair win; the example's
    // `hovered` for the same id stays.
    let overridden = Scope {
        example: Some("active"),
        states: vec![("templates/tab.dsn#tab[active]@state.local:$open".to_string(), Value::Boolean(false))],
        forced: vec![(
            "templates/tab.dsn#tab[active]/mark".to_string(),
            record(&[("interaction.pointer.pressed", Value::Boolean(false))]),
        )],
        ..scope()
    };
    let root = expand(&document, "tab", &overridden);
    let mark = node(&root, "templates/tab.dsn#tab[active]/mark");
    assert_eq!(property(&mark, "content.text.value"), Some(text("shut hovered up")));
    // The scope's keys name the drawn identities: one without the example
    // step names nothing drawn.
    let unstepped = Scope {
        example: Some("active"),
        states: vec![("templates/tab.dsn#tab@state.local:$open".to_string(), Value::Boolean(false))],
        ..scope()
    };
    let root = expand(&document, "tab", &unstepped);
    let mark = node(&root, "templates/tab.dsn#tab[active]/mark");
    assert_eq!(property(&mark, "content.text.value"), Some(text("open hovered pressed")));
}

/// 08 §9.1 item 1, 03 §6 items 4, 6: an example's `"*"` reaches every
/// drawn node, a copy's path reaches only that copy, a path that does not
/// start at the root names nothing, and a constant call is evaluated.
#[test]
fn an_examples_keys_reach_every_node_a_copy_or_nothing() {
    let document = texts(&[(
        "screens/list.dsn",
        "thing list\n  content.text.value: $at == none ? \"none\" : \"set\"\n  state.local: { $at: time? }\n  \
         structure.example: [\n    {\n      name: a,\n      \
         states: { \"list@state.local:$at\": time(\"2026-01-01T00:00:00Z\") },\n      \
         forced: {\n        \"*\": { interaction.pointer.hovered: true },\n        \
         \"list/row[\\\"x\\\"]\": { interaction.pointer.pressed: true },\n        \
         \"other/row[\\\"y\\\"]\": { interaction.pointer.pressed: true },\n      },\n    },\n  ]\n\n  \
         thing row\n    content.text.value: join([self.interaction.pointer.hovered ? \"hovered\" : \"rest\", \
         self.interaction.pointer.pressed ? \"pressed\" : \"up\"], \" \")\n    structure.each: [\"x\", \"y\"]\n",
    )]);
    let root = expand(&document, "list", &scope());
    assert_eq!(id(&root), "pages/list.dsn#list[a]");
    assert_eq!(property(&root, "content.text.value"), Some(text("set")));
    let row = |key: &str| {
        property(&node(&root, &format!("pages/list.dsn#list[a]/row[\"{key}\"]")), "content.text.value")
    };
    assert_eq!(row("x"), Some(text("hovered pressed")));
    assert_eq!(row("y"), Some(text("hovered up")));
}

/// 03 §6 items 6–7: D3806 example keys cannot reach an instance's private
/// template definitions or local states. The caller's explicit scope can.
#[test]
fn an_examples_invalid_private_keys_do_not_cross_template_boundaries() {
    let document = texts(&[
        (
            "pages/host.dsn",
            r#"page host

thing host
  structure.screen: true
  content.text.value: join([$root, self.interaction.pointer.pressed ? "pressed" : "up"], " ")
  state.local: { $root: text = "root" }
  structure.example: [
    {
      name: shown,
      states: {
        "host@state.local:$root": "given",
        "host/panel@state.local:$rootSecret": "leaked-root",
        "host/panel@state.local:$shared": "own-example",
        "host/panel/.caption@state.local:$captionSecret": "leaked-child",
        "host/own@state.local:$own": "own",
        "host/row[\"x\"]@state.local:$row": "x",
      },
      forced: {
        "*": { interaction.pointer.hovered: true },
        host: { interaction.pointer.pressed: true },
        "host/panel": { interaction.pointer.pressed: true },
        "host/panel/.caption": { interaction.pointer.pressed: true },
        "host/row[\"x\"]": { interaction.pointer.pressed: true },
        "host/missing": { interaction.pointer.pressed: true },
      },
    },
  ]

  thing panel
    state.local: { $shared: text = "own-default" }
    structure.instance: badge

    thing fill
      content.text.value: $shared
      structure.slot.fill: body

  thing own
    content.text.value: $own
    state.local: { $own: text = "default" }

  thing row
    content.text.value: join([$row, self.interaction.pointer.hovered ? "hovered" : "rest", self.interaction.pointer.pressed ? "pressed" : "up"], " ")
    state.local: { $row: text = "row" }
    structure.each: ["x", "y"]
"#,
        ),
        (
            "templates/badge.dsn",
            r#"thing badge
  content.text.value: join([$rootSecret, $shared, self.interaction.pointer.pressed ? "pressed" : "up"], " ")
  state.local: { $rootSecret: text = "template", $shared: text = "template-shared" }
  structure.template: true

  thing caption
    content.text.value: join([$captionSecret, self.interaction.pointer.hovered ? "hovered" : "rest", self.interaction.pointer.pressed ? "pressed" : "up"], " ")
    state.local: { $captionSecret: text = "caption" }

  thing body
    structure.slot: body
"#,
        ),
    ]);
    let drawn = "pages/host.dsn#host[shown]";
    let root = expand(&document, "host", &scope());
    let read =
        |root: &Value, path: &str| property(&node(root, &format!("{drawn}{path}")), "content.text.value");
    assert_eq!(read(&root, ""), Some(text("given pressed")));
    assert_eq!(read(&root, "/own"), Some(text("own")));
    assert_eq!(read(&root, "/panel/fill"), Some(text("own-example")));
    assert_eq!(read(&root, "/row[\"x\"]"), Some(text("x hovered pressed")));
    assert_eq!(read(&root, "/row[\"y\"]"), Some(text("row hovered up")));
    let diagnostics = every_diagnostic(&root);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:?}");
    assert!(diagnostics.iter().all(|d| d.contains("D3806:")), "{diagnostics:?}");
    assert_eq!(
        read(&root, "/panel"),
        Some(text("template template-shared pressed")),
        "private root states are ignored"
    );
    assert_eq!(
        read(&root, "/panel/.caption"),
        Some(text("caption hovered up")),
        "private child keys are ignored"
    );

    let explicit = Scope {
        states: vec![
            (format!("{drawn}/panel/.caption@state.local:$captionSecret"), text("scope")),
            (format!("{drawn}/panel@state.local:$shared"), text("scope-shared")),
        ],
        forced: vec![
            (
                format!("{drawn}/panel/.caption"),
                record(&[("interaction.pointer.pressed", Value::Boolean(true))]),
            ),
            (
                format!("{drawn}/row[\"x\"]"),
                record(&[("interaction.pointer.pressed", Value::Boolean(false))]),
            ),
        ],
        ..scope()
    };
    let root = expand(&document, "host", &explicit);
    assert_eq!(read(&root, "/panel"), Some(text("template scope-shared pressed")));
    assert_eq!(read(&root, "/panel/fill"), Some(text("scope-shared")));
    assert_eq!(read(&root, "/panel/.caption"), Some(text("scope hovered pressed")));
    assert_eq!(read(&root, "/row[\"x\"]"), Some(text("x hovered up")), "scope takes precedence");
}

/// 08 §9.1 item 1: a name the root has no example for fails the call.
#[test]
fn an_unknown_example_fails_with_r7005() {
    let named = Scope { example: Some("hovered"), ..scope() };
    let failed = crate::runtime::expand(&tab(), "templates/tab.dsn#tab", &named.value()).map_err(|e| e.code);
    assert_eq!(failed, Err("R7005"));
}

/// Pin. 08 §6.2 item 2: a record-form example, or none at all, adds no
/// step; the record gives the parameters.
#[test]
fn a_record_example_adds_no_identity_step() {
    let document = texts(&[
        (
            "templates/chip.dsn",
            "thing chip\n  content.text.value: $label\n  structure.template: true\n  \
             structure.parameters: { $label: text = \"Chip\" }\n  structure.example: { label: \"Record\" }\n",
        ),
        ("screens/home.dsn", "thing home\n"),
    ]);
    let root = expand(&document, "chip", &scope());
    assert_eq!(id(&root), "templates/chip.dsn#chip");
    assert_eq!(property(&root, "content.text.value"), Some(text("Record")));
    assert_eq!(id(&expand(&document, "home", &scope())), "pages/home.dsn#home");
}

/// 08 §11.1 item 1: a `structure.example` line with a check error is left
/// out whole: the root is drawn once, without examples, and a name finds
/// no example.
#[test]
fn an_example_line_with_a_check_error_is_ignored_whole() {
    let document = texts(&[(
        "templates/tab.dsn",
        "thing tab\n  content.text.value: $label\n  structure.template: true\n  \
         structure.parameters: { $label: text = \"Tab\" }\n  \
         structure.example: [{ name: a, arguments: { label: \"A\" } }, { name: a }]\n",
    )]);
    let root = expand(&document, "tab", &scope());
    assert_eq!(id(&root), "templates/tab.dsn#tab");
    assert_eq!(property(&root, "content.text.value"), Some(text("Tab")));
    assert!(diagnostics(&root).iter().any(|d| d.starts_with("D3805")), "{:?}", diagnostics(&root));
    let named = Scope { example: Some("a"), ..scope() };
    let failed =
        crate::runtime::expand(&document, "templates/tab.dsn#tab", &named.value()).map_err(|e| e.code);
    assert_eq!(failed, Err("R7005"));
}

/// 08 §9.1 item 1, 03 §6 item 9: a required parameter with no value leaves
/// the root without children, and check's D3804 is on the root.
#[test]
fn a_required_parameter_without_a_value_leaves_the_root_empty() {
    let document = texts(&[(
        "templates/card.dsn",
        "thing card\n  structure.template: true\n  structure.parameters: { $picture: file, $title: text = \"Card\" }\n  \
         content.text.value: $title\n\n  thing body\n    content.text.value: \"body\"\n",
    )]);
    let root = expand(&document, "card", &scope());
    assert!(children(&root).is_empty());
    assert!(diagnostics(&root).iter().any(|d| d.starts_with("D3804")), "{:?}", diagnostics(&root));
    // The default still gives `$title`.
    assert_eq!(property(&root, "content.text.value"), Some(text("Card")));
}

/// 08 §9.1 item 3: `scope.states` gives a local its value by runtime
/// identity; a Properties panel opens once something is selected.
#[test]
fn scope_states_give_locals_their_values() {
    let selected =
        record(&[("id", text(&format!("{WORKSPACE}/sidebar"))), ("canvas", Value::Boolean(false))]);
    let mut states = opened();
    states.states.extend([
        (format!("{EDITOR}/editor@state.local:$page"), text("templates/tool-button.dsn")),
        (format!("{EDITOR}/editor@state.local:$selection"), selected),
    ]);
    let root = expand(&playground(), "playground", &states);
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    let page =
        node(&root, &editor_path(EDITOR, "sidebar/templates-panel/template[\"tool-button\"]/.body/name"));
    assert_eq!(property(&page, "accessibility.state.current"), Some(Value::Boolean(true)));
    let board = node(
        &root,
        &editor_path(
            EDITOR,
            "stage/workspace/board[\"templates%2Ftool-button.dsn%23tool-button%5Binactive%5D\"]",
        ),
    );
    assert_eq!(property(&board, "accessibility.label"), Some(text("Button")));
    let panel = node(&root, &editor_path(EDITOR, "properties-panel"));
    assert_eq!(field(&panel, "mounted"), Value::Boolean(true));
    // One row per assignable entry of the engine's `data.schema`.
    let groups = copies(&root, &editor_path(EDITOR, "properties-panel/.group["));
    assert!(groups.len() > 10);
    let rows: Vec<_> = groups.iter().flat_map(|g| copies(&root, &format!("{}/.row[", id(g)))).collect();
    assert!(rows.len() > 100);
    // A value that does not fit the local's type is reported and the
    // default is used.
    let mut wrong = opened();
    wrong.states.push((format!("{EDITOR}/editor@state.local:$page"), Value::Number(3.0)));
    let root = expand(&playground(), "playground", &wrong);
    let editor = node(&root, &format!("{EDITOR}/editor"));
    assert!(diagnostics(&editor).iter().any(|d| d.starts_with("R7006")), "{:?}", diagnostics(&editor));
    let page = node(&root, &editor_path(EDITOR, "sidebar/pages-panel/page[\"login\"]/.body/name"));
    assert_eq!(property(&page, "accessibility.state.current"), Some(Value::Boolean(true)));
}

/// 08 §9.1 item 7, 07 §16 EMBED_DEPTH: an `expand` evaluated on a canvas
/// opens one canvas more. A page that draws itself nests EMBED_DEPTH
/// canvases; the next `expand` fails with R7213 and that canvas shows
/// nothing. A canvas reads no package files unless its scope forces them
/// (08 §9.1 item 3), so the outer scope forces the page's own files and
/// each canvas passes them on through the scope of the one it draws.
#[test]
fn canvases_nest_at_most_embed_depth_deep() {
    let home = "thing home\n  content.text.value: \"+{$inner}\"\n  accessibility.label: join($codes, \",\")\n  \
         state.derived: {\n    $canvas = expand(parse-package(self.data.package.files).document, \"pages/home.dsn#home\", \
         { environment: {}, modes: {}, arguments: {}, states: {}, data: {}, statuses: {}, \
         forced: { \"*\": { data.package.files: self.data.package.files } }, now: now(1s), seed: 0 }),\n    \
         $inner = $canvas[0].properties[\"content.text.value\"] ?? \"\",\n    \
         $codes = concat(map($canvas[0].diagnostics ?? [], $d -> $d.code), compact([$canvas[0].properties[\"accessibility.label\"]])),\n  }\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let files = map(&[("package.dsn", text(MANIFEST)), ("screens/home.dsn", text(home))]);
    let forced = || Scope {
        forced: vec![("*".to_string(), record(&[("data.package.files", files.clone())]))],
        ..scope()
    };
    let root = expand(&document, "home", &forced());
    // This canvas nests three more. The fourth's `expand` fails, so its text,
    // which reads the failed value, takes the schema default ""; each outer
    // canvas adds a "+".
    assert_eq!(property(&root, "content.text.value"), Some(text("+++")));
    let Some(Value::Text(codes)) = property(&root, "accessibility.label") else { panic!("{root:?}") };
    assert!(codes.contains("R7213"), "{codes}");
    // The limit counts the canvases running now: the next call starts over.
    assert_eq!(property(&expand(&document, "home", &forced()), "content.text.value"), Some(text("+++")));
}

/// 08 §9.1 item 3: readouts are forced by id, then by `"*"`, else their
/// schema default; layout readouts come the same way.
#[test]
fn scope_forced_gives_readouts() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n\n  thing a\n    content.text.value: self.interaction.pointer.hovered ? \"hovered\" : \"rest\"\n    \
         accessibility.label: \"{self.geometry.space.bounds(viewport).width}\"\n\n  \
         thing b\n    content.text.value: self.interaction.pointer.hovered ? \"hovered\" : \"rest\"\n",
    )]);
    let value = |root: &Value, name: &str, path: &str| {
        property(&node(root, &format!("pages/home.dsn#home/{name}")), path)
    };
    let root = expand(&document, "home", &scope());
    assert_eq!(value(&root, "a", "content.text.value"), Some(text("rest")));
    assert_eq!(value(&root, "a", "accessibility.label"), Some(text("0")));
    let hovered = record(&[("interaction.pointer.hovered", Value::Boolean(true))]);
    let bounds = record(&[(
        "geometry.space.bounds",
        record(&[
            ("x", Value::Number(0.0)),
            ("y", Value::Number(0.0)),
            ("width", Value::Number(40.0)),
            ("height", Value::Number(10.0)),
        ]),
    )]);
    let forced = Scope { forced: vec![("pages/home.dsn#home/a".to_string(), hovered.clone())], ..scope() };
    let root = expand(&document, "home", &forced);
    assert_eq!(value(&root, "a", "content.text.value"), Some(text("hovered")));
    assert_eq!(value(&root, "b", "content.text.value"), Some(text("rest")));
    let everywhere = Scope {
        forced: vec![("*".to_string(), hovered), ("pages/home.dsn#home/a".to_string(), bounds)],
        ..scope()
    };
    let root = expand(&document, "home", &everywhere);
    // `a`'s own entry has no `hovered`, so `"*"`'s gives it.
    assert_eq!(value(&root, "a", "content.text.value"), Some(text("hovered")));
    assert_eq!(value(&root, "b", "content.text.value"), Some(text("hovered")));
    assert_eq!(value(&root, "a", "accessibility.label"), Some(text("40")));
}

/// 08 §9.1 item 3, 04 §7: `var()` resolves in `scope.modes` at the root and
/// in the `state.mode` rows along the tree.
#[test]
fn scope_modes_choose_token_values() {
    let document = texts(&[
        (
            "variables/color.dsn",
            "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #0D99FF\n    dark: #0C8CE9\n",
        ),
        (
            "screens/home.dsn",
            "thing home\n  appearance.fill.color: var(color.primary)\n\n  thing light\n    state.mode: { scheme: light }\n    \
             appearance.fill.color: var(color.primary)\n",
        ),
    ]);
    let color = |hex: u32| {
        Value::Color(crate::value::Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 })
    };
    let root = expand(&document, "home", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    assert_eq!(property(&root, "appearance.fill.color"), Some(color(0x0D99FF)));
    let dark = Scope { modes: vec![("scheme", Value::symbol("dark"))], ..scope() };
    let root = expand(&document, "home", &dark);
    assert_eq!(property(&root, "appearance.fill.color"), Some(color(0x0C8CE9)));
    let light = node(&root, "pages/home.dsn#home/light");
    assert_eq!(property(&light, "appearance.fill.color"), Some(color(0x0D99FF)));
}

/// 08 §9.1 item 3, 07 §17: `responsive.*` reads `scope.environment` over
/// DEFAULT_ENVIRONMENT; `now()` is `scope.now`.
#[test]
fn scope_environment_and_now_reach_readouts_and_the_clock() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n  content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n  \
         accessibility.label: \"{self.responsive.preference.color-scheme}\"\n\n  \
         thing clock\n    state.local: { $t: time = now() }\n    content.text.value: \"{time-parts($t, utc).year}\"\n",
    )]);
    let root = expand(&document, "home", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    assert_eq!(property(&root, "content.text.value"), Some(text("1280x800")));
    assert_eq!(property(&root, "accessibility.label"), Some(text("light")));
    let clock = node(&root, "pages/home.dsn#home/clock");
    assert_eq!(property(&clock, "content.text.value"), Some(text("1970")));
    let environment = Scope {
        environment: vec![
            ("viewport", record(&[("width", Value::Number(390.0)), ("height", Value::Number(844.0))])),
            ("preference", record(&[("color-scheme", Value::symbol("dark"))])),
        ],
        now: 1_790_000_000_000.0,
        ..scope()
    };
    let root = expand(&document, "home", &environment);
    assert_eq!(property(&root, "content.text.value"), Some(text("390x844")));
    assert_eq!(property(&root, "accessibility.label"), Some(text("dark")));
    let clock = node(&root, "pages/home.dsn#home/clock");
    assert_eq!(property(&clock, "content.text.value"), Some(text("2026")));
}

#[test]
fn scope_environments_follow_each_root_copy_and_its_children_and_nested_drawings() {
    let document = texts(&[
        (
            "pages/home.dsn",
            "page home\n\nthing home\n  structure.each: [small, large, inherited] as $variant\n  \
             content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height} \
             {self.responsive.density} {self.responsive.preference.color-scheme} \
             {self.responsive.viewport.safe-area.top}\"\n\n  thing child\n    structure.instance: view\n\n  \
             thing nested\n    state.derived: {\n      $inner = expand(parse-package({ \
             package.dsn: \"desen 1\\n\\npackage test/inner\\n  version: \\\"0.0.0\\\"\\n  engine: \\\"1.0\\\"\\n  entry: probe\\n\", \
             \"pages/probe.dsn\": \"page probe\\n\\nthing probe\\n  structure.screen: true\\n  content.text.value: \\\"\\{self.responsive.viewport.width\\}x\\{self.responsive.viewport.height\\} \
             \\{self.responsive.density\\}\\\"\\n\", \
             }).document, \"pages/probe.dsn#probe\", { environment: {}, modes: {}, arguments: {}, states: {}, \
             data: {}, statuses: {}, forced: {}, now: time(\"2026-01-01T00:00:00Z\"), seed: 0 }),\n    }\n    \
             content.text.value: $inner[0].properties[\"content.text.value\"]\n",
        ),
        (
            "templates/view.dsn",
            "thing view\n  structure.template: true\n  content.text.value: \
             \"{self.responsive.viewport.width}x{self.responsive.viewport.height} {self.responsive.density}\"\n",
        ),
    ]);
    let viewport = |width, height| {
        record(&[("viewport", record(&[("width", Value::Number(width)), ("height", Value::Number(height))]))])
    };
    let mut large = match viewport(1440.0, 900.0) {
        Value::Record(fields) => (*fields).clone(),
        _ => unreachable!(),
    };
    large.insert(Rc::from("density"), Value::Number(3.0));
    let mut scope = Scope {
        environment: vec![
            (
                "viewport",
                record(&[
                    ("width", Value::Number(600.0)),
                    ("height", Value::Number(400.0)),
                    (
                        "safe-area",
                        record(&[
                            ("top", Value::Number(5.0)),
                            ("right", Value::Number(0.0)),
                            ("bottom", Value::Number(0.0)),
                            ("left", Value::Number(0.0)),
                        ]),
                    ),
                ]),
            ),
            ("density", Value::Number(2.0)),
            ("preference", record(&[("color-scheme", Value::symbol("dark"))])),
        ],
        environments: vec![
            ("pages/home.dsn#home[small]".to_string(), viewport(390.0, 844.0)),
            ("pages/home.dsn#home[large]".to_string(), Value::record(large)),
        ],
        ..scope()
    };
    let roots = items(&crate::runtime::expand(&document, "pages/home.dsn#home", &scope.value()).unwrap().0);
    assert_eq!(roots.len(), 3);
    for (root, (name, own, inherited)) in roots.iter().zip([
        ("small", "390x844 2 dark 0", "390x844 2"),
        ("large", "1440x900 3 dark 0", "1440x900 3"),
        ("inherited", "600x400 2 dark 5", "600x400 2"),
    ]) {
        assert_eq!(id(root), format!("pages/home.dsn#home[{name}]"));
        assert_eq!(every_diagnostic(root), Vec::<String>::new());
        assert_eq!(property(root, "content.text.value"), Some(text(own)));
        for child in children(root) {
            assert_eq!(property(&child, "content.text.value"), Some(text(inherited)));
        }
    }
    scope.environment.clear();
    let environment = globals::default_environment();
    let (_, _, reads) = crate::runtime::canvas::expand(
        &document,
        "pages/home.dsn#home",
        &scope.value(),
        Some(&environment),
        None,
    )
    .unwrap();
    assert!(reads.contains(&"responsive.viewport.width"), "the third root inherits the viewport");
    scope.environments.push(("pages/home.dsn#home[inherited]".to_string(), viewport(600.0, 400.0)));
    let (_, _, reads) = crate::runtime::canvas::expand(
        &document,
        "pages/home.dsn#home",
        &scope.value(),
        Some(&environment),
        None,
    )
    .unwrap();
    assert_eq!(reads, ["responsive.density", "responsive.preference.color-scheme"]);
}

/// 08 §9.1: a kept drawing depends only on what it reads of
/// `scope.environments`. An `expand` whose environments differ only where
/// the drawing does not read them uses it again; one that changes a value
/// it reads, a value its mount read, or where a value it reads comes from,
/// opens it again; a drawing used again reads the new environments from
/// then on. Each gives what opening afresh gives and depends on the same
/// engine fields. Each case starts with no drawings: those kept for other
/// scopes are used again by their own keys.
#[test]
fn a_kept_drawing_depends_only_on_what_it_reads_of_the_environments() {
    type Drawings = crate::runtime::canvas::Drawings;
    type Engine<'a> = Option<&'a desen_frame::message::EnvironmentValues>;
    const TARGET: &str = "pages/home.dsn#home";
    /// `draw_at` the screen root `TARGET`.
    #[track_caller]
    fn draw(drawings: &mut Drawings, document: &Value, scope: &Scope, engine: Engine<'_>) -> Shown {
        draw_at(drawings, document, TARGET, scope, engine)
    }
    /// Expands `target` under `scope` into `drawings`; checks it against
    /// opening afresh and returns whether it opened the tree, each root's
    /// identity and text, and the text of its first root and whether each
    /// of that root's children is mounted. A failed check names the step.
    #[track_caller]
    fn draw_at(
        drawings: &mut Drawings,
        document: &Value,
        target: &str,
        scope: &Scope,
        engine: Engine<'_>,
    ) -> Shown {
        let scope = scope.value();
        let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
        let before = opens();
        let (kept, _, kept_reads) =
            crate::runtime::canvas::expand(document, target, &scope, engine, Some(drawings)).unwrap();
        let opened = opens() != before;
        let (fresh, _, fresh_reads) =
            crate::runtime::canvas::expand(document, target, &scope, engine, None).unwrap();
        assert!(kept.same(&fresh), "the kept drawing differs from the opened one");
        assert_eq!(kept_reads, fresh_reads, "the kept drawing depends on other engine fields");
        let roots =
            items(&kept).iter().map(|root| (id(root), property(root, "content.text.value"))).collect();
        let root = &items(&kept)[0];
        let mounted =
            children(root).iter().map(|child| field(child, "mounted") == Value::Boolean(true)).collect();
        Shown { opened, roots, text: property(root, "content.text.value"), mounted }
    }
    struct Shown {
        opened: bool,
        roots: Vec<(String, Option<Value>)>,
        text: Option<Value>,
        mounted: Vec<bool>,
    }
    let viewport = |width: f64| {
        record(&[("viewport", record(&[("width", Value::Number(width)), ("height", Value::Number(844.0))]))])
    };
    let dense = |width: f64, density: f64| {
        let Value::Record(fields) = viewport(width) else { unreachable!() };
        let mut fields = (*fields).clone();
        fields.insert(Rc::from("density"), Value::Number(density));
        Value::record(fields)
    };
    let given = |entries: &[(&str, Value)]| Scope {
        environments: entries.iter().map(|(identity, entry)| (identity.to_string(), entry.clone())).collect(),
        ..scope()
    };
    // Each fixture is a valid package: its entry `home` is a screen (D6106)
    // and it reports nothing, so an edit is followed, not refused.
    let valid = |document: Value| {
        let written = crate::eval::package_map::written_value(&document).unwrap();
        assert_eq!(crate::check::check_package(&written.package), Vec::new());
        document
    };
    let at = |entry: Value| (TARGET, entry);
    let other = |width: f64| ("other", viewport(width));
    let mut sharp = globals::default_environment();
    sharp.density = 2.0;

    // Another root's entry, which the drawing does not read; then the
    // width its mount reads.
    let home = valid(texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"{self.responsive.density}\"\n\n  \
         thing wide\n    \
         existence.mounted: @home.responsive.viewport.width > 500\n    content.text.value: \"wide\"\n",
    )]));
    let mut drawings = Drawings::default();
    let narrow = draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(100.0)]), None);
    assert!(narrow.opened);
    assert_eq!(narrow.mounted, [false]);
    assert!(!draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(200.0)]), None).opened);
    let wide = draw(&mut drawings, &home, &given(&[at(viewport(600.0)), other(200.0)]), None);
    assert!(wide.opened);
    assert_eq!(wide.mounted, [true]);

    // The same density from the root's entry, which sets no dependency on
    // the engine's cell, and then from the engine; the engine's then
    // changes. And the other way round.
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &home, &given(&[at(dense(390.0, 1.0)), other(100.0)]), None).opened);
    assert!(draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(100.0)]), None).opened);
    assert!(!draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(200.0)]), None).opened);
    let changed = draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(200.0)]), Some(&sharp));
    assert!(changed.opened);
    assert_eq!(changed.text, Some(text("2")));
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &home, &given(&[at(viewport(390.0)), other(100.0)]), None).opened);
    assert!(draw(&mut drawings, &home, &given(&[at(dense(390.0, 1.0)), other(100.0)]), None).opened);

    // The same, read only by a mount.
    let mount = valid(texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"home\"\n\n  thing sharp\n    \
         existence.mounted: @home.responsive.density > 1\n    content.text.value: \"sharp\"\n",
    )]));
    let mut drawings = Drawings::default();
    let blunt = draw(&mut drawings, &mount, &given(&[at(dense(390.0, 1.0)), other(100.0)]), None);
    assert!(blunt.opened);
    assert_eq!(blunt.mounted, [false]);
    assert!(draw(&mut drawings, &mount, &given(&[at(viewport(390.0)), other(100.0)]), None).opened);
    assert!(!draw(&mut drawings, &mount, &given(&[at(viewport(390.0)), other(200.0)]), None).opened);
    let changed = draw(&mut drawings, &mount, &given(&[at(viewport(390.0)), other(200.0)]), Some(&sharp));
    assert!(changed.opened);
    assert_eq!(changed.mounted, [true]);
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &mount, &given(&[at(viewport(390.0)), other(100.0)]), None).opened);
    assert!(draw(&mut drawings, &mount, &given(&[at(dense(390.0, 1.0)), other(100.0)]), None).opened);

    // A drawing used again reads the new environments from then on: its
    // root, whose environment it has read, is edited to read the width it
    // did not read, and reads the new one.
    let density = valid(texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"{self.responsive.density}\"\n",
    )]));
    let width = crate::syntax::parse_expr("\"{self.responsive.viewport.width}\"").unwrap();
    let reading = valid(set_line(&density, "pages/home.dsn#home@content.text.value", width));
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &density, &given(&[at(viewport(390.0))]), None).opened);
    assert!(!draw(&mut drawings, &density, &given(&[at(viewport(777.0))]), None).opened);
    let read = draw(&mut drawings, &reading, &given(&[at(viewport(777.0))]), None);
    assert!(!read.opened);
    assert_eq!(read.text, Some(text("777")));

    // Used again for a scope and then for the one before, it reads that
    // one's environments again.
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &density, &given(&[at(viewport(390.0))]), None).opened);
    assert!(!draw(&mut drawings, &density, &given(&[at(viewport(777.0))]), None).opened);
    assert!(!draw(&mut drawings, &density, &given(&[at(viewport(390.0))]), None).opened);
    let read = draw(&mut drawings, &reading, &given(&[at(viewport(390.0))]), None);
    assert!(!read.opened);
    assert_eq!(read.text, Some(text("390")));

    // Without environments a root reads the engine's cells, which a scope
    // that gives them does not stand for; and another field of the scope
    // still opens the tree again.
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &density, &given(&[]), None).opened);
    let entry = draw(&mut drawings, &density, &given(&[at(dense(390.0, 2.0))]), None);
    assert!(entry.opened);
    assert_eq!(entry.text, Some(text("2")));
    let local = valid(texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  state.local: { $x: number = 0 }\n  \
         content.text.value: \"{$x}\"\n",
    )]));
    let x = |value: f64| vec![("pages/home.dsn#home@state.local:$x".to_string(), Value::Number(value))];
    let mut drawings = Drawings::default();
    let first = Scope { states: x(5.0), ..given(&[at(viewport(390.0)), other(100.0)]) };
    assert!(draw(&mut drawings, &local, &first, None).opened);
    let second = Scope { states: x(6.0), ..given(&[at(viewport(390.0)), other(200.0)]) };
    let state = draw(&mut drawings, &local, &second, None);
    assert!(state.opened);
    assert_eq!(state.text, Some(text("6")));

    // A root a new `each` item adds reads its own entry of the new map. A
    // repeated root is no screen (D3302): it is the page's second root.
    let each = |list: &str| {
        let home = format!(
            "page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"home\"\n\n\
             thing card\n  structure.each: [{list}] as $variant\n  \
             content.text.value: \"{{self.responsive.density}}\"\n"
        );
        valid(texts(&[("pages/home.dsn", &home)]))
    };
    let card = "pages/home.dsn#card";
    let a = ("pages/home.dsn#card[a]", viewport(390.0));
    let b = ("pages/home.dsn#card[b]", dense(500.0, 3.0));
    let shown = |roots: &[(&str, &str)]| -> Vec<(String, Option<Value>)> {
        roots.iter().map(|(identity, value)| (identity.to_string(), Some(text(value)))).collect()
    };
    let mut drawings = Drawings::default();
    let one = draw_at(&mut drawings, &each("a"), card, &given(&[a.clone(), other(100.0)]), None);
    assert!(one.opened);
    assert_eq!(one.roots, shown(&[("pages/home.dsn#card[a]", "1")]));
    let both = draw_at(&mut drawings, &each("a, b"), card, &given(&[a, b, other(100.0)]), None);
    assert_eq!(both.roots, shown(&[("pages/home.dsn#card[a]", "1"), ("pages/home.dsn#card[b]", "3")]));

    // A nested drawing's reads are the outer root's.
    let nested = valid(texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  state.derived: {\n    $inner = expand(parse-package({ \
         package.dsn: \"desen 1\\n\\npackage test/inner\\n  version: \\\"0.0.0\\\"\\n  engine: \\\"1.0\\\"\\n  entry: probe\\n\", \
         \"pages/probe.dsn\": \"page probe\\n\\nthing probe\\n  structure.screen: true\\n  content.text.value: \\\"\\{self.responsive.density\\}\\\"\\n\", \
         }).document, \"pages/probe.dsn#probe\", { environment: {}, modes: {}, arguments: {}, states: {}, \
         data: {}, statuses: {}, forced: {}, now: time(\"2026-01-01T00:00:00Z\"), seed: 0 }),\n  }\n  \
         content.text.value: $inner[0].properties[\"content.text.value\"]\n",
    )]));
    let mut drawings = Drawings::default();
    assert!(draw(&mut drawings, &nested, &given(&[at(viewport(390.0)), other(100.0)]), None).opened);
    assert!(!draw(&mut drawings, &nested, &given(&[at(viewport(390.0)), other(300.0)]), None).opened);
    let changed = draw(&mut drawings, &nested, &given(&[at(dense(390.0, 2.0)), other(300.0)]), None);
    assert!(changed.opened);
    assert_eq!(changed.text, Some(text("2")));
}

/// 08 §9.1: a drawing used again for other environments takes their scope
/// and lets its own go: through a run of other roots' entries, each with an
/// identity of a mebibyte, more than the rest of the drawing weighs, its
/// weight follows what it holds, never below it and within a quarter of its
/// first weight; and a room smaller than what it holds lets it go.
#[test]
fn a_drawing_used_again_for_other_environments_keeps_its_weight() {
    let document = texts(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"{self.responsive.density}\"\n",
    )]);
    let written = crate::eval::package_map::written_value(&document).unwrap();
    assert_eq!(crate::check::check_package(&written.package), Vec::new());
    let target = "pages/home.dsn#home";
    let viewport = |width: f64| {
        record(&[("viewport", record(&[("width", Value::Number(width)), ("height", Value::Number(480.0))]))])
    };
    let scope_of = |step: u32| {
        let environments = vec![
            (target.to_string(), viewport(320.0 + f64::from(step))),
            (format!("{step:04}").repeat(256 << 10), viewport(100.0)),
        ];
        Scope { environments, ..scope() }.value()
    };
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, target, &scope_of(0), None, Some(&mut drawings)).unwrap();
    let whole = drawings.within(usize::MAX).held();
    let room = whole * 5 / 2;
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    for step in 1..64 {
        crate::runtime::canvas::expand(&document, target, &scope_of(step), None, Some(&mut drawings))
            .unwrap();
        let held = drawings.within(room).held();
        assert!(held >= drawings.whole(), "step {step}: weighs {held}, less than it holds");
        assert!(held.abs_diff(whole) <= whole / 4, "step {step}: weighs {held} against {whole}");
    }
    assert_eq!(opens(), before, "other environments opened the tree again");
    let held = drawings.within(usize::MAX).held();
    clear_caches();
    let before = desen_counting_allocator::held();
    assert_eq!(drawings.within(held - 1).held(), 0, "a room smaller than its weight kept the drawing");
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(held >= freed, "the drawing weighs {held} and holds {freed}");
}

/// 08 §9.1 item 3: in a running engine, missing `scope.environment` fields
/// take that engine's own environment, the device the editor runs on, not
/// DEFAULT_ENVIRONMENT, and the drawing follows it when it changes; the
/// scope's fields override it one by one.
#[test]
fn expand_in_an_engine_takes_its_environment_where_the_scope_gives_none() {
    let call = |environment: &str| {
        format!(
            "expand(parse-package(self.data.package.files).document, \"pages/probe.dsn#probe\", {{ environment: {environment}, \
             modes: {{}}, arguments: {{}}, states: {{}}, data: {{}}, statuses: {{}}, forced: {{}}, now: $opened, seed: 0 }})\
             [0].properties[\"content.text.value\"]"
        )
    };
    let home = format!(
        "thing home\n  state.local: {{ $opened: time = now() }}\n  state.derived: {{\n    $own = {},\n    $sized = {},\n  }}\n",
        call("{}"),
        call("{ viewport: { width: 300, height: 200 } }")
    );
    let probe = "thing probe\n  content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height} \
                 {self.responsive.preference.color-scheme}\"\n";
    let sources = [("screens/home.dsn", home.as_str()), ("screens/probe.dsn", probe)];
    let package = crate::runtime::tests::package("home", &sources);
    let mut files: Vec<(String, Vec<u8>)> = vec![("package.dsn".to_string(), MANIFEST.as_bytes().to_vec())];
    files.extend(sources.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_package_files(files);
    let mut env = globals::default_environment();
    env.viewport.width = 390.0;
    env.viewport.height = 844.0;
    env.color_scheme = desen_frame::message::ColorScheme::Dark;
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched =
        rt.launch(&mut *host, LaunchOptions { environment: env, ..LaunchOptions::headless(7, 1_000.0) });
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "own"), text("390x844 dark"));
    assert_eq!(h.state(home, "sized"), text("300x200 dark"));
    // The device changes: the drawings follow it where the scope is silent.
    let update = EnvironmentUpdate {
        color_scheme: Some(desen_frame::message::ColorScheme::Light),
        viewport: Some(desen_frame::message::Viewport {
            width: 600.0,
            ..globals::default_environment().viewport
        }),
        ..Default::default()
    };
    h.rt.environment_task(&mut *h.host, 2_000.0, &update);
    assert_eq!(h.state(home, "own"), text("600x800 light"));
    assert_eq!(h.state(home, "sized"), text("300x200 light"));
}

/// A running package whose `home` draws `probe` with `expand` in its
/// `$drawn`, with `environment` as the scope's, launched in `env`.
fn drawing_in_an_engine(probe: &str, environment: &str, env: EnvironmentValues) -> Harness {
    let home = format!(
        "thing home\n  state.local: {{ $opened: time = now() }}\n  state.derived: {{\n    $drawn = \
         expand(parse-package(self.data.package.files).document, \"pages/probe.dsn#probe\", {{ environment: {environment}, \
         modes: {{}}, arguments: {{}}, states: {{}}, data: {{}}, statuses: {{}}, forced: {{}}, now: $opened, seed: 0 }})\
         [0].properties[\"content.text.value\"],\n  }}\n"
    );
    let sources = [("screens/home.dsn", home.as_str()), ("screens/probe.dsn", probe)];
    let package = crate::runtime::tests::package("home", &sources);
    let mut files: Vec<(String, Vec<u8>)> = vec![("package.dsn".to_string(), MANIFEST.as_bytes().to_vec())];
    files.extend(sources.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_package_files(files);
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched =
        rt.launch(&mut *host, LaunchOptions { environment: env, ..LaunchOptions::headless(7, 1_000.0) });
    Harness { rt, host, time: 1_000.0, launched }
}

/// 08 §9.1 item 3, §10 item 8: a viewport given for a box brings no
/// safe-area insets unless it gives them, as a box has none of its own; a
/// drawing whose scope gives no viewport has the device's.
#[test]
fn a_viewport_given_for_a_box_has_no_safe_area_unless_it_gives_one() {
    let probe = "thing probe\n  content.text.value: \"{self.responsive.viewport.safe-area.top} \
                 {self.responsive.viewport.safe-area.bottom}\"\n";
    let mut env = globals::default_environment();
    env.viewport.safe_area = desen_frame::message::Insets { top: 47.0, right: 0.0, bottom: 34.0, left: 0.0 };
    let drawn = |environment: &str| {
        let mut h = drawing_in_an_engine(probe, environment, env.clone());
        let home = h.find("screens/home.dsn#home");
        h.state(home, "drawn")
    };
    assert_eq!(drawn("{ viewport: { width: 300, height: 200 } }"), text("0 0"));
    assert_eq!(
        drawn(
            "{ viewport: { width: 300, height: 200, safe-area: { top: 5, right: 0, bottom: 6, left: 0 } } }"
        ),
        text("5 6")
    );
    assert_eq!(drawn("{}"), text("47 34"));
}

/// 08 §9.1 item 3: a drawing depends only on the environment fields it
/// reads. A change of another field, such as the input modality when the
/// designer starts typing, does not open the tree again; a drawing that
/// reads the field follows it.
#[test]
fn expand_draws_again_only_for_the_environment_fields_its_drawing_reads() {
    let expands = || crate::runtime::canvas::EXPANDS.with(std::cell::Cell::get);
    let keyboard =
        EnvironmentUpdate { modality: Some(desen_frame::message::Modality::Keyboard), ..Default::default() };
    let sized = "thing probe\n  content.text.value: \"{self.responsive.viewport.width}\"\n";
    let mut h = drawing_in_an_engine(sized, "{}", globals::default_environment());
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("1280"));
    let before = expands();
    h.rt.environment_task(&mut *h.host, 2_000.0, &keyboard);
    assert_eq!(h.state(home, "drawn"), text("1280"));
    assert_eq!(expands(), before, "the modality is not read");
    // A field the scope gives is not the engine's to follow either.
    let mut h = drawing_in_an_engine(
        sized,
        "{ viewport: { width: 300, height: 200 } }",
        globals::default_environment(),
    );
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("300"));
    let before = expands();
    let wider = EnvironmentUpdate {
        viewport: Some(desen_frame::message::Viewport {
            width: 900.0,
            ..globals::default_environment().viewport
        }),
        ..Default::default()
    };
    h.rt.environment_task(&mut *h.host, 2_000.0, &wider);
    assert_eq!(h.state(home, "drawn"), text("300"));
    assert_eq!(expands(), before, "the viewport is the scope's");
    // A drawing that reads the modality follows it.
    let reading = "thing probe\n  content.text.value: \"{self.responsive.input.modality}\"\n";
    let mut h = drawing_in_an_engine(reading, "{}", globals::default_environment());
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("pointer"));
    let before = expands();
    h.rt.environment_task(&mut *h.host, 2_000.0, &keyboard);
    assert_eq!(h.state(home, "drawn"), text("keyboard"));
    assert_eq!(expands(), before + 1);
}

/// 08 §9.1 items 3 and 7: in a nested canvas the safe-area rule and the
/// per-field reads hold at every level. The middle drawing's scope gives a
/// viewport without insets, so the inner drawing has none, whatever the
/// device's; the modality the inner drawing reads is the engine's, through
/// the middle drawing, and a switch draws the outer canvas again once.
#[test]
fn a_nested_canvas_reads_the_environment_field_by_field() {
    let expands = || crate::runtime::canvas::EXPANDS.with(std::cell::Cell::get);
    let middle = |environment: &str| {
        format!(
            "thing middle\n  content.text.value: expand(parse-package(self.data.package.files).document, \"pages/inner.dsn#inner\", \
             {{ environment: {environment}, modes: {{}}, arguments: {{}}, states: {{}}, data: {{}}, statuses: {{}}, \
             forced: {{}}, now: time(\"2026-01-01T00:00:00Z\"), seed: 0 }})[0].properties[\"content.text.value\"] ?? \"\"\n"
        )
    };
    let inner = "thing inner\n  content.text.value: \"{self.responsive.input.modality} \
                 {self.responsive.viewport.safe-area.top}\"\n";
    let home = "thing home\n  state.local: { $opened: time = now() }\n  state.derived: {\n    $drawn = \
                expand(parse-package(self.data.package.files).document, \"pages/middle.dsn#middle\", { environment: {}, modes: {}, \
                arguments: {}, states: {}, data: {}, statuses: {}, forced: { \"*\": { data.package.files: \
                self.data.package.files } }, now: $opened, seed: 0 })[0].properties[\"content.text.value\"],\n  }\n";
    let launch = |middle: &str| {
        let sources =
            [("screens/home.dsn", home), ("screens/middle.dsn", middle), ("screens/inner.dsn", inner)];
        let package = crate::runtime::tests::package("home", &sources);
        let mut files: Vec<(String, Vec<u8>)> =
            vec![("package.dsn".to_string(), MANIFEST.as_bytes().to_vec())];
        files.extend(sources.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
        let mut rt = Runtime::new(&package).unwrap();
        rt.set_package_files(files);
        let mut env = globals::default_environment();
        env.viewport.safe_area =
            desen_frame::message::Insets { top: 47.0, right: 0.0, bottom: 34.0, left: 0.0 };
        let mut host: Box<dyn Host> = Box::new(NoHost);
        let launched =
            rt.launch(&mut *host, LaunchOptions { environment: env, ..LaunchOptions::headless(7, 1_000.0) });
        Harness { rt, host, time: 1_000.0, launched }
    };
    let mut h = launch(&middle("{ viewport: { width: 300, height: 200 } }"));
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("pointer 0"));
    let mut h = launch(&middle("{}"));
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("pointer 47"));
    let before = expands();
    let keyboard =
        EnvironmentUpdate { modality: Some(desen_frame::message::Modality::Keyboard), ..Default::default() };
    h.rt.environment_task(&mut *h.host, 2_000.0, &keyboard);
    assert_eq!(h.state(home, "drawn"), text("keyboard 47"));
    assert_eq!(expands(), before + 2, "the outer canvas and the one nested in it");
    // A field no level reads draws nothing again.
    let before = expands();
    let dark = EnvironmentUpdate {
        color_scheme: Some(desen_frame::message::ColorScheme::Dark),
        ..Default::default()
    };
    h.rt.environment_task(&mut *h.host, 3_000.0, &dark);
    assert_eq!(expands(), before);
}

/// 08 §9.1 items 3 and 7: a canvas drawn on a canvas takes the outer
/// drawing's environment where its own scope gives none.
#[test]
fn a_nested_canvas_takes_the_outer_drawings_environment() {
    let home = "thing home\n  content.text.value: $inner\n  state.derived: {\n    $inner = expand(parse-package(\
         self.data.package.files).document, \"pages/probe.dsn#probe\", { environment: {}, modes: {}, arguments: {}, states: {}, \
         data: {}, statuses: {}, forced: {}, now: now(1s), seed: 0 })[0].properties[\"content.text.value\"] ?? \"\",\n  }\n";
    let probe = "thing probe\n  content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n";
    let document = texts(&[("screens/home.dsn", home), ("screens/probe.dsn", probe)]);
    let files = map(&[
        ("package.dsn", text(MANIFEST)),
        ("screens/home.dsn", text(home)),
        ("screens/probe.dsn", text(probe)),
    ]);
    let outer = Scope {
        environment: vec![(
            "viewport",
            record(&[("width", Value::Number(300.0)), ("height", Value::Number(200.0))]),
        )],
        forced: vec![("*".to_string(), record(&[("data.package.files", files)]))],
        ..scope()
    };
    assert_eq!(property(&expand(&document, "home", &outer), "content.text.value"), Some(text("300x200")));
}

/// 08 §9.1 item 3: `uid()` is a sequence from `scope.seed` in opening order.
#[test]
fn scope_seed_starts_the_uid_sequence() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n  state.local: { $a: text = uid(), $b: text = uid() }\n  content.text.value: $a\n  accessibility.label: $b\n",
    )]);
    let uids = |seed: f64| {
        let root = expand(&document, "home", &Scope { seed, ..scope() });
        (property(&root, "content.text.value"), property(&root, "accessibility.label"))
    };
    let mut rng = crate::base::rng::SplitMix64::new(3);
    let first = rng.next_uid();
    let second = rng.next_uid();
    assert_eq!(uids(3.0), (Some(text(&first)), Some(text(&second))));
    assert_ne!(uids(4.0), uids(3.0));
    let error =
        crate::runtime::expand(&document, "pages/home.dsn#home", &Scope { seed: -1.0, ..scope() }.value())
            .unwrap_err();
    assert_eq!(error.code, "R7005");
}

/// 08 §9.1 item 3: no handler, trigger or lifecycle event runs.
#[test]
fn handlers_never_run() {
    let source = "thing home\n  state.local: { $n = 0 }\n  content.text.value: \"{$n}\"\n  lifecycle.mount: set $n = 1\n  \
                  logic.when($n, changes): set $n = 2\n";
    let root = expand(&texts(&[("screens/home.dsn", source)]), "home", &scope());
    assert_eq!(property(&root, "content.text.value"), Some(text("0")));
    // A running package runs `lifecycle.mount`.
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", source)]);
    let mut h = Harness::launch(&package);
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.leaf(home, "content.text.value"), text("1"));
}

/// 08 §9.2: canvas-inert paths never enter `properties`, a thing value is
/// the target node's id, and an `expr` value stays out with R7015.
#[test]
fn properties_hold_only_what_the_canvas_draws() {
    let source = "thing home\n  content.text.value: \"x\"\n  interaction.focus.focusable: true\n  \
                  accessibility.semantics.modal: true\n  accessibility.relations.labelled-by: @caption\n  \
                  identity.metadata: { formula: parse-expr(\"1 + 2\").value }\n  existence.mounted: true\n\n  \
                  thing caption\n    content.text.value: \"Caption\"\n";
    let root = expand(&texts(&[("screens/home.dsn", source)]), "home", &scope());
    let keys: Vec<String> = match field(&root, "properties") {
        Value::Record(r) => r.iter().map(|(k, _)| k.to_string()).collect(),
        other => panic!("{other:?}"),
    };
    assert_eq!(keys, ["content.text.value", "accessibility.relations.labelled-by"]);
    assert_eq!(
        property(&root, "accessibility.relations.labelled-by"),
        Some(text("pages/home.dsn#home/caption"))
    );
    assert!(diagnostics(&root).iter().any(|d| d.starts_with("R7015")), "{:?}", diagnostics(&root));
}

/// 08 §9.1 items 4–5: a failing expression leaves its leaf at the schema
/// default and reports its runtime diagnostic on its node.
#[test]
fn a_failing_expression_leaves_the_schema_default() {
    let source = "thing home\n  state.local: { $zero = 0 }\n\n  thing text\n    content.text.value: \"a\"\n    \
                  content.text.size: 10 / $zero\n";
    let root = expand(&texts(&[("screens/home.dsn", source)]), "home", &scope());
    let text_node = node(&root, "pages/home.dsn#home/text");
    assert_eq!(property(&text_node, "content.text.size"), Some(Value::Number(14.0)));
    assert!(diagnostics(&text_node).iter().any(|d| d.starts_with("R7004")), "{:?}", diagnostics(&text_node));
    assert!(diagnostics(&root).is_empty());
}

/// 08 §11.1: a document with check errors still opens. A faulty line falls
/// to the next source, a hole is D6203 on its node, a faulty state entry is
/// `none`, and an instance whose template is not found is empty.
#[test]
fn faulty_documents_compile_as_11_1_says() {
    let source = "thing home\n  state.local: { $n: number = \"x\" }\n  content.text.value: \"{$n ?? 5}\"\n  \
                  content.text.size: \"big\"\n  accessibility.label: ?\n\n  \
                  thing missing\n    content.text.value: \"lost\"\n    structure.instance: nowhere\n\n    \
                  thing fill\n      content.text.value: \"fill\"\n";
    let root = expand(&texts(&[("screens/home.dsn", source)]), "home", &scope());
    let codes = diagnostics(&root);
    assert!(codes.iter().any(|d| d.starts_with("D6203")), "{codes:?}");
    assert_eq!(property(&root, "content.text.value"), Some(text("5")));
    assert_eq!(property(&root, "content.text.size"), None);
    assert_eq!(property(&root, "accessibility.label"), None);
    let missing = node(&root, "pages/home.dsn#home/missing");
    assert_eq!(field(&missing, "mounted"), Value::Boolean(true));
    assert_eq!(field(&missing, "template"), text("nowhere"));
    assert_eq!(field(&missing, "properties"), Value::record(Record::new()));
    assert!(children(&missing).is_empty());
    assert!(diagnostics(&missing).iter().any(|d| d.starts_with("D3014")), "{:?}", diagnostics(&missing));
}

/// 05 §15.9: a root that names no screen or template, and a scope that
/// does not fit `desen::Scope`.
#[test]
fn a_wrong_root_or_scope_fails_the_call() {
    let document = texts(&[("screens/home.dsn", "thing home\n")]);
    assert_eq!(
        crate::runtime::expand(&document, "pages/away.dsn#away", &scope().value()).unwrap_err().code,
        "R7005"
    );
    assert_eq!(
        crate::runtime::expand(&document, "pages/home.dsn#home", &Value::record(Record::new()))
            .unwrap_err()
            .code,
        "R7006"
    );
}

/// 08 §9.1 item 2, 02 §6: an instance opens a dependency's template, and a
/// dependency's template its own dependency's; each reads its own types
/// and collections.
#[test]
fn instances_open_dependency_templates() {
    let files: Vec<(String, Content)> = [
        (
            "package.dsn",
            "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@1.0.0\"\n",
        ),
        ("screens/home.dsn", "thing home\n\n  thing badge\n    label: \"New\"\n    structure.instance: ui::badge\n"),
        (
            "packages/ui/package.dsn",
            "desen 1\n\npackage acme/ui\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  uses\n    icons: \"acme/icons@1.0.0\"\n",
        ),
        ("packages/ui/types.dsn", "type Tone = calm | loud\n"),
        ("packages/ui/variables/color.dsn", "variables color: color\n  accent: #FF0000\n"),
        (
            "packages/ui/templates/badge.dsn",
            "thing badge\n  structure.template: true\n  structure.parameters: { $label: text, $tone: Tone = loud }\n  \
             appearance.fill.color: var(color.accent)\n  content.text.value: \"{$label} {$tone}\"\n\n  \
             thing mark\n    structure.instance: icons::dot\n",
        ),
        (
            "packages/ui/packages/icons/package.dsn",
            "desen 1\n\npackage acme/icons\n  version: \"1.0.0\"\n  engine: \"1.0\"\n",
        ),
        (
            "packages/ui/packages/icons/templates/dot.dsn",
            "thing dot\n  structure.template: true\n  geometry.size: 4\n",
        ),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), Content::Text(Rc::from(text))))
    .collect();
    let folder = crate::syntax::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    let root = expand(&package_value(&folder), "home", &scope());
    let badge = node(&root, "pages/home.dsn#home/badge");
    assert_eq!(field(&badge, "template"), text("ui::badge"));
    assert_eq!(property(&badge, "content.text.value"), Some(text("New loud")));
    assert_eq!(
        property(&badge, "appearance.fill.color"),
        Some(Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }))
    );
    let mark = node(&root, "pages/home.dsn#home/badge/.mark");
    // A vendored file's only identity is its path (08 §6.1).
    assert_eq!(field(&mark, "source"), text("packages/ui/templates/badge.dsn"));
    assert_eq!(field(&mark, "template"), text("icons::dot"));
    assert_eq!(property(&mark, "geometry.size.width"), Some(Value::Number(4.0)));
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
}

/// 08 §11.1 item 7: a required parameter without an argument takes its
/// type's zero value; without one, the instance is an empty thing.
#[test]
fn a_missing_argument_takes_the_zero_value() {
    let document = texts(&[
        (
            "screens/home.dsn",
            "thing home\n\n  thing count\n    structure.instance: counter\n\n  thing photo\n    structure.instance: picture\n",
        ),
        (
            "templates/counter.dsn",
            "thing counter\n  structure.template: true\n  structure.parameters: { $n: number }\n  content.text.value: \"{$n}\"\n",
        ),
        (
            "templates/picture.dsn",
            "thing picture\n  structure.template: true\n  structure.parameters: { $f: file }\n  content.text.value: \"picture\"\n\n  \
             thing frame\n    content.text.value: \"frame\"\n",
        ),
    ]);
    let root = expand(&document, "home", &scope());
    let count = node(&root, "pages/home.dsn#home/count");
    assert_eq!(property(&count, "content.text.value"), Some(text("0")));
    let photo = node(&root, "pages/home.dsn#home/photo");
    assert_eq!(field(&photo, "properties"), Value::record(Record::new()));
    assert!(children(&photo).is_empty());
    assert_eq!(field(&photo, "template"), text("picture"));
}

/// 08 §9.1 item 3, 05 §3.5: a handle state comes from `scope.states`, and a
/// source reaches a template through a `source<T>` parameter.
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

    let mut files = SOURCED.to_vec();
    files.push((
        "templates/list-count.dsn",
        "thing list-count\n  structure.template: true\n  structure.parameters: { $items: source<list<Item>> }\n  \
         content.text.value: \"{count($items.value)} {$items.status}\"\n",
    ));
    files.retain(|(path, _)| *path != "screens/home.dsn");
    files.push((
        "screens/home.dsn",
        "thing home\n  data.binding: { $items = items(folder: \"x\") }\n\n  thing count\n    items: $items\n    \
         structure.instance: list-count\n",
    ));
    let root = expand(&texts(&files), "home", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    let count = node(&root, "pages/home.dsn#home/count");
    assert_eq!(property(&count, "content.text.value"), Some(text("1 ready")));
}

/// 08 §9.1 item 3: a global readout other than the environment's is forced,
/// else `data.schema.*` is the schema of the engine drawing the canvas and
/// `data.package.files` its schema default `{}`: a drawn design is no
/// loaded package.
#[test]
fn global_readouts_on_the_canvas() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n  content.text.value: \"{count(self.data.package.files)}\"\n  \
         accessibility.label: count(self.data.schema.entries) > 100 ? \"many\" : \"few\"\n",
    )]);
    let root = expand(&document, "home", &scope());
    assert_eq!(property(&root, "content.text.value"), Some(text("0")));
    assert_eq!(property(&root, "accessibility.label"), Some(text("many")));
    let files = record(&[(
        "data.package.files",
        record(&[("a.dsn", text("")), ("b.dsn", text("")), ("c.dsn", text(""))]),
    )]);
    let forced = Scope { forced: vec![("*".to_string(), files)], ..scope() };
    let root = expand(&document, "home", &forced);
    assert_eq!(property(&root, "content.text.value"), Some(text("3")));
    assert_eq!(property(&root, "accessibility.label"), Some(text("many")));
}

/// schema/00 §10 item 9, 08 §9.1 item 3: a global readout has one value
/// for the whole drawing, so it is forced only through `"*"`; an entry of
/// one runtime identity forces nothing global, even on that node.
#[test]
fn a_global_readout_is_forced_only_through_the_star() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n  content.text.value: \"{count(self.data.package.files)}\"\n\n  \
         thing inner\n    content.text.value: \"{count(self.data.package.files)}\"\n",
    )]);
    let files = |n: usize| {
        let names: Vec<String> = (0..n).map(|i| format!("{i}.dsn")).collect();
        let entries: Vec<(&str, Value)> = names.iter().map(|name| (name.as_str(), text(""))).collect();
        record(&[("data.package.files", record(&entries))])
    };
    let inner = "pages/home.dsn#home/inner";
    let by_id = Scope { forced: vec![(inner.to_string(), files(2))], ..scope() };
    let root = expand(&document, "home", &by_id);
    assert_eq!(property(&node(&root, inner), "content.text.value"), Some(text("0")));
    let both = Scope { forced: vec![("*".to_string(), files(3)), (inner.to_string(), files(2))], ..scope() };
    let root = expand(&document, "home", &both);
    assert_eq!(property(&root, "content.text.value"), Some(text("3")));
    assert_eq!(property(&node(&root, inner), "content.text.value"), Some(text("3")));
}

/// 08 §9.1 item 3: a drawn design is no loaded package and reads no files,
/// so a design that opens its own files through a static value opens no
/// project on the canvas.
#[test]
fn a_drawn_design_that_opens_its_own_files_opens_nothing() {
    let document = texts(&[(
        "screens/home.dsn",
        "thing home\n  content.text.value: \"{$count}\"\n  \
         state.derived: { $count = count(entries(parse-package(self.data.package.files).document.pages)) }\n",
    )]);
    let root = expand(&document, "home", &scope());
    assert_eq!(every_diagnostic(&root), Vec::<String>::new());
    assert_eq!(property(&root, "content.text.value"), Some(text("0")));
}

/// `expand` is pure (08 §9.1): a document built with a node that is not in
/// normal form prints as its normal form does, but only it has D6202 on
/// its canvas node, whichever of the two was drawn first.
#[test]
fn a_document_not_in_normal_form_is_not_drawn_as_its_normal_form() {
    let normal = texts(&[("screens/home.dsn", "thing home\n  identity.tags: [a, b]\n")]);
    let Value::Record(original) = &normal else { panic!("a record") };
    let Ok(written) = crate::eval::package_map::written_value(&normal) else { panic!("a document") };
    let mut package = written.package;
    let tree = package.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.root.0 as usize;
    tree.things[root].properties[0].1.value =
        Value::expr(crate::syntax::node::Node::List { items: vec![Value::symbol("a"), Value::symbol("b")] });
    let built = crate::eval::package_map::with_package(original, &package);
    let codes = |document: &Value| -> Vec<Value> {
        items(&field(&expand(document, "home", &scope()), "diagnostics"))
            .iter()
            .map(|d| field(d, "code"))
            .collect()
    };
    for order in [[&normal, &built], [&built, &normal]] {
        let first = codes(order[0]);
        let second = codes(order[1]);
        let d6202 = Value::text("D6202");
        assert_eq!(first.contains(&d6202), std::ptr::eq(order[0], &built), "{first:?}");
        assert_eq!(second.contains(&d6202), std::ptr::eq(order[1], &built), "{second:?}");
    }
}

/// Applies `set` edits one by one and draws each new document twice: with
/// the drawings an engine keeps from the previous document, and opened
/// afresh. Both give the same nodes in the same order and depend on the
/// same environment fields (08 §9.1: `expand` is pure; item 3). Returns
/// which edits opened the tree again.
fn follow_edits(mut document: Value, root: &str, scope: &Scope, edits: &[(String, Value)]) -> Vec<bool> {
    let target = target(&document, root);
    let scope = scope.value();
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    let mut opened = Vec::new();
    for (line, value) in edits {
        let command =
            record(&[("op", Value::symbol("set")), ("target", text(line)), ("value", value.clone())]);
        let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
        assert_eq!(field(&done, "refusal"), Value::None, "{line}");
        document = field(&done, "document");
        let before = opens();
        let (kept, _, kept_reads) =
            crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
        opened.push(opens() != before);
        let (fresh, _, fresh_reads) =
            crate::runtime::canvas::expand(&document, &target, &scope, None, None).unwrap();
        assert!(kept.same(&fresh), "{line}: the kept drawing differs from the opened one");
        assert_eq!(kept_reads, fresh_reads, "{line}: the kept drawing depends on other fields");
    }
    opened
}

/// 08 §9.1: a document that differs only in property values updates the
/// kept drawing in place; one whose structure may follow the edit (a mount
/// input reads it), or that adds a line, opens the tree again. Either way
/// the drawing is what opening the new document gives.
#[test]
fn a_kept_drawing_follows_edits_as_opening_them_would() {
    let home = "thing home\n  appearance.fill.color: #FFFFFF\n  state.local: { $rows: list<text> = [\"a\", \"b\"] }\n\n  \
        thing card\n    structure.instance: card\n    title: \"One\"\n\n  \
        thing row\n    structure.each: $rows as $row\n    content.text.value: \"row {$row}\"\n\n  \
        thing marker\n    identity.id: \"marker\"\n    content.text.value: \"off\"\n\n  \
        thing late\n    existence.mounted: @{\"marker\"}.content.text.value == \"on\"\n    content.text.value: \"late\"\n";
    let card = "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"Card\" }\n  \
        appearance.fill.color: #FF0000\n  content.text.value: $title\n\n  thing body\n    content.text.value: \"body\"\n";
    let document = texts(&[("screens/home.dsn", home), ("templates/card.dsn", card)]);
    let color = |r, g, b| Value::Color(crate::value::Color { r, g, b, a: 255 });
    let edits = [
        ("pages/home.dsn#home@appearance.fill.color", color(0, 255, 0)),
        ("templates/card.dsn#card@appearance.fill.color", color(0, 0, 255)),
        ("templates/card.dsn#card/body@content.text.value", text("body 2")),
        ("pages/home.dsn#home/row@content.text.value", text("a row")),
        ("pages/home.dsn#home/marker@content.text.value", text("on")),
        ("pages/home.dsn#home/marker@identity.id", text("mark")),
        ("pages/home.dsn#home/row@existence.opacity", Value::Number(0.5)),
        ("pages/home.dsn#home@appearance.fill.color", color(1, 2, 3)),
    ]
    .map(|(line, value)| (line.to_string(), value));
    crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
    let opened = follow_edits(document, "home", &scope(), &edits);
    assert_eq!(opened, [false, false, false, false, true, true, true, false]);
    use crate::runtime::canvas::Unfollowed::{Document, Mount};
    assert_eq!(crate::runtime::canvas::UNFOLLOWED.with(|why| why.take()), [Mount, Mount, Document]);
}

/// The App's Properties panel drawn while property-row's own lines change:
/// every row is an instance, and each edit updates the kept drawing.
#[test]
fn the_properties_panel_follows_edits_to_its_rows_template() {
    let edits = [
        ("templates/property-row.dsn#property-row@layout.distribution.gap", Value::Number(3.0)),
        ("templates/property-row.dsn#property-row@layout.distribution.padding.vertical", Value::Number(6.0)),
    ]
    .map(|(line, value)| (line.to_string(), value));
    let opened = follow_edits(
        playground(),
        "properties-panel",
        &Scope { example: Some("selected"), ..scope() },
        &edits,
    );
    assert_eq!(opened, [false, false], "an edited value opened the panel's tree again");
}

/// 08 §9.1: updating a kept drawing reads again only the things whose
/// lines may have changed, and every other node is the one it gave before.
#[test]
fn an_update_reads_again_only_what_may_have_changed() {
    let home = "thing home\n  appearance.fill.color: #FFFFFF\n\n  thing title\n    content.text.value: \"Title\"\n\n  \
        thing list\n\n    thing first\n      content.text.value: \"First\"\n\n    \
        thing second\n      content.text.value: \"Second\"\n";
    let mut document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let draw = |document: &Value, drawings: &mut crate::runtime::canvas::Drawings| {
        items(&crate::runtime::canvas::expand(document, &target, &scope, None, Some(drawings)).unwrap().0)[0]
            .clone()
    };
    let before = draw(&document, &mut drawings);
    let command = record(&[
        ("op", Value::symbol("set")),
        ("target", text("pages/home.dsn#home/list/second@content.text.value")),
        ("value", text("Changed")),
    ]);
    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
    document = field(&done, "document");
    let reads = || crate::runtime::canvas::PROPERTY_READS.with(std::cell::Cell::get);
    let read = reads();
    let after = draw(&document, &mut drawings);
    assert_eq!(reads() - read, 1, "an update read things whose lines did not change");
    let shared =
        |a: &Value, b: &Value| matches!((a, b), (Value::Record(a), Value::Record(b)) if Rc::ptr_eq(a, b));
    let at = |root: &Value, id: &str| node(root, &format!("pages/home.dsn#home{id}"));
    assert!(shared(&at(&before, "/title"), &at(&after, "/title")), "an unchanged node was made again");
    assert!(shared(&at(&before, "/list/first"), &at(&after, "/list/first")));
    assert!(!shared(&at(&before, "/list/second"), &at(&after, "/list/second")));
    assert_eq!(property(&at(&after, "/list/second"), "content.text.value"), Some(text("Changed")));
}

/// 08 §9.1: a thing whose line an earlier thing reads (`@child`) still
/// gives its own new value when the kept drawing is updated, as opening
/// the document gives it, and a thing neither reads keeps its node.
#[test]
fn a_line_read_by_an_earlier_thing_updates_both() {
    let home = "thing home\n  content.text.value: @child.content.text.value\n\n  \
        thing child\n    content.text.value: \"one\"\n\n  thing other\n    content.text.value: \"other\"\n";
    let mut document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let draw = |document: &Value, drawings: Option<&mut crate::runtime::canvas::Drawings>| {
        items(&crate::runtime::canvas::expand(document, &target, &scope, None, drawings).unwrap().0)[0]
            .clone()
    };
    let before = draw(&document, Some(&mut drawings));
    let command = record(&[
        ("op", Value::symbol("set")),
        ("target", text("pages/home.dsn#home/child@content.text.value")),
        ("value", text("two")),
    ]);
    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
    document = field(&done, "document");
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let opened = opens();
    let after = draw(&document, Some(&mut drawings));
    assert_eq!(opens(), opened, "the edit opened the tree again");
    assert!(after.same(&draw(&document, None)), "the kept drawing differs from opening the document");
    let at = |root: &Value, id: &str| node(root, &format!("pages/home.dsn#home{id}"));
    assert_eq!(property(&after, "content.text.value"), Some(text("two")));
    assert_eq!(property(&at(&after, "/child"), "content.text.value"), Some(text("two")));
    let shared =
        |a: &Value, b: &Value| matches!((a, b), (Value::Record(a), Value::Record(b)) if Rc::ptr_eq(a, b));
    assert!(shared(&at(&before, "/other"), &at(&after, "/other")), "an unchanged node was made again");
}

/// 08 §9.1: a map line whose entries only change order is a new value
/// (05 §7.2 equality ignores the order, `keys` does not): the kept drawing
/// follows it in place, and the thing that writes it and the thing that
/// reads it give the new order, as opening the document gives them.
#[test]
fn a_map_edited_only_in_order_updates_what_reads_it() {
    let home = "thing home\n\n  thing a\n    content.text.value: \"a\"\n    \
        content.text.run-styles: { bold: { weight: 700 }, italic: { italic: true } }\n\n  \
        thing b\n    content.text.value: join(keys(@a.content.text.run-styles), \",\")\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let line = "pages/home.dsn#home/a@content.text.run-styles";
    let style = |key: &str, value: Value| record(&[(key, value)]);
    let reordered = record(&[
        ("italic", style("italic", Value::Boolean(true))),
        ("bold", style("weight", Value::Number(700.0))),
    ]);
    let target = target(&document, "home");
    let read = |document: &Value| {
        let (drawn, _, _) =
            crate::runtime::canvas::expand(document, &target, &scope().value(), None, None).unwrap();
        assert_eq!(field(&items(&drawn)[0], "diagnostics"), Value::list(vec![]));
        property(&node(&items(&drawn)[0], "pages/home.dsn#home/b"), "content.text.value")
    };
    assert_eq!(read(&document), Some(text("bold,italic")));
    assert_eq!(read(&set_line(&document, line, reordered.clone())), Some(text("italic,bold")));
    crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
    let opened = follow_edits(document, "home", &scope(), &[(line.to_string(), reordered)]);
    assert_eq!(opened, [false], "the reordered map opened the tree again");
    assert_eq!(crate::runtime::canvas::UNFOLLOWED.with(|why| why.take()), []);
}

/// 08 §9.1 item 3: a kept drawing followed in place depends on the
/// environment fields its tree depends on now, as opening the document
/// does: not on one only an old line read, nor on one a derived value no
/// line reads any more read, nor on one a line another line now overrides
/// read; still on one a state's default read when the tree was mounted.
#[test]
fn a_followed_drawing_depends_only_on_the_fields_its_tree_reads() {
    let card = "thing card\n  structure.template: true\n  \
        content.text.value: \"{self.responsive.viewport.width}\"\n";
    let home = "thing home\n  state.local: { $h: number = @home.responsive.viewport.height }\n  \
        state.derived: { $d: text = \"{@home.responsive.density}\" }\n  \
        content.text.value: \"{@home.responsive.orientation} {$d}\"\n\n  \
        thing a\n    content.text.value: \"{$h}\"\n\n  \
        thing c\n    structure.instance: card\n    content.text.value: false ? \"own\" : none\n";
    let document = texts(&[("screens/home.dsn", home), ("templates/card.dsn", card)]);
    let target = target(&document, "home");
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let (_, _, reads) =
        crate::runtime::canvas::expand(&document, &target, &scope().value(), None, Some(&mut drawings))
            .unwrap();
    let all = [
        "responsive.density",
        "responsive.orientation",
        "responsive.viewport.height",
        "responsive.viewport.width",
    ];
    assert_eq!(reads, all);
    let edits = [
        ("pages/home.dsn#home@content.text.value", text("fixed"), vec![all[2], all[3]]),
        ("pages/home.dsn#home/c@content.text.value", text("own"), vec![all[2]]),
    ];
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let mut document = document;
    for (line, value, expected) in edits {
        document = set_line(&document, line, value);
        let opened = opens();
        let (_, _, kept) =
            crate::runtime::canvas::expand(&document, &target, &scope().value(), None, Some(&mut drawings))
                .unwrap();
        assert_eq!(opens(), opened, "{line}: the edit opened the tree again");
        let (_, _, fresh) =
            crate::runtime::canvas::expand(&document, &target, &scope().value(), None, None).unwrap();
        assert_eq!(kept, expected, "{line}");
        assert_eq!(fresh, expected, "{line}: opening the document");
    }
}

/// 08 §9.1 item 3: what a mount reads stays a field the drawing depends
/// on, though the node that read it later computes without it or goes,
/// and also once the kept drawing follows an edit in place.
#[test]
fn a_drawing_depends_on_what_its_mount_read() {
    let width = crate::runtime::globals::default_environment().viewport.width;
    let field = ["responsive.viewport.width"];
    // A thing whose default fails at this width is let go with its nodes
    // (R7013); at another width it mounts.
    let gone = format!(
        "thing home\n\n  thing a\n    state.derived: {{ $w = @home.responsive.viewport.width }}\n    \
        state.local: {{ $k: symbol = 1 / ($w - {width}) > 0 ? wide : narrow }}\n    content.text.value: \"a\"\n"
    );
    let document = texts(&[("screens/home.dsn", &gone)]);
    let (drawn, _, reads) =
        crate::runtime::canvas::expand(&document, &target(&document, "home"), &scope().value(), None, None)
            .unwrap();
    assert_eq!(reads, field);
    let a = node(&items(&drawn)[0], "pages/home.dsn#home/a");
    assert!(diagnostics(&a).iter().any(|d| d.starts_with("R7013")), "{:?}", diagnostics(&a));
    // A default that read a derived value the open computes again without
    // the field keeps what it read at mount; an edit of another line
    // keeps the drawing and the field.
    let recomputed = "thing home\n  state.derived: { $d = count(@home.structure.children) < 2 ? \
        \"{@home.responsive.viewport.width}\" : \"two\" }\n  content.text.value: \"{$d}\"\n\n  \
        thing a\n    state.local: { $s: text = $d }\n    content.text.value: \"{$s}\"\n\n  \
        thing b\n    content.text.value: \"b\"\n";
    let document = texts(&[("screens/home.dsn", recomputed)]);
    let target = target(&document, "home");
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let (drawn, _, reads) =
        crate::runtime::canvas::expand(&document, &target, &scope().value(), None, Some(&mut drawings))
            .unwrap();
    assert_eq!(reads, field);
    let root = &items(&drawn)[0];
    assert_eq!(property(root, "content.text.value"), Some(text("two")));
    assert_eq!(
        property(&node(root, "pages/home.dsn#home/a"), "content.text.value"),
        Some(text(&format!("{width}")))
    );
    let edited = set_line(&document, "pages/home.dsn#home/b@content.text.value", text("b2"));
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let opened = opens();
    let (_, _, kept) =
        crate::runtime::canvas::expand(&edited, &target, &scope().value(), None, Some(&mut drawings))
            .unwrap();
    assert_eq!(opens(), opened, "the edit opened the tree again");
    assert_eq!(kept, field, "the kept drawing lost what its mount read");
}

/// 08 §9.1: a line a local state's default or a `structure.each` source
/// reads is a mount input: an edit of it opens the tree again, which gives
/// what opening the new document gives.
#[test]
fn an_edit_read_by_a_state_default_or_an_each_source_opens_the_tree_again() {
    let home = "thing home\n\n  thing first\n    content.text.value: \"a,b\"\n\n  \
        thing second\n    content.text.value: \"a,b\"\n\n  \
        thing label\n    state.local: { $label: text = @first.content.text.value }\n    \
        content.text.value: $label\n\n  \
        thing row\n    structure.each: split(@second.content.text.value, \",\") as $part\n    \
        content.text.value: $part\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let (before, _, _) =
        crate::runtime::canvas::expand(&document, &target, &scope().value(), None, None).unwrap();
    assert_eq!(field(&items(&before)[0], "diagnostics"), Value::list(vec![]));
    let label = node(&items(&before)[0], "pages/home.dsn#home/label");
    assert_eq!(property(&label, "content.text.value"), Some(text("a,b")));
    let edits = [
        ("pages/home.dsn#home/first@content.text.value".to_string(), text("a,b,c")),
        ("pages/home.dsn#home/second@content.text.value".to_string(), text("a,b,c")),
    ];
    crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
    let opened = follow_edits(document, "home", &scope(), &edits);
    assert_eq!(opened, [true, true], "an edit a mount input reads updated the tree in place");
    let mount = crate::runtime::canvas::Unfollowed::Mount;
    assert_eq!(crate::runtime::canvas::UNFOLLOWED.with(|why| why.take()), [mount, mount]);
}

/// 08 §9.1: an update whose document differs only in a warning the check
/// gives (D6202, a line not in normal form) draws every node with the new
/// diagnostics, as opening the document gives them.
#[test]
fn an_edit_that_only_changes_warnings_draws_them_on_every_node() {
    let home = "thing home\n  content.text.value: \"one\"\n\n  \
        thing a\n    identity.tags: [a, b]\n    content.text.value: \"a\"\n\n  \
        thing b\n    content.text.value: \"b\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    let Value::Record(original) = &document else { panic!("a record") };
    let Ok(written) = crate::eval::package_map::written_value(&document) else { panic!("a document") };
    let mut package = written.package;
    let tree = package.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let a = tree.things.iter().position(|thing| &*thing.name == "a").unwrap();
    tree.things[a].properties[0].1.value =
        Value::expr(crate::syntax::node::Node::List { items: vec![Value::symbol("a"), Value::symbol("b")] });
    let built = crate::eval::package_map::with_package(original, &package);
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let opened = opens();
    crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
    let (kept, _, _) =
        crate::runtime::canvas::expand(&built, &target, &scope, None, Some(&mut drawings)).unwrap();
    assert_eq!(opens(), opened, "the edit opened the tree again");
    assert_eq!(crate::runtime::canvas::UNFOLLOWED.with(|why| why.take()), []);
    let (fresh, _, _) = crate::runtime::canvas::expand(&built, &target, &scope, None, None).unwrap();
    assert!(kept.same(&fresh), "the kept drawing differs from the opened one");
    let codes = diagnostics(&node(&items(&kept)[0], "pages/home.dsn#home/a"));
    assert!(codes.iter().any(|code| code.starts_with("D6202")), "{codes:?}");
}

/// 08 §9.1: an update that reports a runtime diagnostic is left to opening
/// the tree, which gives what opening the new document gives; a drawing
/// whose opening reported or drew a `uid()` is not kept.
#[test]
fn a_drawing_that_reports_or_draws_a_uid_is_opened_again() {
    let home = "thing home\n  state.local: { $zero: number = 0 }\n  content.text.value: \"one\"\n\n  \
        thing a\n    content.text.size: 10\n    content.text.value: \"a\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let edits = [(
        "pages/home.dsn#home/a@content.text.size".to_string(),
        crate::syntax::parse_expr("10 / $zero").unwrap(),
    )];
    crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
    assert_eq!(follow_edits(document, "home", &scope(), &edits), [true]);
    let effects = crate::runtime::canvas::Unfollowed::Effects;
    assert_eq!(crate::runtime::canvas::UNFOLLOWED.with(|why| why.take()), [effects]);
    for home in [
        "thing home\n  state.local: { $id: text = uid() }\n  content.text.value: $id\n",
        "thing home\n  state.local: { $zero: number = 0 }\n  content.text.size: 10 / $zero\n",
    ] {
        let document = texts(&[("screens/home.dsn", home)]);
        let target = target(&document, "home");
        let mut drawings = crate::runtime::canvas::Drawings::default();
        crate::runtime::canvas::expand(&document, &target, &scope().value(), None, Some(&mut drawings))
            .unwrap();
        assert_eq!(drawings.held(), 0, "{home}: the drawing was kept");
    }
}

/// Every simple constant property value of a template file (a number,
/// text, color or boolean on a key without arguments), changed: the line
/// and the new value. Things are visited in tree pre-order.
fn changed_constants(document: &Value, file: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let root = field(&field(document, "templates"), file);
    let mut stack = vec![(root, String::new())];
    while let Some((thing, parent)) = stack.pop() {
        let Value::Text(name) = field(&thing, "name") else { continue };
        let path = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
        if let Value::Record(members) = field(&thing, "properties") {
            for (key, member) in members.iter().filter(|(key, _)| !key.contains('(')) {
                let changed = match field(member, "value") {
                    Value::Number(n) => Value::Number(n + 1.0),
                    Value::Text(t) => Value::text(&format!("{t}x")),
                    Value::Boolean(b) => Value::Boolean(!b),
                    Value::Color(c) => Value::Color(crate::value::Color { r: c.g, g: c.b, b: c.r, a: c.a }),
                    _ => continue,
                };
                out.push((format!("templates/{file}.dsn#{path}@{key}"), changed));
            }
        }
        for child in children(&thing).into_iter().rev() {
            stack.push((child, path.clone()));
        }
    }
    out
}

/// 08 §9.1, the App's own templates: every simple constant value of a
/// drawn template and of the templates it instantiates, changed one by
/// one through the editor's `set`, gives the kept drawing what opening
/// the new document gives. Refused edits are left out; value changes that
/// no mount read update in place, and the others open the tree again only
/// for a mount read or a line lowered elsewhere.
#[test]
fn the_apps_templates_follow_every_constant_edit_as_opening_them_would() {
    let pairs: [(&str, &[&str]); 4] = [
        ("properties-panel", &["properties-panel", "property-group", "property-row"]),
        ("toolbar", &["toolbar", "tool-button"]),
        ("layer-row", &["layer-row"]),
        ("selection-mark", &["selection-mark", "selection-handle"]),
    ];
    let mut in_place = 0;
    for (root, files) in pairs {
        let mut document = playground();
        let edits: Vec<(String, Value)> =
            files.iter().flat_map(|file| changed_constants(&document, file)).collect();
        let accepted: Vec<(String, Value)> = edits
            .into_iter()
            .filter(|(line, value)| {
                let command =
                    record(&[("op", Value::symbol("set")), ("target", text(line)), ("value", value.clone())]);
                let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
                let ok = field(&done, "refusal") == Value::None;
                if ok {
                    document = field(&done, "document");
                }
                ok
            })
            .collect();
        crate::runtime::canvas::UNFOLLOWED.with(|why| why.borrow_mut().clear());
        let opened = follow_edits(playground(), root, &scope(), &accepted);
        in_place += opened.iter().filter(|opened| !**opened).count();
        // Each edit that opened the tree again did so because a mount read
        // it or its line is lowered elsewhere, never for another reason.
        let why = crate::runtime::canvas::UNFOLLOWED.with(|why| why.take());
        assert_eq!(why.len(), opened.iter().filter(|opened| **opened).count(), "{root}");
        let (mount, lines) =
            (crate::runtime::canvas::Unfollowed::Mount, crate::runtime::canvas::Unfollowed::Lines);
        assert!(why.iter().all(|why| [mount, lines].contains(why)), "{root}: {why:?}");
    }
    assert!(in_place > 20, "only {in_place} edits updated a kept drawing");
}

/// 08 §8.1 item 3: a check after an edit prepares and hashes again only the
/// file the edit changed, and walks again only the trees an edit can
/// change; the rest comes from the check before. The editor remembers a command's
/// result, so the next command starts from it.
#[test]
fn a_check_after_an_edit_prepares_only_the_file_it_changed() {
    let mut document = playground();
    let prepared = || crate::check::PREPARED_FILES.with(std::cell::Cell::get);
    crate::check::clear_cache();
    crate::editor::clear_cache();
    // The constant edits that change the document: a gray color, for one,
    // turns into itself. Each starts from the result of the one before.
    let mut counts = Vec::new();
    let mut walks = Vec::new();
    let mut hashes = Vec::new();
    let hashed = || crate::check::HASHED_TEXT.with(std::cell::Cell::get);
    for (line, value) in changed_constants(&document, "editor-workspace") {
        let command = record(&[("op", Value::symbol("set")), ("target", text(&line)), ("value", value)]);
        let before = prepared();
        let walked = crate::check::WALKED_FILES.with(std::cell::Cell::get);
        let text = hashed();
        let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
        let edited = field(&done, "document");
        if field(&done, "refusal") == Value::None && !edited.same(&document) {
            walks.push(crate::check::WALKED_FILES.with(std::cell::Cell::get) - walked);
            hashes.push(hashed() - text);
            counts.push(prepared() - before);
            document = edited;
        }
        if counts.len() == 3 {
            break;
        }
    }
    assert_eq!(counts, [1, 1, 1], "files prepared by each edit's check");
    // Each check walks again only the edited file and the files that read
    // it: fewer than the files with trees, which a whole check walks.
    let files = |kind: &str| match field(&document, kind) {
        Value::Record(files) => files.len(),
        _ => 0,
    };
    let with_trees = files("pages") + files("templates");
    assert!(walks.iter().all(|walked| (1..with_trees).contains(walked)), "{walks:?} of {with_trees}");
    // An edit of a line that no other file reads walks only its own file.
    assert!(walks.contains(&1), "{walks:?}");
    // And it hashes the text of the file it printed, not the whole
    // document's canonical text.
    crate::check::clear_cache();
    let whole = hashed();
    let written = crate::eval::package_map::written_value(&document).unwrap();
    let bytes = crate::check::checked(&written.package).1.unwrap();
    let whole = hashed() - whole;
    assert_eq!(whole as u64, bytes, "a whole check hashes every file's text");
    assert!(hashes.iter().all(|text| (1..whole).contains(text)), "{hashes:?} of {whole}");
}

/// 08 §8.1 item 3: a check that reuses the files of the check before gives
/// what a whole check gives, and its files what the whole document gave,
/// for every constant edit of some of the App's own files and for an
/// edit that adds a thing.
#[test]
fn checks_after_the_apps_edits_give_what_whole_checks_give() {
    crate::check::VERIFY_CHECKS.with(|on| on.set(true));
    crate::check::clear_cache();
    crate::editor::clear_cache();
    let verified = || crate::check::VERIFIED.with(std::cell::Cell::get);
    let before = verified();
    let mut document = playground();
    let mut accepted = 0;
    for file in ["editor-workspace", "layer-row", "property-row"] {
        for (line, value) in changed_constants(&document, file) {
            let command = record(&[("op", Value::symbol("set")), ("target", text(&line)), ("value", value)]);
            let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
            let changed = field(&done, "document");
            if field(&done, "refusal") == Value::None && !changed.same(&document) {
                document = changed;
                accepted += 1;
            }
        }
    }
    let placement =
        record(&[("at", Value::symbol("inside")), ("target", text("templates/layer-row.dsn#layer-row"))]);
    let command = record(&[("op", Value::symbol("add")), ("placement", placement)]);
    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
    assert_eq!(field(&done, "refusal"), Value::None);
    crate::check::VERIFY_CHECKS.with(|on| on.set(false));
    assert!(accepted > 50, "only {accepted} edits changed the document");
    assert!(verified() - before > accepted, "only {} checks reused an earlier one", verified() - before);
}

/// The room an engine gives its drawings, every part counted as its fits
/// count it: never more than it holds
/// (an_engines_room_is_never_more_than_it_holds).
fn engine_bytes(h: &mut Harness) -> usize {
    h.rt.w.room(&mut h.rt.g, usize::MAX)
}

/// An expression for a text of `15 << (4 * levels)` code points, made in
/// place with `replace`, so that only what keeps its value holds it.
fn big_text(letter: char, levels: usize) -> String {
    let piece = |count: usize| std::iter::repeat_n(letter, count).collect::<String>();
    let mut made = format!("\"{}\"", piece(15));
    for _ in 0..levels {
        made = format!("replace({made}, \"{letter}\", \"{}\")", piece(16));
    }
    made
}

/// 08 §9.1: any engine keeps the drawings its `expand` calls open, with no
/// setting: a drawing its tasks ask for again with the same inputs is not
/// opened again. The drawings never weigh more than what the engine holds
/// itself, after every call and every task: a drawing of a scope only the
/// call held goes at once, also between the calls of one task, and once
/// the engine lets go of what it held, the drawings it no longer has room
/// for go when the task ends. The text the engine holds in its state is
/// part of its room.
#[test]
fn an_engine_keeps_its_drawings_within_its_own_size() {
    let probe = "thing probe\n  content.text.value: \"drawn\"\n\n  thing a\n    content.text.value: \"a\"\n";
    let call = |data: &str, seed: &str| {
        format!(
            "expand(parse-package(self.data.package.files).document, \"pages/probe.dsn#probe\", {{ \
            environment: {{}}, modes: {{}}, arguments: {{}}, states: {{}}, data: {data}, statuses: {{}}, \
            forced: {{}}, now: $opened, seed: {seed} }})[0].properties[\"content.text.value\"]"
        )
    };
    let unread = format!("{{ unread: {} }}", big_text('x', 4));
    let home = format!(
        "thing home\n  state.local: {{ $opened: time = now(), $n: number = 0, $held: text = {} }}\n  \
        interaction.pointer.click: set $n = $n + 1\n  \
        interaction.pointer.double-click: [set $n = -1, set $held = \"\"]\n  \
        interaction.pointer.press: set $n = 100\n  interaction.pointer.context: set $n = 200\n  \
        state.derived: {{\n    $drawn = $n >= 0 ? {} : \"\",\n    \
        $many = $n == 200 ? map(range(8), $i -> {}) : [],\n  }}\n",
        big_text('h', 4),
        call(&format!("$n == 100 ? {unread} : {{}}"), "0"),
        call(&unread, "$i"),
    );
    let sources = [("screens/home.dsn", home.as_str()), ("screens/probe.dsn", probe)];
    let package = crate::runtime::tests::package("home", &sources);
    let mut files: Vec<(String, Vec<u8>)> = vec![("package.dsn".to_string(), MANIFEST.as_bytes().to_vec())];
    files.extend(sources.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_package_files(files);
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let home = h.find("screens/home.dsn#home");
    assert_eq!(h.state(home, "drawn"), text("drawn"));
    let within = |h: &mut Harness| {
        let held = h.rt.w.drawings.held();
        let room = engine_bytes(h);
        assert!(held <= room, "{held} bytes kept in an engine of {room}");
        held
    };
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    for _ in 0..3 {
        h.click(home);
        assert_eq!(h.state(home, "drawn"), text("drawn"));
        assert!(within(&mut h) > 0, "the engine kept no drawing");
    }
    assert_eq!(opens(), before, "a drawing asked for again was opened again");
    let small = within(&mut h);
    // A scope of about 1 MiB that only the call held: its drawing goes.
    h.fire(home, "interaction.pointer.press", Payload::none());
    assert_eq!(h.state(home, "drawn"), text("drawn"));
    assert_eq!(opens(), before + 1);
    assert_eq!(within(&mut h), small, "the drawing of the large scope stayed");
    // Eight such calls in one task: each drawing goes before the next call.
    crate::runtime::canvas::PEAK.with(|peak| peak.set(0));
    h.fire(home, "interaction.pointer.context", Payload::none());
    assert_eq!(h.state(home, "many"), Value::list(vec![text("drawn"); 8]));
    assert_eq!(opens(), before + 9);
    assert_eq!(within(&mut h), small);
    let peak = crate::runtime::canvas::PEAK.with(std::cell::Cell::get);
    assert!(peak < small + (3 << 20) / 2, "the drawings of one task held {peak} bytes together");
    // A task that draws nothing and lets the engine's text go.
    h.fire(home, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(home, "drawn"), text(""));
    assert_eq!(within(&mut h), 0, "a drawing heavier than the engine stayed");
    // What the room counts, the engine really holds.
    let room = engine_bytes(&mut h);
    clear_caches();
    let before = desen_counting_allocator::held();
    drop(h);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(room <= freed, "the room is {room} where the engine holds {freed}");
}

/// 08 §9.1: a drawing whose scope holds 128 MiB the drawing never reads,
/// in a room of 1 MiB, goes as soon as the room is fitted, whatever else
/// asks for it; drawings that fit stay.
#[test]
fn a_drawing_heavier_than_the_room_goes_at_once() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
    let target = target(&document, "home");
    let room = 1 << 20;
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let small = Scope { seed: 1.0, ..scope() }.value();
    crate::runtime::canvas::expand(&document, &target, &small, None, Some(&mut drawings)).unwrap();
    let one = drawings.within(room).held();
    assert!(one > 0 && one <= room, "{one}");
    for seed in 2..6u32 {
        let unread = Value::list(
            (0..8).map(|part| Value::text(&format!("{seed}{part}{}", "x".repeat(16 << 20)))).collect(),
        );
        let probe = unread.clone();
        let scope = Scope { seed: f64::from(seed), data: vec![("unread", unread)], ..scope() }.value();
        let (node, _, _) =
            crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
        assert_eq!(property(&items(&node)[0], "content.text.value"), Some(text("home")));
        assert!(drawings.held() >= 128 << 20, "{} bytes: the scope was not weighed", drawings.held());
        assert_eq!(drawings.within(room).held(), one, "seed {seed}: {} bytes kept", drawings.held());
        drop(scope);
        assert!(probe.held_once(), "seed {seed}: the drawing that went still holds its scope");
    }
}

/// 08 §9.1: over a long session of drawings with ever new inputs, the kept
/// drawings never weigh more than the room: the most recently used stay
/// while they fit, those of one document share its program and document,
/// and a room smaller than one drawing keeps none.
#[test]
fn kept_drawings_stay_within_the_engine_over_a_long_session() {
    let home = "thing home\n  content.text.value: \"home\"\n\n  thing a\n    content.text.value: \"a\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let draw = |drawings: &mut crate::runtime::canvas::Drawings, now: f64| {
        let scope = Scope { now, ..scope() }.value();
        crate::runtime::canvas::expand(&document, &target, &scope, None, Some(drawings)).unwrap();
    };
    let mut measure = crate::runtime::canvas::Drawings::default();
    draw(&mut measure, 1.0);
    let one = measure.held();
    draw(&mut measure, 2.0);
    // What a second drawing of the same document adds: its own part.
    let own = measure.held() - one;
    assert!(own > 0 && own < one, "{own} of {one}");
    let room = one * 5 / 2;
    let mut drawings = crate::runtime::canvas::Drawings::default();
    for step in 0..50u32 {
        draw(&mut drawings, 2_000.0 + f64::from(step));
        let held = drawings.within(room).held();
        assert!(held <= room, "step {step}: {held} bytes kept");
        assert!(held >= drawings.whole(), "step {step}: {held} weighs less than the drawings hold");
    }
    // The most recent drawings that fit stay: one with the program and
    // the document, the others with their own parts.
    let kept = 1 + (room - one) / own;
    assert!((2..50).contains(&kept), "{kept}");
    assert_eq!(drawings.held(), one + (kept - 1) * own, "the {kept} most recent drawings are not kept");
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    for step in 0..kept {
        draw(&mut drawings, 2_049.0 - step as f64);
    }
    assert_eq!(opens(), before, "a kept drawing was opened again");
    draw(&mut drawings, 2_049.0 - kept as f64);
    assert_eq!(opens(), before + 1, "a drawing that went was kept");
    // What was used least recently goes first, not what was made first.
    drawings.within(room);
    draw(&mut drawings, 2_049.0 - kept as f64);
    assert_eq!(opens(), before + 1, "the most recently used drawing went");
    draw(&mut drawings, 2_049.0);
    assert_eq!(opens(), before + 2, "the least recently used drawing stayed");
    let mut small = crate::runtime::canvas::Drawings::default();
    draw(&mut small, 1.0);
    assert_eq!(small.within(one - 1).held(), 0, "a drawing heavier than the room stayed");
}

/// 08 §9.1: a kept drawing is weighed by the bytes it holds, its scope
/// included, not by its nodes: the same small tree with a 1 MiB and an
/// 8 MiB value in its scope weighs that much more, and only the lighter
/// one fits a room between them.
#[test]
fn a_drawing_is_weighed_by_what_it_holds() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
    let target = target(&document, "home");
    let scope_with =
        |bytes: usize| Scope { data: vec![("unread", Value::text(&"x".repeat(bytes)))], ..scope() }.value();
    let (light, heavy) = (scope_with(1 << 20), scope_with(8 << 20));
    let held = |scope: &Value, drawings: &mut crate::runtime::canvas::Drawings| {
        crate::runtime::canvas::expand(&document, &target, scope, None, Some(drawings)).unwrap();
        drawings.held()
    };
    let weigh = |scope: &Value| held(scope, &mut crate::runtime::canvas::Drawings::default());
    let (one, eight) = (weigh(&light), weigh(&heavy));
    assert!(one >= 1 << 20, "{one}");
    assert!(eight >= one + (7 << 20), "{one} and {eight}: the scope's value was not weighed");
    let room = one + (1 << 20);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    assert_eq!(held(&light, &mut drawings), one);
    assert_eq!(drawings.within(room).held(), one, "a lighter drawing fits the room");
    // The heavier drawing shares the lighter one's program and document.
    let both = held(&heavy, &mut drawings);
    let (own, document, program) = drawings.parts()[0];
    assert_eq!(own + document + program, eight, "the heavier drawing weighs otherwise when it is not alone");
    assert_eq!(both, one + own);
    assert!(own >= 8 << 20, "{own}");
    assert_eq!(drawings.within(room).held(), one, "the heavier drawing stayed, or the lighter one went");
}

/// 08 §9.1: when the engine's room shrinks, the kept drawings that no
/// longer fit go at once, also when the next `expand` fails before it
/// would keep anything.
#[test]
fn a_shrinking_engine_lets_kept_drawings_go_at_once() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
    let target = target(&document, "home");
    let mut drawings = crate::runtime::canvas::Drawings::default();
    for now in [1.0, 2.0] {
        let scope = Scope { now, ..scope() }.value();
        crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    }
    let both = drawings.held();
    assert!(both > 0, "the drawings were not kept");
    let (own, shared, program) = drawings.parts()[0];
    let newest = own + shared + program;
    assert!(newest < both);
    assert_eq!(drawings.within(both - 1).held(), newest, "the newest drawing went, or the older one stayed");
    assert!(
        drawings.within(both / 2).held() <= both / 2,
        "{} bytes kept within {}",
        drawings.held(),
        both / 2
    );
    let missing = crate::runtime::canvas::expand(
        &document,
        "pages/home.dsn#missing",
        &scope().value(),
        None,
        Some(&mut drawings),
    );
    assert!(missing.is_err());
    assert!(drawings.held() <= both / 2);
}

/// Sets `line` to `value` and returns the new document.
fn set_line(document: &Value, line: &str, value: Value) -> Value {
    let command = record(&[("op", Value::symbol("set")), ("target", text(line)), ("value", value)]);
    let (done, _) = crate::editor::run_command(document, &command, None, None).unwrap();
    assert_eq!(field(&done, "refusal"), Value::None, "{line}");
    field(&done, "document")
}

/// 08 §9.1: a long session that writes "one" and "two" in turn holds the
/// same tree throughout. The kept drawing's weight follows what it holds:
/// what an update replaces is taken off once nothing else holds it, so the
/// weight stays where the whole drawing weighs and never below it, it
/// keeps fitting a room of two and a half times that, and no edit opens
/// it again.
#[test]
fn a_drawing_edited_back_and_forth_keeps_its_weight() {
    let home = "thing home\n  content.text.value: \"one\"\n\n  thing a\n    content.text.value: \"a\"\n";
    let mut document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    let whole = drawings.held();
    let room = whole * 5 / 2;
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    for step in 0..400u64 {
        let value = if step % 2 == 0 { "two" } else { "one" };
        document = set_line(&document, "pages/home.dsn#home@content.text.value", text(value));
        let (node, _, _) =
            crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
        assert_eq!(property(&items(&node)[0], "content.text.value"), Some(text(value)));
        let held = drawings.within(room).held();
        assert!(held > 0, "step {step}: the drawing was let go");
        assert!(held >= drawings.whole(), "step {step}: weighs {held}, less than it holds");
        assert!(held.abs_diff(whole) <= whole / 16, "step {step}: weighs {held} against {whole}");
    }
    assert_eq!(opens(), before, "an edit opened the tree again");
}

/// Opens `root` of `document` under `scope`, edits `line` to `value`, and
/// follows the edit; returns the drawings and the tree before and after.
fn follow_one_edit(
    document: &Value,
    root: &str,
    scope: &Value,
    line: &str,
    value: Value,
) -> (crate::runtime::canvas::Drawings, Value, Value) {
    let target = target(document, root);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    let draw = |document: &Value, drawings: Option<&mut crate::runtime::canvas::Drawings>| {
        items(&crate::runtime::canvas::expand(document, &target, scope, None, drawings).unwrap().0)[0].clone()
    };
    let before = draw(document, Some(&mut drawings));
    assert!(drawings.held() >= drawings.whole());
    let edited = set_line(document, line, value);
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let opened = opens();
    let after = draw(&edited, Some(&mut drawings));
    assert_eq!(opens(), opened, "the edit opened the tree again");
    assert!(after.same(&draw(&edited, None)), "the kept drawing differs from the opened one");
    (drawings, before, after)
}

/// 08 §9.1: a kept drawing never weighs less than it holds. A template's
/// root shows a 512 KiB argument the scope still holds; an edit of the
/// root's line to a short literal lets the line's value go, not the
/// argument, and a room of one byte less than it holds lets it go.
#[test]
fn a_kept_drawing_never_weighs_less_than_it_holds() {
    let children: String =
        (0..1000).map(|i| format!("\n  thing c{i}\n    content.text.value: \"child {i}\"\n")).collect();
    let label = format!(
        "thing label\n  structure.template: true\n  structure.parameters: {{ $label: text = \"\" }}\n  \
        content.text.value: $label\n{children}"
    );
    let document = texts(&[("screens/home.dsn", "thing home\n"), ("templates/label.dsn", &label)]);
    let x = Value::text(&"x".repeat(512 << 10));
    let scope = Scope { arguments: vec![("label", x.clone())], ..scope() }.value();
    let (mut drawings, before, after) = follow_one_edit(
        &document,
        "label",
        &scope,
        "templates/label.dsn#label@content.text.value",
        text("small"),
    );
    assert_eq!(property(&before, "content.text.value"), Some(x));
    assert_eq!(property(&after, "content.text.value"), Some(text("small")));
    assert_eq!(field(&after, "diagnostics"), Value::list(vec![]));
    let child = |tree: &Value| items(&field(tree, "children"))[0].clone();
    let (Value::Record(a), Value::Record(b)) = (child(&before), child(&after)) else { panic!() };
    assert!(Rc::ptr_eq(&a, &b), "an unchanged child was made again");
    let (held, whole) = (drawings.held(), drawings.whole());
    assert!(held >= whole, "the drawings weigh {held} and hold {whole}");
    assert_eq!(drawings.within(whole - 1).held(), 0, "a room smaller than what it holds kept the drawing");
}

/// 08 §9.1: a literal an unchanged thing still holds from the program the
/// drawing was opened with stays weighed when an edit moves the drawing to
/// a new program.
#[test]
fn an_old_literal_an_unchanged_thing_holds_stays_weighed() {
    let big = "y".repeat(512 << 10);
    let home = format!(
        "thing home\n  content.text.value: \"one\"\n\n  thing a\n    content.text.value: \"{big}\"\n"
    );
    let document = texts(&[("screens/home.dsn", &home)]);
    let (drawings, _, after) = follow_one_edit(
        &document,
        "home",
        &scope().value(),
        "pages/home.dsn#home@content.text.value",
        text("two"),
    );
    assert_eq!(property(&after, "content.text.value"), Some(text("two")));
    let (held, whole) = (drawings.held(), drawings.whole());
    assert!(held >= whole, "the drawings weigh {held} and hold {whole}");
    let own = drawings.parts()[0].0;
    assert!(own >= 512 << 10, "{own}: the old literal is not in the drawing's own part");
}

/// 08 §9.1: an example argument the scope's argument overrides is held by
/// the drawing's canvas, not by its tree; it stays weighed when an edit
/// moves the drawing to a new program.
#[test]
fn an_example_the_scope_overrides_stays_weighed() {
    let big = "z".repeat(512 << 10);
    let card = format!(
        "thing card\n  structure.template: true\n  structure.parameters: {{ $label: text = \"\" }}\n  \
        structure.example: [{{ name: a, arguments: {{ label: \"{big}\" }} }}]\n  content.text.value: $label\n\n  \
        thing mark\n    content.text.value: \"one\"\n"
    );
    let document = texts(&[("screens/home.dsn", "thing home\n"), ("templates/card.dsn", &card)]);
    let scope = Scope { example: Some("a"), arguments: vec![("label", text("x"))], ..scope() }.value();
    let (drawings, _, after) = follow_one_edit(
        &document,
        "card",
        &scope,
        "templates/card.dsn#card/mark@content.text.value",
        text("two"),
    );
    assert_eq!(property(&after, "content.text.value"), Some(text("x")));
    let (held, whole) = (drawings.held(), drawings.whole());
    assert!(held >= whole, "the drawings weigh {held} and hold {whole}");
    let own = drawings.parts()[0].0;
    assert!(own >= 512 << 10, "{own}: the example is not in the drawing's own part");
}

/// 08 §9.1: drawings of one document hold its program and document once:
/// together they weigh less than each kept alone, never less than they
/// hold.
#[test]
fn drawings_of_one_document_count_its_program_and_document_once() {
    let document = tab();
    let target = target(&document, "tab");
    let alone = |example: &'static str| {
        let mut drawings = crate::runtime::canvas::Drawings::default();
        let scope = Scope { example: Some(example), ..scope() }.value();
        crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
        drawings.held()
    };
    let mut drawings = crate::runtime::canvas::Drawings::default();
    for example in ["inactive", "active"] {
        let scope = Scope { example: Some(example), ..scope() }.value();
        crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    }
    let held = drawings.held();
    assert!(held < alone("inactive") + alone("active"), "{held}: the shared parts were counted twice");
    let parts = drawings.parts();
    let (shared, program) = (parts[0].1, parts[0].2);
    assert_eq!(held, parts.iter().map(|(own, _, _)| own).sum::<usize>() + shared + program);
    assert!(held >= drawings.whole());
    // Drawings of two documents hold each one's document and program.
    let other = set_line(&document, "templates/tab.dsn#tab/mark@content.text.value", text("other"));
    let mut two = crate::runtime::canvas::Drawings::default();
    for (document, example) in [(&document, "inactive"), (&other, "active")] {
        let scope = Scope { example: Some(example), ..scope() }.value();
        crate::runtime::canvas::expand(document, &target, &scope, None, Some(&mut two)).unwrap();
    }
    let parts = two.parts();
    let held = two.held();
    assert_eq!(held, parts.iter().map(|(own, document, program)| own + document + program).sum::<usize>());
    assert!(held >= two.whole());
}

/// 08 §9.1: a document part the new document holds anew, equal to the
/// old one, counts for what its new allocation holds, larger than the old
/// one here.
#[test]
fn a_document_part_made_anew_is_weighed() {
    let home = "thing home\n  content.text.value: \"one\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    let edited = set_line(&document, "pages/home.dsn#home@content.text.value", text("two"));
    let Value::Record(fields) = &edited else { panic!() };
    let mut fields = (**fields).clone();
    assert_eq!(fields.get("images"), Some(&Value::list(vec![])));
    fields.insert(Rc::from("images"), Value::list(Vec::with_capacity(1 << 16)));
    let edited = Value::record(fields);
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    crate::runtime::canvas::expand(&edited, &target, &scope, None, Some(&mut drawings)).unwrap();
    assert_eq!(opens(), before, "the edit opened the tree again");
    let document = drawings.parts()[0].1;
    assert!(document >= (1 << 16) * std::mem::size_of::<Value>(), "{document}: the new list was not counted");
    assert!(drawings.held() >= drawings.whole());
}

/// `value` with the member at `path` replaced by what `make` gives for it,
/// each container on the way made anew.
fn rebuilt(value: &Value, path: &[&str], make: &dyn Fn(&Value) -> Value) -> Value {
    let Some((step, rest)) = path.split_first() else { return make(value) };
    match value {
        Value::Record(fields) => {
            let mut fields = (**fields).clone();
            let member = fields.get(step).cloned().unwrap_or_else(|| panic!("no {step}"));
            fields.insert(Rc::from(*step), rebuilt(&member, rest, make));
            Value::record(fields)
        }
        Value::List(list) => {
            let mut items: Vec<Value> = list.iter().cloned().collect();
            let at: usize = step.parse().unwrap();
            items[at] = rebuilt(&items[at], rest, make);
            Value::list(items)
        }
        _ => panic!("{value:?} has no {step}"),
    }
}

/// 08 §9.1: a thing's part the new document makes anew, equal to the old
/// one, counts for what its new allocation holds.
#[test]
fn a_things_part_made_anew_is_weighed() {
    let home = "thing home\n  content.text.value: \"one\"\n\n  thing a\n    content.text.value: \"a\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let target = target(&document, "home");
    let scope = scope().value();
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    let edited = set_line(&document, "pages/home.dsn#home@content.text.value", text("two"));
    let edited = rebuilt(&edited, &["pages", "home", "things", "0", "children"], &|children| {
        let Value::List(children) = children else { panic!("{children:?}") };
        let mut made = Vec::with_capacity(1 << 16);
        made.extend(children.iter().cloned());
        Value::list(made)
    });
    let opens = || crate::runtime::canvas::OPENS.with(std::cell::Cell::get);
    let before = opens();
    crate::runtime::canvas::expand(&edited, &target, &scope, None, Some(&mut drawings)).unwrap();
    assert_eq!(opens(), before, "the edit opened the tree again");
    let document = drawings.parts()[0].1;
    assert!(document >= (1 << 16) * std::mem::size_of::<Value>(), "{document}: the new list was not counted");
    assert!(drawings.held() >= drawings.whole());
}

/// 08 §9.1: a value an edit replaces while something else still holds it
/// stays counted, and is taken off once nothing but the drawing's release
/// list holds it.
#[test]
fn a_released_value_is_taken_off_once_nothing_else_holds_it() {
    let big = "w".repeat(512 << 10);
    let home =
        format!("thing home\n  content.text.value: \"{big}\"\n\n  thing a\n    content.text.value: \"a\"\n");
    let document = texts(&[("screens/home.dsn", &home)]);
    let (mut drawings, _, _) = follow_one_edit(
        &document,
        "home",
        &scope().value(),
        "pages/home.dsn#home@content.text.value",
        text("a"),
    );
    let held = drawings.held();
    assert!(held >= drawings.whole());
    // Other documents push the edited one's programs out of the compile
    // cache; the old literal is then held by the release list alone.
    for i in 0..16 {
        let other = texts(&[("screens/home.dsn", &format!("thing home\n  content.text.value: \"{i}\"\n"))]);
        crate::runtime::canvas::expand(&other, &target(&other, "home"), &scope().value(), None, None)
            .unwrap();
    }
    drawings.drain();
    let drained = drawings.held();
    assert!(drained + (512 << 10) <= held, "{held} then {drained}: the released literal was not taken off");
    assert!(drained >= drawings.whole());
}

/// 08 §9.1: a kept drawing's set of the lines its mount read (here 500,
/// which a later sibling's state default reads) is weighed from above:
/// letting it go gives back no more than the weight counts.
#[test]
fn a_drawings_mount_set_is_weighed_from_above() {
    let children: String =
        (0..500).map(|i| format!("\n  thing c{i}\n    content.text.value: \"c{i}\"\n")).collect();
    let read: Vec<String> = (0..500).map(|i| format!("@c{i}.content.text.value")).collect();
    let home = format!(
        "thing home\n{children}\n  thing reader\n    state.local: {{ $all: list<text> = [{}] }}\n    \
        content.text.value: \"{{count($all)}}\"\n",
        read.join(", ")
    );
    let document = texts(&[("screens/home.dsn", &home)]);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(
        &document,
        &target(&document, "home"),
        &scope().value(),
        None,
        Some(&mut drawings),
    )
    .unwrap();
    assert!(drawings.held() > 0, "the drawing was not kept");
    let (counted, mounted) = drawings.take_mounted();
    assert!(mounted.len() >= 500, "{} lines: the mount read too few lines", mounted.len());
    let before = desen_counting_allocator::held();
    drop(mounted);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(counted >= freed, "the mount set weighs {counted} and holds {freed}");
}

/// 08 §9.1: a kept drawing's set of released allocations keeps its
/// buckets when the values go: its weight counts the set at the largest it
/// was, never below what letting it go gives back.
#[test]
fn a_drawings_release_set_is_weighed_from_above_after_removals() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(
        &document,
        &target(&document, "home"),
        &scope().value(),
        None,
        Some(&mut drawings),
    )
    .unwrap();
    assert!(drawings.held() > 0, "the drawing was not kept");
    let values = (0..896).map(|i| Value::text(&format!("released {i}"))).collect();
    let (counted, tops) = drawings.release_and_take_tops(values);
    assert!(tops.is_empty(), "a released value nothing else held stayed listed");
    let before = desen_counting_allocator::held();
    drop(tops);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(counted >= freed, "the release set weighs {counted} and holds {freed}");
}

/// Opens `home` of a one-file document with drawings kept.
fn kept(home: &str) -> crate::runtime::canvas::Drawings {
    let document = texts(&[("screens/home.dsn", home)]);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    crate::runtime::canvas::expand(
        &document,
        &target(&document, "home"),
        &scope().value(),
        None,
        Some(&mut drawings),
    )
    .unwrap();
    assert!(drawings.held() > 0, "the drawing was not kept");
    drawings
}

/// What the allocator gets back when `part` goes.
fn freed<T>(part: T) -> usize {
    let before = desen_counting_allocator::held();
    drop(part);
    usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0)
}

/// 08 §9.1: the tables a kept drawing's world fills on the canvas are
/// weighed from above, each part on its own: the clock steps its lines
/// read and the budgets of its nested computations.
#[test]
fn a_drawings_world_tables_are_weighed_from_above() {
    let steps: String = (0..300).map(|k| format!("    $t{k} = now({}ms),\n", 16 + k)).collect();
    let read: Vec<String> = (0..300).map(|k| format!("$t{k}")).collect();
    let chain: String = (1..60).map(|k| format!("    $d{k} = $d{} + 1,\n", k - 1)).collect();
    let home = format!(
        "thing home\n  state.derived: {{\n{steps}    $d0 = 0,\n{chain}  }}\n  \
        content.text.value: \"{{count([{}])}} {{$d59}}\"\n",
        read.join(", ")
    );
    fn part<T>(home: &str, name: &str, take: impl FnOnce(&mut crate::runtime::world::World) -> T) {
        let mut drawings = kept(home);
        let (counted, part) = drawings.take_from_world(take);
        let freed = freed(part);
        assert!(freed > 0, "{name}: the drawing filled none");
        assert!(counted >= freed, "{name} weigh {counted} and hold {freed}");
    }
    part(&home, "clock steps", |w| std::mem::take(&mut w.clocks));
    part(&home, "budgets", |w| std::mem::take(&mut w.budgets));
}

/// The bytes `w` counts for its part `name`.
fn world_part(w: &crate::runtime::world::World, name: &str) -> usize {
    let mut bytes = None;
    w.weigh_parts(&mut crate::base::hash::WordSet::default(), &mut |part, counted| {
        if part == name {
            bytes = Some(counted);
        }
    });
    bytes.unwrap_or_else(|| panic!("the world has no part {name}"))
}

/// 08 §9.1: the state histories a world holds, and the things' stacks
/// with their undo steps, weigh at least what letting them go gives back.
/// A canvas runs no handler and fills none; an engine's are weighed here.
#[test]
fn histories_weigh_at_least_what_they_hold() {
    let home = "thing home\n  state.local: { $n: number = 0, $t: text = \"\" }\n  state.history: { $n, $t }\n  \
        interaction.pointer.click: [increment $n, set $t = \"step {$n}\"]\n";
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", home)]);
    let mut h = Harness::launch(&package);
    let home = h.find("screens/home.dsn#home");
    for _ in 0..60 {
        h.click(home);
    }
    let counted = world_part(&h.rt.w, "history");
    let history = std::mem::take(&mut h.rt.w.history);
    let freed = freed(history);
    assert!(freed > 0, "the histories held nothing");
    assert!(counted >= freed, "the histories weigh {counted} and hold {freed}");
    // The undo steps live in the things' stacks, weighed with the things.
    let with = world_part(&h.rt.w, "things");
    let before = desen_counting_allocator::held();
    for entry in &mut h.rt.w.things {
        if let Some(thing) = entry.rec.as_mut() {
            drop(thing.own.history.take());
            drop(thing.template_decls.history.take());
        }
    }
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    let counted = with - world_part(&h.rt.w, "things");
    assert!(freed > 60 * std::mem::size_of::<Value>(), "{freed}: the stacks held no undo steps");
    assert!(counted >= freed, "the stacks weigh {counted} and hold {freed}");
}

/// 08 §9.1: a kept drawing's world holds requests though a canvas opens
/// none: their weight is at least what letting them go gives back.
#[test]
fn a_drawings_requests_are_weighed() {
    let mut drawings = kept("thing home\n  content.text.value: \"home\"\n");
    let w = drawings.newest_world();
    let counted = world_part(w, "requests");
    // Made before, so that only the drawing's own requests are measured.
    let spare = crate::runtime::requests::Requests::default();
    let requests = std::mem::replace(&mut w.requests, spare);
    let freed = freed(requests);
    assert!(freed > 0, "the requests hold nothing");
    assert!(counted >= freed, "the requests weigh {counted} and hold {freed}");
}

/// 08 §9.1: a kept drawing's program counts its own allocation, its
/// program's and its diagnostics', at least what letting each go gives
/// back.
#[test]
fn a_programs_allocations_are_weighed() {
    let home = "thing home\n  identity.tags: [a, b]\n  content.text.value: \"home\"\n";
    let plain = texts(&[("screens/home.dsn", home)]);
    // Tags written as an expression give a warning, so the diagnostics
    // hold one.
    let Value::Record(original) = &plain else { panic!("a record") };
    let Ok(written) = crate::eval::package_map::written_value(&plain) else { panic!("a document") };
    let mut package = written.package;
    let tree = package.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.things.iter().position(|thing| &*thing.name == "home").unwrap();
    tree.things[root].properties[0].1.value =
        Value::expr(crate::syntax::node::Node::List { items: vec![Value::symbol("a"), Value::symbol("b")] });
    let document = crate::eval::package_map::with_package(original, &package);
    let (parts, freed) = crate::runtime::canvas::compiled_parts(&document);
    assert_eq!(freed.len(), 4);
    for (name, freed) in freed {
        let counted = parts.iter().find(|(part, _)| *part == name).map_or(0, |(_, bytes)| *bytes);
        assert!(freed > 0, "letting the {name} go gave nothing back");
        assert!(counted >= freed, "the {name} weighs {counted} and holds {freed}");
    }
    let diagnostics = parts.iter().find(|(part, _)| *part == "diagnostics").map_or(0, |(_, bytes)| *bytes);
    assert!(diagnostics > 2 * std::mem::size_of::<usize>(), "the document gave no warning");
}

/// 08 §9.1: a kept drawing's runtime holds allocations of its own beside
/// its world and graph: its read owner and its list of retainers' reports.
/// A kept drawing's runtime starts no reports, but the list is weighed all
/// the same. Its weight counts at least what letting them go gives back.
#[test]
fn a_drawings_runtime_is_weighed() {
    let mut drawings = kept("thing home\n  content.text.value: \"home\"\n");
    let reports = crate::runtime::Reports::new();
    drawings.newest_runtime().take_touched(&reports);
    let counted = drawings.newest_part("runtime");
    // Made before, so that only the drawing's own are measured.
    let spare = Rc::new(());
    let runtime = drawings.newest_runtime();
    let owner = std::mem::replace(&mut runtime.read_owner, spare);
    let list = std::mem::take(&mut runtime.reports);
    assert_eq!(Rc::strong_count(&owner), 1, "something else holds the drawing's read owner");
    assert_eq!(list.len(), 1, "the retainer's reports were not started");
    let freed = freed(owner) + freed(list);
    assert!(counted >= freed, "the runtime weighs {counted} and holds {freed}");
}

/// 08 §9.1: the slot a kept drawing takes in the list of kept drawings
/// weighs at least what the allocator gives it.
#[test]
fn a_drawings_slot_is_weighed() {
    let drawings = kept("thing home\n  content.text.value: \"home\"\n");
    let slot = crate::runtime::canvas::drawing_slot();
    let counted = drawings.newest_part("drawing");
    assert!(slot > 0);
    assert!(counted >= slot, "the drawing's slot weighs {counted} and holds {slot}");
}

/// 08 §9.1: the list of kept drawings holds no slot for a drawing that
/// went: fitting gives the space back.
#[test]
fn kept_drawings_hold_no_empty_slot() {
    let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
    let target = target(&document, "home");
    let mut drawings = crate::runtime::canvas::Drawings::default();
    for seed in 0..5u32 {
        let scope = Scope { seed: f64::from(seed), ..scope() }.value();
        crate::runtime::canvas::expand(&document, &target, &scope, None, Some(&mut drawings)).unwrap();
    }
    assert!(drawings.empty_slots() > 0, "the list grew to exactly five");
    let (own, shared, program) = drawings.parts()[0];
    assert_eq!(drawings.within(own + shared + program).held(), own + shared + program);
    assert_eq!(drawings.empty_slots(), 0, "the list holds slots for drawings that went");
}

/// Empties the caches that may share a drawing's parts, so that what
/// dropping drawings frees is all they hold.
fn clear_caches() {
    crate::runtime::canvas::clear_cache();
    crate::check::clear_cache();
    crate::editor::clear_cache();
}

/// What the allocator gets back when `drawings` goes, the caches emptied
/// first: all the drawings hold once nothing else holds their parts.
fn freed_by(drawings: crate::runtime::canvas::Drawings) -> usize {
    clear_caches();
    let before = desen_counting_allocator::held();
    drop(drawings);
    usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0)
}

/// Opens `root` of `document` with `scope` into `drawings`.
fn open(document: &Value, root: &str, scope: &Value, drawings: &mut crate::runtime::canvas::Drawings) {
    let target = target(document, root);
    crate::runtime::canvas::expand(document, &target, scope, None, Some(drawings)).unwrap();
}

/// A named way to fill kept drawings.
type Case = (&'static str, Box<dyn Fn(&mut crate::runtime::canvas::Drawings)>);

/// Kept drawings of the kinds their weight counts: small and large trees,
/// long expressions, scope arguments, examples, the app's workspace
/// followed through edits, checker call types, clock steps and a line
/// edited back and forth.
fn weighing_cases() -> Vec<Case> {
    type Drawings = crate::runtime::canvas::Drawings;
    vec![
        (
            "a small tree",
            Box::new(|drawings: &mut Drawings| {
                let document = texts(&[("screens/home.dsn", "thing home\n  content.text.value: \"home\"\n")]);
                open(&document, "home", &scope().value(), drawings);
            }),
        ),
        (
            "1000 children in eight drawings",
            Box::new(|drawings: &mut Drawings| {
                let body: String = (0..1000)
                    .map(|i| {
                        format!(
                            "  thing t{i}\n    content.text.value: \"text {i}\"\n    geometry.size.width: {}\n",
                            10 + i % 300
                        )
                    })
                    .collect();
                let document = texts(&[("screens/home.dsn", &format!("thing home\n{body}"))]);
                for seed in 0..8u32 {
                    open(&document, "home", &Scope { seed: f64::from(seed), ..scope() }.value(), drawings);
                }
            }),
        ),
        (
            "environments a kept drawing reads the same",
            Box::new(|drawings: &mut Drawings| {
                let document = texts(&[(
                    "pages/home.dsn",
                    "page home\n\nthing home\n  structure.screen: true\n  \
                     content.text.value: \"{self.responsive.density}\"\n",
                )]);
                let viewport = |width: f64| {
                    record(&[(
                        "viewport",
                        record(&[("width", Value::Number(width)), ("height", Value::Number(480.0))]),
                    )])
                };
                for (width, other) in [(320.0, "a"), (321.0, "b"), (322.0, "c")] {
                    let scope = Scope {
                        environments: vec![
                            ("pages/home.dsn#home".to_string(), viewport(width)),
                            (other.repeat(64 << 10), viewport(100.0)),
                        ],
                        ..scope()
                    };
                    open(&document, "home", &scope.value(), drawings);
                }
            }),
        ),
        (
            "200 long expressions",
            Box::new(|drawings: &mut Drawings| {
                let body: String = (0..200)
                    .map(|i| {
                        let parts: Vec<String> = (0..40).map(|k| format!("\"p{i}-{k}\"")).collect();
                        format!("  thing e{i}\n    content.text.value: join([{}], \"\")\n", parts.join(", "))
                    })
                    .collect();
                let document = texts(&[("screens/home.dsn", &format!("thing home\n{body}"))]);
                open(&document, "home", &scope().value(), drawings);
            }),
        ),
        (
            "a scope argument the root line lets go",
            Box::new(|drawings: &mut Drawings| {
                let children: String = (0..1000)
                    .map(|i| format!("\n  thing c{i}\n    content.text.value: \"child {i}\"\n"))
                    .collect();
                let label = format!(
                    "thing label\n  structure.template: true\n  structure.parameters: {{ $label: text = \"\" }}\n  \
                    content.text.value: $label\n{children}"
                );
                let document =
                    texts(&[("screens/home.dsn", "thing home\n"), ("templates/label.dsn", &label)]);
                let scope =
                    Scope { arguments: vec![("label", Value::text(&"x".repeat(512 << 10)))], ..scope() };
                let scope = scope.value();
                open(&document, "label", &scope, drawings);
                let edited =
                    set_line(&document, "templates/label.dsn#label@content.text.value", text("small"));
                open(&edited, "label", &scope, drawings);
            }),
        ),
        (
            "an old literal an unchanged thing holds",
            Box::new(|drawings: &mut Drawings| {
                let big = "y".repeat(512 << 10);
                let home = format!(
                    "thing home\n  content.text.value: \"one\"\n\n  thing a\n    content.text.value: \"{big}\"\n"
                );
                let document = texts(&[("screens/home.dsn", &home)]);
                open(&document, "home", &scope().value(), drawings);
                let edited = set_line(&document, "pages/home.dsn#home@content.text.value", text("two"));
                open(&edited, "home", &scope().value(), drawings);
            }),
        ),
        (
            "an example the scope overrides",
            Box::new(|drawings: &mut Drawings| {
                let big = "z".repeat(512 << 10);
                let card = format!(
                    "thing card\n  structure.template: true\n  structure.parameters: {{ $label: text = \"\" }}\n  \
                    structure.example: [{{ name: a, arguments: {{ label: \"{big}\" }} }}]\n  \
                    content.text.value: $label\n\n  thing mark\n    content.text.value: \"one\"\n"
                );
                let document = texts(&[("screens/home.dsn", "thing home\n"), ("templates/card.dsn", &card)]);
                let scope =
                    Scope { example: Some("a"), arguments: vec![("label", text("x"))], ..scope() }.value();
                open(&document, "card", &scope, drawings);
                let edited =
                    set_line(&document, "templates/card.dsn#card/mark@content.text.value", text("two"));
                open(&edited, "card", &scope, drawings);
            }),
        ),
        (
            "the app's workspace examples followed through edits",
            Box::new(|drawings: &mut Drawings| {
                let mut document = playground();
                let edits = changed_constants(&document, "editor-workspace");
                for example in ["in-use", "empty"] {
                    open(
                        &document,
                        "editor-workspace",
                        &Scope { example: Some(example), ..scope() }.value(),
                        drawings,
                    );
                }
                for (line, value) in edits.into_iter().take(3) {
                    let command =
                        record(&[("op", Value::symbol("set")), ("target", text(&line)), ("value", value)]);
                    let (done, _) = crate::editor::run_command(&document, &command, None, None).unwrap();
                    if field(&done, "refusal") != Value::None {
                        continue;
                    }
                    document = field(&done, "document");
                    for example in ["in-use", "empty"] {
                        let scope = Scope { example: Some(example), ..scope() }.value();
                        open(&document, "editor-workspace", &scope, drawings);
                    }
                }
            }),
        ),
        (
            "call types the checker records",
            Box::new(|drawings: &mut Drawings| {
                let nested = format!("{}$i{}", "[".repeat(40), "]".repeat(40));
                let lines: String =
                    (0..200).map(|k| format!("    $d{k} = map(range(3), $i -> {nested}),\n")).collect();
                let home =
                    format!("thing home\n  state.derived: {{\n{lines}  }}\n  content.text.value: \"home\"\n");
                let document = texts(&[("screens/home.dsn", &home)]);
                open(&document, "home", &scope().value(), drawings);
            }),
        ),
        (
            "steps of now() a drawing reads",
            Box::new(|drawings: &mut Drawings| {
                let lines: String = (0..3000).map(|k| format!("    $t{k} = now({}ms),\n", 16 + k)).collect();
                let read: Vec<String> = (0..3000).map(|k| format!("$t{k}")).collect();
                let home = format!(
                    "thing home\n  state.derived: {{\n{lines}  }}\n  content.text.value: \"{{count([{}])}}\"\n",
                    read.join(", ")
                );
                let document = texts(&[("screens/home.dsn", &home)]);
                open(&document, "home", &scope().value(), drawings);
            }),
        ),
        (
            "a line written \"one\" and \"two\" in turn",
            Box::new(|drawings: &mut Drawings| {
                let home =
                    "thing home\n  content.text.value: \"one\"\n\n  thing a\n    content.text.value: \"a\"\n";
                let mut document = texts(&[("screens/home.dsn", home)]);
                open(&document, "home", &scope().value(), drawings);
                for step in 0..20 {
                    let value = if step % 2 == 0 { "two" } else { "one" };
                    document = set_line(&document, "pages/home.dsn#home@content.text.value", text(value));
                    open(&document, "home", &scope().value(), drawings);
                }
            }),
        ),
    ]
}

/// 08 §9.1: kept drawings never weigh less than they hold, measured by the
/// allocator: for each case, everything else that held their parts is
/// gone, and dropping them gives back no more than they weigh.
#[test]
fn kept_drawings_weigh_at_least_what_letting_them_go_frees() {
    for (name, build) in weighing_cases() {
        let mut drawings = crate::runtime::canvas::Drawings::default();
        build(&mut drawings);
        drawings.drain();
        let held = drawings.held();
        assert!(held > 0, "{name}: nothing was kept");
        let freed = freed_by(drawings);
        assert!(held >= freed, "{name}: the drawings weigh {held} and hold {freed}");
    }
}

/// 08 §9.1: each part of a kept drawing's own weight, its world's parts by
/// name among them, holds no more than the weight counts for it: let go
/// alone, it gives the allocator back no more, in every case. A part
/// smaller than what the whole weight counts over would pass the test of
/// the whole; here it cannot.
#[test]
fn every_part_of_a_kept_drawing_weighs_at_least_what_it_holds() {
    let mut filled = std::collections::BTreeSet::new();
    for (name, build) in weighing_cases() {
        let mut drawings = crate::runtime::canvas::Drawings::default();
        build(&mut drawings);
        drawings.drain();
        clear_caches();
        for (part, counted, freed) in drawings.let_parts_go() {
            assert!(counted >= freed, "{name}: the {part} weighs {counted} and holds {freed}");
            if freed > 0 {
                filled.insert(part);
            }
        }
    }
    // The parts the cases fill, each let go at least once.
    for part in [
        "drawing",
        "key",
        "graph",
        "things",
        "slots",
        "copies",
        "nodes",
        "leaf info",
        "fixed leaves",
        "globals",
        "readout epochs",
        "canvas",
        "environment",
        "clocks",
        "budgets",
        "requests",
        "runtime",
        "node",
        "opened",
        "mounted",
        "reads",
        "lists",
        "released",
    ] {
        assert!(filled.contains(part), "no case fills the {part}");
    }
}

/// 08 §9.1: each part of a world holds no more than the weight counts for
/// it, also the parts the cases of kept drawings leave empty: history,
/// persistence, watchers and navigation, filled here by an engine. A
/// task's requests and emits are left out: a kept drawing holds none (a
/// test build checks every one), and its weight does not count what a
/// task holds.
#[test]
fn every_part_of_an_engines_world_weighs_at_least_what_it_holds() {
    let history = "thing s\n  state.local: { $n = 0, $double = 0, $log: list<number> = [] }\n  \
        state.history: { $n, $double }\n  state.persistence: { $n key \"count\" }\n  \
        logic.when($n, changes): [if event.value > 0 then set $double = 2 * event.value, add event.value to $log]\n  \
        interaction.pointer.click: increment $n\n";
    let visit = "thing s\n  structure.screen: true\n  interaction.pointer.click: navigate other\n";
    let other = "thing other\n  structure.screen: true\n  navigation.transition: instant\n  \
        interaction.pointer.click: navigate back\n";
    let fails = "thing s\n  state.local: { $zero: number = 0, $x: number = 0 }\n  \
        interaction.pointer.click: set $x = 1 / $zero\n";
    let designs: [(&[(&str, &str)], usize); 3] = [
        (&[("screens/s.dsn", history)], 5),
        (&[("screens/s.dsn", visit), ("screens/other.dsn", other)], 1),
        (&[("screens/s.dsn", fails)], 2),
    ];
    let mut filled = std::collections::BTreeSet::new();
    for (files, clicks) in designs {
        let package = crate::runtime::tests::package("s", files);
        let mut h = Harness::launch(&package);
        let s = h.find("screens/s.dsn#s");
        for _ in 0..clicks {
            h.click(s);
        }
        clear_caches();
        for (part, counted, freed) in h.rt.w.let_parts_go() {
            if ["requests", "emits"].contains(&part) {
                continue;
            }
            assert!(counted >= freed, "the {part} weighs {counted} and holds {freed}");
            if freed > 0 {
                filled.insert(part);
            }
        }
    }
    for part in [
        "things",
        "slots",
        "copies",
        "watchers",
        "nodes",
        "leaf info",
        "fixed leaves",
        "globals",
        "environment",
        "diagnostics",
        "reported",
        "persisted",
        "marks",
        "store",
        "live",
        "destinations",
        "budgets",
        "history",
    ] {
        assert!(filled.contains(part), "no design fills the {part}");
    }
}

/// 08 §9.1: when the last kept drawing goes, the engine gives its slot in
/// the list back too.
#[test]
fn an_engine_gives_back_the_slot_of_its_last_drawing() {
    let home = "thing home\n  state.local: { $zero: number = 0 }\n  content.text.value: \"one\"\n\n  \
        thing a\n    content.text.size: 10\n    content.text.value: \"a\"\n";
    let document = texts(&[("screens/home.dsn", home)]);
    let mut drawings = crate::runtime::canvas::Drawings::default();
    open(&document, "home", &scope().value(), &mut drawings);
    assert!(drawings.held() > 0, "the drawing was not kept");
    // An edit whose drawing reports is opened again, and not kept.
    let edited = set_line(
        &document,
        "pages/home.dsn#home/a@content.text.size",
        crate::syntax::parse_expr("10 / $zero").unwrap(),
    );
    open(&edited, "home", &scope().value(), &mut drawings);
    assert_eq!(drawings.held(), 0, "the reporting drawing was kept");
    assert!(drawings.empty_slots() > 0, "the list gave its slot back by itself");
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", "thing home\n")]);
    let mut h = Harness::launch(&package);
    let drawings = crate::runtime::canvas::fit_in_engine(drawings, &mut h.rt);
    assert_eq!(drawings.empty_slots(), 0, "the engine holds the slot of a drawing that went");
}

/// 08 §9.1: the room an engine gives its drawings is never more than the
/// engine holds: letting the engine go, its drawings gone first, gives the
/// allocator back at least the room.
#[test]
fn an_engines_room_is_never_more_than_it_holds() {
    let probe = "thing probe\n  content.text.value: \"drawn\"\n\n  thing a\n    content.text.value: \"a\"\n";
    let home = format!(
        "thing home\n  state.local: {{ $opened: time = now(), $n: number = 0, $held: text = {}, \
        $list: list<text> = [{}] }}\n  interaction.pointer.click: set $n = $n + 1\n  state.derived: {{\n    \
        $drawn = expand(parse-package(self.data.package.files).document, \"pages/probe.dsn#probe\", {{ \
        environment: {{}}, modes: {{}}, arguments: {{}}, states: {{}}, data: {{}}, statuses: {{}}, forced: {{}}, \
        now: $opened, seed: 0 }})[0].properties[\"content.text.value\"],\n  }}\n",
        big_text('h', 3),
        big_text('l', 3),
    );
    let sources = [("screens/home.dsn", home.as_str()), ("screens/probe.dsn", probe)];
    let package = crate::runtime::tests::package("home", &sources);
    let mut files: Vec<(String, Vec<u8>)> = vec![("package.dsn".to_string(), MANIFEST.as_bytes().to_vec())];
    files.extend(sources.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())));
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_package_files(files);
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let home = h.find("screens/home.dsn#home");
    for _ in 0..3 {
        h.click(home);
    }
    assert_eq!(h.state(home, "drawn"), text("drawn"));
    let room = h.rt.w.room(&mut h.rt.g, usize::MAX);
    assert!(room >= 2 * 61_440, "{room}: the texts the engine holds alone are not in its room");
    drop(std::mem::take(&mut h.rt.w.drawings));
    clear_caches();
    let before = desen_counting_allocator::held();
    drop(h);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(room <= freed, "the room is {room} where the engine holds {freed}");
}

/// 08 §9.1: a value the engine holds that something outside the engine
/// also holds is not the engine's own: its room counts the text the engine
/// holds alone and leaves out the one the test also holds, and letting the
/// engine go gives the allocator back at least the room.
#[test]
fn an_engines_room_leaves_out_what_others_also_hold() {
    let home = format!(
        "thing home\n  state.local: {{ $own: text = {}, $outside: text = \"\" }}\n\n  \
        thing field\n    input.type: line\n    input.commit: set $outside = event.value\n",
        big_text('w', 3)
    );
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", home.as_str())]);
    let mut h = Harness::launch(&package);
    let (home, field) = (h.find("screens/home.dsn#home"), h.find("screens/home.dsn#home/field"));
    let outside = Value::text(&"o".repeat(1 << 20));
    let commit = record(&[
        ("value", outside.clone()),
        ("cause", Value::symbol("enter")),
        ("changed", Value::Boolean(true)),
    ]);
    h.fire(field, "input.commit", Payload::record(commit));
    assert_eq!(h.state(home, "outside"), outside);
    assert!(!outside.held_once(), "the engine holds a copy of its own");
    let room = engine_bytes(&mut h);
    assert!(room >= 61_440, "{room}: the text the engine holds alone is not in its room");
    clear_caches();
    let before = desen_counting_allocator::held();
    drop(h);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(room <= freed, "the room is {room} where the engine holds {freed}");
    assert!(outside.held_once());
}

/// 08 §9.1: the room weighs a result when it changes. A value the engine
/// held alone when weighed stays in the room while the engine holds it,
/// though something else takes it too; once the engine lets it go, the
/// room leaves it out at once.
#[test]
fn an_engines_room_keeps_a_weighed_value_until_the_engine_lets_it_go() {
    let home = format!(
        "thing home\n  state.local: {{ $own: text = {} }}\n  interaction.pointer.click: set $own = \"\"\n",
        big_text('w', 3)
    );
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", home.as_str())]);
    let mut h = Harness::launch(&package);
    let home = h.find("screens/home.dsn#home");
    // The results the room counts, settled as it settles them.
    let sole = |h: &mut Harness| {
        engine_bytes(h);
        h.rt.g.sole_bytes()
    };
    let weighed = sole(&mut h);
    assert!(weighed >= 61_440, "{weighed}: the text is not in the room");
    let kept = h.state(home, "own");
    assert_eq!(sole(&mut h), weighed, "the engine still holds the text");
    h.click(home);
    let left = sole(&mut h);
    assert!(left + 61_440 <= weighed, "{left} of {weighed}: the text the engine let go stayed in its room");
    assert!(kept.held_once());
}

/// 08 §9.1: the part of an engine's room its thing tables give is never
/// more than letting them go gives the allocator back, with 3000 things
/// whose lines were read and fill their tables.
#[test]
fn an_engines_room_counts_its_thing_tables_from_below() {
    let body: String = (0..3000)
        .map(|i| {
            format!(
                "\n  thing t{i}\n    content.text.value: \"t\"\n    geometry.size.width: {}\n    \
                appearance.fill.color: #FF0000\n",
                10 + i % 7
            )
        })
        .collect();
    let home = format!("thing home\n{body}");
    let package = crate::runtime::tests::package("home", &[("screens/home.dsn", home.as_str())]);
    let mut h = Harness::launch(&package);
    for i in 0..3000 {
        let thing = h.find(&format!("screens/home.dsn#home/t{i}"));
        for path in ["content.text.value", "geometry.size.width", "appearance.fill.color"] {
            h.leaf(thing, path);
        }
    }
    let with = engine_bytes(&mut h);
    let things = std::mem::take(&mut h.rt.w.things);
    let part = with - engine_bytes(&mut h);
    let before = desen_counting_allocator::held();
    drop(things);
    let freed = usize::try_from(before - desen_counting_allocator::held()).unwrap_or(0);
    assert!(part <= freed, "the thing tables give {part} where they hold {freed}");
    assert!(2 * part >= freed, "{part} of {freed}: the thing tables are hardly counted");
}
