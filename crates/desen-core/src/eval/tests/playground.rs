//! The MVP playground's own expressions (docs/mvp.md), read from the
//! package files and evaluated against a fake running package.

use super::*;
use crate::eval::{select_match_arm, truthy_test};
use crate::schema::{self, Class};
use crate::syntax::document::{File, Thing, ThingTree};
use crate::syntax::node::Node;

const SCREEN: &str = include_str!("../../../../../playground.desen/screens/playground.dsn");
const PROPERTY_ROW: &str = include_str!("../../../../../playground.desen/templates/property-row.dsn");
const LAYER_ROW: &str = include_str!("../../../../../playground.desen/templates/layer-row.dsn");
const NODE_VIEW: &str = include_str!("../../../../../playground.desen/templates/node-view.dsn");

fn tree(path: &str, source: &str) -> ThingTree {
    match crate::syntax::parse_file(path, source.as_bytes()) {
        (Some(File::Thing(tree)), _) => tree,
        (_, diagnostics) => panic!("{path} does not parse: {diagnostics:?}"),
    }
}

fn thing<'t>(tree: &'t ThingTree, name: &str) -> &'t Thing {
    tree.things.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no thing `{name}`"))
}

fn argument(thing: &Thing, name: &str) -> Value {
    thing.arguments.get(name).map(|m| m.value.clone()).unwrap_or_else(|| panic!("no argument `{name}`"))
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

fn let_value(action: &Value, name: &str) -> Value {
    let mut found = Vec::new();
    lets(action, &mut found);
    found.into_iter().find(|(n, _)| n == name).map(|(_, v)| v).unwrap_or_else(|| panic!("no `let ${name}`"))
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
                ])
            })
            .collect(),
    )
}

fn node(id: &str, properties: Value, children: Vec<Value>) -> Value {
    record(&[("id", text(id)), ("properties", properties), ("children", list(children))])
}

fn empty() -> Value {
    record(&[])
}

fn document() -> Value {
    record(&[(
        "children",
        list(vec![
            node(
                "p1",
                record(&[("identity.metadata", record(&[("label", text("Home"))]))]),
                vec![
                    node(
                        "a",
                        record(&[(
                            "appearance.fill.color",
                            Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }),
                        )]),
                        vec![node("a1", empty(), vec![])],
                    ),
                    node("b", empty(), vec![]),
                ],
            ),
            node("p2", empty(), vec![]),
        ]),
    )])
}

fn screen_env() -> FakeEnv {
    let mut env = FakeEnv::new()
        .var("document", document())
        .var(
            "page",
            select::read(
                &select::read(&document(), &select::Step::Field("children".into())),
                &select::Step::Index(num(0.0)),
            ),
        )
        .var("pageId", Value::None)
        .var("selection", Value::None)
        .var("birth", Value::None)
        .var("tool", sym("select"));
    env.things[0].capabilities.insert("data.schema.entries".into(), schema_entries());
    for (id, bounds) in [
        ("a", rect(0.0, 0.0, 100.0, 100.0)),
        ("a1", rect(0.0, 0.0, 50.0, 50.0)),
        ("b", rect(100.0, 100.0, 10.0, 10.0)),
    ] {
        let mut thing = FakeThing {
            id: Some(id.into()),
            name: format!("node-{id}"),
            bounds: Some(bounds),
            ..FakeThing::default()
        };
        thing.capabilities.insert("existence.visible".into(), Value::Boolean(true));
        env.add_thing(thing);
    }
    env.add_thing(FakeThing { name: "workspace".into(), ..FakeThing::default() });
    env
}

#[test]
fn entries_keep_the_assignable_rows() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let derived = property(thing(&screen, "playground"), "state.derived");
    let mut env = screen_env();
    let value = eval(&mut env, &mut Locals::new(), &declaration(derived, "entries"));
    let Value::List(rows) = value else { panic!("not a list") };
    let got: Vec<String> = rows
        .iter()
        .map(|row| match row {
            Value::Record(r) => match r.get("path") {
                Some(Value::Path(p) | Value::Symbol(p)) => p.to_string(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        })
        .collect();
    let expected: Vec<String> = schema::entries()
        .iter()
        .filter(|e| match e.class {
            Class::Leaf | Class::Alias | Class::ModeGroup | Class::Declaration => true,
            Class::Group => e.shorthand.is_some() || !e.composite.is_empty(),
            Class::Handler => e.key.is_none() && !e.arguments.iter().any(|a| a.required),
            Class::Construct => e.path == "structure.each",
            _ => false,
        })
        .map(|e| e.path.to_string())
        .collect();
    assert!(expected.len() > 100);
    assert_eq!(got, expected);
    assert!(got.iter().any(|p| p == "geometry.size"));
    assert!(!got.iter().any(|p| p == "events.on"));
}

#[test]
fn page_props_and_texts_follow_the_selection() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let derived = property(thing(&screen, "playground"), "state.derived");
    let mut env = screen_env();
    let page = declaration(derived, "page");
    let props = declaration(derived, "props");
    let texts = declaration(derived, "texts");

    // No page chosen: the first page.
    let first = eval(&mut env, &mut Locals::new(), &page);
    assert_eq!(select::read(&first, &select::Step::Field("id".into())), text("p1"));
    env.vars.insert("pageId".into(), text("p2"));
    let second = eval(&mut env, &mut Locals::new(), &page);
    assert_eq!(select::read(&second, &select::Step::Field("id".into())), text("p2"));
    // No pages at all: the empty stand-in.
    env.vars.insert("document".into(), record(&[("children", list(vec![]))]));
    assert_eq!(eval(&mut env, &mut Locals::new(), &page), node("", empty(), vec![]));
    env.vars.insert("document".into(), document());

    assert_eq!(eval(&mut env, &mut Locals::new(), &props), empty());
    env.vars.insert("selection".into(), text("a"));
    let selected = eval(&mut env, &mut Locals::new(), &props);
    assert_eq!(
        selected,
        record(&[(
            "appearance.fill.color",
            Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 })
        )])
    );
    let mut locals = Locals::new();
    locals.bind("props".into(), selected);
    assert_eq!(eval(&mut env, &mut locals, &texts), record(&[("appearance.fill.color", text("#FF0000"))]));
}

use crate::eval::select;

/// A page is a unit of the project, not a thing on the canvas (08 §8.2):
/// the launch cleanup drops empty things and keeps every page.
#[test]
fn mount_drops_empty_things_and_keeps_every_page() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let mount = property(thing(&screen, "playground"), "lifecycle.mount");
    let mut env = screen_env();
    let filtered = eval(&mut env, &mut Locals::new(), &set_value(mount, "document"));
    let expected = record(&[(
        "children",
        list(vec![
            node(
                "p1",
                record(&[("identity.metadata", record(&[("label", text("Home"))]))]),
                vec![node(
                    "a",
                    record(&[(
                        "appearance.fill.color",
                        Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }),
                    )]),
                    vec![],
                )],
            ),
            node("p2", empty(), vec![]),
        ]),
    )]);
    assert_eq!(filtered, expected, "the empty page p2 stays");
}

#[test]
fn layers_list_the_page_tree_with_depths() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let each = property(thing(&screen, "layer"), "structure.each");
    let Some(Node::Repeat { source, key, .. }) = each.as_node() else { panic!("not a repeat") };
    let mut env = screen_env();
    let mut locals = Locals::new();
    let pages = select::read(&document(), &select::Step::Field("children".into()));
    locals.bind("page".into(), select::read(&pages, &select::Step::Index(num(0.0))));
    let entries = eval(&mut env, &mut locals, source);
    let Value::List(rows) = &entries else { panic!() };
    let summary: Vec<(Value, Value, Value)> = rows
        .iter()
        .map(|row| {
            let node = select::read(row, &select::Step::Field("node".into()));
            (
                select::read(&node, &select::Step::Field("id".into())),
                select::read(row, &select::Step::Field("depth".into())),
                select::read(row, &select::Step::Field("path".into())),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (text("a"), num(1.0), list(vec![text("children"), num(0.0)])),
            (text("a1"), num(2.0), list(vec![text("children"), num(0.0), text("children"), num(0.0)])),
            (text("b"), num(1.0), list(vec![text("children"), num(1.0)])),
        ]
    );
    // The copy key is the node id.
    locals.bind("layer".into(), rows[1].clone());
    assert_eq!(eval(&mut env, &mut locals, key.as_ref().unwrap()), text("a1"));
    // The row's label and indent.
    let layer = thing(&screen, "layer");
    locals.bind("layerOrder".into(), num(1.0));
    assert_eq!(eval(&mut env, &mut locals, &argument(layer, "label")), text("thing-2"));
    let row = tree("templates/layer-row.dsn", LAYER_ROW);
    // The page's root is level 0, so a thing at depth 3 is three steps in.
    let mut row_env = FakeEnv::new().var("depth", num(3.0));
    let padding = property(thing(&row, "layer-row"), "layout.distribution.padding.start");
    assert_eq!(eval(&mut row_env, &mut Locals::new(), padding), num(44.0));
    let mut root_env = FakeEnv::new().var("depth", num(0.0));
    assert_eq!(eval(&mut root_env, &mut Locals::new(), padding), num(8.0));
}

#[test]
fn pages_are_labelled_from_their_metadata() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let label = argument(thing(&screen, "page"), "label");
    let mut env = screen_env();
    let pages = select::read(&document(), &select::Step::Field("children".into()));
    let mut locals = Locals::new();
    locals.bind("pageItem".into(), select::read(&pages, &select::Step::Index(num(0.0))));
    locals.bind("pageOrder".into(), num(0.0));
    assert_eq!(eval(&mut env, &mut locals, &label), text("Home"));
    locals.bind("pageItem".into(), select::read(&pages, &select::Step::Index(num(1.0))));
    locals.bind("pageOrder".into(), num(1.0));
    assert_eq!(eval(&mut env, &mut locals, &label), text("Page 2"));
    // The open page's Layers row reads the same name.
    let derived = property(thing(&screen, "playground"), "state.derived");
    let page_label = declaration(derived, "pageLabel");
    assert_eq!(eval(&mut env, &mut Locals::new(), &page_label), text("Home"));
    env.vars.insert("page".into(), select::read(&pages, &select::Step::Index(num(1.0))));
    assert_eq!(eval(&mut env, &mut Locals::new(), &page_label), text("Page 2"));
}

/// 08 §8.3 create: a new page is born with the first free "Page N" from the
/// page count on.
#[test]
fn a_new_page_takes_the_first_free_name() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let press = property(thing(&screen, "new-page"), "events.on.press");
    let names = let_value(press, "names");
    let number = let_value(press, "number");
    let name_of = |labels: &[Option<&str>]| {
        let pages = labels
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let properties = match label {
                    Some(l) => record(&[("identity.metadata", record(&[("label", text(l))]))]),
                    None => empty(),
                };
                node(&format!("p{i}"), properties, vec![])
            })
            .collect();
        let mut env = screen_env();
        env.vars.insert("document".into(), record(&[("children", list(pages))]));
        let mut locals = Locals::new();
        let value = eval(&mut env, &mut locals, &names);
        locals.bind("names".into(), value);
        eval(&mut env, &mut locals, &number)
    };
    assert_eq!(name_of(&[Some("Page 1")]), num(2.0));
    assert_eq!(name_of(&[None, Some("Home")]), num(3.0));
    assert_eq!(name_of(&[Some("Page 1"), Some("Page 3")]), num(4.0));
    assert_eq!(name_of(&[Some("Page 3"), Some("Page 4")]), num(5.0));
}

#[test]
fn the_canvas_hits_the_topmost_visible_thing() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let click = property(thing(&screen, "workspace"), "interaction.pointer.click");
    let mut env = screen_env();
    let pages = select::read(&document(), &select::Step::Field("children".into()));
    let mut locals = Locals::new();
    locals.bind("page".into(), select::read(&pages, &select::Step::Index(num(0.0))));
    let point = eval(&mut env, &mut locals, &let_value(click, "point"));
    assert_eq!(point, super::point(10.0, 20.0));
    locals.bind("point".into(), point);
    let hit = eval(&mut env, &mut locals, &let_value(click, "hit"));
    assert_eq!(select::read(&hit, &select::Step::Field("id".into())), text("a1"));
    // A thing that is not visible is passed over.
    env.things[2].capabilities.insert("existence.visible".into(), Value::Boolean(false));
    let hit = eval(&mut env, &mut locals, &let_value(click, "hit"));
    assert_eq!(select::read(&hit, &select::Step::Field("id".into())), text("a"));
}

#[test]
fn the_overlay_marks_the_selection_or_the_newborn() {
    let screen = tree("screens/playground.dsn", SCREEN);
    let derived = property(thing(&screen, "overlay"), "state.derived");
    let run_all = |env: &mut FakeEnv| {
        let mut locals = Locals::new();
        for (name, value) in declarations(derived) {
            let result = eval(env, &mut locals, &value);
            locals.bind(name.into(), result);
        }
        locals.get("mark").cloned().unwrap_or(Value::None)
    };
    let mut env = screen_env();
    assert_eq!(run_all(&mut env), Value::None);
    env.vars.insert("selection".into(), text("a1"));
    assert_eq!(run_all(&mut env), rect(0.0, 0.0, 50.0, 50.0));
    env.things[2].bounds = Some(rect(20.0, 30.0, 0.0, 0.0));
    assert_eq!(run_all(&mut env), rect(16.0, 26.0, 8.0, 8.0));
    env.vars.insert(
        "birth".into(),
        record(&[("id", text("a1")), ("position", Value::None), ("mark", super::point(5.0, 6.0))]),
    );
    assert_eq!(run_all(&mut env), rect(1001.0, 1002.0, 8.0, 8.0));
    // The open page's root is the canvas itself: no small square when it has
    // no size, and a frame only once it has a size of its own.
    env.vars.insert("birth".into(), Value::None);
    env.vars.insert("selection".into(), text("p1"));
    env.add_thing(FakeThing {
        id: Some("p1".into()),
        name: "board".into(),
        bounds: Some(rect(0.0, 0.0, 0.0, 0.0)),
        ..FakeThing::default()
    });
    assert_eq!(run_all(&mut env), Value::None);
    let sized = node(
        "p1",
        record(&[("geometry.size.width", num(390.0)), ("geometry.size.height", num(844.0))]),
        vec![],
    );
    env.vars.insert("page".into(), sized);
    let index = env.things.len() - 1;
    env.things[index].bounds = Some(rect(0.0, 0.0, 390.0, 844.0));
    assert_eq!(run_all(&mut env), rect(0.0, 0.0, 390.0, 844.0));
}

#[test]
fn the_property_row_checks_what_the_designer_commits() {
    let row = tree("templates/property-row.dsn", PROPERTY_ROW);
    let commit = property(thing(&row, "field"), "input.commit");
    let Some(Node::If { test, then, .. }) = commit.as_node() else { panic!("not an if") };
    let items = match then.as_node() {
        Some(Node::List { items }) => items.clone(),
        other => panic!("{other:?}"),
    };
    let arm_for = |source: &str, shown: &str| {
        let mut env = FakeEnv::new()
            .var("readonly", Value::Boolean(false))
            .var("path", Value::path("appearance.fill.color"))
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
        eval(&mut env, &mut locals, &parse("format-value(\"{$path}\", $checked.value, true)")),
        text("#0D99FF")
    );
    assert_eq!(arm_for("#0D99FF", "#0D99FF").0, Some(0));
    assert_eq!(arm_for(" none ", "#0D99FF").0, Some(1));
    let (arm, mut locals, mut env) = arm_for("#0D99FF +", "");
    assert_eq!(arm, Some(2));
    assert!(matches!(eval(&mut env, &mut locals, &parse("first($errors).message")), Value::Text(_)));
}

#[test]
fn the_node_view_spreads_only_drawable_plain_values() {
    let view = tree("templates/node-view.dsn", NODE_VIEW);
    let root = thing(&view, "node-view");
    let derived = property(root, "state.derived");
    let properties = record(&[
        ("geometry.size", num(100.0)),
        ("system.window.title", text("x")),
        ("content.text.value", parse("$x")),
        ("appearance.fill.color", Value::Color(crate::value::Color { r: 0xD9, g: 0xD9, b: 0xD9, a: 255 })),
    ]);
    let mut env =
        FakeEnv::new().var("node", node("n", properties, vec![])).var("board", Value::Boolean(true));
    env.things[0].capabilities.insert("data.schema.entries".into(), schema_entries());
    let mut locals = Locals::new();
    for (name, value) in declarations(derived) {
        let result = eval(&mut env, &mut locals, &value);
        locals.bind(name.into(), result);
    }
    let props = locals.get("props").cloned().unwrap();
    assert_eq!(
        props,
        record(&[
            ("geometry.size", num(100.0)),
            (
                "appearance.fill.color",
                Value::Color(crate::value::Color { r: 0xD9, g: 0xD9, b: 0xD9, a: 255 })
            ),
        ])
    );
    let flow = property(root, "layout.flow");
    assert_eq!(eval(&mut env, &mut locals, flow), sym("free"));
    let position = property(root, "geometry.position");
    assert_eq!(eval(&mut env, &mut locals, position), Value::None);
    let mounted = property(root, "existence.mounted");
    assert_eq!(eval(&mut env, &mut locals, mounted), Value::Boolean(true));
}

const TYPES: &str = include_str!("../../../../../playground.desen/types.dsn");

/// The playground's `types.dsn` as named types.
fn package_types() -> Types {
    let (Some(File::Types(file)), _) = crate::syntax::parse_file("types.dsn", TYPES.as_bytes()) else {
        panic!("types.dsn does not parse")
    };
    let mut types = Types::new();
    for decl in &file.types {
        let definition = match &decl.alias {
            Some(alias) => {
                crate::types::lower::lower(alias, crate::types::lower::NameContext::Package).unwrap()
            }
            None => Type::record(decl.fields.iter().map(|f| {
                (
                    Rc::from(f.name.as_str()),
                    crate::types::lower::lower(&f.ty, crate::types::lower::NameContext::Package).unwrap(),
                )
            })),
        };
        types = types.with(&decl.name, definition);
    }
    types
}

#[test]
fn state_values_convert_to_the_package_types() {
    use crate::eval::{convert, fits, zero};
    use crate::types::{TypeName, zero_value};
    let types = package_types();
    let document_type = Type::Named(TypeName::local("Document"));
    let birth_type = Type::Named(TypeName::local("Birth"));

    // The `$document` default: one empty page with a fresh id.
    let screen = tree("screens/playground.dsn", SCREEN);
    let local = property(thing(&screen, "playground"), "state.local");
    let default = match local.as_node() {
        Some(Node::Declarations { entries }) => {
            entries.iter().find(|e| &*e.name == "document").and_then(|e| e.value.clone())
        }
        _ => None,
    }
    .expect("a `$document` default");
    let mut env = FakeEnv::new();
    let value = eval(&mut env, &mut Locals::new(), &default);
    let converted = convert(value, &document_type, &types).unwrap();
    assert!(fits(&converted, &document_type, &types));
    assert_eq!(select::descendants(&converted).len(), 1);

    // A stored document with a field the type no longer has still fits and
    // projects onto the type.
    let stored = record(&[(
        "children",
        list(vec![record(&[
            ("id", text("p")),
            ("properties", empty()),
            ("children", list(vec![])),
            ("old", num(1.0)),
        ])]),
    )]);
    assert!(fits(&stored, &document_type, &types));
    assert_eq!(
        convert(stored, &document_type, &types).unwrap(),
        record(&[("children", list(vec![node("p", empty(), vec![])]))])
    );
    let broken = record(&[("children", list(vec![record(&[("id", num(1.0))])]))]);
    assert!(!fits(&broken, &document_type, &types));

    // `$birth`: a position of numbers becomes px lengths; none stays none.
    let birth = record(&[("id", text("a")), ("position", Value::None), ("mark", super::point(1.0, 2.0))]);
    assert_eq!(convert(birth.clone(), &birth_type, &types).unwrap(), birth);
    let placed =
        record(&[("id", text("a")), ("position", super::point(3.0, 4.0)), ("mark", super::point(1.0, 2.0))]);
    assert!(fits(&placed, &birth_type, &types));

    let zero_document = zero(&zero_value(&document_type, &types).unwrap());
    assert_eq!(zero_document, record(&[("children", list(vec![]))]));
}
