//! The Desen App's own expressions, read from the
//! package files and evaluated against a fake running package: the editor
//! of its own package (08 §8.2, §9).

use super::eval_env::*;
use desen_core::eval::{select_match_arm, truthy_test};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::{File, Thing, ThingTree};
use desen_core::syntax::node::Node;

const ACCOUNT_SCREEN: &str = include_str!("../../../../desen.package/pages/playground.dsn");
const EDITOR_WORKSPACE: &str = include_str!("../../../../desen.package/templates/editor-workspace.dsn");
const PROPERTY_ROW: &str = include_str!("../../../../desen.package/templates/property-row.dsn");
const SELECTION_MARK: &str = include_str!("../../../../desen.package/templates/selection-mark.dsn");

fn tree(path: &str, source: &str) -> ThingTree {
    match desen_core::syntax::parse_file(path, source.as_bytes()) {
        (Some(File::Page(mut page)), _) if page.trees.len() == 1 => page.trees.remove(0),
        (Some(File::Thing(tree)), _) => tree,
        (_, diagnostics) => panic!("{path} does not parse: {diagnostics:?}"),
    }
}

fn thing<'t>(tree: &'t ThingTree, name: &str) -> &'t Thing {
    tree.things.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no thing `{name}`"))
}

fn property<'t>(thing: &'t Thing, key: &str) -> &'t Value {
    &thing.property(key).unwrap_or_else(|| panic!("no `{key}` on `{}`", thing.name)).value
}

/// The declarations of a declaration value, by name, in order.
fn declarations(value: &Value) -> Vec<(String, Value)> {
    match value.as_node() {
        Some(Node::Declarations { entries }) => entries
            .iter()
            .map(|e| (e.name.to_string(), e.value.clone().or_else(|| e.ty.clone()).unwrap_or(Value::None)))
            .collect(),
        other => panic!("not declarations: {other:?}"),
    }
}

fn declaration(value: &Value, name: &str) -> Value {
    declarations(value)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("no `${name}`"))
}

/// Every `let` in an action value, depth first, in order.
fn lets(value: &Value, out: &mut Vec<(String, Value)>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| lets(item, out)),
        Value::Expr(node) => match &**node {
            Node::Let { name, value } => out.push((name.to_string(), value.clone())),
            Node::List { items } => items.iter().for_each(|item| lets(item, out)),
            Node::If { then, otherwise, .. } => {
                lets(then, out);
                if let Some(otherwise) = otherwise {
                    lets(otherwise, out);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// The value of the first `set $target = …` in an action value.
fn set_value(action: &Value, target: &str) -> Value {
    let mut stack = vec![action.clone()];
    while let Some(value) = stack.pop() {
        match &value {
            Value::List(items) => stack.extend(items.iter().rev().cloned()),
            Value::Expr(node) => match &**node {
                Node::Set { target: t, value } if matches!(t.as_node(), Some(Node::Var { name }) if &**name == target) =>
                {
                    return value.clone();
                }
                Node::List { items } => stack.extend(items.iter().rev().cloned()),
                _ => {}
            },
            _ => {}
        }
    }
    panic!("no `set ${target}`")
}

fn eval(env: &mut FakeEnv, locals: &mut Locals, value: &Value) -> Value {
    evaluate(value, locals, env).unwrap_or_else(|e| panic!("{e:?} in {value:?}"))
}

/// Seed missing fixture variables from the authored defaults, parameters first.
fn initialize_defaults(env: &mut FakeEnv, owner: &Thing) {
    for key in ["structure.parameters", "state.local"] {
        let Some(Node::Declarations { entries }) = property(owner, key).as_node() else {
            panic!("not declarations: {key}");
        };
        for entry in entries {
            if env.vars.contains_key(entry.name.as_ref()) {
                continue;
            }
            let value = match &entry.value {
                Some(value) => eval(env, &mut Locals::new(), value),
                None => {
                    assert!(
                        matches!(entry.ty.as_ref().and_then(Value::as_node), Some(Node::TOptional { .. })),
                        "the fixture needs a value for `${}`",
                        entry.name
                    );
                    Value::None
                }
            };
            env.vars.insert(entry.name.to_string(), value);
        }
    }
}

/// `self.data.schema.entries` as `desen::SchemaEntry` values (the fields
/// the playground reads).
fn schema_entries() -> Value {
    let opt = |t: Option<&str>| t.map_or(Value::None, Value::text);
    list(
        schema::entries()
            .iter()
            .map(|e| {
                let path = if e.path.contains('.') { Value::path(e.path) } else { Value::symbol(e.path) };
                let arguments = e
                    .arguments
                    .iter()
                    .map(|a| {
                        record(&[
                            ("name", text(a.name)),
                            ("type", text(a.ty)),
                            ("default", text(a.default)),
                            ("required", Value::Boolean(a.required)),
                        ])
                    })
                    .collect();
                record(&[
                    ("path", path),
                    ("class", sym(e.class.as_str())),
                    ("type", opt(e.ty)),
                    ("shorthand", opt(e.shorthand)),
                    ("composite", list(e.composite.iter().map(|c| text(c)).collect())),
                    ("key", opt(e.key)),
                    ("arguments", list(arguments)),
                    ("options", text(e.options)),
                ])
            })
            .collect(),
    )
}

fn get_field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(r) => r.get(name).cloned().unwrap_or(Value::None),
        other => panic!("not a record: {other:?}"),
    }
}

fn empty() -> Value {
    record(&[])
}

fn screen_env() -> FakeEnv {
    let mut env = FakeEnv::new()
        .var("page", Value::None)
        .var("selection", Value::None)
        .var("pressed", Value::None)
        .var("clickable", Value::Boolean(true))
        .var("templatePositions", empty())
        .var("rotating", Value::None)
        .var("moving", Value::None)
        .var("resizing", Value::None)
        .var("completedResize", Value::None)
        .var("writing", Value::None)
        .var("reading", Value::None)
        .var("cloudReading", Value::None)
        .var("creating", Value::None)
        .var("publishing", Value::None)
        .var("savedDocument", Value::None)
        .var("cloud", Value::None)
        .var("saveError", Value::None)
        .var("tool", sym("select"))
        .var("nodes", list(vec![]));
    env.things[0].capabilities.insert("data.schema.entries".into(), schema_entries());
    let mut workspace = FakeThing { name: "workspace".into(), parent: Some(0), ..FakeThing::default() };
    workspace.capabilities.insert("existence.mounted".into(), Value::Boolean(true));
    workspace.capabilities.insert("structure.children".into(), list(vec![]));
    env.add_thing(workspace);
    env
}

/// Evaluates a thing's `state.derived` entries in order, up to and with
/// `last`, into locals.
fn derive(env: &mut FakeEnv, derived: &Value, last: &str) -> Locals {
    let mut locals = Locals::new();
    for (name, value) in declarations(derived) {
        let result = eval(env, &mut locals, &value);
        env.vars.insert(name.clone(), result.clone());
        locals.bind(name.clone().into(), result);
        if name == last {
            break;
        }
    }
    locals
}

/// A package's files, as `data.package.files` gives them.
fn files(entries: &[(&str, &str)]) -> Value {
    record(
        &entries
            .iter()
            .map(|(path, source)| {
                let source = if let Some(name) =
                    path.strip_prefix("pages/").and_then(|path| path.strip_suffix(".dsn"))
                {
                    if source.starts_with("thing ") {
                        let (head, rest) = source.split_once('\n').unwrap_or((source, ""));
                        let body = format!("{head}\n  structure.screen: true\n{rest}");
                        format!("page {name}\n\n{body}")
                    } else {
                        source.to_string()
                    }
                } else {
                    source.to_string()
                };
                (*path, text(&source))
            })
            .collect::<Vec<_>>(),
    )
}

/// The chosen files parsed into a document for expression-only fixtures.
/// Actual picker delivery is covered by runtime and shell integration tests.
fn open_project(env: &mut FakeEnv, playground: &Thing) {
    let read =
        desen_core::syntax::parse_value("state.derived", "parse-package(self.data.package.files).document")
            .expect("the package expression");
    let document = eval(env, &mut Locals::new(), &read);
    env.vars.insert("initialDocument".into(), document.clone());
    env.vars.insert("document".into(), document);
    initialize_defaults(env, playground);
}

const MANIFEST: &str =
    "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// Pages are named by their files; the entry screen opens its containing
/// page at launch. Document things retain independent source identities.
#[test]
fn pages_open_the_entry_and_things_have_their_identities() {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let playground = thing(&screen, "editor-workspace");
    let derived = property(playground, "state.derived");
    let mut env = screen_env();
    env.things[0].capabilities.insert(
        "data.package.files".into(),
        files(&[
            ("package.dsn", MANIFEST),
            ("pages/home.dsn", "thing home\n\n  thing list\n\n    thing row\n\n  thing footer\n"),
            ("pages/about.dsn", "thing about\n"),
            ("templates/card.dsn", "thing card\n  structure.template: true\n\n  thing title\n"),
        ]),
    );
    open_project(&mut env, playground);
    let locals = derive(&mut env, derived, "things");
    let names = |value: &Value, field: &str| -> Vec<Value> {
        let Value::List(items) = value else { panic!("{value:?}") };
        items.iter().map(|i| get_field(i, field)).collect()
    };
    let pages = locals.get("pages").unwrap();
    assert_eq!(names(pages, "file"), ["pages/about.dsn", "pages/home.dsn"].map(text));
    assert_eq!(names(locals.get("templates").unwrap(), "file"), [text("templates/card.dsn")]);
    assert_eq!(get_field(locals.get("open").unwrap(), "name"), text("home"));
    let things = locals.get("things").unwrap();
    assert_eq!(
        names(things, "id"),
        [
            "pages/about.dsn#about",
            "pages/home.dsn#home",
            "pages/home.dsn#home/list",
            "pages/home.dsn#home/list/row",
            "pages/home.dsn#home/footer",
            "templates/card.dsn#card",
            "templates/card.dsn#card/title",
        ]
        .map(text)
    );
    assert_eq!(names(things, "depth"), [0.0, 0.0, 1.0, 2.0, 1.0, 0.0, 1.0].map(num));
    // An independently opened template definition wins over the entry page.
    env.vars.insert("page".into(), text("templates/card.dsn"));
    let locals = derive(&mut env, derived, "open");
    assert_eq!(get_field(locals.get("open").unwrap(), "name"), text("card"));
    // The account's unopened document is its empty package. The shared
    // editor receives that document through its public initialDocument
    // parameter: no page and nothing to draw.
    let account = tree("pages/playground.dsn", ACCOUNT_SCREEN);
    let default = declaration(property(thing(&account, "playground"), "state.local"), "document");
    let empty = eval(&mut screen_env(), &mut Locals::new(), &default);
    let initial = declaration(property(playground, "state.local"), "document");
    let mut env = screen_env().var("initialDocument", empty.clone());
    let document = eval(&mut env, &mut Locals::new(), &initial);
    assert_eq!(document, empty);
    env.vars.insert("document".into(), document);
    initialize_defaults(&mut env, playground);
    let locals = derive(&mut env, derived, "canvases");
    assert_eq!(locals.get("pages"), Some(&list(vec![])));
    assert_eq!(locals.get("canvases"), Some(&list(vec![])));
}

/// 08 §9.2 Scope.environment, §9.3 item 6: every drawing reads its own
/// settled bounds as its viewport. The workspace's camera size does not
/// change the drawn root's viewport.
#[test]
fn the_canvas_uses_each_roots_bounds_as_its_viewport() {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let playground = thing(&screen, "editor-workspace");
    let derived = property(playground, "state.derived");
    let mut env = screen_env().var("opened", Value::Time(0.0));
    env.things[1].content = Some(rect(40.0, 40.0, 390.0, 844.0));
    let mut drawn = FakeThing {
        id: Some("pages/home.dsn#home".into()),
        name: "home".into(),
        parent: Some(1),
        bounds: Some(rect(40.0, 40.0, 1440.0, 900.0)),
        ..FakeThing::default()
    };
    drawn.capabilities.insert("identity.id".into(), text("pages/home.dsn#home"));
    let root = env.add_thing(drawn);
    env.things[1].capabilities.insert("structure.children".into(), list(vec![root]));
    let home = "thing home\n  geometry.size.width: 1440\n  geometry.size.height: 900\n  content.text.value: \"{self.responsive.viewport.width}x{self.responsive.viewport.height}\"\n";
    env.things[0]
        .capabilities
        .insert("data.package.files".into(), files(&[("package.dsn", MANIFEST), ("pages/home.dsn", home)]));
    open_project(&mut env, playground);
    let shown = |env: &mut FakeEnv| {
        let locals = derive(env, derived, "canvases");
        let Some(Value::List(canvases)) = locals.get("canvases") else { panic!("the canvases") };
        assert_eq!(canvases.len(), 1, "a root without examples is drawn once");
        get_field(&get_field(&canvases[0], "properties"), "content.text.value")
    };
    assert_eq!(shown(&mut env), text("1440x900"));
    env.things[1].content = Some(rect(40.0, 40.0, 960.0, 720.0));
    assert_eq!(shown(&mut env), text("1440x900"));
    let resized = home.replace("1440", "1800").replace("900", "1200");
    env.things[0].capabilities.insert(
        "data.package.files".into(),
        files(&[("package.dsn", MANIFEST), ("pages/home.dsn", &resized)]),
    );
    open_project(&mut env, playground);
    env.things[2].bounds = Some(rect(40.0, 40.0, 1800.0, 1200.0));
    assert_eq!(shown(&mut env), text("1800x1200"));
}

/// 08 §9.3 item 6: the board that draws the page's root writes no size of
/// its own: the root's authored size lines apply as they are.
#[test]
fn the_board_leaves_the_roots_size_to_the_root() {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let board = thing(&screen, "board");
    for path in ["geometry.size", "geometry.size.width", "geometry.size.height"] {
        assert!(board.property(path).is_none(), "the board writes {path}");
    }
}

fn canvas_node(id: &str, template: Option<&str>, children: Vec<Value>) -> Value {
    record(&[
        ("id", text(id)),
        ("source", text(id)),
        ("name", text(id.rsplit('/').next().unwrap())),
        ("template", template.map_or(Value::None, text)),
        ("mounted", Value::Boolean(true)),
        ("properties", empty()),
        ("children", list(children)),
        ("diagnostics", list(vec![])),
    ])
}

const R: &str = "s.dsn#r";
const A: &str = "s.dsn#r/a";
const BODY: &str = "s.dsn#r/a/.body";
const TEXT: &str = "s.dsn#r/a/.body/.text";
const FILL: &str = "s.dsn#r/a/fill";
const B: &str = "s.dsn#r/b";

/// A canvas: `a` is an instance of `card`, whose `body` is an instance of
/// `row` holding a `text`; `fill` is a fill thing of the page file placed
/// in the card; `b` is a plain thing.
fn canvas() -> Value {
    let body = canvas_node(
        BODY,
        Some("row"),
        vec![canvas_node(TEXT, None, vec![]), canvas_node(FILL, None, vec![])],
    );
    canvas_node(R, None, vec![canvas_node(A, Some("card"), vec![body]), canvas_node(B, None, vec![])])
}

/// The selection a canvas click at viewport (10, 20) makes, from the
/// selection before it, with the nodes that contain the point.
fn click(selected: Option<&str>, hit: &[&str]) -> Value {
    click_on(canvas(), &[R, A, BODY, TEXT, FILL, B], selected, hit)
}

/// As `click`, on a canvas whose nodes are `ids`.
fn click_on(canvas: Value, ids: &[&str], selected: Option<&str>, hit: &[&str]) -> Value {
    click_on_examples(vec![canvas], ids, selected, hit)
}

/// As `click`, on a page drawn once for each example, each drawing's nodes
/// among `ids`.
fn click_on_examples(canvases: Vec<Value>, ids: &[&str], selected: Option<&str>, hit: &[&str]) -> Value {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let playground = thing(&screen, "editor-workspace");
    let mut env = screen_env().var("canvases", list(canvases));
    if let Some(id) = selected {
        let selection = record(&[("id", text(id)), ("canvas", Value::Boolean(true))]);
        env.vars.insert("selection".into(), selection.clone());
        env.vars.insert("pressed".into(), selection);
    }
    for &id in ids {
        let bounds =
            if hit.contains(&id) { rect(0.0, 0.0, 100.0, 100.0) } else { rect(200.0, 200.0, 10.0, 10.0) };
        let mut thing =
            FakeThing { id: Some(id.into()), name: id.into(), bounds: Some(bounds), ..FakeThing::default() };
        thing.capabilities.insert("existence.visible".into(), Value::Boolean(true));
        env.add_thing(thing);
    }
    let derived = property(playground, "state.derived");
    for name in ["canvasRoots", "nodes", "instanceRoots", "instanceChildren"] {
        let value = eval(&mut env, &mut Locals::new(), &declaration(derived, name));
        env.vars.insert(name.into(), value);
    }
    let action = property(thing(&screen, "workspace"), "interaction.pointer.press");
    let items = match action.as_node() {
        Some(Node::List { items }) => items.clone(),
        _ => match action {
            Value::List(items) => items.to_vec(),
            other => panic!("not a list: {other:?}"),
        },
    };
    let select = items
        .iter()
        .find_map(|item| match item.as_node() {
            Some(Node::If { test, then, .. }) if *test == parse("$tool == select") => Some(then.clone()),
            _ => None,
        })
        .expect("the Select tool's press branch");
    let mut found = Vec::new();
    lets(&select, &mut found);
    let mut locals = Locals::new();
    for (name, value) in found {
        if name == "target" {
            break;
        }
        let result = eval(&mut env, &mut locals, &value);
        locals.bind(name.into(), result);
    }
    let selection = eval(&mut env, &mut locals, &set_value(&select, "selection"));
    match selection {
        Value::None => Value::None,
        other => get_field(&other, "id"),
    }
}

/// 08 §9.4 items 2–3: a click selects the hit node's ancestor-or-self at the
/// runtime instance boundary; a single click preserves the selected ancestor.
/// Caller-authored fills follow the same runtime ancestry.
#[test]
fn a_canvas_click_selects_by_levels_and_scopes() {
    let inside_text = [R, A, BODY, TEXT];
    // Nothing selected: the instance root.
    assert_eq!(click(None, &inside_text), text(A));
    // A single click retains the selected instance root.
    assert_eq!(click(Some(A), &inside_text), text(A));
    // The selected inner instance also remains selected.
    assert_eq!(click(Some(BODY), &inside_text), text(BODY));
    // A node that is no instance stays selected.
    assert_eq!(click(Some(TEXT), &inside_text), text(TEXT));
    // Outside the selected instance: the ordinary sibling is selected.
    assert_eq!(click(Some(TEXT), &[R, B]), text(B));
    // A fill is written in the page but belongs to the instance at runtime.
    assert_eq!(click(None, &[R, A, BODY, FILL]), text(A));
    // The independent root is activated through its App caption.
    assert_eq!(click(None, &[R]), Value::None);
    assert_eq!(click(Some(R), &[R]), text(R), "an already selected root stays selected");
    // Nothing hit: nothing selected.
    assert_eq!(click(Some(A), &[]), Value::None);
}

const R2: &str = "s.dsn#r[second]";
const A2: &str = "s.dsn#r[second]/a";
const BODY2: &str = "s.dsn#r[second]/a/.body";

/// The page's second example: its root and an instance `a` of `card`
/// holding `body`, under the example's identity step (08 §6.2 item 2).
fn second() -> Value {
    let body = canvas_node(BODY2, Some("row"), vec![]);
    canvas_node(R2, None, vec![canvas_node(A2, Some("card"), vec![body])])
}

/// 08 §9.5 item 4: a click selects the node in the example it hits, by the
/// runtime instance ancestry; an example step does not create a boundary.
/// A single click retains its selected parent; switching examples selects
/// the instance root in the newly hit example.
#[test]
fn a_canvas_click_selects_in_the_example_it_hits() {
    let ids = [R, A, BODY, TEXT, FILL, B, R2, A2, BODY2];
    let click = |selected: Option<&str>, hit: &[&str]| {
        click_on_examples(vec![canvas(), second()], &ids, selected, hit)
    };
    assert_eq!(click(None, &[R2]), Value::None, "the second example's root needs its caption");
    assert_eq!(click(None, &[R2, A2, BODY2]), text(A2), "its instance root");
    assert_eq!(click(Some(A2), &[R2, A2, BODY2]), text(A2), "single click retains that example's parent");
    assert_eq!(click(Some(BODY2), &[R, A, BODY]), text(A), "the instance root in the first example");
}

const O: &str = "s.dsn#r/o";
const M: &str = "s.dsn#r/o/m";

/// The node, its design passing the pointer through.
fn passing(node: Value) -> Value {
    let Value::Record(fields) = node else { panic!("not a node") };
    let mut fields = (*fields).clone();
    fields.insert("properties".into(), record(&[("interaction.pointer.passthrough", Value::Boolean(true))]));
    Value::record(fields)
}

/// 08 §9.3 item 7, §9.4 item 1: the design's pointer passthrough does not
/// affect document selection. `o` covers `b`; `m` is a thing inside it.
#[test]
fn a_canvas_click_selects_what_the_design_passes_through() {
    let overlay = passing(canvas_node(O, None, vec![canvas_node(M, None, vec![])]));
    let canvas = canvas_node(R, None, vec![canvas_node(B, None, vec![]), overlay]);
    let click = |hit: &[&str]| click_on(canvas.clone(), &[R, B, O, M], None, hit);
    assert_eq!(click(&[R, B, O]), text(O), "the design's passthrough is inert while editing");
    assert_eq!(click(&[R, O]), text(O));
    assert_eq!(click(&[R, B, O, M]), text(M), "a child of `o` is hit");
    // A node that does not pass the pointer through is hit as before.
    let plain = canvas_node(R, None, vec![canvas_node(B, None, vec![]), canvas_node(O, None, vec![])]);
    assert_eq!(click_on(plain, &[R, B, O], None, &[R, B, O]), text(O));
}

/// The workspace gives the selected canvas node's box to its `selection`, an
/// instance of `selection-mark`, which frames it; a document thing has no
/// box and no frame. The mark is a small square where the node has no
/// size.
#[test]
fn the_overlay_frames_the_selected_canvas_node() {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let selection = thing(&screen, "selection");
    assert_eq!(property(selection, "structure.instance"), &parse("selection-mark"));
    let derived = property(thing(&screen, "workspace"), "state.derived");
    let boxed = |env: &mut FakeEnv| derive(env, derived, "box").get("box").cloned().unwrap_or(Value::None);
    let mut env = screen_env().var("instanceMarks", list(vec![]));
    env.add_thing(FakeThing {
        id: Some("a".into()),
        bounds: Some(rect(0.0, 0.0, 50.0, 50.0)),
        ..FakeThing::default()
    });
    assert_eq!(boxed(&mut env), Value::None);
    env.vars.insert("selection".into(), record(&[("id", text("a")), ("canvas", Value::Boolean(true))]));
    // FakeEnv translates each convert call by 1000; the box is in world space.
    assert_eq!(boxed(&mut env), rect(1000.0, 1000.0, 50.0, 50.0));
    env.self_index = 1;
    env.things[1].content = Some(rect(1000.0, 1000.0, 200.0, 200.0));
    let marked = derive(&mut env, derived, "markBox");
    assert_eq!(
        marked.get("markBox"),
        Some(&rect(0.0, 0.0, 50.0, 50.0)),
        "the mark uses the workspace content's coordinates"
    );
    env.vars.insert("selection".into(), record(&[("id", text("a")), ("canvas", Value::Boolean(false))]));
    assert_eq!(boxed(&mut env), Value::None);

    // The template's own lines: the box as it is, or a small square.
    let template = tree("templates/selection-mark.dsn", SELECTION_MARK);
    let mark = thing(&template, "selection-mark");
    let drawn = |b: Value| {
        let mut env = screen_env()
            .var("box", b)
            .var("pose", Value::None)
            .var("target", Value::None)
            .var("pixelScale", Value::Number(1.0));
        let mut locals = derive(&mut env, property(mark, "state.derived"), "markPose");
        let at = |path: &str, env: &mut FakeEnv, locals: &mut Locals| match eval(
            env,
            locals,
            property(mark, path),
        ) {
            Value::Number(n) => n,
            other => panic!("{path}: {other:?}"),
        };
        [
            at("geometry.position.x", &mut env, &mut locals),
            at("geometry.position.y", &mut env, &mut locals),
            at("geometry.size.width", &mut env, &mut locals),
            at("geometry.size.height", &mut env, &mut locals),
        ]
    };
    assert_eq!(drawn(rect(10.0, 20.0, 50.0, 40.0)), [10.0, 20.0, 50.0, 40.0]);
    assert_eq!(drawn(rect(20.0, 30.0, 0.0, 0.0)), [16.0, 26.0, 8.0, 8.0]);
    assert_eq!(property(mark, "interaction.pointer.passthrough"), &Value::Boolean(true));
}

#[test]
fn entries_keep_the_assignable_rows() {
    let screen = tree("templates/editor-workspace.dsn", EDITOR_WORKSPACE);
    let derived = property(thing(&screen, "editor-workspace"), "state.derived");
    let mut env = screen_env();
    env.vars.insert("tokensAvailable".into(), Value::Boolean(false));
    let field = |row: &Value, name: &str| match row {
        Value::Record(r) => match r.get(name) {
            Some(Value::Path(p) | Value::Symbol(p) | Value::Text(p)) => p.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let value = eval(&mut env, &mut Locals::new(), &declaration(derived, "entries"));
    let Value::List(rows) = value.clone() else { panic!("not a list") };
    let got: Vec<String> = rows.iter().map(|row| field(row, "path")).collect();
    let assignable = |e: &&schema::SchemaEntry| match e.class {
        Class::Leaf | Class::Alias | Class::ModeGroup | Class::Declaration | Class::Handler => true,
        Class::Group => e.shorthand.is_some() || !e.composite.is_empty(),
        Class::Construct => e.path == "structure.each",
        _ => false,
    };
    let expected: Vec<String> =
        schema::entries().iter().filter(assignable).map(|e| e.path.to_string()).collect();
    assert!(expected.len() > 100);
    assert_eq!(got, expected);
    assert!(got.iter().any(|p| p == "geometry.size"));

    // schema/00 §17 items 2–3: a fixed row for every entry but a handler
    // with a key or a required filter argument, and a key row, after it,
    // for every keyed path: its path and key form.
    env.vars.insert("entries".into(), value);
    let slots = eval(&mut env, &mut Locals::new(), &declaration(derived, "slots"));
    let Value::List(slots) = slots else { panic!("not a list") };
    let got: Vec<(String, String, String)> =
        slots.iter().map(|s| (field(s, "kind"), field(s, "id"), field(s, "form"))).collect();
    let mut expected = Vec::new();
    for e in schema::entries().iter().filter(assignable) {
        let handler = e.class == Class::Handler;
        if !handler || e.key.is_none() && !e.arguments.iter().any(|a| a.required) {
            expected.push(("line".to_string(), e.path.to_string(), String::new()));
        }
        if handler && (e.key.is_some() || !e.arguments.is_empty()) {
            let names: Vec<String> = e.arguments.iter().map(|a| format!("<{}>", a.name)).collect();
            let form = e.key.map_or_else(|| format!("({})", names.join(", ")), str::to_string);
            expected.push(("key".to_string(), format!("{}{form}", e.path), form));
        }
    }
    assert_eq!(got, expected);
    let id = |kind: &str, id: &str| got.iter().any(|(k, i, _)| k == kind && i == id);
    assert!(id("key", "events.on.<custom-event>") && !id("line", "events.on"));
    assert!(id("key", "logic.when(<condition>[, changes])"));
    assert!(id("line", "interaction.keyboard.key") && id("key", "interaction.keyboard.key(<name>, <phase>)"));
    assert!(
        !id("line", "interaction.keyboard.shortcut") && id("key", "interaction.keyboard.shortcut(<chord>)")
    );
}

#[test]
fn the_property_row_checks_what_the_designer_commits() {
    let row = tree("templates/property-row.dsn", PROPERTY_ROW);
    let commit = property(thing(&row, "text"), "input.commit");
    // The final branch commits an ordinary property line. Earlier branches
    // handle names, pending keys, entry and authoring coordinates.
    let mut line = commit;
    while let Some(Node::If { otherwise: Some(next), .. }) = line.as_node() {
        line = next;
    }
    let Some(Node::If { test, then, .. }) = line.as_node() else { panic!("not an if") };
    let items = match then.as_node() {
        Some(Node::List { items }) => items.clone(),
        other => panic!("{other:?}"),
    };
    let arm_for = |source: &str, shown: &str| {
        let mut env = FakeEnv::new()
            .var("readonly", Value::Boolean(false))
            .var("kind", Value::Symbol("line".into()))
            .var("key", text("appearance.fill.color"))
            .var("shown", text(shown));
        env.event = record(&[("value", text(source))]);
        let mut locals = Locals::new();
        assert!(truthy_test(test, &mut locals, &mut env).unwrap());
        let mut arm = None;
        for item in &items {
            match item.as_node() {
                Some(Node::Let { name, value }) => {
                    let result = eval(&mut env, &mut locals, value);
                    locals.bind(name.clone(), result);
                }
                Some(node @ Node::Match { .. }) => {
                    arm = select_match_arm(node, &mut locals, &mut env).unwrap()
                }
                _ => {}
            }
        }
        (arm, locals, env)
    };
    let (arm, mut locals, mut env) = arm_for("  #0d99ff ", "");
    assert_eq!(arm, Some(3));
    assert_eq!(
        eval(&mut env, &mut locals, &parse("format-value($key, $checked.value, true)")),
        text("#0D99FF")
    );
    assert_eq!(arm_for("#0D99FF", "#0D99FF").0, Some(0));
    assert_eq!(arm_for(" none ", "#0D99FF").0, Some(1));
    let (arm, mut locals, mut env) = arm_for("#0D99FF +", "");
    assert_eq!(arm, Some(2));
    assert!(matches!(eval(&mut env, &mut locals, &parse("first($errors).message")), Value::Text(_)));
}
