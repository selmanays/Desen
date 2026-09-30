//! Optional parameter aliases are omitted consistently by every consumer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::compile::Program;
use desen_core::editor::{Command, Editor, LineRef, Page, Query, ThingRef};
use desen_core::eval::package_map::package_value;
use desen_core::runtime::{LaunchOptions, NoHost, Runtime};
use desen_core::syntax::document::Content;
use desen_core::syntax::folder::Folder;
use desen_core::value::{Record, Value};

fn folder(ty: &str, instance: bool) -> Folder {
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/omission\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                .into(),
        ),
        (
            "types.dsn",
            "type Maybe = text?\n\ntype Again = Maybe\n\ntype Anything = any\n\ntype Required = text\n"
                .into(),
        ),
        (
            "pages/home.dsn",
            format!(
                "page home\n\nthing home\n  structure.screen: true\n\n  thing copy\n{}",
                if instance { "    structure.instance: card\n" } else { "" }
            ),
        ),
        (
            "templates/card.dsn",
            format!(
                "thing card\n  structure.template: true\n  structure.parameters: {{ $value: {ty} }}\n\n  thing label\n    content.text.value: $value ?? \"Empty\"\n"
            ),
        ),
    ];
    let folder = desen_core::syntax::read_folder(
        files.into_iter().map(|(path, text)| (path.into(), Content::Text(text.into()))).collect(),
        &[],
    );
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    folder
}

fn instance_line() -> LineRef {
    LineRef::new(
        &ThingRef { page: Page::new("home"), path: vec!["home".into(), "copy".into()] },
        "structure.instance",
    )
}

#[test]
fn editor_leaves_optional_parameter_arguments_absent() {
    for ty in ["text?", "Maybe", "Again", "any", "Anything"] {
        let folder = folder(ty, false);
        let editor = Editor::new(&folder.package);
        let line = instance_line();
        let choices = editor.options(&Query::SetValue(line.clone()));
        assert!(choices.iter().any(|choice| choice.label == "card"), "{ty}: {choices:?}");
        let next = editor.apply(&Command::Set(line, Value::symbol("card"))).unwrap();
        let copy =
            next.document().pages["home"].trees[0].things.iter().find(|thing| thing.name == "copy").unwrap();
        assert!(copy.arguments.is_empty(), "{ty}: {:?}", copy.arguments);
        assert!(next.errors().is_empty(), "{ty}: {:?}", next.errors());
    }
    let editor = Editor::new(&folder("Required", false).package);
    assert!(editor.apply(&Command::Set(instance_line(), Value::symbol("card"))).is_err());
}

#[test]
fn optional_parameter_aliases_keep_canvas_instances() {
    for ty in ["text?", "Maybe", "Again", "any", "Anything"] {
        let folder = folder(ty, true);
        let program = Program::for_canvas(&folder.package, &[]);
        let copy = program.defs.iter().find(|def| def.name.as_ref() == "copy").unwrap();
        assert!(copy.instance_of.is_some(), "{ty}: optional parameters keep their template");
    }
    let program = Program::for_canvas(&folder("Required", true).package, &[]);
    let copy = program.defs.iter().find(|def| def.name.as_ref() == "copy").unwrap();
    assert!(copy.instance_of.is_none());
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    let Value::Record(record) = value else { panic!("record: {value:?}") };
    record.get(name).unwrap()
}

fn preview(ty: &str) -> Value {
    let document = package_value(&folder(ty, true));
    let mut scope = Record::new();
    for name in ["environment", "modes", "arguments", "states", "data", "statuses", "forced"] {
        scope.insert(name.into(), Value::record(Record::new()));
    }
    scope.insert("now".into(), Value::Time(1000.0));
    scope.insert("seed".into(), Value::Number(7.0));
    let scope = Value::record(scope);
    let (roots, _) = desen_core::runtime::expand(&document, "templates/card.dsn#card", &scope).unwrap();
    let Value::List(roots) = roots else { panic!() };
    roots[0].clone()
}

#[test]
fn optional_parameter_aliases_draw_without_example_values() {
    for ty in ["text?", "Maybe", "Again", "any", "Anything"] {
        let root = preview(ty);
        let Value::List(children) = field(&root, "children") else { panic!() };
        assert_eq!(children.len(), 1, "{ty}: {root:?}");
        assert_eq!(field(field(&children[0], "properties"), "content.text.value"), &Value::text("Empty"));
    }
    let root = preview("Required");
    assert_eq!(field(&root, "children"), &Value::list(Vec::new()));
}

#[test]
fn optional_parameter_aliases_read_none_in_running_instances() {
    for ty in ["text?", "Maybe", "Again", "any", "Anything"] {
        let folder = folder(ty, true);
        let mut runtime = Runtime::new(&folder.package).unwrap();
        let mut host = NoHost;
        runtime.launch(
            &mut host,
            LaunchOptions {
                seed: 7,
                time: 1000.0,
                environment: test_host::environment(),
                storage: Vec::new(),
            },
        );
        let label = runtime.find("screens/home.dsn#home/copy/.label").unwrap();
        let value =
            runtime.leaf(&mut host, label, desen_core::schema::Leaf::of("content.text.value").unwrap());
        assert_eq!(value, Value::text("Empty"), "{ty}");
        let diagnostics = runtime.take_diagnostics();
        assert!(diagnostics.is_empty(), "{ty}: {diagnostics:?}");
    }
}
