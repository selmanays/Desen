//! Authoring pages contain independent things; roles choose executable roots.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use std::rc::Rc;

use desen_core::check::check_package;
use desen_core::compile::{CompileError, Program};
use desen_core::eval::package_map::{package_value, written_value};
use desen_core::runtime::{LaunchOptions, NoHost, Runtime};
use desen_core::syntax::document::{CanvasPlacement, Content, Package};
use desen_core::value::Value;

fn document(page: &str, body: &str, entry: Option<&str>) -> Value {
    document_with_files(page, body, entry, &[])
}

fn document_with_files(page: &str, body: &str, entry: Option<&str>, extra: &[(&str, &str)]) -> Value {
    let entry = entry.map(|name| format!("  entry: {name}\n")).unwrap_or_default();
    let manifest = format!("desen 1\n\npackage test/pages\n  version: \"0.0.0\"\n  engine: \"1.0\"\n{entry}");
    let mut files = vec![
        ("package.dsn".into(), Content::Text(Rc::from(manifest))),
        (format!("pages/{page}.dsn"), Content::Text(Rc::from(format!("page {page}\n{body}")))),
    ];
    files.extend(extra.iter().map(|(path, text)| (path.to_string(), Content::Text(Rc::from(*text)))));
    let folder = desen_core::syntax::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    package_value(&folder)
}

fn package(value: &Value) -> Package {
    written_value(value).unwrap().package
}

fn scope() -> Value {
    Value::record(
        [
            (Rc::from("environment"), Value::record(Default::default())),
            (Rc::from("modes"), Value::record(Default::default())),
            (Rc::from("arguments"), Value::record(Default::default())),
            (Rc::from("states"), Value::record(Default::default())),
            (Rc::from("data"), Value::record(Default::default())),
            (Rc::from("statuses"), Value::record(Default::default())),
            (Rc::from("forced"), Value::record(Default::default())),
            (Rc::from("now"), Value::Time(0.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect(),
    )
}

fn nodes(document: &Value, target: &str) -> Vec<Value> {
    let (value, _) = desen_core::runtime::expand(document, target, &scope()).unwrap();
    let Value::List(nodes) = value else { panic!("expand must return all root copies") };
    nodes.to_vec()
}

fn field(value: &Value, key: &str) -> Value {
    let Value::Record(fields) = value else { panic!("expected node record") };
    fields.get(key).cloned().unwrap()
}

#[test]
fn an_empty_page_is_a_valid_document_with_no_executable_root() {
    let package = package(&document("blank", "", None));
    assert!(check_package(&package).is_empty());
    assert!(package.pages["blank"].trees.is_empty());
    let canvas = Program::for_canvas(&package, &[]);
    assert!(canvas.defs.is_empty());
    assert!(canvas.roots.is_empty());
    assert!(matches!(Program::new(&package), Err(CompileError::NoEntry)));
}

#[test]
fn a_plain_root_expands_without_becoming_a_screen_or_acquiring_properties() {
    let doc = document("draft", "\nthing plain\n", None);
    let package = package(&doc);
    assert!(check_package(&package).is_empty());
    let compiled = Program::for_canvas(&package, &[]);
    assert_eq!(compiled.roots.len(), 1);
    assert!(compiled.screens.is_empty());
    assert!(compiled.templates.is_empty());
    let nodes = nodes(&doc, "pages/draft.dsn#plain");
    assert_eq!(nodes.len(), 1);
    assert_eq!(field(&nodes[0], "source"), Value::text("pages/draft.dsn#plain"));
    assert_eq!(field(&nodes[0], "id"), Value::text("pages/draft.dsn#plain"));
    assert!(package.pages["draft"].trees[0].root().unwrap().properties.is_empty());
    assert!(desen_core::runtime::expand(&doc, "plain", &scope()).is_err());
}

#[test]
fn independent_roots_on_one_page_have_independent_lexical_scopes() {
    let doc = document(
        "work",
        "\nthing first\n  state.local: { $value = 1 }\n\nthing second\n  state.local: { $value = 2 }\n",
        None,
    );
    assert!(check_package(&package(&doc)).is_empty());
    let bad = document(
        "work",
        "\nthing first\n  state.local: { $value = 1 }\n\nthing second\n  content.text.value: \"{$value}\"\n  accessibility.relations.controls: @first\n",
        None,
    );
    let diagnostics = check_package(&package(&bad));
    assert!(diagnostics.iter().any(|d| d.code == "D1006"));
    assert!(diagnostics.iter().any(|d| d.code == "D1007"));
}

#[test]
fn an_ordinary_independent_root_has_an_optional_parent_and_no_runtime_parent() {
    let doc = document(
        "work",
        "\nthing loose\n  content.text.value: parent == none ? \"root\" : \"nested\"\n",
        None,
    );
    let diagnostics = check_package(&package(&doc));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let node = nodes(&doc, "pages/work.dsn#loose").remove(0);
    assert_eq!(field(&field(&node, "properties"), "content.text.value"), Value::text("root"));
}

#[test]
fn roles_are_explicit_exclusive_and_only_on_top_level_things() {
    for body in [
        "\nthing one\n  structure.template: true\n",
        "\nthing one\n  structure.screen: true\n  structure.template: true\n",
        "\nthing one\n\n  thing nested\n    structure.screen: true\n",
        "\nthing one\n\n  thing nested\n    structure.template: true\n",
    ] {
        assert!(check_package(&package(&document("work", body, None))).iter().any(|d| d.code == "D3013"));
    }
    let doc = document("work", "\nthing home\n  structure.screen: true\n", None);
    assert!(check_package(&package(&doc)).is_empty());
    assert!(matches!(Program::new(&package(&doc)), Err(CompileError::NoEntry)));
    let ordinary_entry = document("work", "\nthing home\n", Some("home"));
    assert!(check_package(&package(&ordinary_entry)).iter().any(|d| d.code == "D6106"));
}

#[test]
fn page_names_and_authoring_placement_do_not_change_running_identity_or_state() {
    let body = "\nthing home\n  state.local: { $value = 42 }\n  structure.screen: true\n";
    let first = package(&document("before", body, Some("home")));
    let mut second = package(&document("after", body, Some("home")));
    second
        .pages
        .get_mut("after")
        .unwrap()
        .placements
        .insert("home".into(), CanvasPlacement { x: -470.0, y: 912.0 });
    for package in [&first, &second] {
        let mut runtime = Runtime::new(package).unwrap();
        runtime.launch(
            &mut NoHost,
            LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
        );
        let root = runtime.root().unwrap();
        assert_eq!(runtime.identity(root).as_deref(), Some("screens/home.dsn#home"));
        assert_eq!(runtime.state(&mut NoHost, root, "value"), Some(Value::Number(42.0)));
        assert_eq!(runtime.things().len(), 1);
    }
    assert_eq!(first.pages["before"].trees, second.pages["after"].trees);
}

#[test]
fn a_repeated_plain_root_returns_every_copy_and_an_empty_repeat_returns_none() {
    let doc = document(
        "work",
        "\nthing item\n  content.text.value: \"{$item}\"\n  structure.each: [1, 2, 3] as $item\n",
        None,
    );
    let diagnostics = check_package(&package(&doc));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let copies = nodes(&doc, "pages/work.dsn#item");
    assert_eq!(copies.len(), 3);
    assert_eq!(field(&copies[0], "id"), Value::text("pages/work.dsn#item[1]"));
    assert_eq!(field(&copies[2], "id"), Value::text("pages/work.dsn#item[3]"));
    let empty = document("work", "\nthing item\n  structure.each: [] as $item key $item\n", None);
    assert!(nodes(&empty, "pages/work.dsn#item").is_empty());
}

#[test]
fn typing_facts_do_not_collide_between_same_page_root_arenas() {
    let doc = document(
        "work",
        "\nthing first\n  state.local: { $values: list<number> = [1] }\n\n  thing item\n    structure.each: $values as $value\n\nthing second\n  state.local: { $values: list<Item> = [] }\n\n  thing item\n    structure.each: $values as $value\n",
        None,
    );
    let mut package = package(&doc);
    let (types, diagnostics) = desen_core::syntax::parse_file("types.dsn", b"type Item key id\n  id: text\n");
    assert!(diagnostics.is_empty());
    let Some(desen_core::syntax::document::File::Types(types)) = types else { panic!("types") };
    package.types = Some(types);
    assert!(check_package(&package).is_empty());
    let program = Program::for_canvas(&package, &[]);
    let first = program.defs.iter().find(|d| program.identity(d.id) == "pages/work.dsn#first/item").unwrap();
    assert_eq!(first.repeat.as_ref().unwrap().default_key, desen_core::compile::DefaultKey::Item);
    let second =
        program.defs.iter().find(|d| program.identity(d.id) == "pages/work.dsn#second/item").unwrap();
    assert_eq!(
        second.repeat.as_ref().unwrap().default_key,
        desen_core::compile::DefaultKey::Field(Rc::from("id"))
    );
}

#[test]
fn an_ordinary_root_instance_reads_its_arguments_including_repeat_aliases() {
    let doc = document_with_files(
        "work",
        "\nthing copies\n  label: $item\n  structure.instance: chip\n  structure.each: [\"One\", \"Two\"] as $item\n",
        None,
        &[(
            "templates/chip.dsn",
            "thing chip\n  content.text.value: $label\n  structure.template: true\n  structure.parameters: { $label: text = \"Default\" }\n",
        )],
    );
    let diagnostics = check_package(&package(&doc));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let copies = nodes(&doc, "pages/work.dsn#copies");
    assert_eq!(copies.len(), 2);
    assert_eq!(field(&field(&copies[0], "properties"), "content.text.value"), Value::text("One"));
    assert_eq!(field(&field(&copies[1], "properties"), "content.text.value"), Value::text("Two"));
}

#[test]
fn an_independent_template_definition_updates_instances_on_multiple_pages() {
    for label in ["Before", "After"] {
        let template = format!(
            "thing card\n  structure.template: true\n\n  thing title\n    content.text.value: \"{label}\"\n"
        );
        let doc = document_with_files(
            "one",
            "\nthing first\n  structure.instance: card\n\nthing second\n  structure.instance: card\n\nthing card\n",
            None,
            &[
                ("templates/card.dsn", &template),
                ("pages/two.dsn", "page two\n\nthing third\n  structure.instance: card\n"),
            ],
        );
        let parsed = package(&doc);
        assert_eq!(parsed.pages.len(), 2);
        assert!(!parsed.pages.contains_key("card"));
        assert_eq!(parsed.templates.len(), 1);
        let diagnostics = check_package(&parsed);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let program = Program::for_canvas(&parsed, &[]);
        let definition = program.templates["card"];
        assert_eq!(program.identity(definition), "templates/card.dsn#card");
        assert!(program.roots.contains_key("pages/one.dsn#card"));
        for target in
            ["pages/one.dsn#first", "pages/one.dsn#second", "pages/two.dsn#third", "templates/card.dsn#card"]
        {
            let node = nodes(&doc, target).remove(0);
            let Value::List(children) = field(&node, "children") else { panic!("children") };
            assert_eq!(children.len(), 1);
            assert_eq!(field(&children[0], "source"), Value::text("templates/card.dsn#card/title"));
            assert_eq!(field(&field(&children[0], "properties"), "content.text.value"), Value::text(label));
        }
    }
}

#[test]
fn template_definitions_require_their_own_root_role() {
    for template in [
        "thing card\n",
        "thing card\n  structure.template: false\n",
        "thing card\n  structure.screen: true\n  structure.template: true\n",
    ] {
        let doc = document_with_files("work", "", None, &[("templates/card.dsn", template)]);
        assert!(check_package(&package(&doc)).iter().any(|d| d.code == "D3013"));
    }
}

#[test]
fn duplicate_roles_report_both_sites_and_placements_name_real_top_level_things() {
    let mut first = package(&document("before", "\nthing home\n  structure.screen: true\n", None));
    let mut second = package(&document("after", "\nthing home\n  structure.screen: true\n", None));
    first.pages.append(&mut second.pages);
    let diagnostics = check_package(&first);
    for page in ["before", "after"] {
        let id = format!("pages/{page}.dsn#home@structure.screen");
        assert!(diagnostics.iter().any(|d| d.code == "D1105" && d.identity.as_deref() == Some(id.as_str())));
    }
    first
        .pages
        .get_mut("before")
        .unwrap()
        .placements
        .insert("missing".into(), CanvasPlacement { x: 0.0, y: 0.0 });
    let diagnostics = check_package(&first);
    let missing = diagnostics
        .iter()
        .find(|d| {
            d.code == "D1007"
                && d.identity.as_deref() == Some("pages/before.dsn#page:before@placements:missing")
        })
        .unwrap();
    assert!(missing.location.is_some(), "placement diagnostic must point at its printed value");
}

#[test]
fn exported_names_are_case_sensitive_and_independent_of_page_filenames() {
    let doc = document_with_files(
        "work",
        "\nthing home\n  structure.screen: true\n\nthing hOme\n  structure.screen: true\n\nthing sample\n  structure.instance: foo\n",
        Some("hOme"),
        &[("templates/foo.dsn", "thing foo\n  content.text.value: \"mixed\"\n  structure.template: true\n")],
    );
    let parsed = package(&doc);
    let diagnostics = check_package(&parsed);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(Program::new(&parsed).unwrap().screens.len(), 2);
    let node = nodes(&doc, "pages/work.dsn#sample").remove(0);
    assert_eq!(field(&field(&node, "properties"), "content.text.value"), Value::text("mixed"));
    let wrong_case = document_with_files(
        "work",
        "\nthing sample\n  structure.instance: FOO\n",
        None,
        &[("templates/foo.dsn", "thing foo\n  structure.template: true\n")],
    );
    assert!(check_package(&package(&wrong_case)).iter().any(|d| d.code == "D3014"));
}

#[test]
fn a_broken_page_defers_unknown_exports_but_checks_known_roles() {
    let manifest = "desen 1\n\npackage test/pages\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
    let page = "page sketch\n\nthing home\n  content.text.value: (((\n";
    let other = "page valid\n\nthing trigger\n  interaction.pointer.click: navigate home\n  structure.screen: true\n\nthing instance\n  structure.instance: card\n\nthing wrong\n  structure.instance: trigger\n";
    let files = [("package.dsn", manifest), ("pages/sketch.dsn", page), ("pages/valid.dsn", other)]
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()));
    let (_, diagnostics) = desen_core::check::check_files(&files);
    assert!(diagnostics.iter().any(|d| d.file == "pages/sketch.dsn"));
    assert!(!diagnostics.iter().any(|d| d.code == "D6106"));
    assert!(!diagnostics.iter().any(|d| d.code == "D2406" && d.message.contains("home")));
    assert!(diagnostics.iter().any(|d| d.code == "D3014" && d.message.contains("card")));
    assert!(diagnostics.iter().any(|d| d.code == "D3014" && d.message.contains("trigger")));
}

#[test]
fn screen_role_is_a_literal_boolean_and_has_no_implicit_entry() {
    for value in ["1", "1 == 1"] {
        let body = format!("\nthing home\n  structure.screen: {value}\n");
        assert!(check_package(&package(&document("work", &body, None))).iter().any(|d| d.code == "D2110"));
    }
    let doc = document("work", "\nthing home\n  structure.screen: false\n", None);
    let package = package(&doc);
    assert!(check_package(&package).is_empty());
    assert!(Program::for_canvas(&package, &[]).screens.is_empty());
    assert!(matches!(Program::new(&package), Err(CompileError::NoEntry)));
}

#[test]
fn a_screen_role_resolves_as_its_written_property() {
    let doc = document(
        "work",
        "\nthing home\n  content.text.value: self.structure.screen == true ? \"screen\" : \"plain\"\n  structure.screen: true\n",
        None,
    );
    assert!(check_package(&package(&doc)).is_empty());
    let node = nodes(&doc, "pages/work.dsn#home").remove(0);
    assert_eq!(field(&field(&node, "properties"), "content.text.value"), Value::text("screen"));
}

#[test]
fn moving_a_subtree_to_another_root_cannot_discard_its_example_overrides() {
    use desen_core::editor::{Command, Editor, Placement, ThingRef};
    let doc = document(
        "work",
        "\nthing first\n  structure.screen: true\n  structure.example: [{ name: active, states: { \"first/child@state.local:$on\": true } }]\n\n  thing child\n    state.local: { $on = false }\n\nthing second\n  structure.screen: true\n",
        None,
    );
    let mut parsed = package(&doc);
    parsed.pages.append(&mut package(&document("other", "\nthing first\n", None)).pages);
    assert!(check_package(&parsed).is_empty());
    for destination in ["pages/work.dsn#second", "pages/other.dsn#first"] {
        let editor = Editor::new(&parsed);
        let moving = ThingRef::from_identity("pages/work.dsn#first/child").unwrap();
        let to = ThingRef::from_identity(destination).unwrap();
        let result = editor.apply(&Command::Move(moving, Placement::Inside(to)));
        assert!(
            result.is_err(),
            "move discarded root-specific example scope; diagnostics: {:?}",
            result.as_ref().map(|next| check_package(next.document()))
        );
        assert!(check_package(editor.document()).is_empty());
    }
}
