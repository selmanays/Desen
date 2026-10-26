#![allow(dead_code)]
//! `expand` (spec 08 §9.1–§9.2): the App's real pages, examples and scope.

use std::path::Path;

use super::runtime_support::*;
use desen_core::base::archive::archive_folder;
use desen_core::eval::package_map::package_value;
use desen_core::syntax::document::Content;
use desen_core::value::Record;

/// The `desen::Package` of a package folder, as `parse-package` reads it.
fn document(path: &Path) -> Value {
    let archive = archive_folder(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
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

fn playground() -> Value {
    document(&crate::source_root())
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
    assert_eq!(templates.len(), crate::authored_template_count());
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
        Some(Value::Color(desen_core::value::Color { r: 0xD9, g: 0xD9, b: 0xD9, a: 255 }))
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
        let (examples, _) = desen_core::runtime::examples(&document, &target(&document, page)).unwrap();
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
    let checked = desen_core::check::check_value("appearance.fill.color", "#0D99FZ");
    let error = checked.diagnostics.iter().find(|d| d.is_error()).unwrap().message.clone();
    let command = record(&[
        ("op", Value::symbol("set")),
        ("target", text(&format!("{WORKSPACE}/sidebar@structure.template"))),
        ("value", Value::Boolean(true)),
    ]);
    let (done, _) = desen_core::editor::run_command(&document, &command, None, None).unwrap();
    assert_ne!(field(&done, "refusal"), Value::None);
    let refusal = field(&items(&field(&done, "diagnostics"))[0], "message");
    let red = Value::Color(desen_core::value::Color { r: 0xF2, g: 0x48, b: 0x22, a: 255 });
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
    let color = |r: u8, g: u8, b: u8| Value::Color(desen_core::value::Color { r, g, b, a: 255 });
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
    let (done, _) = desen_core::editor::run_command(&document, &command, None, None).unwrap();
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
    let red = Value::Color(desen_core::value::Color { r: 0xF2, g: 0x48, b: 0x22, a: 255 });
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

/// 08 §9.1 item 1: `scope.arguments` gives the root's parameters before
/// `structure.example`.
#[test]
fn scope_arguments_come_before_the_example() {
    let arguments = Scope { arguments: vec![("label", text("Drafts"))], ..scope() };
    let root = expand(&playground(), "page-item", &arguments);
    let name = node(&root, "templates/page-item.dsn#page-item[page]/body/name/label");
    assert_eq!(property(&name, "input.value"), Some(text("Drafts")));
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

fn changed_constants(document: &Value, file: &str) -> Vec<(String, Value)> {
    let mut token_env = super::eval_env::FakeEnv::new().with_app_tokens();
    let mut out = Vec::new();
    let root = field(&field(document, "templates"), file);
    let mut stack = vec![(root, String::new())];
    while let Some((thing, parent)) = stack.pop() {
        let Value::Text(name) = field(&thing, "name") else { continue };
        let path = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
        if let Value::Record(members) = field(&thing, "properties") {
            for (key, member) in members.iter().filter(|(key, _)| !key.contains('(')) {
                let value = field(member, "value");
                let value = if matches!(
                    value.as_node(),
                    Some(
                        desen_core::syntax::node::Node::Variable { .. }
                            | desen_core::syntax::node::Node::VariablePart { .. }
                    )
                ) {
                    desen_core::eval::evaluate(&value, &mut desen_core::eval::Locals::new(), &mut token_env)
                        .unwrap()
                } else {
                    value
                };
                let changed = match value {
                    Value::Number(n) => Value::Number(n + 1.0),
                    Value::Text(t) => Value::text(&format!("{t}x")),
                    Value::Boolean(b) => Value::Boolean(!b),
                    Value::Color(c) => {
                        Value::Color(desen_core::value::Color { r: c.g, g: c.b, b: c.r, a: c.a })
                    }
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

#[test]
fn checks_after_the_apps_edits_give_what_whole_checks_give() {
    let mut document = playground();
    let mut accepted = 0;
    for file in ["editor-workspace", "layer-row", "property-row"] {
        for (line, value) in changed_constants(&document, file) {
            let command = record(&[("op", Value::symbol("set")), ("target", text(&line)), ("value", value)]);
            let (done, _) = desen_core::editor::run_command(&document, &command, None, None).unwrap();
            let changed = field(&done, "document");
            if field(&done, "refusal") == Value::None && !changed.same(&document) {
                document = changed;
                let written = desen_core::eval::package_map::written_value(&document).unwrap();
                let (_, diagnostics) = desen_core::check::check_files(
                    &desen_core::syntax::format_package(&written.package)
                        .into_iter()
                        .map(|(path, source)| (path, source.into_bytes()))
                        .collect::<Vec<_>>(),
                );
                assert!(
                    !diagnostics.iter().any(|diagnostic| diagnostic.is_error()),
                    "{line}: {diagnostics:#?}"
                );
                accepted += 1;
            }
        }
    }
    assert!(accepted > 50, "only {accepted} real App constants changed");
}
