//! Editor tests: every command and option kind, validity, determinism and
//! normal form (spec 08 §8.2–§8.5, §8.7, §8.10).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use super::*;
use crate::syntax::document::Content;
use crate::syntax::{format_package, parse_package};
use crate::value::Record;

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// A package from files; `package.dsn` is added when missing.
fn package(files: &[(&str, &str)]) -> Package {
    let mut all: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(path, text)| {
            let text = if let Some(name) = path.strip_prefix("pages/").and_then(|p| p.strip_suffix(".dsn")) {
                if text.starts_with("thing ") { page_source(name, text) } else { text.to_string() }
            } else {
                text.to_string()
            };
            (path.to_string(), text.into_bytes())
        })
        .collect();
    if !all.iter().any(|(p, _)| p == "package.dsn") {
        all.push(("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()));
    }
    let (package, diagnostics) = parse_package(&all);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

/// Canonical page fixture for the screen command cases.
fn page_source(name: &str, body: &str) -> String {
    let body = if body.contains("  structure.template: true") {
        body.to_string()
    } else {
        let (head, rest) = body.split_once('\n').unwrap_or((body, ""));
        format!("{head}\n  structure.screen: true\n{rest}")
    };
    let source = format!("page {name}\n\n{body}");
    let (file, diagnostics) = crate::syntax::parse_file(&format!("pages/{name}.dsn"), source.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    crate::syntax::printer::format_file(&file.unwrap()).unwrap()
}

/// An editor on an error-free package.
fn editor(files: &[(&str, &str)]) -> Editor {
    let e = Editor::new(&package(files));
    assert!(e.errors().is_empty(), "the test package has errors: {:#?}", e.errors());
    e
}

fn home() -> ThingRef {
    at("home")
}

fn at(path: &str) -> ThingRef {
    ThingRef { page: Page::new("home"), path: path.split('/').map(str::to_string).collect() }
}

fn labels(e: &Editor, q: &Query) -> Vec<String> {
    e.options(q).into_iter().map(|c| c.label).collect()
}

fn pick(e: &Editor, q: &Query, label: &str) -> Pick {
    let options = e.options(q);
    match options.iter().find(|c| c.label == label) {
        Some(c) => c.pick.clone(),
        None => panic!(
            "`{label}` not offered for {q:?}: {:?}",
            options.iter().map(|c| &c.label).collect::<Vec<_>>()
        ),
    }
}

fn apply(e: &Editor, command: Command) -> Editor {
    e.apply(&command).unwrap_or_else(|r| panic!("{command:?}: {r:#?}"))
}

fn select(e: &Editor, thing: &ThingRef) -> Editor {
    apply(e, Command::Select(Some(thing.clone())))
}

/// The canonical text of the `home` screen.
fn home_text(e: &Editor) -> String {
    file_text(e, "pages/home.dsn")
}

fn file_text(e: &Editor, path: &str) -> String {
    format_package(e.document()).into_iter().find(|(p, _)| p == path).map(|(_, t)| t).unwrap_or_default()
}

fn set(e: &Editor, thing: &ThingRef, key: &str, source: &str) -> Editor {
    let value = crate::syntax::parse_value(key, source).unwrap();
    apply(e, Command::Set(LineRef::new(thing, key), value))
}

fn value_labels(e: &Editor, thing: &ThingRef, key: &str) -> Vec<String> {
    labels(e, &Query::SetValue(LineRef::new(thing, key)))
}

// ---- Opening and selecting (08 §8.2) -------------------------------------------

#[test]
fn opens_the_entry_screen_or_the_first_page() {
    let e = editor(&[("pages/home.dsn", "thing home\n"), ("pages/about.dsn", "thing about\n")]);
    assert_eq!(e.page(), Some(&Page::new("home")));
    assert_eq!(e.selection(), None);
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
    let e = Editor::new(&package(&[
        ("package.dsn", manifest),
        ("pages/zeta.dsn", "thing zeta\n"),
        ("templates/alpha.dsn", "thing alpha\n  structure.template: true\n"),
    ]));
    assert_eq!(e.page(), Some(&Page::new("zeta")));
    let e = Editor::new(&package(&[("package.dsn", manifest)]));
    assert_eq!(e.page(), None);
    assert_eq!(labels(&e, &Query::Command), ["select", "create"]);
}

#[test]
fn open_offers_the_pages_by_name_that_change_the_view() {
    let e = editor(&[
        ("pages/home.dsn", "thing home\n\n  thing a\n"),
        ("pages/about.dsn", "thing about\n"),
        ("templates/chip.dsn", "thing chip\n  structure.template: true\n"),
    ]);
    // `home` is open with nothing selected: opening it changes nothing.
    assert_eq!(labels(&e, &Query::OpenPage), ["pages/about.dsn", "templates/chip.dsn"]);
    let e = select(&e, &at("home/a"));
    assert_eq!(labels(&e, &Query::OpenPage), ["pages/about.dsn", "pages/home.dsn", "templates/chip.dsn"]);
    let e = apply(&e, Command::Open(Page::template("chip")));
    assert_eq!(e.page(), Some(&Page::template("chip")));
    assert_eq!(e.selection(), None);
    assert!(e.apply(&Command::Open(Page::new("nowhere"))).is_err());
}

#[test]
fn select_offers_the_open_page_in_document_order_then_none() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n\n    thing b\n\n  thing c\n")]);
    assert_eq!(
        labels(&e, &Query::SelectTarget),
        [
            "pages/home.dsn#home",
            "pages/home.dsn#home/a",
            "pages/home.dsn#home/a/b",
            "pages/home.dsn#home/c",
            "package.dsn#manifest",
            "package.dsn#manifest/option:engine",
            "package.dsn#manifest/option:entry",
            "package.dsn#manifest/option:version",
            "pages/home.dsn#home@structure.screen",
            "pages/home.dsn#page:home",
        ]
    );
    let e = select(&e, &at("home/a/b"));
    assert_eq!(e.edited(), Some(&at("home/a/b")));
    assert_eq!(
        labels(&e, &Query::SelectTarget),
        [
            "pages/home.dsn#home",
            "pages/home.dsn#home/a",
            "pages/home.dsn#home/c",
            "package.dsn#manifest",
            "package.dsn#manifest/option:engine",
            "package.dsn#manifest/option:entry",
            "package.dsn#manifest/option:version",
            "pages/home.dsn#home@structure.screen",
            "pages/home.dsn#page:home",
            "none",
        ]
    );
    assert!(e.apply(&Command::Select(Some(at("home/x")))).is_err());
}

// ---- add (08 §8.3 item 4, §8.7) ----------------------------------------------------

#[test]
fn add_places_a_numbered_thing_and_selects_it() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n\n    thing thing-1\n")]);
    assert_eq!(
        labels(&e, &Query::AddPlacement),
        [
            "area(pages/home.dsn)",
            "inside(pages/home.dsn#home)",
            "before(pages/home.dsn#home)",
            "after(pages/home.dsn#home)",
            "inside(pages/home.dsn#home/a)",
            "before(pages/home.dsn#home/a)",
            "after(pages/home.dsn#home/a)",
            "inside(pages/home.dsn#home/a/thing-1)",
            "before(pages/home.dsn#home/a/thing-1)",
            "after(pages/home.dsn#home/a/thing-1)",
        ]
    );
    // The name is unique in the file, not only among siblings.
    let e = apply(&e, Command::Add(Placement::Before(at("home/a"))));
    assert_eq!(e.selection(), Some(&at("home/thing-2")));
    let e = apply(&e, Command::Add(Placement::Area(Page::new("home"))));
    assert_eq!(e.selection(), Some(&at("thing-1")));
    let e = apply(&e, Command::Add(Placement::After(at("home/a/thing-1"))));
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  thing thing-2\n\n  thing a\n    thing thing-1\n\n    thing thing-3\n\nthing thing-1\n"
        )
    );
    let e = apply(&e, Command::Add(Placement::Before(home())));
    assert_eq!(e.document().pages["home"].trees[0].root().unwrap().name, "thing-2");
}

// ---- set: the property tree (schema/00 §15.7) -------------------------------------

#[test]
fn set_target_offers_the_lines_then_the_tree() {
    let e = editor(&[("pages/home.dsn", "thing home\n  layout.flow: vertical\n")]);
    // Nothing selected: nothing to set (08 §8.3).
    assert!(labels(&e, &Query::SetTarget(None)).is_empty());
    assert!(!labels(&e, &Query::Command).contains(&"set".to_string()));
    let e = select(&e, &home());
    let first = labels(&e, &Query::SetTarget(None));
    assert_eq!(first.first().map(String::as_str), Some("layout.flow"));
    assert!(first.contains(&"layout.*".to_string()));
    // An existing key is not a new line; every level offered is not empty.
    let layout = labels(&e, &Query::SetTarget(Some(Level::Path("layout".into()))));
    assert!(!layout.contains(&"layout.flow".to_string()));
    assert!(layout.contains(&"layout.distribution.*".to_string()));
    let padding = labels(&e, &Query::SetTarget(Some(Level::Path("layout.distribution.padding".into()))));
    assert_eq!(
        padding,
        [
            "layout.distribution.padding",
            "layout.distribution.padding.horizontal",
            "layout.distribution.padding.vertical",
            "layout.distribution.padding.top",
            "layout.distribution.padding.end",
            "layout.distribution.padding.bottom",
            "layout.distribution.padding.start",
        ]
    );
    // Levels without a line that can be written are left out: actions are
    // not lines, and handlers and declarations need the value builder.
    assert!(!first.contains(&"actions.*".to_string()));
    assert!(!first.contains(&"events.*".to_string()));
    assert!(!first.contains(&"state.*".to_string()));
}

#[test]
fn an_alternatives_configuration_is_offered_only_under_its_literal_mode() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let e = select(&e, &home());
    let flow = Some(Level::Path("layout.flow".into()));
    assert!(
        !labels(&e, &Query::SetTarget(Some(Level::Path("layout".into()))))
            .contains(&"layout.flow.*".to_string())
    );
    let e = set(&e, &home(), "layout.flow", "grid");
    let layout = labels(&e, &Query::SetTarget(Some(Level::Path("layout".into()))));
    assert!(layout.contains(&"layout.flow.*".to_string()), "{layout:?}");
    let under = labels(&e, &Query::SetTarget(flow));
    assert!(under.iter().all(|l| l.starts_with("layout.flow.grid")), "{under:?}");
}

// ---- set: values (schema/00 §15.2–§15.4) ------------------------------------------

#[test]
fn values_come_from_the_facet_then_free_literals() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n    content.text.value: \"Hi\"\n")]);
    let e = select(&e, &home());
    // enum, and the current value is never offered.
    assert_eq!(
        value_labels(&e, &home(), "layout.flow"),
        ["horizontal", "vertical", "wrap", "grid", "overlay", "free"]
    );
    let e = set(&e, &home(), "layout.flow", "vertical");
    assert_eq!(value_labels(&e, &home(), "layout.flow"), ["horizontal", "wrap", "grid", "overlay", "free"]);
    // enum and bool; enum of a type; steps then a literal.
    assert_eq!(value_labels(&e, &home(), "interaction.focus.focusable"), ["auto", "true", "false"]);
    assert!(value_labels(&e, &home(), "accessibility.role").contains(&"heading".to_string()));
    assert_eq!(
        value_labels(&e, &home(), "geometry.position.z"),
        ["-1", "0", "1", "2", "10", "100", "<number>"]
    );
    // Literals of the line's type: a length, a color, a number, a duration.
    assert_eq!(value_labels(&e, &home(), "geometry.size"), ["fit", "<length>"]);
    assert_eq!(value_labels(&e, &home(), "content.text.fill"), ["<color>"]);
    assert_eq!(value_labels(&e, &home(), "content.text.weight"), ["<number>"]);
    assert_eq!(value_labels(&e, &home(), "motion.transition.duration"), ["<duration>"]);
    // text: the text model first, then the texts already written.
    assert_eq!(value_labels(&e, &home(), "content.text.value"), ["<text>", "\"Hi\""]);
    // symbols: those used on the path, then a new one.
    let e = set(&e, &home(), "identity.role", "card");
    let e = select(&e, &at("home/a"));
    assert_eq!(value_labels(&e, &at("home/a"), "identity.role"), ["card", "symbol-1"]);
}

#[test]
fn screen_root_size_controls_and_commands_keep_fill_on_children_and_templates() {
    let e = editor(&[
        ("pages/home.dsn", "thing home\n\n  thing child\n"),
        ("templates/panel.dsn", "thing panel\n  structure.template: true\n  geometry.size: fill\n"),
        ("variables/size.dsn", "variables size: fill | fit\n  flexible: fill\n"),
    ]);
    let files = format_package(e.document())
        .into_iter()
        .map(|(path, text)| (path, Content::Text(Rc::from(text))))
        .collect();
    let folder = crate::syntax::read_folder(files, &[]);
    let document = crate::eval::package_map::package_value(&folder);
    let template = ThingRef { page: Page::template("panel"), path: vec!["panel".into()] };
    for key in ["geometry.size", "geometry.size.width", "geometry.size.height"] {
        let line = LineRef::new(&home(), key);
        let Value::Record(controls) = value_controls(&document, &line.identity()).unwrap() else {
            panic!("control metadata")
        };
        assert_eq!(controls.get("choices"), Some(&Value::list(vec![Value::text("fit")])));
        assert_eq!(controls.get("inputs"), Some(&Value::list(vec![Value::text("length")])));
        assert_eq!(value_labels(&select(&e, &home()), &home(), key), ["fit", "<length>"]);
        assert!(
            e.apply(&Command::Set(line, Value::symbol("fill")))
                .unwrap_err()
                .diagnostics
                .iter()
                .any(|d| d.code == "D2406")
        );
        for thing in [&at("home/child"), &template] {
            let Value::Record(controls) =
                value_controls(&document, &LineRef::new(thing, key).identity()).unwrap()
            else {
                panic!("control metadata")
            };
            let Some(Value::List(choices)) = controls.get("choices") else { panic!("choices") };
            assert!(choices.contains(&Value::text("fill")));
            assert!(choices.contains(&Value::text("var(size.flexible)")));
            assert!(set(&e, thing, key, "fill").errors().is_empty());
        }
    }
}

#[test]
fn tokens_are_offered_when_their_type_fits() {
    let e = editor(&[
        ("pages/home.dsn", "thing home\n"),
        ("variables/space.dsn", "variables space: length\n  s: 4\n  m: 8\n"),
        ("variables/color.dsn", "variables color: color\n  primary: #0D99FF\n"),
    ]);
    let e = select(&e, &home());
    assert_eq!(
        value_labels(&e, &home(), "layout.distribution.gap"),
        ["var(space.s)", "var(space.m)", "-var(space.s)", "-var(space.m)", "<length>"]
    );
    assert_eq!(value_labels(&e, &home(), "appearance.fill.color"), ["var(color.primary)", "<color>"]);
    let e = set(&e, &home(), "appearance.fill.color", "var(color.primary)");
    assert!(e.errors().is_empty());
}

/// schema/00 §15.4 item 2: a token whose value in some mode is outside the
/// line's range is not offered; one in range in every mode is.
#[test]
fn tokens_outside_the_lines_range_in_some_mode_are_not_offered() {
    let e = editor(&[
        ("pages/home.dsn", "thing home\n"),
        (
            "variables/alpha.dsn",
            "variables alpha: number\n  mode scheme: light | dark\n  soft\n    light: 0.5\n    dark: 2\n  full: 1\n",
        ),
    ]);
    let e = select(&e, &home());
    let labels = value_labels(&e, &home(), "existence.opacity");
    assert!(labels.contains(&"var(alpha.full)".to_string()), "{labels:?}");
    assert!(!labels.contains(&"var(alpha.soft)".to_string()), "{labels:?}");
}

#[test]
fn free_inputs_read_literals_and_the_command_checks_the_range() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let e = select(&e, &home());
    let line = LineRef::new(&home(), "content.text.weight");
    let Pick::Input(input) = pick(&e, &Query::SetValue(line.clone()), "<number>") else { panic!() };
    assert_eq!(input.range, Some("1..1000"));
    assert_eq!(input.read("600").unwrap(), Pick::Value(Value::Number(600.0)));
    assert!(input.read("#FFFFFF").is_err());
    assert!(input.read("6 0").is_err());
    let Pick::Value(big) = input.read("2000").unwrap() else { panic!() };
    // Out of range: refused, and the document does not change.
    let refused = e.apply(&Command::Set(line.clone(), big)).unwrap_err();
    assert!(!refused.diagnostics.is_empty());
    let Pick::Input(text) = pick(&e, &Query::SetValue(LineRef::new(&home(), "content.text.value")), "<text>")
    else {
        panic!()
    };
    assert_eq!(text.read("Tasks").unwrap(), Pick::Value(Value::text("Tasks")));
    let Pick::Input(length) = pick(&e, &Query::SetValue(LineRef::new(&home(), "geometry.size")), "<length>")
    else {
        panic!()
    };
    assert_eq!(length.read("50%").unwrap(), Pick::Value(Value::Length { px: 0.0, pct: 50.0 }));
}

#[test]
fn a_note_limits_structure_template_to_a_template_root() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let e = select(&e, &home());
    assert!(value_labels(&e, &home(), "structure.template").is_empty());
    assert!(
        e.apply(&Command::Set(LineRef::new(&home(), "structure.template"), Value::Boolean(true))).is_err()
    );
    let structure = labels(&e, &Query::SetTarget(Some(Level::Path("structure".into()))));
    assert!(!structure.contains(&"structure.template".to_string()), "{structure:?}");
}

#[test]
fn a_value_without_canonical_text_is_refused() {
    // D6204 has no identity; it counts against a command that wrote into
    // its file (08 §8.4 item 1).
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let line = LineRef::new(&home(), "geometry.position.z");
    let refused = e.apply(&Command::Set(line, Value::Number(f64::INFINITY))).unwrap_err();
    let codes: Vec<(&str, Option<&str>)> =
        refused.diagnostics.iter().map(|d| (d.code, d.identity.as_deref())).collect();
    assert_eq!(codes, [("D6204", None)]);
}

// ---- set: instances, arguments and slots (08 §8.3 item 8) ------------------------

const CHIP: &str = "thing chip\n  structure.template: true\n  structure.parameters: { $label: text, $size: sm | md = md, $on: boolean }\n  structure.example: { label: \"Chip\" }\n";

#[test]
fn an_instance_gets_its_required_arguments() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n"), ("templates/chip.dsn", CHIP)]);
    let a = at("home/a");
    let e = select(&e, &a);
    assert_eq!(value_labels(&e, &a, "structure.instance"), ["chip"]);
    let e = set(&e, &a, "structure.instance", "chip");
    // `label` from the example, `on` its type's zero value; `size` has a
    // default.
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  thing a\n    label: \"Chip\"\n    on: false\n    structure.instance: chip\n"
        )
    );
    assert_eq!(labels(&e, &Query::SetTarget(Some(Level::Arguments))), ["size"]);
    assert_eq!(value_labels(&e, &a, "size"), ["sm", "md"]);
    assert_eq!(value_labels(&e, &a, "on"), ["true"]);
    // "Chip" is the only text written, and it is the current value.
    assert_eq!(value_labels(&e, &a, "label"), ["<text>"]);
    // The engine's name for an instance of `chip`.
    assert_eq!(labels(&e, &Query::RenameName(Target::Thing(a.clone()))), ["chip-1", "<name>"]);
}

#[test]
fn an_instance_needing_the_value_builder_is_neither_offered_nor_applied() {
    let field = "thing field\n  structure.template: true\n  structure.parameters: { $value: bind text }\n";
    let e = editor(&[
        ("pages/home.dsn", "thing home\n\n  thing a\n"),
        ("templates/chip.dsn", CHIP),
        ("templates/field.dsn", field),
    ]);
    let e = select(&e, &at("home/a"));
    assert_eq!(value_labels(&e, &at("home/a"), "structure.instance"), ["chip"]);
    // Nor is it written without its argument (D3001, 08 §8.4 item 6).
    let line = LineRef::new(&at("home/a"), "structure.instance");
    let refused = e.apply(&Command::Set(line, Value::symbol("field"))).unwrap_err();
    assert_eq!(
        refused.message,
        "An instance of `field` needs arguments only the value builder makes: `value`."
    );
}

#[test]
fn a_bind_argument_is_left_to_the_value_builder_even_with_an_example() {
    // The example's field is a constant; a `bind` argument is an lvalue
    // (08 §8.3 item 8.2).
    let field = "thing field\n  structure.template: true\n  structure.parameters: { $value: bind text }\n  structure.example: { value: \"x\" }\n";
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n"), ("templates/field.dsn", field)]);
    let line = LineRef::new(&at("home/a"), "structure.instance");
    let refused = e.apply(&Command::Set(line, Value::symbol("field"))).unwrap_err();
    assert_eq!(
        refused.message,
        "An instance of `field` needs arguments only the value builder makes: `value`."
    );
    assert!(refused.diagnostics.is_empty(), "{refused:#?}");
}

#[test]
fn a_recursive_instance_takes_zero_values() {
    let node = "thing node\n  structure.template: true\n  structure.parameters: { $depth: number }\n  structure.example: { depth: 3 }\n\n  thing inner\n    existence.mounted: $depth > 0\n";
    let e = editor(&[("pages/home.dsn", "thing home\n"), ("templates/node.dsn", node)]);
    let inner = ThingRef { page: Page::template("node"), path: vec!["node".into(), "inner".into()] };
    let e = apply(&e, Command::Open(Page::template("node")));
    let e = select(&e, &inner);
    assert_eq!(value_labels(&e, &inner, "structure.instance"), ["node"]);
    let next = e.apply(&Command::Set(LineRef::new(&inner, "structure.instance"), Value::symbol("node")));
    let text = next.as_ref().map(|n| file_text(n, "templates/node.dsn"));
    assert!(text.as_ref().is_ok_and(|t| t.contains("depth: 0")), "{text:#?}");
}

#[test]
fn set_instance_seeds_arguments_from_the_main_example() {
    // The main example is the list's first (03 §6 item 1, 08 §8.3 item 8.1).
    let chip = "thing chip\n  structure.template: true\n  structure.parameters: { $label: text }\n  \
                structure.example: [\n    { name: main, arguments: { label: \"Main\" } },\n    \
                { name: other, arguments: { label: \"Other\" } },\n  ]\n";
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n"), ("templates/chip.dsn", chip)]);
    let e = set(&e, &at("home/a"), "structure.instance", "chip");
    assert_eq!(
        home_text(&e),
        page_source("home", "thing home\n  thing a\n    label: \"Main\"\n    structure.instance: chip\n")
    );
}

#[test]
fn a_fill_thing_is_offered_its_templates_slots() {
    let card = "thing card\n  structure.template: true\n\n  thing top\n    structure.slot: header\n\n  thing body\n    structure.slot: default\n";
    let e = editor(&[
        ("pages/home.dsn", "thing home\n\n  thing c\n    structure.instance: card\n\n    thing f\n"),
        ("templates/card.dsn", card),
    ]);
    let f = at("home/c/f");
    let e = select(&e, &f);
    assert_eq!(value_labels(&e, &f, "structure.slot.fill"), ["header"]);
}

#[test]
fn a_symbol_written_through_a_shorthand_is_offered_again() {
    // `structure.slot: header` gives `header` to the placeholder leaf.
    let card = "thing card\n  structure.template: true\n\n  thing top\n    structure.slot: header\n";
    let row = "thing row\n  structure.template: true\n\n  thing lead\n";
    let e = editor(&[
        ("pages/home.dsn", "thing home\n"),
        ("templates/card.dsn", card),
        ("templates/row.dsn", row),
    ]);
    let lead = ThingRef { page: Page::template("row"), path: vec!["row".into(), "lead".into()] };
    let e = apply(&e, Command::Open(Page::template("row")));
    let e = select(&e, &lead);
    assert_eq!(value_labels(&e, &lead, "structure.slot.placeholder"), ["default", "header", "symbol-1"]);
    assert_eq!(value_labels(&e, &lead, "structure.slot"), ["default", "header", "symbol-1"]);
}

// ---- remove (08 §8.3, §8.4 item 2) ------------------------------------------------

#[test]
fn remove_offers_lines_whose_removal_adds_no_error() {
    let body = "thing home\n  layout.flow: horizontal\n  state.local: { $n = 1 }\n\n  thing a\n    content.text.value: \"{$n}\"\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = select(&e, &home());
    assert_eq!(labels(&e, &Query::RemoveTarget), ["layout.flow"]);
    let e2 = apply(&e, Command::Remove(LineRef::new(&home(), "layout.flow")));
    assert!(!home_text(&e2).contains("layout.flow"));
    // Removing a state others read is not an option, but the command is
    // locally valid: the errors are elsewhere (08 §8.4 item 2).
    let e3 = apply(&e, Command::Remove(LineRef::new(&home(), "state.local")));
    assert!(!e3.errors().is_empty());
    assert!(e.apply(&Command::Remove(LineRef::new(&home(), "layout.gap"))).is_err());
}

// ---- The minimal cover (08 §8.10 item 4) -----------------------------------------

#[test]
fn a_shorthand_groups_lines_are_a_minimal_cover() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let e = select(&e, &home());
    let e = set(&e, &home(), "layout.distribution.padding.horizontal", "8");
    assert!(home_text(&e).contains("  layout.distribution.padding.horizontal: 8\n"));
    let e = set(&e, &home(), "layout.distribution.padding.vertical", "8");
    assert_eq!(home_text(&e), page_source("home", "thing home\n  layout.distribution.padding: 8\n"));
    let e = set(&e, &home(), "layout.distribution.padding.top", "4");
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  layout.distribution.padding.horizontal: 8\n  layout.distribution.padding.top: 4\n  layout.distribution.padding.bottom: 8\n"
        )
    );
    // Radius: an alias per equal pair, and no two aliases share a corner.
    let e = set(&e, &home(), "appearance.border.radius.top", "1");
    let e = set(&e, &home(), "appearance.border.radius.bottom-end", "1");
    let e = set(&e, &home(), "appearance.border.radius.bottom-start", "2");
    let text = home_text(&e);
    assert!(text.contains("  appearance.border.radius.top: 1\n"), "{text}");
    assert!(text.contains("  appearance.border.radius.bottom-end: 1\n"), "{text}");
    assert!(text.contains("  appearance.border.radius.bottom-start: 2\n"), "{text}");
    // A group that covers one leaf is written as the group.
    let e = set(&e, &home(), "content.text.selection.enabled", "true");
    assert!(home_text(&e).contains("  content.text.selection: true\n"));
}

#[test]
fn a_single_leaf_shorthand_can_be_updated_through_its_leaf_repeatedly() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    let e = set(&e, &home(), "geometry.transform.rotate.z", "90deg");
    let e = set(&e, &home(), "geometry.transform.rotate.z", "180deg");
    assert!(home_text(&e).contains("  geometry.transform.rotate: 180deg\n"));
    let e = set(&e, &home(), "content.text.selection.enabled", "true");
    let e = set(&e, &home(), "content.text.selection.enabled", "false");
    assert!(home_text(&e).contains("  content.text.selection: false\n"));
}

#[test]
fn a_cover_with_an_expression_is_left_alone() {
    let e = editor(&[("pages/home.dsn", "thing home\n  layout.distribution.padding.top: 1 + 1\n")]);
    let e = select(&e, &home());
    let e = set(&e, &home(), "layout.distribution.padding.bottom", "2");
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  layout.distribution.padding.top: 1 + 1\n  layout.distribution.padding.bottom: 2\n"
        )
    );
}

#[test]
fn a_cover_with_a_comment_is_left_alone() {
    let body = "thing home\n  // Wide.\n  layout.distribution.padding.horizontal: 8\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = set(&e, &home(), "layout.distribution.padding.vertical", "8");
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  // Wide.\n  layout.distribution.padding.horizontal: 8\n  layout.distribution.padding.vertical: 8\n"
        )
    );
}

#[test]
fn a_cover_with_two_lines_on_one_leaf_is_left_alone() {
    // `top` and `start` both assign the top-start corner (D2103): the
    // corner has no value, so no cover is computed and no line is lost.
    let body = "thing home\n  appearance.border.radius.top: 1\n  appearance.border.radius.start: 2\n";
    let e = Editor::new(&package(&[("pages/home.dsn", body)]));
    let codes: Vec<&str> = e.errors().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D2103"]);
    let e = set(&e, &home(), "appearance.border.radius.bottom-end", "3");
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  appearance.border.radius.top: 1\n  appearance.border.radius.start: 2\n  appearance.border.radius.bottom-end: 3\n"
        )
    );
}

// ---- Errors that move with their node (08 §8.4 item 4) ------------------------------

#[test]
fn an_error_that_moves_with_its_node_is_not_new() {
    let body = "thing home\n\n  thing a\n    content.text.weight: 2000\n\n  thing b\n";
    let e = Editor::new(&package(&[("pages/home.dsn", body)]));
    let places: Vec<&str> = e.errors().iter().filter_map(|d| d.identity.as_deref()).collect();
    assert_eq!(places, ["pages/home.dsn#home/a@content.text.weight"]);
    // The rename writes the renamed thing, which now holds the error, and
    // the move writes the moved one; the error only moved with it.
    let a = Target::Thing(at("home/a"));
    assert_eq!(labels(&e, &Query::RenameName(a.clone())), ["thing-1", "<name>"]);
    let renamed = apply(&e, Command::Rename(a, "c".into()));
    let places: Vec<&str> = renamed.errors().iter().filter_map(|d| d.identity.as_deref()).collect();
    assert_eq!(places, ["pages/home.dsn#home/c@content.text.weight"]);
    let placement = Placement::Inside(at("home/b"));
    assert!(labels(&e, &Query::MovePlacement(at("home/a"))).contains(&placement.label()));
    let moved = apply(&e, Command::Move(at("home/a"), placement));
    let places: Vec<&str> = moved.errors().iter().filter_map(|d| d.identity.as_deref()).collect();
    assert_eq!(places, ["pages/home.dsn#home/b/a@content.text.weight"]);
}

// ---- move (08 §8.3 items 4 and 7) -------------------------------------------------

#[test]
fn move_offers_placements_outside_itself_that_change_the_tree() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n\n    thing b\n\n  thing c\n")]);
    let e = select(&e, &home());
    assert_eq!(
        labels(&e, &Query::MovePlacement(at("home/a"))),
        [
            "area(pages/home.dsn)",
            "inside(pages/home.dsn#home)",
            "before(pages/home.dsn#home)",
            "after(pages/home.dsn#home)",
            "inside(pages/home.dsn#home/c)",
            "after(pages/home.dsn#home/c)"
        ]
    );
    // Before `c` is where `a` already is.
    assert!(
        !labels(&e, &Query::MovePlacement(at("home/a")))
            .contains(&"before(pages/home.dsn#home/c)".to_string())
    );
    let e = apply(&e, Command::Move(at("home/c"), Placement::Inside(at("home/a"))));
    assert_eq!(home_text(&e), page_source("home", "thing home\n  thing a\n    thing b\n\n    thing c\n"));
    assert!(e.apply(&Command::Move(at("home/a"), Placement::Inside(at("home/a/b")))).is_err());
}

#[test]
fn a_moved_thing_takes_a_free_name_and_its_references_follow() {
    let body =
        "thing home\n  accessibility.relations.labelled-by: @x\n\n  thing a\n\n    thing x\n\n  thing x\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = select(&e, &at("home/x"));
    let e = apply(&e, Command::Move(at("home/x"), Placement::Inside(at("home/a"))));
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  accessibility.relations.labelled-by: @x-2\n\n  thing a\n    thing x\n\n    thing x-2\n"
        )
    );
    assert_eq!(e.selection(), Some(&at("home/a/x-2")));
    assert!(e.errors().is_empty());
}

#[test]
fn an_unreferenced_subtree_can_move_to_another_page() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n"), ("pages/about.dsn", "thing about\n")]);
    let other = ThingRef { page: Page::new("about"), path: vec!["about".into()] };
    let e = apply(&e, Command::Move(at("home/a"), Placement::Inside(other.clone())));
    assert!(!home_text(&e).contains("thing a"));
    assert!(file_text(&e, "pages/about.dsn").contains("  thing a\n"));
    assert!(tree::thing(e.document(), &other.child("a")).is_some());
}

// ---- delete ------------------------------------------------------------------------

#[test]
fn delete_offers_what_nothing_needs() {
    let body = "thing home\n  accessibility.relations.labelled-by: @a\n\n  thing a\n\n  thing b\n";
    let e = editor(&[("pages/home.dsn", body), ("pages/about.dsn", "thing about\n")]);
    // `a` is named by `@a`; `home` is the entry.
    assert_eq!(labels(&e, &Query::DeleteTarget), ["pages/home.dsn#home/b", "pages/about.dsn"]);
    let e = select(&e, &at("home/b"));
    let e = apply(&e, Command::Delete(Target::Thing(at("home/b"))));
    assert_eq!(e.selection(), None);
    // Selecting another page's thing opens that page. Deleting the old
    // page leaves the surviving page open and clears selection.
    let e = apply(&e, Command::Open(Page::new("about")));
    let e = select(&e, &at("home/a"));
    let e = apply(&e, Command::Delete(Target::Page(Page::new("about"))));
    assert_eq!((e.page(), e.selection()), (Some(&Page::new("home")), None));
    // Offered options must stay globally valid; an explicit deletion may
    // leave an unresolved entry in the draft, without rewriting the entry.
    assert!(!labels(&e, &Query::DeleteTarget).contains(&home().identity()));
    let deleted = apply(&e, Command::Delete(Target::Thing(home())));
    assert_eq!(file_text(&deleted, "pages/home.dsn"), "page home\n");
    assert!(file_text(&deleted, "package.dsn").contains("entry: home"));
    assert_eq!(deleted.errors().iter().map(|d| d.code).collect::<Vec<_>>(), ["D6106"]);
}

// ---- rename (08 §8.7, §8.10 item 5) ------------------------------------------------

#[test]
fn rename_offers_the_engines_name_and_a_free_name() {
    let e = editor(&[("pages/home.dsn", "thing home\n\n  thing a\n\n  thing thing-1\n")]);
    assert_eq!(labels(&e, &Query::RenameName(Target::Thing(at("home/a")))), ["thing-2", "<name>"]);
    // The engine's name is the current one: only a free name.
    assert_eq!(labels(&e, &Query::RenameName(Target::Thing(at("home/thing-1")))), ["<name>"]);
    assert_eq!(labels(&e, &Query::RenameName(Target::Page(Page::new("home")))), ["page-1", "<name>"]);
    assert!(e.apply(&Command::Rename(Target::Thing(at("home/a")), "thing-1".into())).is_err());
    let refused = e.apply(&Command::Rename(Target::Thing(at("home/a")), "Not a name".into())).unwrap_err();
    assert_eq!(refused.message, "`Not a name` is not a name.");
}

#[test]
fn a_renamed_thing_is_renamed_where_it_is_named() {
    let body = "thing home\n  accessibility.relations.labelled-by: @a\n\n  thing a\n\n  thing b\n    accessibility.relations.described-by: @a\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = select(&e, &at("home/a"));
    let e = apply(&e, Command::Rename(Target::Thing(at("home/a")), "title".into()));
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  accessibility.relations.labelled-by: @title\n\n  thing title\n\n  thing b\n    accessibility.relations.described-by: @title\n"
        )
    );
    assert_eq!(e.selection(), Some(&at("home/title")));
}

#[test]
fn a_renamed_thing_is_renamed_in_keys() {
    // A key argument's `@a` and the thing segment of `events.listen.a.…`
    // (08 §8.10 item 5).
    let body = "thing home\n  state.local: { $n = 0 }\n  logic.when(@a.interaction.pointer.hovered): set $n = 1\n  events.listen.a.interaction.pointer.press: set $n = 2\n\n  thing a\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = apply(&e, Command::Rename(Target::Thing(at("home/a")), "title".into()));
    assert_eq!(
        home_text(&e),
        page_source(
            "home",
            "thing home\n  state.local: { $n = 0 }\n  logic.when(@title.interaction.pointer.hovered): set $n = 1\n  events.listen.title.interaction.pointer.press: set $n = 2\n\n  thing title\n"
        )
    );
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
}

/// The `<name>` input of a rename of `thing`.
fn name_input(e: &Editor, thing: &str) -> (Query, Input) {
    let query = Query::RenameName(Target::Thing(at(thing)));
    let Pick::Input(input) = pick(e, &query, "<name>") else { panic!() };
    (query, input)
}

#[test]
fn a_typed_name_that_would_capture_a_reference_is_refused() {
    let body = "thing home\n\n  thing a\n    accessibility.relations.labelled-by: @y\n\n    thing x\n\n  thing b\n\n    thing y\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let (query, input) = name_input(&e, "home/a/x");
    // `@y` on `a` names `b/y`; a child `y` of `a` would be nearer. The
    // command alone adds no error at all.
    let capture = Command::Rename(Target::Thing(at("home/a/x")), "y".into());
    assert!(apply(&e, capture).errors().is_empty());
    let refused = e.complete(&query, &input, "y").unwrap_err();
    assert_eq!(
        refused.message,
        "A reference on `pages/home.dsn#home/a` would stop naming `pages/home.dsn#home/b/y`."
    );
    assert_eq!(
        e.complete(&query, &input, "z"),
        Ok(Command::Rename(Target::Thing(at("home/a/x")), "z".into()))
    );
}

#[test]
fn a_typed_name_that_would_add_an_error_elsewhere_is_refused() {
    let body = "thing home\n\n  thing a\n    accessibility.relations.labelled-by: @y\n\n  thing b\n\n    thing y\n\n  thing c\n\n    thing x\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let (query, input) = name_input(&e, "home/c/x");
    // A `y` under `c` is as near to `a` as `b/y` (D1002). The error is not
    // in what the rename writes, so the command alone is accepted.
    let ambiguous = Command::Rename(Target::Thing(at("home/c/x")), "y".into());
    let codes: Vec<&str> = apply(&e, ambiguous).errors().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D1002"]);
    let refused = e.complete(&query, &input, "y").unwrap_err();
    let codes: Vec<&str> = refused.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D1002"], "{refused:#?}");
    assert!(e.complete(&query, &input, "w").is_ok());
}

#[test]
fn a_line_that_names_a_thing_can_be_changed_and_removed() {
    // Taking a line out of the document changes what no `@name` names: its
    // own references leave with it and are not lost (08 §8.4 item 3, §8.5).
    let body = "thing home\n  existence.visible: @a.interaction.pointer.hovered\n\n  thing a\n    content.text.value: \"A\"\n\n  thing b\n    accessibility.label: \"{@a.content.text.value}\"\n\n  thing c\n    accessibility.relations.labelled-by: @a\n";
    let e = editor(&[("pages/home.dsn", body)]);
    let e = select(&e, &home());
    assert_eq!(value_labels(&e, &home(), "existence.visible"), ["true", "false"]);
    assert_eq!(labels(&e, &Query::RemoveTarget), ["existence.visible"]);
    let b = at("home/b");
    let e = select(&e, &b);
    let line = LineRef::new(&b, "accessibility.label");
    let query = Query::SetValue(line.clone());
    let Pick::Input(input) = pick(&e, &query, "<text>") else { panic!() };
    assert_eq!(e.complete(&query, &input, "B"), Ok(Command::Set(line, Value::text("B"))));
    assert_eq!(labels(&e, &Query::RemoveTarget), ["accessibility.label"]);
    let c = at("home/c");
    let e = select(&e, &c);
    assert_eq!(labels(&e, &Query::RemoveTarget), ["accessibility.relations.labelled-by"]);
}

#[test]
fn a_typed_value_is_read_as_its_input_and_must_change_the_line() {
    let e = editor(&[("pages/home.dsn", "thing home\n  content.text.weight: 600\n")]);
    let line = LineRef::new(&home(), "content.text.weight");
    let query = Query::SetValue(line.clone());
    let e = select(&e, &home());
    let Pick::Input(input) = pick(&e, &query, "<number>") else { panic!() };
    assert_eq!(e.complete(&query, &input, "700"), Ok(Command::Set(line.clone(), Value::Number(700.0))));
    assert!(e.complete(&query, &input, "#FFFFFF").is_err());
    // The current value, and a value out of range.
    assert_eq!(e.complete(&query, &input, "600").unwrap_err().message, "The command changes nothing.");
    assert!(!e.complete(&query, &input, "2000").unwrap_err().diagnostics.is_empty());
    // An input answers only its own question.
    let other = Query::SetValue(LineRef::new(&home(), "geometry.position.z"));
    assert!(e.complete(&other, &input, "1").is_err());
}

#[test]
fn renamed_role_roots_rewrite_entry_navigation_instances_and_local_references() {
    let about = "thing about\n  interaction.pointer.click: navigate home\n\n  thing c\n    label: \"A\"\n    on: true\n    structure.instance: chip\n\n  thing d\n    interaction.pointer.click: open home\n";
    let home = "thing home\n\n  thing t\n    accessibility.relations.labelled-by: @home\n";
    let chip = format!("{CHIP}\n  thing inner\n    accessibility.relations.labelled-by: @chip\n");
    let e = editor(&[("pages/home.dsn", home), ("pages/about.dsn", about), ("templates/chip.dsn", &chip)]);
    let e = apply(&e, Command::Rename(Target::Thing(at("home")), "start".into()));
    assert_eq!(e.page(), Some(&Page::new("home")));
    assert!(file_text(&e, "package.dsn").contains("entry: start"));
    let about = file_text(&e, "pages/about.dsn");
    assert!(about.contains("navigate start") && about.contains("open start"), "{about}");
    // `@home` inside the page names its root.
    assert_eq!(
        file_text(&e, "pages/home.dsn"),
        page_source("home", "thing start\n  thing t\n    accessibility.relations.labelled-by: @start\n")
    );
    let e = apply(
        &e,
        Command::Rename(
            Target::Thing(ThingRef { page: Page::template("chip"), path: vec!["chip".into()] }),
            "tag".into(),
        ),
    );
    assert!(
        file_text(&e, "pages/about.dsn").contains("structure.instance: tag"),
        "{}",
        file_text(&e, "pages/about.dsn")
    );
    let tag = file_text(&e, "templates/tag.dsn");
    assert!(tag.starts_with("thing tag\n") && tag.contains("labelled-by: @tag\n"), "{tag}");
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
    // Another page's name, as it is or in other letter case, is refused
    // (D6005).
    let refused = |name: &str| e.apply(&Command::Rename(Target::Page(Page::new("home")), name.into()));
    assert_eq!(refused("about").unwrap_err().message, "There is already a page `about`.");
    assert_eq!(refused("About").unwrap_err().message, "`About` differs from `about` only in letter case.");
}

// ---- example paths (08 §8.10 item 5, 03 §6 item 6) ---------------------------------

/// A template whose examples name its things by path: `mark`, a copy of
/// `row` and, by a longer name, `mark-2`.
const TAB: &str = "thing tab\n  structure.template: true\n  structure.example: [\n    {\n      name: on,\n      \
     states: { \"tab/mark@state.local:$on\": true },\n      \
     forced: {\n        \"*\": { interaction.pointer.hovered: true },\n        \
     \"tab/mark\": { interaction.pointer.pressed: true },\n        \
     \"tab/mark-2\": { interaction.pointer.pressed: true },\n        \
     \"tab/row[\\\"a\\\"]/label\": { interaction.pointer.pressed: true },\n      },\n    },\n  ]\n\n  \
     thing box\n    thing mark\n\n  thing mark\n    state.local: { $on = false }\n\n  thing mark-2\n\n  \
     thing row\n    structure.each: [\"a\"]\n\n    thing label\n";

fn tab() -> Page {
    Page::template("tab")
}

fn in_tab(path: &str) -> ThingRef {
    ThingRef { page: tab(), path: path.split('/').map(String::from).collect() }
}

/// The text keys written in a file, in order: every string literal
/// followed by `:`.
fn example_keys(e: &Editor, file: &str) -> Vec<String> {
    let text = file_text(e, file);
    let mut keys = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut key = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => key.extend(chars.next()),
                '"' => break,
                c => key.push(c),
            }
        }
        if chars.peek() == Some(&':') {
            keys.push(key);
        }
    }
    keys.sort();
    keys
}

fn tab_editor() -> Editor {
    tab_editor_of(TAB)
}

/// `TAB` with a constant call in its example, which makes the stored value
/// an expression node rather than a plain list.
fn tab_with_a_call() -> String {
    TAB.replacen(
        "  structure.template: true\n",
        "  structure.parameters: { $at: time? }\n  structure.template: true\n",
        1,
    )
    .replacen("name: on,\n", "name: on,\n      arguments: { at: time(\"2026-01-01T00:00:00Z\") },\n", 1)
}

fn tab_editor_of(text: &str) -> Editor {
    let e = editor(&[("pages/home.dsn", "thing home\n"), ("templates/tab.dsn", text)]);
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
    apply(&e, Command::Open(tab()))
}

#[test]
fn renaming_a_thing_rewrites_example_paths() {
    let e = tab_editor();
    assert_eq!(
        example_keys(&e, "templates/tab.dsn"),
        ["*", "tab/mark", "tab/mark-2", "tab/mark@state.local:$on", "tab/row[\"a\"]/label"]
    );
    let e = apply(&e, Command::Rename(Target::Thing(in_tab("tab/mark")), "dot".into()));
    assert_eq!(
        example_keys(&e, "templates/tab.dsn"),
        ["*", "tab/dot", "tab/dot@state.local:$on", "tab/mark-2", "tab/row[\"a\"]/label"]
    );
    // A step keeps its copy key.
    let e = apply(&e, Command::Rename(Target::Thing(in_tab("tab/row")), "line".into()));
    assert_eq!(
        example_keys(&e, "templates/tab.dsn"),
        ["*", "tab/dot", "tab/dot@state.local:$on", "tab/line[\"a\"]/label", "tab/mark-2"]
    );
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
}

#[test]
fn moving_a_thing_rewrites_example_paths_with_its_new_name() {
    // `mark` moves into `box`, which has a `mark`: it becomes `mark-2`, the
    // smallest free `-n` there (08 §8.3 item 7), and its keys follow; the
    // key of the other `mark-2` stays. The example here is an expression.
    let e = tab_editor_of(&tab_with_a_call());
    let e = apply(&e, Command::Move(in_tab("tab/mark"), Placement::Inside(in_tab("tab/box"))));
    assert_eq!(
        example_keys(&e, "templates/tab.dsn"),
        ["*", "tab/box/mark-2", "tab/box/mark-2@state.local:$on", "tab/mark-2", "tab/row[\"a\"]/label"]
    );
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
}

#[test]
fn renaming_a_template_root_rewrites_the_first_step_of_example_paths() {
    let e = tab_editor();
    let e = apply(&e, Command::Rename(Target::Thing(in_tab("tab")), "tag".into()));
    assert_eq!(
        example_keys(&e, "templates/tag.dsn"),
        ["*", "tag/mark", "tag/mark-2", "tag/mark@state.local:$on", "tag/row[\"a\"]/label"]
    );
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
}

// ---- create (08 §8.3 item 5) --------------------------------------------------------

#[test]
fn create_makes_a_page_and_opens_it() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    assert_eq!(labels(&e, &Query::CreateKind), ["page", "template", "type"]);
    assert_eq!(labels(&e, &Query::CreateName(CreateKind::Page)), ["page-1", "<name>"]);
    let e = apply(&e, Command::Create(CreateKind::Page, "card".into()));
    assert_eq!(e.page(), Some(&Page::new("card")));
    assert_eq!(file_text(&e, "pages/card.dsn"), "page card\n");
    assert!(e.document().pages["card"].trees.is_empty());
    assert_eq!(e.selection(), None);
    for name in ["Home", "con", "1a", "card"] {
        let refused = e.apply(&Command::Create(CreateKind::Page, name.into())).unwrap_err();
        assert!(!refused.diagnostics.is_empty(), "{name}");
    }
    assert_eq!(labels(&e, &Query::CreateName(CreateKind::Page)), ["page-1", "<name>"]);
}

// ---- The command question ----------------------------------------------------------

#[test]
fn the_command_question_offers_what_can_be_completed() {
    let e = editor(&[("pages/home.dsn", "thing home\n")]);
    assert_eq!(labels(&e, &Query::Command), ["select", "add", "create", "rename", "place", "set-entry"]);
    let e = select(&e, &home());
    assert_eq!(
        labels(&e, &Query::Command),
        ["open", "select", "add", "set", "create", "rename", "place", "set-entry"]
    );
    let e = apply(&e, Command::Add(Placement::Inside(home())));
    // A child can move out to become an independent root.
    assert_eq!(
        labels(&e, &Query::Command),
        ["open", "select", "add", "set", "move", "delete", "create", "rename", "place", "set-entry"]
    );
    let e = apply(&e, Command::Add(Placement::Inside(home())));
    assert_eq!(
        labels(&e, &Query::Command),
        ["open", "select", "add", "set", "move", "delete", "create", "rename", "place", "set-entry"]
    );
    // A line of another thing is not the edited node's.
    let e = set(&e, &at("home/thing-1"), "layout.flow", "horizontal");
    assert!(!labels(&e, &Query::Command).contains(&"remove".to_string()));
    let e = set(&e, &at("home/thing-2"), "layout.flow", "horizontal");
    assert!(labels(&e, &Query::Command).contains(&"remove".to_string()));
}

// ---- Validity, normal form and determinism (08 §8.4, §5.3) ------------------------

/// SplitMix64, as the engine's `uid()` (07 §14 item 5).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Names and texts a walk types into free inputs.
const NAMES: [&str; 6] = ["title", "list", "row", "a-b", "x1", "Bad name"];
const TEXTS: [&str; 3] = ["Tasks", "", "Add {"];

/// What a walk chose, and each question's option count and time.
#[derive(Default)]
struct Trace {
    labels: Vec<String>,
    sizes: Vec<usize>,
    times: Vec<std::time::Duration>,
}

/// One question: a random option, recorded in the trace.
fn ask(e: &Editor, q: &Query, rng: &mut Rng, trace: &mut Trace) -> Option<Pick> {
    let start = std::time::Instant::now();
    let options = e.options(q);
    trace.times.push(start.elapsed());
    trace.sizes.push(options.len());
    if options.is_empty() {
        return None;
    }
    let choice = options.get(rng.below(options.len()))?.clone();
    trace.labels.push(choice.label);
    Some(choice.pick)
}

/// A command for a free input: the first text, from a random start, that
/// the editor completes; the walk types only what completes.
fn typed(e: &Editor, query: &Query, input: &Input, rng: &mut Rng) -> Option<Command> {
    let texts: Vec<String> = match input.kind {
        InputKind::Name => NAMES.iter().map(|s| s.to_string()).collect(),
        InputKind::Text => TEXTS.iter().map(|s| s.to_string()).collect(),
        _ => facet::samples(input)
            .iter()
            .filter_map(|v| crate::syntax::format_value(&input.key, v, true))
            .collect(),
    };
    let start = rng.below(texts.len().max(1));
    (0..texts.len())
        .filter_map(|i| texts.get((start + i) % texts.len()))
        .find_map(|text| e.complete(query, input, text).ok())
}

/// A random command whose every parameter comes from its options.
fn random_command(e: &Editor, rng: &mut Rng, trace: &mut Trace) -> Option<Command> {
    let Pick::Command(kind) = ask(e, &Query::Command, rng, trace)? else { return None };
    Some(match kind {
        CommandKind::Open => match ask(e, &Query::OpenPage, rng, trace)? {
            Pick::Page(page) => Command::Open(page),
            _ => return None,
        },
        CommandKind::Select => match ask(e, &Query::SelectTarget, rng, trace)? {
            Pick::Selection(target) => Command::Select(target),
            Pick::SourceSelection(identity) => Command::SelectNode(identity),
            _ => return None,
        },
        CommandKind::Add => match ask(e, &Query::AddPlacement, rng, trace)? {
            Pick::Placement(p) => Command::Add(p),
            _ => return None,
        },
        CommandKind::Set => {
            let mut level = None;
            let line = loop {
                match ask(e, &Query::SetTarget(level.clone()), rng, trace)? {
                    Pick::Level(next) => level = Some(next),
                    Pick::Line(line) => break line,
                    _ => return None,
                }
            };
            let query = Query::SetValue(line.clone());
            match ask(e, &query, rng, trace)? {
                Pick::Value(value) => Command::Set(line, value),
                Pick::Input(input) => typed(e, &query, &input, rng)?,
                _ => return None,
            }
        }
        CommandKind::Remove => match ask(e, &Query::RemoveTarget, rng, trace)? {
            Pick::Line(line) => Command::Remove(line),
            _ => return None,
        },
        CommandKind::Move => {
            let Pick::Target(Target::Thing(thing)) = ask(e, &Query::MoveTarget, rng, trace)? else {
                return None;
            };
            match ask(e, &Query::MovePlacement(thing.clone()), rng, trace)? {
                Pick::Placement(p) => Command::Move(thing, p),
                _ => return None,
            }
        }
        CommandKind::Delete => match ask(e, &Query::DeleteTarget, rng, trace)? {
            Pick::Target(target) => Command::Delete(target),
            _ => return None,
        },
        CommandKind::Create => {
            let Pick::Kind(kind) = ask(e, &Query::CreateKind, rng, trace)? else { return None };
            let query = Query::CreateName(kind);
            match ask(e, &query, rng, trace)? {
                Pick::Name(name) => Command::Create(kind, name),
                Pick::Input(input) => typed(e, &query, &input, rng)?,
                _ => return None,
            }
        }
        CommandKind::Place => {
            let Pick::Target(Target::Thing(thing)) = ask(e, &Query::PlaceTarget, rng, trace)? else {
                return None;
            };
            let query = if rng.below(2) == 0 { Query::PlaceX(thing) } else { Query::PlaceY(thing) };
            let Pick::Input(input) = ask(e, &query, rng, trace)? else { return None };
            typed(e, &query, &input, rng)?
        }
        CommandKind::SetEntry => match ask(e, &Query::SetEntryTarget, rng, trace)? {
            Pick::Entry(name) => Command::SetEntry(name),
            _ => return None,
        },
        CommandKind::Rename => {
            let Pick::Target(target) = ask(e, &Query::RenameTarget, rng, trace)? else { return None };
            let query = Query::RenameName(target.clone());
            match ask(e, &query, rng, trace)? {
                Pick::Name(name) => Command::Rename(target, name),
                Pick::Input(input) => typed(e, &query, &input, rng)?,
                _ => return None,
            }
        }
    })
}

/// A seeded walk of about `choices` choices from an error-free editor.
/// Every offered option must apply and leave the document without errors,
/// in normal form, and equal to what its text parses to (08 §5.3 item 2).
fn walk(start: &Editor, seed: u64, choices: usize) -> (Trace, Editor) {
    let mut rng = Rng(seed);
    let mut e = start.clone();
    let mut trace = Trace::default();
    while trace.labels.len() < choices {
        let before = trace.labels.len();
        let Some(command) = random_command(&e, &mut rng, &mut trace) else {
            assert!(trace.labels.len() > before, "no command is offered");
            continue;
        };
        e = e.apply(&command).unwrap_or_else(|r| panic!("offered {command:?} refused: {r:#?}"));
        assert!(e.errors().is_empty(), "{command:?} added errors: {:#?}", e.errors());
        let normal = crate::syntax::normal::normalize_package(e.document());
        assert_eq!(&normal, e.document(), "not in normal form after {command:?}");
        let files: Vec<(String, Vec<u8>)> =
            format_package(e.document()).into_iter().map(|(p, t)| (p, t.into_bytes())).collect();
        let (parsed, diagnostics) = parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(parsed.as_ref(), Some(e.document()), "does not round-trip after {command:?}");
    }
    (trace, e)
}

fn walk_start() -> Editor {
    editor(&[
        (
            "pages/home.dsn",
            "thing home\n\n  thing a\n\n    thing b\n\n  thing c\n    content.text.value: \"Hi\"\n",
        ),
        ("pages/about.dsn", "thing about\n"),
        ("templates/chip.dsn", CHIP),
        ("variables/space.dsn", "variables space: length\n  s: 4\n  m: 8\n"),
    ])
}

#[test]
fn a_random_walk_of_offered_options_never_adds_an_error() {
    let (trace, end) = walk(&walk_start(), 7, 2000);
    // Every command was taken, and the walk changed the document.
    for kind in CommandKind::ALL {
        assert!(trace.labels.iter().any(|label| label == kind.label()), "{} never taken", kind.label());
    }
    assert_ne!(end.document(), walk_start().document());
}

/// Option-set sizes and the time per question over a walk (docs/mvp-2.md,
/// stage B1a's measurements). Run in release mode.
#[test]
#[ignore = "measurement"]
fn measure_the_option_sets() {
    let (trace, _) = walk(&walk_start(), 7, 2000);
    let mut sizes = trace.sizes.clone();
    sizes.sort_unstable();
    let mut times = trace.times.clone();
    times.sort_unstable();
    let at = |q: f64| ((times.len() as f64 - 1.0) * q).round() as usize;
    println!(
        "{} questions; option-set size median {}, max {}; time per question median {:?}, p95 {:?}, max {:?}",
        times.len(),
        sizes.get(sizes.len() / 2).copied().unwrap_or(0),
        sizes.last().copied().unwrap_or(0),
        times.get(at(0.5)).copied().unwrap_or_default(),
        times.get(at(0.95)).copied().unwrap_or_default(),
        times.last().copied().unwrap_or_default(),
    );
}

#[test]
fn options_and_walks_are_deterministic() {
    let e = walk_start();
    let e = select(&e, &at("home/a"));
    for q in [Query::Command, Query::SetTarget(None), Query::AddPlacement, Query::RenameTarget] {
        assert_eq!(e.options(&q), e.clone().options(&q));
    }
    let (first, end) = walk(&walk_start(), 11, 120);
    let (second, again) = walk(&walk_start(), 11, 120);
    assert_eq!(first.labels, second.labels);
    assert_eq!(first.sizes, second.sizes);
    assert_eq!(end.document(), again.document());
    assert_eq!(end.selection(), again.selection());
}

/// `run-command` on the document the previous command returned: its value
/// and a `set` command of `home`'s width.
fn commanded(document: &Value, width: f64) -> Value {
    let command = Value::record(
        [
            (Rc::from("op"), Value::Symbol(Rc::from("set"))),
            (Rc::from("target"), Value::text("pages/home.dsn#home@geometry.size.width")),
            (Rc::from("value"), Value::Number(width)),
        ]
        .into_iter()
        .collect(),
    );
    let (result, _) = run_command(document, &command, None, None).unwrap();
    let Value::Record(result) = result else { panic!("a record") };
    assert_eq!(result.get("refusal"), Some(&Value::None), "{result:?}");
    result.get("document").cloned().unwrap()
}

/// 08 §8.1 item 3: every command is checked, but a document is checked
/// once. Each `run-command` checks the document it is given and the one it
/// gives back; the next command is given that one, whose check is cached,
/// and so is the canvas that draws it.
#[test]
fn a_document_is_checked_once_per_content() {
    let home = page_source("home", "thing home\n  layout.flow: free\n  geometry.size.width: 7\n");
    let files = vec![
        ("package.dsn".to_string(), Content::Text(Rc::from(MANIFEST))),
        ("pages/home.dsn".to_string(), Content::Text(Rc::from(home))),
    ];
    let folder = crate::syntax::folder::read_folder(files, &[]);
    let mut document = crate::eval::package_map::package_value(&folder);
    let checks = || crate::check::CHECKS.with(std::cell::Cell::get);
    crate::check::clear_cache();
    let before = checks();
    for width in [11.0, 12.0, 13.0] {
        document = commanded(&document, width);
    }
    assert_eq!(checks() - before, 4, "three commands check four documents");
    let empty = || Value::record(Record::default());
    let scope = Value::record(
        ["environment", "modes", "arguments", "states", "data", "statuses", "forced"]
            .into_iter()
            .map(|name| (Rc::from(name), empty()))
            .chain([(Rc::from("now"), Value::Time(0.0)), (Rc::from("seed"), Value::Number(0.0))])
            .collect(),
    );
    crate::runtime::expand(&document, "pages/home.dsn#home", &scope).unwrap();
    assert_eq!(checks() - before, 4, "the canvas draws the last document as checked");
}

#[test]
fn run_commands_prepare_exact_documents_once_and_keep_caller_state_and_costs() {
    let files = vec![
        ("package.dsn".to_string(), Content::Text(Rc::from(MANIFEST))),
        (
            "pages/home.dsn".to_string(),
            Content::Text(Rc::from(page_source("home", "thing home\n  geometry.size.width: 7\n"))),
        ),
        ("pages/about.dsn".to_string(), Content::Text(Rc::from(page_source("about", "thing about\n")))),
    ];
    let folder = crate::syntax::folder::read_folder(files, &[]);
    let document = crate::eval::package_map::package_value(&folder);
    let preparations = || run::PREPARATIONS.with(std::cell::Cell::get);
    let select_none =
        Value::record([(Rc::from("op"), Value::Symbol(Rc::from("select")))].into_iter().collect());
    let before = preparations();
    let cold = run_command(&document, &select_none, None, None).unwrap();
    let hot = run_command(&document, &select_none, None, None).unwrap();
    assert_eq!(preparations() - before, 1, "the exact immutable input is prepared once");
    assert_eq!(cold, hot, "reuse preserves the result and canonical byte charge");
    let result = |value: &Value, field: &str| {
        let Value::Record(record) = value else { panic!("a result record") };
        record.get(field).cloned().unwrap()
    };
    let caller_page = Value::text("pages/about.dsn");
    let caller_selection = Value::text("pages/home.dsn#home");
    let inspect = Value::record(
        [
            (Rc::from("op"), Value::Symbol(Rc::from("set"))),
            (Rc::from("target"), Value::text("pages/missing.dsn#missing@geometry.size.width")),
            (Rc::from("value"), Value::Number(1.0)),
        ]
        .into_iter()
        .collect(),
    );
    let (custom, _) = run_command(&document, &inspect, Some(&caller_selection), Some(&caller_page)).unwrap();
    assert_eq!(result(&custom, "page"), caller_page);
    assert_eq!(result(&custom, "selection"), caller_selection);
    let (plain, _) = run_command(&document, &inspect, None, None).unwrap();
    assert_eq!(result(&plain, "page"), Value::text("pages/home.dsn"));
    assert_eq!(result(&plain, "selection"), Value::None);

    let set = Value::record(
        [
            (Rc::from("op"), Value::Symbol(Rc::from("set"))),
            (Rc::from("target"), Value::text("pages/home.dsn#home@geometry.size.width")),
            (Rc::from("value"), Value::Number(11.0)),
        ]
        .into_iter()
        .collect(),
    );
    let changed = run_command(&document, &set, Some(&caller_selection), Some(&caller_page)).unwrap();
    let next = result(&changed.0, "document");
    let resumed = run_command(&next, &inspect, None, None).unwrap();
    assert_eq!(preparations() - before, 1, "a command result carries its prepared document");
    assert_eq!(result(&resumed.0, "page"), Value::text("pages/home.dsn"));
    assert_eq!(result(&resumed.0, "selection"), Value::None);
    let repeated = run_command(&document, &set, Some(&caller_selection), Some(&caller_page)).unwrap();
    assert_eq!(changed, repeated, "cached checks keep command costs and diagnostics");
    let Value::Record(set_record) = &set else { panic!("a command record") };
    let mut invalid_set = (**set_record).clone();
    invalid_set.insert(Rc::from("value"), Value::text("wide"));
    let invalid_set = Value::record(invalid_set);
    let refused = run_command(&document, &invalid_set, None, None).unwrap();
    assert_ne!(result(&refused.0, "refusal"), Value::None);
    assert_ne!(result(&refused.0, "diagnostics"), Value::list(Vec::new()));
    let again = run_command(&document, &invalid_set, None, None).unwrap();
    assert_eq!(refused, again, "reuse preserves a refusal's diagnostics and canonical byte charge");

    let Value::Record(record) = &document else { panic!("a document record") };
    let fields: Vec<_> = record.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let reversed = Value::record(fields.into_iter().rev().collect());
    assert_eq!(document, reversed, "record equality ignores authored field order");
    let before = preparations();
    let reordered = run_command(&reversed, &select_none, None, None).unwrap();
    assert_eq!(preparations() - before, 1, "equal differently authored inputs are still validated");
    assert_eq!(reordered, cold);
    let again = run_command(&reversed, &select_none, None, None).unwrap();
    assert_eq!(preparations() - before, 1);
    assert_eq!(reordered, again);

    for language in [Value::text("bad"), Value::Number(0.5)] {
        let mut invalid = (**record).clone();
        invalid.insert(Rc::from("language"), language.clone());
        let invalid = Value::record(invalid);
        let before = preparations();
        for _ in 0..2 {
            let error = run_command(&invalid, &select_none, None, None).unwrap_err();
            assert_eq!(error.code, if matches!(language, Value::Text(_)) { "R7006" } else { "R7005" });
        }
        assert_eq!(preparations() - before, 2, "invalid inputs are validated on every call");
    }
}

#[test]
fn edited_documents_keep_unchanged_file_snapshots() {
    use crate::eval::package_map::{TREE_VALUES, package_value, with_package, written_value};
    use crate::syntax::node::Node;
    use crate::value::Expr;

    fn field(value: &Value, key: &str) -> Value {
        let Value::Record(record) = value else { panic!("a record: {value:?}") };
        record.get(key).cloned().unwrap()
    }
    fn command(op: &str, target: &str, value: Value) -> Value {
        Value::record(
            [
                (Rc::from("op"), Value::symbol(op)),
                (Rc::from("target"), Value::text(target)),
                (Rc::from("value"), value),
            ]
            .into_iter()
            .collect(),
        )
    }
    fn edited(document: &Value, command: &Value, expected: &Editor) -> Value {
        let (result, bytes) = run_command(document, command, None, None).unwrap();
        assert_eq!(field(&result, "refusal"), Value::None);
        assert_eq!(field(&result, "diagnostics"), Value::list(Vec::new()));
        let next = field(&result, "document");
        let before = Editor::new(&written_value(document).unwrap().package);
        assert_eq!(bytes, before.canonical_bytes().unwrap() + expected.canonical_bytes().unwrap());
        let Value::Record(original) = document else { panic!("document") };
        let full = with_package(original, expected.document());
        assert_eq!(next, full, "the normal writer remains the value oracle");
        let written = written_value(&next).unwrap();
        assert_eq!(written.package, *expected.document());
        assert_eq!(
            crate::syntax::lines::print_package(&written.package),
            crate::syntax::lines::print_package(expected.document()),
            "canonical files and every source identity's line remain the same"
        );
        let Value::Record(next_record) = &next else { panic!("document") };
        let Value::Record(full_record) = &full else { panic!("document") };
        assert_eq!(
            next_record.iter().map(|(key, _)| key).collect::<Vec<_>>(),
            full_record.iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
        next
    }
    fn file(document: &Value, group: &str, name: &str) -> Value {
        field(&field(document, group), name)
    }
    fn member(tree: &Value, key: &str) -> Value {
        field(&field(&field(tree, "properties"), key), "value")
    }

    assert_eq!(
        crate::syntax::printer::number_text(-0.0),
        crate::syntax::printer::number_text(0.0),
        "equal signed zero has the same canonical source representation"
    );
    let home_source = "thing home\n  geometry.size.width: 7\n\n  thing card\n    structure.instance: chip\n";
    let chip = "thing chip\n  structure.template: true\n  content.text.value: \"{format-json({ beta: 2, alpha: 1 })}\"\n";
    let files = [
        ("package.dsn", MANIFEST.to_string()),
        ("pages/home.dsn", page_source("home", home_source)),
        (
            "pages/about.dsn",
            page_source("about", "thing about\n  interaction.pointer.click: navigate home\n"),
        ),
        ("templates/chip.dsn", chip.to_string()),
        (
            "templates/folded.dsn",
            "thing folded\n  structure.template: true\n  identity.tags: [proof]\n".to_string(),
        ),
    ];
    let files =
        files.into_iter().map(|(path, source)| (path.to_string(), Content::Text(Rc::from(source)))).collect();
    let mut folder = crate::syntax::folder::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    let folded = folder.package.templates.get_mut("folded").unwrap();
    let root = folded.root.0 as usize;
    folded.things[root].properties.iter_mut().find(|(key, _)| key == "identity.tags").unwrap().1.value =
        Value::expr(Node::List { items: vec![Value::symbol("proof")] });
    let document = package_value(&folder);
    let original = Editor::new(&folder.package);
    assert!(original.errors().is_empty(), "{:?}", original.errors());
    let expected =
        apply(&original, Command::Set(LineRef::new(&home(), "geometry.size.width"), Value::Number(11.0)));
    let before = TREE_VALUES.get();
    let set = command("set", "pages/home.dsn#home@geometry.size.width", Value::Number(11.0));
    let (result, _) = run_command(&document, &set, None, None).unwrap();
    let tree_values = TREE_VALUES.get() - before;
    let next = field(&result, "document");
    let checked = edited(&document, &set, &expected);
    assert_eq!(next, checked);
    assert!(
        matches!(member(&file(&next, "templates", "folded"), "identity.tags"), Value::List(_)),
        "normalization writes an untouched non-normal file"
    );
    let Value::Record(old_folded) = file(&document, "templates", "folded") else { panic!("file") };
    let Value::Record(new_folded) = file(&next, "templates", "folded") else { panic!("file") };
    assert!(!Rc::ptr_eq(&old_folded, &new_folded));

    let reordered =
        crate::syntax::parse_value("content.text.value", "\"{format-json({ alpha: 1, beta: 2 })}\"").unwrap();
    let chip_ref = ThingRef { page: Page::template("chip"), path: vec!["chip".into()] };
    let reordered_editor =
        apply(&expected, Command::Set(LineRef::new(&chip_ref, "content.text.value"), reordered.clone()));
    assert_eq!(expected.document(), reordered_editor.document(), "map equality alone misses source order");
    let ordered = edited(
        &next,
        &command("set", "templates/chip.dsn#chip@content.text.value", reordered),
        &reordered_editor,
    );
    let Value::Record(old_chip) = file(&next, "templates", "chip") else { panic!("file") };
    let Value::Record(new_chip) = file(&ordered, "templates", "chip") else { panic!("file") };
    assert!(!Rc::ptr_eq(&old_chip, &new_chip), "changed literal order needs a new snapshot");

    let renamed_editor = apply(&reordered_editor, Command::Rename(Target::Thing(home()), "start".into()));
    let rename = Value::record(
        [
            (Rc::from("op"), Value::symbol("rename")),
            (Rc::from("target"), Value::text("pages/home.dsn#home")),
            (Rc::from("name"), Value::text("start")),
        ]
        .into_iter()
        .collect(),
    );
    let renamed = edited(&ordered, &rename, &renamed_editor);
    let written = written_value(&renamed).unwrap();
    let text = format_package(&written.package);
    assert!(text.iter().any(|(path, text)| path == "package.dsn" && text.contains("entry: start")));
    assert!(text.iter().any(|(path, text)| path == "pages/about.dsn" && text.contains("navigate start")));
    assert!(text.iter().any(|(path, text)| path == "pages/home.dsn" && text.contains("thing start")));

    let template_editor = apply(&renamed_editor, Command::Rename(Target::Thing(chip_ref), "tag".into()));
    let template_rename = Value::record(
        [
            (Rc::from("op"), Value::symbol("rename")),
            (Rc::from("target"), Value::text("templates/chip.dsn#chip")),
            (Rc::from("name"), Value::text("tag")),
        ]
        .into_iter()
        .collect(),
    );
    let tagged = edited(&renamed, &template_rename, &template_editor);
    let text = format_package(&written_value(&tagged).unwrap().package);
    assert!(text.iter().all(|(path, _)| path != "templates/chip.dsn"));
    assert!(text.iter().any(|(path, text)| path == "templates/tag.dsn" && text.starts_with("thing tag\n")));
    assert!(
        text.iter().any(|(path, text)| path == "pages/home.dsn" && text.contains("structure.instance: tag"))
    );
    let compacted_editor = apply(&template_editor, Command::Delete(Target::Thing(at("start/card"))));
    let compacted =
        edited(&tagged, &command("delete", "pages/home.dsn#start/card", Value::None), &compacted_editor);
    let package = written_value(&compacted).unwrap().package;
    assert_eq!(
        package.pages["home"].trees[0].things.len(),
        1,
        "deleted arenas are compacted before snapshot comparison"
    );

    // A copied/custom root has no writer provenance, even when its other
    // values still point to writer-produced file nodes.
    let Value::Record(mut custom) = document.clone() else { panic!("document") };
    let custom_record = Rc::make_mut(&mut custom);
    let Value::Record(templates) = custom_record.get("templates").unwrap() else { panic!("templates") };
    let mut templates = (**templates).clone();
    let Value::Record(chip) = templates.get("chip").unwrap() else { panic!("template") };
    let mut chip = (**chip).clone();
    chip.insert(Rc::from("ignored-field"), Value::Number(5.0));
    templates.insert(Rc::from("chip"), Value::record(chip));
    custom_record.insert(Rc::from("templates"), Value::record(templates));
    let custom = Value::Record(custom);
    let custom_next = edited(&custom, &set, &expected);
    let Value::Record(chip) = file(&custom_next, "templates", "chip") else { panic!("template") };
    assert!(chip.get("ignored-field").is_none(), "unknown input still uses the complete writer");

    // Resource assertions follow the normal-form, order, cost and rename oracles.
    let Value::Record(old_about) = file(&document, "pages", "about") else { panic!("file") };
    let Value::Record(new_about) = file(&next, "pages", "about") else { panic!("file") };
    let old_chip = file(&document, "templates", "chip");
    let new_chip = file(&next, "templates", "chip");
    let (Value::Expr(old_expr), Value::Expr(new_expr)) =
        (member(&old_chip, "content.text.value"), member(&new_chip, "content.text.value"))
    else {
        panic!("expression")
    };
    let (Value::Record(old_chip), Value::Record(new_chip)) = (old_chip, new_chip) else { panic!("file") };
    assert_eq!(
        (
            tree_values,
            Rc::ptr_eq(&old_about, &new_about),
            Rc::ptr_eq(&old_chip, &new_chip),
            Expr::ptr_eq(&old_expr, &new_expr)
        ),
        (2, true, true, true),
        "unchanged files neither rebuild their trees nor lose their snapshots"
    );
}

// ---- Independent authoring pages ---------------------------------------------------

fn workspace_thing(page: &str, path: &str) -> ThingRef {
    ThingRef { page: Page::new(page), path: path.split('/').map(str::to_string).collect() }
}

fn empty_editor() -> Editor {
    editor(&[("package.dsn", "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n")])
}

#[test]
fn creating_a_blank_page_adds_no_thing_role_geometry_or_entry() {
    let before = empty_editor();
    let e = apply(&before, Command::Create(CreateKind::Page, "work".into()));
    assert_eq!(e.page(), Some(&Page::new("work")));
    assert_eq!(e.selection(), None);
    assert_eq!(file_text(&e, "pages/work.dsn"), "page work\n");
    let page = &e.document().pages["work"];
    assert!(page.trees.is_empty() && page.placements.is_empty());
    assert_eq!(e.document().manifest, before.document().manifest);
    assert_eq!(e.document().screens().count(), 0);
    assert_eq!(e.document().templates().count(), 0);
}

#[test]
fn adding_to_a_page_area_creates_ordered_independent_trees() {
    let e = apply(&empty_editor(), Command::Create(CreateKind::Page, "work".into()));
    let e = apply(&e, Command::Add(Placement::Area(Page::new("work"))));
    let first = workspace_thing("work", "thing-1");
    assert_eq!(e.selection(), Some(&first));
    let e = apply(&e, Command::Add(Placement::Area(Page::new("work"))));
    assert_eq!(e.selection(), Some(&workspace_thing("work", "thing-2")));
    assert_eq!(file_text(&e, "pages/work.dsn"), "page work\n\nthing thing-1\n\nthing thing-2\n");
    assert!(e.document().pages["work"].trees.iter().all(|tree| tree.things.len() == 1));
    let e = apply(&e, Command::Add(Placement::Inside(first)));
    assert_eq!(e.document().pages["work"].trees.len(), 2);
    assert_eq!(e.document().pages["work"].trees[0].things.len(), 2);
    assert_eq!(e.document().pages["work"].trees[1].things.len(), 1);
}

#[test]
fn page_and_root_names_are_independent_and_entry_follows_only_the_screen() {
    let e = editor(&[(
        "pages/home.dsn",
        "page home\n  placements: { home: { x: 17, y: -4 } }\n\nthing home\n  structure.screen: true\n",
    )]);
    let e = select(&e, &home());
    let e = apply(&e, Command::Rename(Target::Page(Page::new("home")), "work".into()));
    assert_eq!(e.page(), Some(&Page::new("work")));
    assert_eq!(e.selection(), Some(&workspace_thing("work", "home")));
    assert!(file_text(&e, "package.dsn").contains("entry: home"));
    assert!(e.document().screen("home").is_some());
    assert_eq!(e.document().pages["work"].placements["home"], CanvasPlacement { x: 17.0, y: -4.0 });
    let e = apply(&e, Command::Rename(Target::Thing(workspace_thing("work", "home")), "start".into()));
    assert!(e.document().pages.contains_key("work"));
    assert!(file_text(&e, "package.dsn").contains("entry: start"));
    assert_eq!(e.selection(), Some(&workspace_thing("work", "start")));
    assert_eq!(e.document().pages["work"].placements["start"], CanvasPlacement { x: 17.0, y: -4.0 });
    assert!(!e.document().pages["work"].placements.contains_key("home"));
}

#[test]
fn placing_a_root_changes_authoring_coordinates_without_changing_its_geometry() {
    let e = editor(&[(
        "pages/home.dsn",
        "page home\n\nthing home\n  structure.screen: true\n  geometry.position.x: 12\n  geometry.position.y: 8\n  geometry.size: 70\n\n  thing child\n",
    )]);
    let root = e.document().pages["home"].trees[0].clone();
    let e = apply(&e, Command::Place(home(), CanvasPlacement { x: -80.5, y: 220.0 }));
    assert_eq!(e.document().pages["home"].trees[0], root);
    assert_eq!(e.document().pages["home"].placements["home"], CanvasPlacement { x: -80.5, y: 220.0 });
    let query = Query::PlaceY(home());
    let Pick::Input(input) = pick(&e, &query, "<number>") else { panic!() };
    let command = e.complete(&query, &input, "-15").unwrap();
    let e = apply(&e, command);
    assert_eq!(e.document().pages["home"].placements["home"], CanvasPlacement { x: -80.5, y: -15.0 });
    assert_eq!(e.document().pages["home"].trees[0], root);
    assert!(e.options(&Query::PlaceX(at("home/child"))).is_empty());
    assert!(e.apply(&Command::Place(at("home/child"), CanvasPlacement::default())).is_err());
    assert!(e.apply(&Command::Place(home(), CanvasPlacement { x: f64::NAN, y: 0.0 })).is_err());
}

#[test]
fn setting_a_screen_role_does_not_choose_entry_and_entry_is_explicitly_clearable() {
    let e = apply(&empty_editor(), Command::Create(CreateKind::Page, "work".into()));
    let e = apply(&e, Command::Add(Placement::Area(Page::new("work"))));
    let root = workspace_thing("work", "thing-1");
    let e = set(&e, &root, "structure.screen", "true");
    assert!(!file_text(&e, "package.dsn").contains("entry:"));
    assert_eq!(labels(&e, &Query::SetEntryTarget), ["thing-1"]);
    let e = apply(&e, Command::SetEntry(Some("thing-1".into())));
    assert!(file_text(&e, "package.dsn").contains("entry: thing-1"));
    assert_eq!(labels(&e, &Query::SetEntryTarget), ["none"]);
    assert!(e.apply(&Command::SetEntry(Some("work".into()))).is_err());
    let e = apply(&e, Command::SetEntry(None));
    assert!(!file_text(&e, "package.dsn").contains("entry:"));
    assert!(e.document().screen("thing-1").is_some());
}

#[test]
fn moving_a_screen_between_pages_keeps_its_template_instances_independent() {
    let e = editor(&[
        (
            "pages/work.dsn",
            "page work\n  placements: { home: { x: 50, y: 60 } }\n\nthing home\n  structure.screen: true\n\n  thing instance\n    structure.instance: chip\n",
        ),
        (
            "templates/chip.dsn",
            "thing chip\n  structure.template: true\n\n  thing label\n    accessibility.relations.labelled-by: @chip\n",
        ),
        (
            "pages/destination.dsn",
            "page destination\n\nthing link\n  structure.screen: true\n  interaction.pointer.click: navigate home\n",
        ),
    ]);
    let definition = e.document().templates["chip"].clone();
    let e = select(&e, &workspace_thing("work", "home/instance"));
    let e =
        apply(&e, Command::Move(workspace_thing("work", "home"), Placement::Area(Page::new("destination"))));
    assert_eq!(e.selection(), Some(&workspace_thing("destination", "home/instance")));
    assert!(e.document().pages["work"].trees.is_empty());
    assert!(e.document().pages["work"].placements.is_empty());
    assert_eq!(
        e.document().pages["destination"]
            .trees
            .iter()
            .map(|tree| tree.root().unwrap().name.as_str())
            .collect::<Vec<_>>(),
        ["link", "home"]
    );
    assert_eq!(e.document().pages["destination"].placements["home"], CanvasPlacement { x: 50.0, y: 60.0 });
    assert_eq!(e.document().templates["chip"], definition);
    assert!(e.document().screen("home").is_some());
    assert!(file_text(&e, "package.dsn").contains("entry: home"));
    let text = file_text(&e, "pages/destination.dsn");
    assert!(text.contains("navigate home") && text.contains("structure.instance: chip"));
    let template = ThingRef { page: Page::template("chip"), path: vec!["chip".into()] };
    assert!(e.apply(&Command::Move(template.clone(), Placement::Area(Page::new("destination")))).is_err());
    assert!(e.apply(&Command::Place(template, CanvasPlacement::default())).is_err());
    assert!(e.errors().is_empty(), "{:#?}", e.errors());
}

#[test]
fn a_created_template_composition_updates_every_instance_and_survives_rename() {
    let e = apply(&empty_editor(), Command::Create(CreateKind::Page, "card".into()));
    let e = apply(&e, Command::Create(CreateKind::Template, "card".into()));
    assert_eq!(e.page(), Some(&Page::template("card")));
    assert!(e.document().pages["card"].trees.is_empty());
    assert_eq!(file_text(&e, "templates/card.dsn"), "thing card\n  structure.template: true\n");
    let e = apply(&e, Command::Add(Placement::Area(Page::template("card"))));
    let title = ThingRef { page: Page::template("card"), path: vec!["card".into(), "thing-1".into()] };
    assert_eq!(e.selection(), Some(&title));
    let e = set(&e, &title, "content.text.value", "\"Before\"");
    let e = apply(&e, Command::Add(Placement::Area(Page::new("card"))));
    let first = workspace_thing("card", "thing-1");
    let e = set(&e, &first, "structure.instance", "card");
    let e = apply(&e, Command::Add(Placement::Area(Page::new("card"))));
    let second = workspace_thing("card", "thing-2");
    let e = set(&e, &second, "structure.instance", "card");
    let assert_copies = |e: &Editor, expected: &str| {
        let files = format_package(e.document())
            .into_iter()
            .map(|(path, text)| (path, Content::Text(Rc::from(text))))
            .collect();
        let folder = crate::syntax::read_folder(files, &[]);
        let document = crate::eval::package_map::package_value(&folder);
        let scope = Value::record(
            [
                (Rc::from("environment"), Value::record(Default::default())),
                (Rc::from("modes"), Value::record(Default::default())),
                (Rc::from("arguments"), Value::record(Default::default())),
                (Rc::from("states"), Value::record(Default::default())),
                (Rc::from("data"), Value::record(Default::default())),
                (Rc::from("statuses"), Value::record(Default::default())),
                (Rc::from("forced"), Value::record(Default::default())),
                (Rc::from("now"), Value::Time(0.0)),
                (Rc::from("seed"), Value::Number(0.0)),
            ]
            .into_iter()
            .collect(),
        );
        for target in [&first, &second] {
            let (Value::List(roots), _) =
                crate::runtime::expand(&document, &target.identity(), &scope).unwrap()
            else {
                panic!("canvas roots")
            };
            let Value::Record(root) = &roots[0] else { panic!("canvas root") };
            let Some(Value::List(children)) = root.get("children") else { panic!("children") };
            let Value::Record(child) = &children[0] else { panic!("child") };
            let Some(Value::Record(properties)) = child.get("properties") else { panic!("properties") };
            assert_eq!(properties.get("content.text.value"), Some(&Value::text(expected)));
        }
    };
    assert_copies(&e, "Before");
    let e = set(&e, &title, "content.text.value", "\"After\"");
    assert_copies(&e, "After");
    let e = apply(&e, Command::Rename(Target::Page(Page::template("card")), "tile".into()));
    assert!(e.document().pages.contains_key("card"));
    assert!(!e.document().pages.contains_key("tile"));
    assert!(!e.document().templates.contains_key("card"));
    assert!(e.document().templates.contains_key("tile"));
    assert_eq!(file_text(&e, "pages/card.dsn").matches("structure.instance: tile").count(), 2);
    assert_copies(&e, "After");
}

#[test]
fn a_missing_template_root_cannot_delete_or_rename_its_definition() {
    let e = apply(&empty_editor(), Command::Create(CreateKind::Template, "card".into()));
    let missing = ThingRef { page: Page::template("card"), path: vec!["missing".into()] };
    assert!(e.apply(&Command::Delete(Target::Thing(missing.clone()))).is_err());
    assert!(e.apply(&Command::Rename(Target::Thing(missing), "tile".into())).is_err());
    assert!(e.document().templates.contains_key("card"));
}

#[test]
fn selection_and_open_share_the_unchanged_document() {
    let editor = Editor::new(&package(&[("pages/home.dsn", "thing home\n")]));
    let selected = editor.apply(&Command::Select(None)).unwrap();
    let opened = selected.apply(&Command::Open(Page::new("home"))).unwrap();
    let copied = opened.clone();
    for next in [&selected, &opened, &copied] {
        assert!(std::ptr::eq(editor.document(), next.document()));
        assert_eq!(editor.canonical_bytes(), next.canonical_bytes());
        assert_eq!(editor.errors(), next.errors());
    }
    let edited = opened.apply(&Command::Add(Placement::Area(Page::new("home")))).unwrap();
    assert!(!std::ptr::eq(editor.document(), edited.document()));
    assert_eq!(editor.document().pages["home"].trees.len(), 1);
    assert_eq!(edited.document().pages["home"].trees.len(), 2);
}

#[test]
fn positioned_add_matches_add_then_place_and_rejects_invalid_coordinates() {
    let files = vec![
        (
            "package.dsn".into(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
            )),
        ),
        (
            "pages/home.dsn".into(),
            Content::Text(Rc::from(
                "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n",
            )),
        ),
        ("pages/work.dsn".into(), Content::Text(Rc::from("page work\n"))),
    ];
    let folder = crate::syntax::folder::read_folder(files, &[]);
    let document = crate::eval::package_map::package_value(&folder);
    let field = |value: &Value, key: &str| {
        let Value::Record(record) = value else { panic!("a result record") };
        record.get(key).cloned().unwrap()
    };
    let parse = |text: &str| crate::syntax::parse_expr(text).unwrap();
    let positioned =
        parse("{ op: add, placement: { at: area, target: \"pages/work.dsn\" }, x: -12.5, y: 23 }");
    let (single, single_cost) = crate::editor::run_command(&document, &positioned, None, None).unwrap();
    assert_eq!(field(&single, "refusal"), Value::None);
    let plain = parse("{ op: add, placement: { at: area, target: \"pages/work.dsn\" } }");
    let (added, add_cost) = crate::editor::run_command(&document, &plain, None, None).unwrap();
    let Value::Text(target) = field(&added, "selection") else { panic!("the new root") };
    let place = parse(&format!("{{ op: place, target: \"{target}\", x: -12.5, y: 23 }}"));
    let (sequential, place_cost) =
        crate::editor::run_command(&field(&added, "document"), &place, None, None).unwrap();
    assert_eq!(field(&sequential, "refusal"), Value::None);
    assert_eq!(field(&single, "document"), field(&sequential, "document"));
    assert_eq!(field(&single, "selection"), field(&added, "selection"));
    assert!(single_cost < add_cost + place_cost, "one edit charges one resulting document");
    for source in [
        "{ op: add, placement: { at: area, target: \"pages/work.dsn\" }, x: 1 }",
        "{ op: add, placement: { at: area, target: \"pages/work.dsn\" }, y: 1 }",
        "{ op: add, placement: { at: inside, target: \"pages/home.dsn#home\" }, x: 1, y: 2 }",
    ] {
        let (refused, _) = crate::editor::run_command(&document, &parse(source), None, None).unwrap();
        assert_ne!(field(&refused, "refusal"), Value::None, "{source}");
        assert_eq!(field(&refused, "document"), document, "refusal creates no thing");
    }
    let Value::Record(command) = positioned else { panic!("a command record") };
    let mut infinite = (*command).clone();
    infinite.insert(Rc::from("x"), Value::Number(f64::INFINITY));
    let (refused, _) = crate::editor::run_command(&document, &Value::record(infinite), None, None).unwrap();
    assert_ne!(field(&refused, "refusal"), Value::None);
    assert_eq!(field(&refused, "document"), document);
}

#[test]
fn declaration_commands_build_a_contract_through_run_command() {
    let folder = crate::syntax::folder::read_folder(
        vec![(
            "package.dsn".into(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/declarations\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
            )),
        )],
        &[],
    );
    let mut document = crate::eval::package_map::package_value(&folder);
    let field = |record: &Value, name: &str| {
        let Value::Record(record) = record else { panic!("a command result") };
        record.get(name).cloned().unwrap()
    };
    let commands = [
        vec![
            ("op", Value::symbol("create")),
            ("kind", Value::symbol("contract-type")),
            ("name", Value::text("Receipt")),
        ],
        vec![
            ("op", Value::symbol("set")),
            ("target", Value::text("contract.dsn#type:Receipt/field:identity")),
            ("value", crate::syntax::parse_type("text").unwrap()),
        ],
        vec![
            ("op", Value::symbol("create")),
            ("kind", Value::symbol("action-member")),
            ("name", Value::text("submit")),
            ("type", crate::syntax::parse_type("Receipt").unwrap()),
        ],
        vec![
            ("op", Value::symbol("set")),
            ("target", Value::text("contract.dsn#action:submit/param:files")),
            ("value", crate::syntax::parse_type("map<file>").unwrap()),
        ],
        vec![
            ("op", Value::symbol("set")),
            ("target", Value::text("contract.dsn#action:submit/option:errors")),
            ("value", Value::list(vec![Value::symbol("invalid-input"), Value::symbol("server-rejected")])),
        ],
    ];
    let commands = Value::list(
        commands
            .into_iter()
            .map(|fields| {
                Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
            })
            .collect(),
    );
    let (result, _) = run_commands(&document, &commands, None, None).unwrap();
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    document = field(&result, "document");
    let written = crate::eval::package_map::written_value(&document).unwrap();
    let canonical = format_package(&written.package)
        .into_iter()
        .map(|(path, source)| (path, source.into_bytes()))
        .collect::<Vec<_>>();
    let (package, diagnostics) = crate::syntax::parse_package(&canonical);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    let contract = package.contract.unwrap();
    assert_eq!(contract.types[0].fields[0].name, "identity");
    assert_eq!(contract.actions[0].params[0].name, "files");
    assert_eq!(
        crate::syntax::format_value("type", &contract.actions[0].params[0].ty, true).as_deref(),
        Some("map<file>")
    );
    assert_eq!(package.samples["submit"].options.len(), 0);
}

#[test]
fn declaration_edits_are_atomic_and_use_the_real_checker() {
    let empty = empty_editor();
    let e = apply(&empty, Command::Create(CreateKind::Type, "Receipt".into()));
    let e = apply(
        &e,
        Command::SetDeclaration(
            "types.dsn#type:Receipt/field:id".into(),
            crate::syntax::parse_type("text").unwrap(),
        ),
    );
    let e = apply(&e, Command::SetDeclaration("types.dsn#type:Receipt/key".into(), Value::text("id")));
    let before = e.document().clone();
    for command in [
        Command::SetDeclaration("types.dsn#type:Receipt/field:broken".into(), Value::Number(3.0)),
        Command::SetDeclaration("types.dsn#type:Receipt/key".into(), Value::text("missing")),
        Command::SetDeclaration(
            "types.dsn#type:Receipt/field:broken".into(),
            crate::syntax::parse_type("Unknown").unwrap(),
        ),
        Command::CreateTyped(CreateKind::ActionMember, "submit".into(), Value::Number(4.0)),
        Command::Create(CreateKind::ContractType, "receipt".into()),
    ] {
        assert!(e.apply(&command).is_err(), "{command:?}");
        assert_eq!(e.document(), &before);
    }
    assert!(!e.document().samples.contains_key("submit"));
    let e = apply(
        &e,
        Command::SetDeclaration(
            "types.dsn#type:Receipt/alias".into(),
            crate::syntax::parse_type("number").unwrap(),
        ),
    );
    let ty = &e.document().types.as_ref().unwrap().types[0];
    assert!(ty.fields.is_empty());
    assert!(ty.key.is_none());
    let e = apply(
        &e,
        Command::SetDeclaration(
            "types.dsn#type:Receipt/field:value".into(),
            crate::syntax::parse_type("text").unwrap(),
        ),
    );
    assert!(e.document().types.as_ref().unwrap().types[0].alias.is_none());
    let e = apply(&e, Command::RemoveDeclaration("types.dsn#type:Receipt/field:value".into()));
    assert!(e.document().types.as_ref().unwrap().types[0].fields.is_empty());
}

#[test]
fn declaration_rename_rewrites_types_invocations_bindings_and_samples() {
    let e = editor(&[
        (
            "contract.dsn",
            "type Receipt\n  id: text\n\ndata receipts(): list<Receipt>\n\naction submit(): Receipt\n",
        ),
        ("samples/receipts.dsn", "sample receipts\n"),
        ("samples/submit.dsn", "sample submit\n"),
        (
            "pages/home.dsn",
            "thing home\n  data.binding: { $receipts = receipts() }\n  state.local: { $submitting: handle<Receipt>? }\n  interaction.pointer.click: set $submitting = invoke submit()\n",
        ),
    ]);
    let e = apply(&e, Command::RenameDeclaration("contract.dsn#type:Receipt".into(), "Result".into()));
    let e = apply(&e, Command::RenameDeclaration("contract.dsn#action:submit".into(), "send".into()));
    let e = apply(&e, Command::RenameDeclaration("contract.dsn#data:receipts".into(), "results".into()));
    let text = format_package(e.document()).into_iter().map(|(_, text)| text).collect::<String>();
    assert!(text.contains("handle<Result>"), "{text}");
    assert!(text.contains("invoke send()"), "{text}");
    assert!(text.contains("results()"), "{text}");
    assert!(!text.contains("Receipt"), "{text}");
    assert!(!e.document().samples.contains_key("submit"));
    assert_eq!(e.document().samples["send"].name, "send");
    assert!(e.errors().is_empty(), "{:?}", e.errors());
    let e = apply(&e, Command::DeleteDeclaration("contract.dsn#action:send".into()));
    assert!(!e.document().samples.contains_key("send"));
}

#[test]
fn deleting_last_declarations_removes_their_files_and_member_samples() {
    let e = apply(&empty_editor(), Command::Create(CreateKind::Type, "Metric".into()));
    let e = apply(&e, Command::DeleteDeclaration("types.dsn#type:Metric".into()));
    assert!(e.document().types.is_none());
    let e = apply(
        &e,
        Command::CreateTyped(
            CreateKind::DataMember,
            "items".into(),
            crate::syntax::parse_type("list<text>").unwrap(),
        ),
    );
    assert!(e.document().samples.contains_key("items"));
    let e = apply(&e, Command::DeleteDeclaration("contract.dsn#data:items".into()));
    assert!(e.document().contract.is_none());
    assert!(e.document().samples.is_empty());
}

#[test]
fn atomic_command_batches_keep_checker_refusals_as_separate_drafts() {
    let folder = crate::syntax::folder::read_folder(
        vec![(
            "package.dsn".into(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/atomic\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
            )),
        )],
        &[],
    );
    let document = crate::eval::package_map::package_value(&folder);
    let field = |record: &Value, name: &str| {
        let Value::Record(record) = record else { panic!("a command result") };
        record.get(name).cloned().unwrap()
    };
    let make = |fields: Vec<(&str, Value)>| {
        Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
    };
    let create = make(vec![
        ("op", Value::symbol("create")),
        ("kind", Value::symbol("contract-type")),
        ("name", Value::text("Receipt")),
    ]);
    let (refused, _) = run_commands(&document, &Value::list(vec![create.clone()]), None, None).unwrap();
    assert_eq!(field(&refused, "document"), document);
    assert!(!field(&refused, "refusal").is_none());
    let candidate = crate::eval::package_map::written_value(&field(&refused, "draft")).unwrap();
    assert_eq!(candidate.package.contract.unwrap().types[0].name, "Receipt");
    let Value::List(diagnostics) = field(&refused, "diagnostics") else { panic!("diagnostics") };
    assert_eq!(field(&diagnostics[0], "code"), Value::text("D4001"));

    let member = make(vec![
        ("op", Value::symbol("create")),
        ("kind", Value::symbol("action-member")),
        ("name", Value::text("send")),
        ("type", crate::syntax::parse_type("Receipt").unwrap()),
    ]);
    let (accepted, _) =
        run_commands(&document, &Value::list(vec![create.clone(), member]), None, None).unwrap();
    assert_eq!(field(&accepted, "refusal"), Value::None);
    assert_eq!(field(&accepted, "draft"), Value::None);
    let written = crate::eval::package_map::written_value(&field(&accepted, "document")).unwrap();
    assert!(Editor::new(&written.package).errors().is_empty());
    assert!(written.package.samples.contains_key("send"));

    let bad = make(vec![
        ("op", Value::symbol("set")),
        ("target", Value::text("contract.dsn#type:Missing/field:id")),
        ("value", crate::syntax::parse_type("text").unwrap()),
    ]);
    let (refused, _) = run_commands(&document, &Value::list(vec![create, bad]), None, None).unwrap();
    assert_eq!(field(&refused, "document"), document);
    assert_eq!(field(&refused, "draft"), Value::None, "structural failures have no final candidate");
    let (empty, _) = run_commands(&document, &Value::list(Vec::new()), None, None).unwrap();
    assert_eq!(field(&empty, "document"), document);
    assert_eq!(field(&empty, "refusal"), Value::None);
}

#[test]
fn named_add_makes_the_thing_under_its_name_in_one_atomic_batch() {
    let folder = crate::syntax::folder::read_folder(
        vec![(
            "package.dsn".into(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/named\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
            )),
        )],
        &[],
    );
    let document = crate::eval::package_map::package_value(&folder);
    let make = |fields: Vec<(&str, Value)>| {
        Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
    };
    let add = |at: &str, target: &str, name: &str| {
        make(vec![
            ("op", Value::symbol("add")),
            ("placement", make(vec![("at", Value::symbol(at)), ("target", Value::text(target))])),
            ("name", Value::text(name)),
        ])
    };
    let create = make(vec![
        ("op", Value::symbol("create")),
        ("kind", Value::symbol("page")),
        ("name", Value::text("sign-in")),
    ]);
    let set = make(vec![
        ("op", Value::symbol("set")),
        ("target", Value::text("pages/sign-in.dsn#form/email-field@content.text.value")),
        ("value", Value::text("Email")),
    ]);
    let commands = Value::list(vec![
        create.clone(),
        add("area", "pages/sign-in.dsn", "form"),
        add("inside", "pages/sign-in.dsn#form", "email-field"),
        set,
    ]);
    let (result, _) = run_commands(&document, &commands, None, None).unwrap();
    let Value::Record(result) = result else { panic!("receipt") };
    assert_eq!(result.get("refusal"), Some(&Value::None));
    assert_eq!(result.get("selection"), Some(&Value::text("pages/sign-in.dsn#form/email-field")));
    let written = crate::eval::package_map::written_value(result.get("document").unwrap()).unwrap();
    let page = &written.package.pages["sign-in"];
    let form = page.trees[0].root().unwrap();
    assert_eq!(form.name, "form");
    let field = page.trees[0].get(form.children[0]).unwrap();
    assert_eq!(field.name, "email-field");

    // A taken sibling name and a non-name are refused; nothing is suffixed.
    for name in ["form", "Email field"] {
        let commands = Value::list(vec![
            create.clone(),
            add("area", "pages/sign-in.dsn", "form"),
            add("area", "pages/sign-in.dsn", name),
        ]);
        let (refused, _) = run_commands(&document, &commands, None, None).unwrap();
        let Value::Record(refused) = refused else { panic!("receipt") };
        assert!(!refused.get("refusal").unwrap().is_none(), "`{name}` must be refused");
        assert_eq!(refused.get("document"), Some(&document));
    }
}

#[test]
fn atomic_command_batches_follow_created_selection_through_later_rename() {
    let folder = crate::syntax::folder::read_folder(
        vec![(
            "package.dsn".into(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/atomic\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
            )),
        )],
        &[],
    );
    let document = crate::eval::package_map::package_value(&folder);
    let make = |fields: Vec<(&str, Value)>| {
        Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
    };
    let commands = Value::list(vec![
        make(vec![
            ("op", Value::symbol("create")),
            ("kind", Value::symbol("page")),
            ("name", Value::text("work")),
        ]),
        make(vec![
            ("op", Value::symbol("add")),
            (
                "placement",
                make(vec![("at", Value::symbol("area")), ("target", Value::text("pages/work.dsn"))]),
            ),
        ]),
        make(vec![
            ("op", Value::symbol("rename")),
            ("target", Value::text("pages/work.dsn#thing-1")),
            ("name", Value::text("shape")),
        ]),
    ]);
    let (result, _) = run_commands(&document, &commands, None, None).unwrap();
    let Value::Record(result) = result else { panic!("receipt") };
    assert_eq!(result.get("refusal"), Some(&Value::None));
    assert_eq!(result.get("selection"), Some(&Value::text("pages/work.dsn#shape")));
    assert_eq!(result.get("page"), Some(&Value::text("pages/work.dsn")));
}

#[test]
fn published_declaration_rename_needs_a_real_baseline_and_preserves_the_document() {
    let e = editor(&[
        ("package.dsn", "desen 1\n\npackage acme/published\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ("contract.dsn", "type Receipt\n  id: text\n\naction send(): Receipt\n"),
        ("samples/send.dsn", "sample send\n"),
    ]);
    let before = e.document().clone();
    for (target, name) in [("contract.dsn#type:Receipt", "Result"), ("contract.dsn#action:send", "submit")] {
        let refused = e.apply(&Command::RenameDeclaration(target.into(), name.into())).unwrap_err();
        assert!(refused.message.contains("last-published baseline"), "{refused:?}");
        assert_eq!(e.document(), &before);
    }
    assert!(e.document().manifest.renames.is_none(), "no invented publication history");
    assert!(e.document().samples.contains_key("send"));
}

#[test]
fn edits_normalize_changed_files_and_compact_changed_topology_only() {
    use crate::eval::package_map::{package_value, written_value};
    use crate::syntax::document::{LineNote, Note, Thing};
    use crate::syntax::node::Node;
    use crate::syntax::normal::NORMALIZED_VALUES;

    fn full<T>(run: impl FnOnce() -> T) -> T {
        let previous = FORCE_FULL_EDITS.replace(true);
        let result = run();
        FORCE_FULL_EDITS.set(previous);
        result
    }
    fn same(actual: &Editor, expected: &Editor) {
        assert_eq!(actual.document(), expected.document());
        assert_eq!(format_package(actual.document()), format_package(expected.document()));
        assert_eq!(
            crate::syntax::lines::print_package(actual.document()),
            crate::syntax::lines::print_package(expected.document())
        );
        assert_eq!(actual.errors(), expected.errors());
        assert_eq!(actual.canonical_bytes(), expected.canonical_bytes());
        assert_eq!(actual.page(), expected.page());
        assert_eq!(actual.selection(), expected.selection());
    }
    fn checked(editor: &Editor, command: Command) -> Editor {
        let expected = full(|| editor.apply(&command));
        let actual = editor.apply(&command);
        match (actual, expected) {
            (Ok(actual), Ok(expected)) => {
                same(&actual, &expected);
                assert!(actual.errors().is_empty(), "{command:?}: {:?}", actual.errors());
                match &command {
                    Command::Select(target) => assert_eq!(actual.selection(), target.as_ref()),
                    Command::Set(line, value) => {
                        let thing = tree::thing(actual.document(), &line.thing).unwrap();
                        assert_eq!(
                            thing.property(&line.key).unwrap().value,
                            crate::syntax::normal::normalize_value(value)
                        );
                    }
                    Command::Remove(line) => assert!(
                        tree::thing(actual.document(), &line.thing).unwrap().property(&line.key).is_none()
                    ),
                    Command::Create(CreateKind::Page, name) => {
                        assert!(actual.document().pages.contains_key(name))
                    }
                    Command::Add(_) => {
                        assert!(tree::thing(actual.document(), actual.selection().unwrap()).is_some())
                    }
                    Command::Delete(Target::Thing(target)) => {
                        assert!(tree::thing(actual.document(), target).is_none())
                    }
                    Command::Delete(Target::Page(target)) => {
                        assert!(!tree::exists(actual.document(), target))
                    }
                    Command::Rename(Target::Thing(target), name) => {
                        assert!(tree::thing(actual.document(), target).is_none());
                        let mut renamed = target.clone();
                        *renamed.path.last_mut().unwrap() = name.clone();
                        if renamed.page.kind == PageKind::Template {
                            renamed.page.name = name.clone();
                        }
                        assert!(tree::thing(actual.document(), &renamed).is_some());
                    }
                    Command::Rename(Target::Page(target), name) => {
                        assert!(!tree::exists(actual.document(), target));
                        assert!(tree::exists(actual.document(), &Page::new(name)));
                    }
                    Command::Move(target, Placement::Inside(parent)) => {
                        assert!(tree::thing(actual.document(), target).is_none());
                        assert!(tree::thing(actual.document(), &parent.child(target.name())).is_some());
                    }
                    _ => {}
                }
                actual
            }
            (Err(actual), Err(expected)) => {
                assert_eq!(actual, expected);
                assert!(
                    matches!(&command, Command::Set(line, Value::Text(value)) if line.key == "geometry.size.width" && &**value == "invalid"),
                    "unexpected refusal: {command:?}: {actual:?}"
                );
                editor.clone()
            }
            (actual, expected) => panic!("{command:?}: {actual:?} != {expected:?}"),
        }
    }
    fn field(value: &Value, key: &str) -> Value {
        let Value::Record(value) = value else { panic!("record") };
        value.get(key).cloned().unwrap()
    }
    fn batch(document: &Value, commands: Value) -> Value {
        let expected = full(|| run_commands(document, &commands, None, None)).unwrap();
        let actual = run_commands(document, &commands, None, None).unwrap();
        assert_eq!(actual, expected, "atomic outputs and charged canonical bytes");
        for key in ["document", "draft"] {
            let actual_document = field(&actual.0, key);
            let expected_document = field(&expected.0, key);
            if !actual_document.is_none() {
                let actual = written_value(&actual_document).unwrap();
                let expected = written_value(&expected_document).unwrap();
                assert_eq!(actual.package, expected.package);
                assert_eq!(
                    crate::syntax::lines::print_package(&actual.package),
                    crate::syntax::lines::print_package(&expected.package)
                );
            }
        }
        actual.0
    }

    let mut source = package(&[
        (
            "pages/home.dsn",
            "thing home\n  geometry.size.width: 7\n  data.binding: { $receipts = receipts() }\n  state.local: { $submitting: handle<Receipt>? }\n  interaction.pointer.click: set $submitting = invoke submit()\n\n  thing card\n    structure.instance: chip\n\n  thing other\n",
        ),
        ("pages/about.dsn", "thing about\n  interaction.pointer.click: navigate home\n"),
        (
            "templates/chip.dsn",
            "thing chip\n  structure.template: true\n  content.text.value: \"{format-json({ beta: { z: 2, a: 1 }, alpha: 1 })}\"\n",
        ),
        ("templates/unused.dsn", "thing unused\n  structure.template: true\n  identity.tags: [proof]\n"),
        ("variables/space.dsn", "variables space: length\n  small: 4\n"),
        ("types.dsn", "type Metric = number\n"),
        (
            "contract.dsn",
            "type Receipt\n  id: text\n\ndata receipts(): list<Receipt>\n\naction submit(): Receipt\n",
        ),
        ("samples/receipts.dsn", "sample receipts\n"),
        ("samples/submit.dsn", "sample submit\n"),
    ]);
    // The initial input need not be normalized or compact. Only Editor's
    // already-normal result may serve as the proof for a subsequent edit.
    let page = source.pages.get_mut("home").unwrap();
    page.placements.insert("home".into(), CanvasPlacement { x: -0.0, y: -0.0 });
    page.note = Some(Note { before: vec!["e\u{301}".into()], ..Note::default() });
    page.trees[0].things.push(Thing::new("unreachable"));
    let unused = source.templates.get_mut("unused").unwrap();
    unused.things[0].properties.iter_mut().find(|(key, _)| key == "identity.tags").unwrap().1.value =
        Value::expr(Node::List { items: vec![Value::symbol("proof")] });
    let mut editor = Editor::new(&source);
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    assert_eq!(editor.document().pages["home"].trees[0].things.len(), 3);
    assert_eq!(editor.document().pages["home"].placements["home"].x.to_bits(), 0.0_f64.to_bits());
    assert!(matches!(
        editor.document().templates["unused"].things[0].property("identity.tags").unwrap().value,
        Value::List(_)
    ));

    let chip = ThingRef { page: Page::template("chip"), path: vec!["chip".into()] };
    for command in [
        Command::Select(Some(at("home/card"))),
        Command::Set(LineRef::new(&home(), "geometry.size.width"), Value::Number(-0.0)),
        Command::Place(home(), CanvasPlacement { x: -0.0, y: 12.0 }),
        Command::Remove(LineRef::new(&home(), "geometry.size.width")),
        Command::Set(
            LineRef::new(&chip, "content.text.value"),
            crate::syntax::parse_value(
                "content.text.value",
                "\"{format-json({ alpha: 1, beta: { a: 1, z: 2 } })}\"",
            )
            .unwrap(),
        ),
        Command::Set(
            LineRef::new(&chip, "state.derived"),
            crate::syntax::parse_value("state.derived", "{ $label = sum([1, 2], $x -> $x) }").unwrap(),
        ),
        Command::Set(
            LineRef::new(&chip, "state.derived"),
            crate::syntax::parse_value("state.derived", "{ $label = sum([1, 2], $y -> $y) }").unwrap(),
        ),
        Command::Rename(Target::Thing(home()), "start".into()),
        Command::Rename(Target::Thing(chip), "tag".into()),
        Command::Move(
            ThingRef::from_identity("pages/home.dsn#start/card").unwrap(),
            Placement::Inside(ThingRef::from_identity("pages/home.dsn#start/other").unwrap()),
        ),
        Command::Delete(Target::Thing(ThingRef::from_identity("pages/home.dsn#start/other/card").unwrap())),
        Command::Create(CreateKind::Page, "work".into()),
        Command::Add(Placement::Area(Page::new("work"))),
        Command::Rename(Target::Page(Page::new("work")), "draft".into()),
        Command::Delete(Target::Page(Page::new("draft"))),
        Command::SetDeclaration(
            "types.dsn#type:Metric/alias".into(),
            crate::syntax::parse_type("length").unwrap(),
        ),
        Command::RenameDeclaration("contract.dsn#type:Receipt".into(), "Result".into()),
        Command::RenameDeclaration("contract.dsn#action:submit".into(), "send".into()),
        Command::RenameDeclaration("contract.dsn#data:receipts".into(), "results".into()),
        Command::Set(
            LineRef::new(&ThingRef::from_identity("pages/home.dsn#start").unwrap(), "geometry.size.width"),
            Value::text("invalid"),
        ),
    ] {
        editor = checked(&editor, command);
    }
    let text = format_package(editor.document()).into_iter().map(|(_, text)| text).collect::<String>();
    assert!(text.contains("navigate start"));
    assert!(text.contains("thing tag"));
    assert!(text.contains("handle<Result>"));
    assert!(text.contains("invoke send()"));
    assert!(text.contains("results()"));
    assert!(text.contains("$y -> $y"));
    assert!(editor.document().samples.contains_key("send"));
    assert!(editor.document().samples.contains_key("results"));

    let start = ThingRef::from_identity("pages/home.dsn#start").unwrap();
    editor = checked(&editor, Command::Set(LineRef::new(&start, "geometry.size.width"), Value::Number(0.0)));
    // PartialEq treats these zeros as equal; normalization still has to run.
    let mut zeros = tree::Edit::new(editor.document());
    let page = zeros.document.pages.get_mut("home").unwrap();
    page.placements.get_mut("start").unwrap().x = -0.0;
    page.trees[0].things[0]
        .properties
        .iter_mut()
        .find(|(key, _)| key == "geometry.size.width")
        .unwrap()
        .1
        .value = Value::Number(-0.0);
    let normalized = editor.finish(zeros).document.unwrap();
    let Value::Number(width) =
        normalized.pages["home"].trees[0].things[0].property("geometry.size.width").unwrap().value
    else {
        panic!("number")
    };
    assert_eq!(width.to_bits(), 0.0_f64.to_bits());
    assert_eq!(normalized.pages["home"].placements["start"].x.to_bits(), 0.0_f64.to_bits());

    // Direct edit metadata has the same source guard as command-written values.
    let mut edit = tree::Edit::new(editor.document());
    let root = &mut edit.document.pages.get_mut("home").unwrap().trees[0].things[0];
    root.note = Some(Note { after: Some("e\u{301}".into()), ..Note::default() });
    root.properties.push((
        "identity.label".into(),
        crate::syntax::document::Member {
            value: Value::Text(Rc::from("e\u{301}")),
            note: Some(LineNote { before: vec!["e\u{301}".into()], after: None }),
        },
    ));
    let forced = tree::compact_package(&normalize_package(&edit.document));
    let actual = editor.finish(edit).document.unwrap();
    assert_eq!(actual, forced);
    assert_eq!(crate::syntax::lines::print_package(&actual), crate::syntax::lines::print_package(&forced));

    let files = format_package(editor.document())
        .into_iter()
        .map(|(path, source)| (path, Content::Text(Rc::from(source))))
        .collect();
    let folder = crate::syntax::folder::read_folder(files, &[]);
    let multi = package_value(&folder);
    let atomic = batch(
        &multi,
        Value::list(vec![
            crate::syntax::parse_expr(
                "{ op: set, target: \"pages/home.dsn#start@geometry.size.width\", value: 21 }",
            )
            .unwrap(),
            crate::syntax::parse_expr("{ op: remove, target: \"pages/home.dsn#start@geometry.size.width\" }")
                .unwrap(),
            crate::syntax::parse_expr(
                "{ op: set, target: \"templates/tag.dsn#tag@existence.opacity\", value: 0.5 }",
            )
            .unwrap(),
        ]),
    );
    assert_eq!(field(&atomic, "refusal"), Value::None);
    assert_eq!(field(&atomic, "draft"), Value::None);
    let written = written_value(&field(&atomic, "document")).unwrap();
    assert!(written.package.pages["home"].trees[0].things[0].property("geometry.size.width").is_none());
    assert_eq!(
        written.package.templates["tag"].things[0].property("existence.opacity").unwrap().value,
        Value::Number(0.5)
    );

    let folder = crate::syntax::folder::read_folder(
        vec![("package.dsn".into(), Content::Text(Rc::from(MANIFEST)))],
        &[],
    );
    let document = package_value(&folder);
    let parse = |source| crate::syntax::parse_expr(source).unwrap();
    let create = parse("{ op: create, kind: contract-type, name: \"Draft\" }");
    let refused = batch(&document, Value::list(vec![create.clone()]));
    assert_ne!(field(&refused, "refusal"), Value::None);
    assert_ne!(field(&refused, "draft"), Value::None);
    assert_eq!(field(&refused, "document"), document);
    let mut action = Record::new();
    action.insert(Rc::from("op"), Value::symbol("create"));
    action.insert(Rc::from("kind"), Value::symbol("action-member"));
    action.insert(Rc::from("name"), Value::text("send"));
    action.insert(Rc::from("type"), crate::syntax::parse_type("Draft").unwrap());
    let accepted = batch(&document, Value::list(vec![create.clone(), Value::record(action)]));
    assert_eq!(field(&accepted, "refusal"), Value::None);
    assert_eq!(field(&accepted, "draft"), Value::None);
    let refused = batch(
        &document,
        Value::list(vec![
            create,
            parse("{ op: set, target: \"contract.dsn#type:Missing/field:x\", value: 1 }"),
        ]),
    );
    assert_eq!(field(&refused, "document"), document);
    assert_eq!(field(&refused, "draft"), Value::None);

    // A custom runtime document is validated and normalized at its boundary.
    let Value::Record(mut custom) = document else { panic!("package") };
    Rc::make_mut(&mut custom).insert(Rc::from("custom"), Value::Number(9.0));
    let custom = Value::Record(custom);
    let command = parse("{ op: create, kind: page, name: \"scratch\" }");
    let expected = full(|| run_command(&custom, &command, None, None)).unwrap();
    let actual = run_command(&custom, &command, None, None).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(field(&actual.0, "refusal"), Value::None);
    let Value::Record(next) = field(&actual.0, "document") else { panic!("package") };
    assert_eq!(next.get("custom"), None, "the ordinary writer keeps the Package fields");
    assert!(!field(&field(&Value::Record(next), "pages"), "scratch").is_none());

    let resource = self::editor(&[
        ("pages/home.dsn", "thing home\n  geometry.size.width: 7\n"),
        ("pages/about.dsn", "thing about\n"),
        ("templates/one.dsn", "thing one\n  structure.template: true\n"),
        ("templates/two.dsn", "thing two\n  structure.template: true\n"),
    ]);
    NORMALIZED_VALUES.set(0);
    tree::COMPACTED_TREES.set(0);
    let command = Command::Set(LineRef::new(&home(), "geometry.size.width"), Value::Number(11.0));
    let document = resource.run(&command).unwrap().document.unwrap();
    let work = (NORMALIZED_VALUES.get(), tree::COMPACTED_TREES.get());
    let next = resource.apply(&command).unwrap();
    assert_eq!(document, *next.document());
    assert_eq!(
        tree::thing(next.document(), &home()).unwrap().property("geometry.size.width").unwrap().value,
        Value::Number(11.0)
    );
    assert!(next.errors().is_empty());
    assert_eq!(work, (2, 0), "unchanged files and canonical arenas need no normalization or rebuilding");
}

#[test]
fn state_declaration_rename_follows_bindings_and_history_operands() {
    let e = editor(&[(
        "pages/home.dsn",
        "thing home\n  state.local: { $n = 0 }\n  state.persistence: { $n key \"counter.n\" }\n  state.history: { $n }\n  interaction.pointer.click: [increment $n, group-history $n by \"batch\"]\n  interaction.pointer.double-click: undo $n\n  interaction.pointer.context: redo $n\n  interaction.keyboard.shortcut(\"mod+k\"): clear-history $n\n  logic.when($n, changes): copy \"{$n}\"\n\n  thing reader\n    content.text.value: \"{$n} {@home.$n}\"\n\nthing other\n  state.local: { $n = 5 }\n  state.history: { $n }\n  interaction.pointer.click: [increment $n, group-history $n by \"other\"]\n",
    )]);
    let renamed =
        apply(&e, Command::RenameDeclaration("pages/home.dsn#home@state.local:$n".into(), "count".into()));
    let source = home_text(&renamed);
    for expected in [
        "state.local: { $count = 0 }",
        "state.persistence: { $count key \"counter.n\" }",
        "state.history: { $count }",
        "increment $count",
        "group-history $count by \"batch\"",
        "undo $count",
        "redo $count",
        "clear-history $count",
        "@home.$count",
        "state.local: { $n = 5 }",
        "group-history $n by \"other\"",
        "copy \"{$count}\"",
        "logic.when($count, changes)",
    ] {
        assert!(source.contains(expected), "missing {expected:?}\n{source}");
    }
    assert!(renamed.errors().is_empty());
    let ordered = editor(&[(
        "pages/home.dsn",
        "thing home\n  state.local: { $a = 0, $z = 0 }\n  logic.when($a, changes): copy \"{$a}\"\n  logic.when($z, changes): copy \"{$z}\"\n",
    )]);
    let ordered =
        apply(&ordered, Command::RenameDeclaration("pages/home.dsn#home@state.local:$a".into(), "zz".into()));
    assert!(home_text(&ordered).contains("logic.when($zz, changes): copy \"{$zz}\""));
    assert!(home_text(&ordered).contains("logic.when($z, changes): copy \"{$z}\""));
    let lazy = editor(&[(
        "pages/home.dsn",
        "thing home\n\n  thing trigger\n    interaction.pointer.click: [let $n = 2, copy \"{$n}\", copy \"{@counter.$double}\"]\n\n  thing counter\n    state.local: { $n = 1 }\n    state.derived: { $double = $n + 1 }\n",
    )]);
    let lazy = apply(
        &lazy,
        Command::RenameDeclaration("pages/home.dsn#home/counter@state.local:$n".into(), "count".into()),
    );
    assert!(home_text(&lazy).contains("state.derived: { $double = $count + 1 }"));
    assert!(home_text(&lazy).contains("let $n = 2"));
    let contents = format_package(e.document())
        .into_iter()
        .map(|(path, source)| (path, Content::Text(Rc::from(source))))
        .collect();
    let folder = crate::syntax::read_folder(contents, &[]);
    let document = crate::eval::package_map::package_value(&folder);
    let command = command_value(&Command::RenameDeclaration(
        "pages/home.dsn#home@state.local:$n".into(),
        "count".into(),
    ));
    let (outcome, _) = run_command(&document, &command, None, None).unwrap();
    let Value::Record(outcome) = outcome else { panic!("command outcome") };
    assert_eq!(outcome.get("refusal"), Some(&Value::None));
    let restored = crate::eval::package_map::written_value(outcome.get("document").unwrap()).unwrap();
    assert_eq!(
        format_package(&restored.package),
        format_package(renamed.document()),
        "the general command reader must take the same declaration path"
    );
    let collision = editor(&[(
        "pages/home.dsn",
        "thing home\n  state.local: { $n = 1 }\n  interaction.pointer.click: [let $count = 2, copy \"{$n}\"]\n",
    )]);
    assert!(
        collision
            .apply(&Command::RenameDeclaration("pages/home.dsn#home@state.local:$n".into(), "count".into()))
            .is_err(),
        "a syntactically valid rename cannot capture a reference in a local scope"
    );
    let unresolved = Editor::new(&package(&[(
        "pages/home.dsn",
        "thing home\n  state.local: { $n = 1 }\n  interaction.pointer.click: copy \"{$count}\"\n",
    )]));
    assert!(unresolved.errors().iter().any(|d| d.code == "D1006"));
    assert!(
        unresolved
            .apply(&Command::RenameDeclaration("pages/home.dsn#home@state.local:$n".into(), "count".into()))
            .is_err(),
        "a rename cannot silently bind a previously unresolved reference"
    );
}

// Replaces integration02's two unexecuted axis tests; these fixtures declare
// their real Screen entry and use the native Editor throughout.
fn a2_mode_editor(body: &str) -> Editor {
    editor(&[
        ("pages/home.dsn", &format!("thing home\n{body}")),
        (
            "variables/color.dsn",
            "variables color: color\n  // Axis note.\n  mode scheme: light | dark\n  description \"Color metadata\"\n  scope strict appearance.fill.color\n  group brand\n    description \"Group metadata\"\n  brand.primary\n    // Light line.\n    light: #FFFFFF\n    // Dark line.\n    dark: #000000\n  alias: var(color.brand.primary)\n",
        ),
        (
            "variables/space.dsn",
            "variables space: number\n  mode scheme: light | dark\n  primary\n    light: 0.5\n    dark: 1\n",
        ),
    ])
}

fn a2_axis() -> Command {
    Command::RenameDeclaration("variables/color.dsn#color/axis".into(), "theme".into())
}
fn a2_mode() -> Command {
    Command::RenameDeclaration("variables/color.dsn#color/axis/mode:dark".into(), "night".into())
}
fn a2_has_shared_rename() {
    let e = a2_mode_editor("  state.mode: { scheme: dark }\n");
    assert!(e.apply(&a2_axis()).is_ok(), "BASE capability boundary: native shared axis rename is absent");
    assert!(e.apply(&a2_mode()).is_ok(), "BASE capability boundary: native shared mode rename is absent");
}

#[test]
fn shared_axis_rename_updates_declarations_and_real_mode_consumers_atomically() {
    let e = select(
        &a2_mode_editor(
            "  state.mode: { scheme: dark }\n  existence.opacity: self.state.mode.scheme == dark ? 1 : 0.5\n  appearance.fill.color: var(color.alias)\n",
        ),
        &home(),
    );
    let result = e.apply(&a2_axis());
    assert!(result.is_ok(), "BASE must reach this behavioral assertion: {:?}", result.as_ref().err());
    let renamed = result.unwrap();
    for name in ["color", "space"] {
        assert_eq!(renamed.document().variables[name].axis.as_ref().unwrap().name, "theme");
        assert_eq!(renamed.document().variables[name].entries, e.document().variables[name].entries);
    }
    let source = home_text(&renamed);
    assert!(source.contains("theme: dark") && source.contains("self.state.mode.theme == dark"), "{source}");
    assert_eq!(renamed.page(), e.page());
    assert_eq!(renamed.selection(), e.selection());
    assert!(home_text(&e).contains("scheme: dark"));
}

#[test]
fn shared_mode_rename_preserves_axis_order_values_notes_and_native_selection() {
    let e = select(
        &a2_mode_editor(
            "  state.mode: { scheme: dark }\n  existence.opacity: self.state.mode.scheme == dark ? 1 : 0.5\n",
        ),
        &home(),
    );
    let result = e.apply(&a2_mode());
    assert!(result.is_ok(), "BASE must reach this behavioral assertion: {:?}", result.as_ref().err());
    let renamed = result.unwrap();
    for name in ["color", "space"] {
        let (before, after) = (&e.document().variables[name], &renamed.document().variables[name]);
        assert_eq!(after.axis.as_ref().unwrap().modes, ["light", "night"]);
        assert_eq!(after.axis.as_ref().unwrap().note, before.axis.as_ref().unwrap().note);
        assert_eq!(after.scope, before.scope);
        assert_eq!(after.meta, before.meta);
        assert_eq!(after.groups, before.groups);
        assert_eq!(after.entries.len(), before.entries.len());
        for (before, after) in before.entries.iter().zip(&after.entries) {
            assert_eq!(after.name, before.name);
            assert_eq!(after.value, before.value);
            assert_eq!(after.meta, before.meta);
            assert_eq!(after.note, before.note);
            match (&before.modes, &after.modes) {
                (Some(a), Some(b)) => {
                    assert_eq!(b.len(), a.len());
                    for (a, b) in a.iter().zip(b) {
                        assert_eq!(a.value, b.value);
                        assert_eq!(a.note, b.note);
                    }
                }
                (None, None) => {}
                _ => panic!("entry form changed"),
            }
        }
    }
    let source = home_text(&renamed);
    assert!(source.contains("scheme: night") && source.contains("== night"), "{source}");
    assert_eq!(renamed.selection(), e.selection());
    assert_eq!(renamed.page(), e.page());
}

#[test]
fn shared_mode_rename_tracks_native_bound_state_types_defaults_writes_and_sibling_bindings() {
    a2_has_shared_rename();
    let e = a2_mode_editor(
        "  state.local: { $caption: light | dark = dark }\n  content.text.value: format-json($caption)\n\n  thing provider\n    state.local: { $choice: light | dark = dark }\n    state.mode: { scheme: $choice }\n    interaction.pointer.press: set $choice = dark\n\n  thing unrelated\n    state.local: { $choice: light | dark = dark }\n    content.text.value: format-json($choice)\n",
    );
    let renamed = apply(&e, a2_mode());
    let source = home_text(&renamed);
    assert!(source.contains("$choice: light | night = night"), "{source}");
    assert!(source.contains("set $choice = night"), "{source}");
    assert!(
        source.contains("$caption: light | dark = dark") && source.contains("$choice: light | dark = dark"),
        "{source}"
    );
    assert!(renamed.errors().is_empty(), "{:?}", renamed.errors());
}

#[test]
fn shared_axis_rename_tracks_closed_map_provenance_datapaths_and_conditional_producers() {
    a2_has_shared_rename();
    let e = a2_mode_editor(
        "  state.local: { $flag = true, $base: map<symbol> = { scheme: light } }\n  state.mode: $flag ? put($base, [\"scheme\"], dark) : merge(to-map(entries($base), $entry -> $entry.key, $entry -> $entry.value), [], { scheme: light })\n  existence.opacity: get(self.state.mode, [\"scheme\"]) == dark ? 1 : 0.5\n",
    );
    let renamed = apply(&e, a2_axis());
    let source = home_text(&renamed);
    assert!(source.contains("theme: light") && source.contains("[\"theme\"]"), "{source}");
    assert!(!source.contains("\"scheme\"") && !source.contains("scheme:"), "{source}");
    assert!(renamed.errors().is_empty(), "{:?}", renamed.errors());
}

#[test]
fn shared_mode_rename_rewrites_typed_match_patterns_without_changing_unrelated_literals() {
    a2_has_shared_rename();
    let e = a2_mode_editor(
        "  state.mode: { scheme: dark }\n  content.text.value: match self.state.mode.scheme { dark: \"dark\", _: \"other\" }\n",
    );
    let renamed = apply(&e, a2_mode());
    let source = home_text(&renamed);
    assert!(source.contains("night: \"dark\"") && !source.contains("dark: \"dark\""), "{source}");
}

#[test]
fn shared_mode_rename_refuses_external_dynamic_values_and_shared_ordinary_map_escapes_atomically() {
    a2_has_shared_rename();
    for body in [
        "  state.local: { $choice: light | dark = dark }\n  state.persistence: { $choice key \"choice\" }\n  state.mode: { scheme: $choice }\n",
        "  state.mode: { scheme: self.responsive.preference.color-scheme }\n",
        "  state.local: { $values: map<symbol> = { scheme: dark } }\n  state.mode: $values\n  content.text.value: format-json($values)\n",
        "  state.local: { $key = \"scheme\" }\n  state.mode: { scheme: dark }\n  content.text.value: format-json(get(self.state.mode, [$key]))\n",
    ] {
        let e = select(&a2_mode_editor(body), &home());
        let before = e.document().clone();
        let refused = e.apply(&a2_mode()).unwrap_err();
        assert!(refused.message.contains("prove"), "{refused:?}");
        assert_eq!(e.document(), &before);
        assert_eq!(e.selection(), Some(&home()));
    }
}

#[test]
fn shared_mode_rename_refuses_axis_mode_and_map_key_collisions_without_merging() {
    a2_has_shared_rename();
    let e = a2_mode_editor("  state.mode: { scheme: dark, theme: light }\n");
    assert!(e.apply(&a2_axis()).is_err());
    assert!(
        e.apply(&Command::RenameDeclaration(
            "variables/color.dsn#color/axis/mode:dark".into(),
            "light".into()
        ))
        .is_err()
    );
    let after = apply(&a2_mode_editor("  state.mode: { scheme: dark }\n"), a2_mode());
    assert!(
        after
            .apply(&Command::RenameDeclaration("variables/color.dsn#color/axis".into(), "not a name".into()))
            .is_err()
    );
}

#[test]
fn shared_axis_rename_rejects_readonly_vendor_participation_and_unseen_dependencies() {
    a2_has_shared_rename();
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@0.1.0\"\n";
    for vendor in [true, false] {
        let mut files = vec![
            ("package.dsn".to_string(), Content::Text(Rc::from(manifest))),
            (
                "pages/home.dsn".to_string(),
                Content::Text(Rc::from(
                    "page home\n\nthing home\n  structure.screen: true\n  state.mode: { scheme: dark }\n",
                )),
            ),
            (
                "variables/color.dsn".to_string(),
                Content::Text(Rc::from(
                    "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #FFFFFF\n    dark: #000000\n",
                )),
            ),
        ];
        if vendor {
            files.push((
                "packages/ui/package.dsn".into(),
                Content::Text(Rc::from(
                    "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
                )),
            ));
            files.push(("packages/ui/variables/shade.dsn".into(),Content::Text(Rc::from("variables shade: color\n  mode scheme: light | dark\n  primary\n    light: #FFFFFF\n    dark: #000000\n"))));
        }
        let folder = crate::syntax::read_folder(files, &[]);
        let e = Editor::with_context(&folder.package, crate::check::Context::from_folder(&folder));
        let before = e.document().clone();
        for command in [a2_axis(), a2_mode()] {
            let refusal = e.apply(&command).unwrap_err();
            assert!(
                if vendor {
                    refusal.message.contains("read-only")
                } else {
                    refusal.message.contains("complete")
                },
                "{refusal:?}"
            );
            assert_eq!(e.document(), &before);
        }
    }
}

#[test]
fn shared_mode_rename_uses_checker_owned_example_state_provenance_and_record_types() {
    a2_has_shared_rename();
    let e = a2_mode_editor(
        "  state.local: { $selected: light | dark = dark, $map: map<light | dark> = { scheme: dark }, $record: { scheme: light | dark } = { scheme: dark } }\n  state.mode: $map\n  structure.example: [{ name: preview, states: { \"home@state.local:$map\": { scheme: dark } } }]\n",
    );
    let example = |editor: &Editor| {
        tree::thing(editor.document(), &home()).unwrap().property("structure.example").unwrap().value.clone()
    };
    let declaration = |editor: &Editor, name: &str| {
        let root = tree::thing(editor.document(), &home()).unwrap();
        let Some(crate::syntax::node::Node::Declarations { entries }) =
            root.property("state.local").unwrap().value.as_node()
        else {
            panic!("local state declarations")
        };
        entries.iter().find(|entry| &*entry.name == name).unwrap().clone()
    };
    let expected_example = |source: &str| {
        crate::syntax::normal::normalize_value(
            &crate::syntax::parse_value("structure.example", source).unwrap(),
        )
    };
    let record_before = declaration(&e, "record");
    let example_before = example(&e);
    let renamed = apply(&e, a2_axis());
    assert_eq!(
        example(&renamed),
        expected_example(r#"[{ name: preview, states: { "home@state.local:$map": { theme: dark } } }]"#,),
        "axis rename must rewrite the checker-bound example override, not only its default",
    );
    assert_eq!(declaration(&renamed, "record"), record_before);
    assert_eq!(example(&e), example_before);
    let source = home_text(&renamed);
    assert!(
        source.contains("$map: map<light | dark> = { theme: dark }") && source.contains("theme: dark"),
        "{source}"
    );
    let renamed = apply(&e, a2_mode());
    assert_eq!(
        example(&renamed),
        expected_example(r#"[{ name: preview, states: { "home@state.local:$map": { scheme: night } } }]"#,),
        "mode rename must rewrite the checker-bound example override, not only its default",
    );
    assert_eq!(declaration(&renamed, "record"), record_before);
    assert_eq!(example(&e), example_before);
    let source = home_text(&renamed);
    assert!(
        source.contains("$map: map<light | night> = { scheme: night }") && source.contains("scheme: night"),
        "{source}"
    );
    assert!(source.contains("$selected: light | dark = dark"), "{source}");
    assert!(source.contains("$record: { scheme: light | dark } = { scheme: dark }"), "{source}");
    assert!(renamed.errors().is_empty(), "{:?}", renamed.errors());
}
