//! Package documents as values (spec 08 §1–§2): `parse-package`,
//! `format-package` (05 §15.9) and the `file` values they carry.

use super::*;
use crate::syntax::node::{Node, expr};
use crate::value::FileRef;

/// `.dsn` texts by path as `map<text | file>`.
fn text_files(files: &[(&str, &str)]) -> Value {
    record(&files.iter().map(|(path, t)| (*path, text(t))).collect::<Vec<_>>())
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(record) => record.get(name).cloned().unwrap_or_else(|| panic!("no field `{name}`")),
        other => panic!("not a record: {other:?}"),
    }
}

fn keys(value: &Value) -> Vec<String> {
    match value {
        Value::Record(record) => record.iter().map(|(k, _)| k.to_string()).collect(),
        other => panic!("not a map: {other:?}"),
    }
}

/// Evaluates `source` with `$name` bound to each value.
fn eval(vars: &[(&str, Value)], source: &str) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source)
}

fn parse_package(files: &Value) -> Value {
    eval(&[("files", files.clone())], "parse-package($files)").unwrap_or_else(|e| panic!("{e:?}"))
}

fn format_package(document: &Value) -> Value {
    eval(&[("document", document.clone())], "format-package($document)").unwrap_or_else(|e| panic!("{e:?}"))
}

fn bytes(value: &Value) -> &[u8] {
    match value {
        Value::Text(text) => text.as_bytes(),
        Value::File(file) => file.bytes().expect("package fixture file has actual bytes"),
        other => panic!("not a text or a file: {other:?}"),
    }
}

/// The first place where `a` and `b` differ, comparing records by their
/// entries in order: the document's field and key order is part of it.
fn difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Record(x), Value::Record(y)) => {
            let (xk, yk): (Vec<&str>, Vec<&str>) =
                (x.iter().map(|(k, _)| &**k).collect(), y.iter().map(|(k, _)| &**k).collect());
            if xk != yk {
                return Some(format!("{at}: keys {xk:?}, expected {yk:?}"));
            }
            x.iter().zip(y.iter()).find_map(|((k, v), (_, w))| difference(v, w, &format!("{at}.{k}")))
        }
        (Value::List(x), Value::List(y)) if x.len() == y.len() => {
            x.iter().zip(y.iter()).enumerate().find_map(|(i, (v, w))| difference(v, w, &format!("{at}[{i}]")))
        }
        _ if a == b => None,
        _ => Some(format!("{at}: {a:?}, expected {b:?}")),
    }
}

fn assert_same(actual: &Value, expected: &Value) {
    if let Some(difference) = difference(actual, expected, "document") {
        panic!("{difference}");
    }
}

// ---- The repository's own packages -------------------------------------------------

/// Undoes the identity escapes of 08 §6.1 item 3.
fn unescape(text: &str) -> String {
    [("%2F", "/"), ("%23", "#"), ("%40", "@"), ("%3A", ":"), ("%5B", "["), ("%5D", "]"), ("%25", "%")]
        .iter()
        .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

/// Whether `line` is where the node named by `identity` starts (08 §6.3).
fn starts_there(identity: &str, line: &str) -> bool {
    let Some((file, node)) = identity.split_once('#') else { return false };
    let t = line.trim_start();
    if let Some((_, member)) = node.split_once('@') {
        // A key is escaped, so its first `:` starts an entry's name.
        return match member.split_once(':') {
            Some((_, entry)) => line.contains(&unescape(entry)),
            None => t.starts_with(&format!("{}: ", unescape(member))),
        };
    }
    let steps: Vec<&str> = node.split('/').collect();
    let option = |step: &str| step.strip_prefix("option:").map(|name| t.starts_with(&format!("{name}: ")));
    match steps.as_slice() {
        [name] if name.starts_with("page:") => t.starts_with(&format!("page {}", &name[5..])),
        ["manifest"] => t.starts_with("package "),
        ["manifest", "uses"] => t == "uses" || t.starts_with("uses //"),
        ["manifest", "renames"] => t == "renames" || t.starts_with("renames //"),
        ["manifest", step] if step.starts_with("uses:") => t.starts_with(&format!("{}: ", &step[5..])),
        ["manifest", step] if step.starts_with("renames:") => {
            let (kind, from) = step[8..].split_once(':').unwrap_or_default();
            t.starts_with(&format!("{kind} {} -> ", unescape(from)))
        }
        ["manifest", step] => option(step).unwrap_or(false),
        ["file"] => true,
        [first, rest @ ..] if first.starts_with("type:") => match rest {
            [] => t.starts_with(&format!("type {}", &first[5..])),
            ["key"] => t.contains(" key "),
            ["alias"] => t.contains(" = "),
            [step] if step.starts_with("field:") => t.starts_with(&format!("{}: ", &step[6..])),
            _ => false,
        },
        [first, rest @ ..] if first.starts_with("data:") || first.starts_with("action:") => {
            let (word, name) = first.split_once(':').unwrap_or_default();
            match rest {
                [] => t.starts_with(&format!("{word} {name}(")),
                ["result"] => t.contains("): "),
                [step] if step.starts_with("param:") => t.contains(&format!("{}: ", &step[6..])),
                [step] => option(step).unwrap_or(false),
                _ => false,
            }
        }
        [name, rest @ ..] if file.starts_with("variables/") => match rest {
            [] | ["type"] => t.starts_with(&format!("variables {name}: ")),
            ["axis"] => t.starts_with("mode "),
            ["axis", mode] if mode.starts_with("mode:") => {
                let mode = unescape(&mode[5..]);
                t.strip_prefix("mode ").and_then(|line| line.split_once(':')).is_some_and(|(_, choices)| {
                    choices.split("//").next().unwrap_or("").split('|').any(|item| item.trim() == mode)
                })
            }
            [entry] => t.starts_with(entry.strip_prefix("entry:").unwrap_or("?")),
            [_, mode] => t.starts_with(&format!("{}: ", mode.strip_prefix("mode:").unwrap_or("?"))),
            _ => false,
        },
        [name, rest @ ..] if file.starts_with("samples/") => match rest {
            [] => t.starts_with(&format!("sample {name}")),
            [step] => option(step).unwrap_or(false),
            _ => false,
        },
        [.., name] => t == format!("thing {name}") || t.starts_with(&format!("thing {name} //")),
        [] => false,
    }
}

/// Checks a line map against the files it maps into: every identity names
/// a line of its file where its node starts, and every `thing` line has one.
fn check_lines(files: &Value, lines: &Value) {
    let Value::Record(lines) = lines else { panic!("lines is not a map") };
    let mut things: std::collections::BTreeMap<String, usize> = Default::default();
    for (identity, place) in lines.iter() {
        let Value::Text(place) = place else { panic!("{identity}: {place:?}") };
        let (path, line) = place.rsplit_once(':').unwrap_or_else(|| panic!("{identity}: {place}"));
        assert!(identity.starts_with(&format!("{path}#")), "{identity} maps to {place}");
        let text = String::from_utf8(bytes(&field(files, path)).to_vec()).unwrap();
        let number: usize = line.parse().unwrap();
        let written = text.lines().nth(number - 1).unwrap_or_else(|| panic!("{identity}: no line {number}"));
        assert!(starts_there(identity, written), "{identity} → {place}: {written:?}");
        if written.trim_start().starts_with("thing ") && !identity.contains('@') {
            *things.entry(path.to_string()).or_default() += 1;
        }
    }
    for (path, content) in match files {
        Value::Record(files) => files.iter().collect::<Vec<_>>(),
        _ => Vec::new(),
    } {
        let written = String::from_utf8_lossy(bytes(content)).to_string();
        let thing_lines = written.lines().filter(|l| l.trim_start().starts_with("thing ")).count();
        assert_eq!(things.get(&**path).copied().unwrap_or(0), thing_lines, "{path}: every thing has a line");
    }
}

// ---- The document model, field by field ---------------------------------------------

const MANIFEST: &str = "desen 1\n\n// The app.\npackage acme/drafts // the manifest\n  version: \"1.0.0\"\n  \
                        engine: \"1.0\"\n  entry: drafts\n";

const CONTRACT: &str = "// The backend.\n\ntype Draft key id\n  id: text\n  // shown in the list\n  title: text\n\n\
                        data drafts(): list<Draft>\n\naction saveDraft(id: text, title: text): none\n  \
                        errors: [conflict]\n";

const TYPES: &str = "type Size = sm | md | lg\n";

const COLOR: &str = "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #0D99FF\n    \
                     dark: #FFFFFF\n  ink: #000000 // text\n";

const SAMPLE: &str = "sample drafts\n  value: [{ id: \"d1\", title: \"First\" }]\n";

/// The screen of 08 §4.7, as written there.
const DRAFTS: &str = "// The drafts screen.
// Autosaves while typing.

page drafts

thing drafts
  layout.flow: vertical
  layout.distribution.gap: 8
  interaction.keyboard.shortcut(\"mod+s\"): invoke saveDraft(id: $id, title: $title)
  state.local: { $id = \"d1\", $title = \"\" } // the open draft
  // autosave half a second after the last keystroke
  logic.when($title, changes): debounce 500ms do invoke saveDraft(id: $id, title: $title)
  structure.screen: true

  thing title
    input.value: $title
    input.type: line
    input.placeholder: \"Title\"
    accessibility.label: \"Title\"

  // saves and returns to the title
  thing save
    label: \"Save\"
    events.on.press: [
      invoke saveDraft(id: $id, title: $title),
      focus @title,
    ] // one step for pointer and keyboard
    structure.instance: button
    // more actions come here
";

const BUTTON: &str = "thing button\n  content.text.value: $label\n  events.custom: [press]\n  \
                      structure.template: true\n  structure.parameters: { $label: text }\n  \
                      structure.example: { label: \"OK\" }\n";

fn drafts_files() -> Value {
    text_files(&[
        ("contract.dsn", CONTRACT),
        ("package.dsn", MANIFEST),
        ("samples/drafts.dsn", SAMPLE),
        ("pages/drafts.dsn", DRAFTS),
        ("templates/button.dsn", BUTTON),
        ("types.dsn", TYPES),
        ("variables/color.dsn", COLOR),
    ])
}

fn texts(items: &[&str]) -> Value {
    list(items.iter().map(|t| text(t)).collect())
}

fn line_note(before: &[&str], after: Option<&str>) -> Value {
    record(&[("before", texts(before)), ("after", after.map_or(Value::None, text))])
}

fn note(before: &[&str], after: Option<&str>, end: &[&str]) -> Value {
    record(&[("before", texts(before)), ("after", after.map_or(Value::None, text)), ("end", texts(end))])
}

fn member(value: Value, note: Value) -> Value {
    record(&[("value", value), ("note", note)])
}

/// A member value as the parser reads it for `key` (08 §2).
fn value(key: &str, source: &str) -> Value {
    crate::syntax::parse_value(key, source).unwrap_or_else(|d| panic!("{source}: {d:?}"))
}

fn builtin(name: &str, args: Vec<Value>) -> Value {
    expr(Node::TBuiltin { name: name.into(), args })
}

fn thing(
    name: &str,
    arguments: Vec<(&str, Value)>,
    properties: Vec<(&str, Value)>,
    children: Vec<Value>,
) -> Value {
    record(&[
        ("name", text(name)),
        ("arguments", record(&arguments)),
        ("properties", record(&properties)),
        ("children", list(children)),
        ("note", Value::None),
        ("file", Value::None),
    ])
}

fn with(value: Value, name: &str, field: Value) -> Value {
    let Value::Record(record) = &value else { panic!() };
    let mut record = (**record).clone();
    record.insert(name.into(), field);
    Value::record(record)
}

/// The document of `drafts_files`, written out from 08 §1–§2 and the table
/// of 08 §4.7.
fn drafts_document() -> Value {
    let none = || Value::None;
    let manifest = record(&[
        ("owner", text("acme")),
        ("name", text("drafts")),
        (
            "options",
            record(&[
                ("version", member(text("1.0.0"), none())),
                ("engine", member(text("1.0"), none())),
                ("entry", member(sym("drafts"), none())),
            ]),
        ),
        ("uses", none()),
        ("renames", none()),
        ("note", note(&["The app."], Some("the manifest"), &[])),
        ("file", none()),
    ]);
    let text_type = || builtin("text", vec![]);
    let contract = record(&[
        (
            "types",
            list(vec![record(&[
                ("name", text("Draft")),
                ("key", text("id")),
                (
                    "fields",
                    list(vec![
                        record(&[("name", text("id")), ("type", text_type()), ("note", none())]),
                        record(&[
                            ("name", text("title")),
                            ("type", text_type()),
                            ("note", line_note(&["shown in the list"], None)),
                        ]),
                    ]),
                ),
                ("alias", none()),
                ("note", none()),
            ])]),
        ),
        (
            "data",
            list(vec![record(&[
                ("name", text("drafts")),
                ("params", list(vec![])),
                ("result", builtin("list", vec![expr(Node::TNamed { package: None, name: "Draft".into() })])),
                ("options", record(&[])),
                ("note", none()),
            ])]),
        ),
        (
            "actions",
            list(vec![record(&[
                ("name", text("saveDraft")),
                (
                    "params",
                    list(vec![
                        record(&[("name", text("id")), ("type", text_type())]),
                        record(&[("name", text("title")), ("type", text_type())]),
                    ]),
                ),
                ("result", builtin("none", vec![])),
                ("options", record(&[("errors", member(list(vec![sym("conflict")]), none()))])),
                ("note", none()),
            ])]),
        ),
        ("file", record(&[("head", texts(&["The backend."])), ("tail", texts(&[]))])),
    ]);
    let types = record(&[
        (
            "types",
            list(vec![record(&[
                ("name", text("Size")),
                ("key", none()),
                ("fields", list(vec![])),
                (
                    "alias",
                    expr(Node::TUnion {
                        members: ["sm", "md", "lg"]
                            .iter()
                            .map(|m| expr(Node::TSymbol { name: (*m).into() }))
                            .collect(),
                    }),
                ),
                ("note", none()),
            ])]),
        ),
        ("file", none()),
    ]);
    let color = |hex: &str| value("x", hex);
    let collection = record(&[
        ("name", text("color")),
        ("type", builtin("color", vec![])),
        ("axis", record(&[("name", text("scheme")), ("modes", texts(&["light", "dark"])), ("note", none())])),
        (
            "entries",
            list(vec![
                record(&[
                    ("name", text("primary")),
                    ("value", none()),
                    (
                        "modes",
                        list(vec![
                            record(&[("mode", text("light")), ("value", color("#0D99FF")), ("note", none())]),
                            record(&[("mode", text("dark")), ("value", color("#FFFFFF")), ("note", none())]),
                        ]),
                    ),
                    ("note", none()),
                    ("description", none()),
                    ("deprecated", none()),
                    ("extensions", record(&[])),
                ]),
                record(&[
                    ("name", text("ink")),
                    ("value", color("#000000")),
                    ("modes", none()),
                    ("note", note(&[], Some("text"), &[])),
                    ("description", none()),
                    ("deprecated", none()),
                    ("extensions", record(&[])),
                ]),
            ]),
        ),
        ("note", none()),
        ("file", none()),
        // The token fields follow the earlier ones (02 §8.10, §8.11).
        ("description", none()),
        ("deprecated", none()),
        ("extensions", record(&[])),
        ("groups", list(vec![])),
        ("scope", none()),
    ]);
    let sample = record(&[
        ("name", text("drafts")),
        (
            "options",
            record(&[("value", member(value("value", "[{ id: \"d1\", title: \"First\" }]"), none()))]),
        ),
        ("note", none()),
        ("file", none()),
    ]);
    let invoke = "invoke saveDraft(id: $id, title: $title)";
    let title = thing(
        "title",
        vec![],
        vec![
            ("input.value", member(value("input.value", "$title"), none())),
            ("input.type", member(sym("line"), none())),
            ("input.placeholder", member(text("Title"), none())),
            ("accessibility.label", member(text("Title"), none())),
        ],
        vec![],
    );
    let press = value("events.on.press", "[invoke saveDraft(id: $id, title: $title), focus @title]");
    let save = with(
        thing(
            "save",
            vec![("label", member(text("Save"), none()))],
            vec![
                ("events.on.press", member(press, line_note(&[], Some("one step for pointer and keyboard")))),
                ("structure.instance", member(sym("button"), none())),
            ],
            vec![],
        ),
        "note",
        note(&["saves and returns to the title"], None, &["more actions come here"]),
    );
    let when = "logic.when($title, changes)";
    let drafts = with(
        thing(
            "drafts",
            vec![],
            vec![
                ("layout.flow", member(sym("vertical"), none())),
                ("layout.distribution.gap", member(num(8.0), none())),
                (
                    "interaction.keyboard.shortcut(\"mod+s\")",
                    member(value("interaction.keyboard.shortcut(\"mod+s\")", invoke), none()),
                ),
                (
                    "state.local",
                    member(
                        value("state.local", "{ $id = \"d1\", $title = \"\" }"),
                        line_note(&[], Some("the open draft")),
                    ),
                ),
                (
                    when,
                    member(
                        value(when, &format!("debounce 500ms do {invoke}")),
                        line_note(&["autosave half a second after the last keystroke"], None),
                    ),
                ),
            ],
            vec![title, save],
        ),
        "file",
        record(&[("head", texts(&["The drafts screen.", "Autosaves while typing."])), ("tail", texts(&[]))]),
    );
    let button = thing(
        "button",
        vec![],
        vec![
            ("content.text.value", member(value("content.text.value", "$label"), none())),
            ("events.custom", member(value("events.custom", "[press]"), none())),
            ("structure.template", member(Value::Boolean(true), none())),
            ("structure.parameters", member(value("structure.parameters", "{ $label: text }"), none())),
            ("structure.example", member(value("structure.example", "{ label: \"OK\" }"), none())),
        ],
        vec![],
    );
    let drafts_file = field(&drafts, "file");
    let drafts = with(drafts, "file", none());
    let properties = field(&drafts, "properties");
    let properties = with(properties, "structure.screen", member(Value::Boolean(true), none()));
    let drafts = with(drafts, "properties", properties);
    let page = |name: &str, root: Value, file: Value| {
        record(&[
            ("name", text(name)),
            ("things", list(vec![root])),
            ("placements", record(&[])),
            ("note", none()),
            ("file", file),
            ("placements-note", none()),
        ])
    };
    record(&[
        ("language", num(1.0)),
        ("manifest", manifest),
        ("contract", contract),
        ("types", types),
        ("variables", record(&[("color", collection)])),
        ("pages", record(&[("drafts", page("drafts", drafts, drafts_file))])),
        ("templates", record(&[("button", button)])),
        ("samples", record(&[("drafts", sample)])),
        ("images", list(vec![])),
        ("vectors", list(vec![])),
        ("fonts", list(vec![])),
        ("dependencies", record(&[])),
        ("embedded", record(&[])),
    ])
}

/// 08 §1–§2: every node is a record with the fields 08 names, in its order,
/// and every value a plain value or an `expr` node; notes land where 01
/// §3.2 attaches them (the rows of 08 §4.7).
#[test]
fn a_document_value_has_the_fields_of_the_document_model() {
    let parsed = parse_package(&drafts_files());
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    let document = field(&parsed, "document");
    assert_same(&document, &drafts_document());
    // The rows of 08 §4.7, read through the value.
    let rows = [
        ("pages.drafts.file.head", texts(&["The drafts screen.", "Autosaves while typing."])),
        ("pages.drafts.things[0].children[1].arguments.label.value", text("Save")),
        ("pages.drafts.things[0].children[1].properties[\"structure.instance\"].value", sym("button")),
        ("pages.drafts.things[0].children[1].note.end", texts(&["more actions come here"])),
    ];
    for (path, expected) in rows {
        let got = eval(&[("d", document.clone())], &format!("$d.{path}")).unwrap();
        assert_eq!(got, expected, "{path}");
    }
    // A declaration value is an `expr` node whose entries `get` reads.
    let entries = eval(
        &[("d", document.clone())],
        "get($d.pages.drafts.things[0].properties[\"state.local\"].value, [\"entries\", 1, \"name\"])",
    );
    assert_eq!(entries, Ok(text("title")));
}

/// 08 §1.4 item 2, §3.2: properties are in canonical key order, whatever
/// order the file writes them in.
#[test]
fn properties_come_in_canonical_order() {
    let files = text_files(&[
        ("package.dsn", MANIFEST),
        (
            "screens/drafts.dsn",
            "thing drafts\n  state.local: { $a = 1 }\n  layout.flow: vertical\n  identity.id: \"x\"\n",
        ),
    ]);
    let document = field(&parse_package(&files), "document");
    let properties = eval(&[("d", document)], "$d.pages.drafts.things[0].properties").unwrap();
    assert_eq!(keys(&properties), ["identity.id", "layout.flow", "state.local", "structure.screen"]);
}

/// 08 §6.3: each document identity maps to the line its node starts on.
#[test]
fn the_line_map_names_every_node_of_the_drafts_package() {
    let files = drafts_files();
    let formatted = format_package(&field(&parse_package(&files), "document"));
    assert_eq!(field(&formatted, "files"), files, "the files are canonical");
    let lines = field(&formatted, "lines");
    check_lines(&files, &lines);
    let expected = [
        ("package.dsn#manifest", "package.dsn:4"),
        ("package.dsn#manifest/option:entry", "package.dsn:7"),
        ("contract.dsn#file", "contract.dsn:1"),
        ("contract.dsn#type:Draft", "contract.dsn:3"),
        ("contract.dsn#type:Draft/key", "contract.dsn:3"),
        ("contract.dsn#type:Draft/field:title", "contract.dsn:6"),
        ("contract.dsn#data:drafts", "contract.dsn:8"),
        ("contract.dsn#data:drafts/result", "contract.dsn:8"),
        ("contract.dsn#action:saveDraft/param:title", "contract.dsn:10"),
        ("contract.dsn#action:saveDraft/option:errors", "contract.dsn:11"),
        ("types.dsn#type:Size/alias", "types.dsn:1"),
        ("variables/color.dsn#color/type", "variables/color.dsn:1"),
        ("variables/color.dsn#color/axis", "variables/color.dsn:2"),
        ("variables/color.dsn#color/entry:primary/mode:dark", "variables/color.dsn:5"),
        ("variables/color.dsn#color/entry:ink", "variables/color.dsn:6"),
        ("samples/drafts.dsn#drafts/option:value", "samples/drafts.dsn:2"),
        ("pages/drafts.dsn#drafts", "pages/drafts.dsn:6"),
        ("pages/drafts.dsn#drafts@interaction.keyboard.shortcut(\"mod+s\")", "pages/drafts.dsn:9"),
        ("pages/drafts.dsn#drafts@state.local:$title", "pages/drafts.dsn:10"),
        ("pages/drafts.dsn#drafts@logic.when($title, changes)", "pages/drafts.dsn:12"),
        ("pages/drafts.dsn#drafts/save", "pages/drafts.dsn:22"),
        ("pages/drafts.dsn#drafts/save@label", "pages/drafts.dsn:23"),
        ("pages/drafts.dsn#drafts/save@events.on.press", "pages/drafts.dsn:24"),
        ("templates/button.dsn#button@events.custom:press", "templates/button.dsn:3"),
        ("templates/button.dsn#button@structure.parameters:$label", "templates/button.dsn:5"),
    ];
    for (identity, place) in expected {
        assert_eq!(field(&lines, identity), text(place), "{identity}");
    }
}

/// 08 §6.1: the manifest's sections and lines, and a broken declaration's
/// entries on their own lines.
#[test]
fn the_line_map_names_manifest_sections_and_broken_entries() {
    let manifest = "desen 1\n\npackage acme/ui\n  version: \"2.1.0\"\n  engine: \"1.2\"\n  uses\n    \
                    icons: \"acme/icons@1.3.0\"\n  renames\n    template chip -> tag\n    \
                    parameter button.$label -> button.$text\n";
    let screen = "page home\n\nthing home\n  state.local: {\n    $a = 1,\n    $b = 2,\n    $c = 3,\n    $d = 4,\n    $e = 5,\n  }\n";
    let files = text_files(&[("package.dsn", manifest), ("pages/home.dsn", screen)]);
    let formatted = format_package(&field(&parse_package(&files), "document"));
    assert_eq!(field(&formatted, "files"), files, "the files are canonical");
    let lines = field(&formatted, "lines");
    check_lines(&files, &lines);
    for (identity, place) in [
        ("package.dsn#manifest/uses", "package.dsn:6"),
        ("package.dsn#manifest/uses:icons", "package.dsn:7"),
        ("package.dsn#manifest/renames", "package.dsn:8"),
        ("package.dsn#manifest/renames:parameter:button.$label", "package.dsn:10"),
        ("pages/home.dsn#home@state.local", "pages/home.dsn:4"),
        ("pages/home.dsn#home@state.local:$a", "pages/home.dsn:5"),
        ("pages/home.dsn#home@state.local:$e", "pages/home.dsn:9"),
    ] {
        assert_eq!(field(&lines, identity), text(place), "{identity}");
    }
}

// ---- Files that do not parse ---------------------------------------------------------

/// 05 §15.9: a file that does not parse adds no declaration, is listed in
/// `unparsed` and reports its D0 errors; the other files still add theirs.
#[test]
fn a_file_that_does_not_parse_is_unparsed() {
    let latin = Value::File(FileRef::new("latin.dsn", "", b"thing latin\n  label: \"\xFF\"\n".to_vec()));
    let files = record(&[
        ("package.dsn", text(MANIFEST)),
        ("screens/bad.dsn", text("thing bad\n  layout.flow: [\n")),
        ("screens/drafts.dsn", text("thing drafts\n")),
        ("screens/latin.dsn", latin),
        ("screens/home.dsn", Value::File(FileRef::new("home.dsn", "", b"thing home\n".to_vec()))),
    ]);
    let parsed = parse_package(&files);
    assert_eq!(field(&parsed, "unparsed"), texts(&["screens/bad.dsn", "screens/latin.dsn"]));
    let diagnostics = field(&parsed, "diagnostics");
    let found: Vec<(Value, Value, Value)> = match &diagnostics {
        Value::List(items) => {
            items.iter().map(|d| (field(d, "code"), field(d, "file"), field(d, "severity"))).collect()
        }
        _ => panic!(),
    };
    assert_eq!(
        found,
        [
            (text("D0007"), text("screens/bad.dsn"), sym("error")),
            (text("D0010"), text("screens/latin.dsn"), sym("error")),
        ]
    );
    assert!(match &diagnostics {
        Value::List(items) => items.iter().all(|d| field(d, "line") != Value::None),
        _ => false,
    });
    // A `file` value for a `.dsn` path is read as UTF-8 (`home`).
    let document = field(&parsed, "document");
    assert_eq!(keys(&field(&document, "pages")), ["drafts", "home"]);
}

/// Without `package.dsn` the document keeps the other files' declarations;
/// its language and manifest are zero values (05 §2.3), which have no
/// normal form, so `format-package` writes nothing (08 §5.2).
#[test]
fn a_package_without_a_manifest_still_has_a_document() {
    let files = text_files(&[("screens/drafts.dsn", "thing drafts\n")]);
    let parsed = parse_package(&files);
    assert_eq!(field(&parsed, "unparsed"), list(vec![]));
    let diagnostics = field(&parsed, "diagnostics");
    let Value::List(diagnostics) = diagnostics else { panic!() };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(field(&diagnostics[0], "code"), text("D6007"));
    assert_eq!(field(&diagnostics[0], "file"), text("package.dsn"));
    assert_eq!(field(&diagnostics[0], "line"), Value::None);
    let document = field(&parsed, "document");
    assert_eq!(field(&document, "language"), num(0.0));
    assert_eq!(field(&field(&document, "manifest"), "owner"), text(""));
    assert_eq!(keys(&field(&document, "pages")), ["drafts"]);
    let empty = record(&[("files", record(&[])), ("lines", record(&[]))]);
    assert_eq!(format_package(&document), empty);
}

// ---- Assets and vendored folders ------------------------------------------------------

fn png(name: &str) -> FileRef {
    FileRef::new(name, "image/png", b"\x89PNG\r\n\x1a\nrest".to_vec())
}

/// 08 §1.2: assets are read from their paths and keep their `file` values;
/// a vendored folder keeps its exact files and gets its own document.
#[test]
fn assets_and_vendored_folders_come_back_as_given() {
    let logo = png("logo.png");
    let logo2x = png("logo@2x.png");
    let face = FileRef::new("400.ttf", "font/ttf", vec![0, 1, 0, 0]);
    let chip = "thing chip\n  structure.template: true\n";
    let files = record(&[
        ("assets/fonts/inter/400.ttf", Value::File(face.clone())),
        ("assets/images/logo.png", Value::File(logo.clone())),
        ("assets/images/logo@2x.png", Value::File(logo2x.clone())),
        ("embedded/acme/chat@1.0.0/package.dsn", text("desen 1\n\npackage acme/chat\n")),
        ("package.dsn", text(MANIFEST)),
        ("packages/ui/package.dsn", text("desen 1\n\npackage acme/ui\n")),
        ("packages/ui/templates/chip.dsn", text(chip)),
        ("pages/drafts.dsn", text("page drafts\n\nthing drafts\n  structure.screen: true\n")),
    ]);
    let parsed = parse_package(&files);
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    let document = field(&parsed, "document");
    let asset = |name: &str, variant: Option<&str>, format: &str, data: &FileRef| {
        record(&[
            ("name", text(name)),
            ("variant", variant.map_or(Value::None, text)),
            ("format", sym(format)),
            ("data", Value::File(data.clone())),
        ])
    };
    assert_same(
        &field(&document, "images"),
        &list(vec![asset("logo", None, "png", &logo), asset("logo", Some("2x"), "png", &logo2x)]),
    );
    assert_same(&field(&document, "fonts"), &list(vec![asset("inter", Some("400"), "ttf", &face)]));
    let ui = field(&field(&document, "dependencies"), "ui");
    assert_same(
        &field(&ui, "files"),
        &record(&[("package.dsn", text("desen 1\n\npackage acme/ui\n")), ("templates/chip.dsn", text(chip))]),
    );
    assert_eq!(keys(&field(&field(&ui, "document"), "templates")), ["chip"]);
    assert_eq!(keys(&field(&document, "embedded")), ["acme/chat@1.0.0"]);
    // Everything is written back as given: the same texts and the same files.
    let formatted = format_package(&document);
    assert_eq!(field(&formatted, "files"), files);
}

/// 02 §1–§2: a path outside the package's layout is D6001 and a name that
/// differs from another only in letter case D6005; the file is unparsed.
#[test]
fn assets_outside_the_layout_do_not_parse() {
    let files = record(&[
        ("assets/images/Logo.png", Value::File(png("Logo.png"))),
        ("assets/images/anim.gif", Value::File(FileRef::new("anim.gif", "", vec![1]))),
        ("assets/images/logo.png", Value::File(png("logo.png"))),
        ("assets/images/photo.jpeg", Value::File(FileRef::new("photo.jpeg", "", vec![1]))),
        ("assets/sounds/beep.wav", Value::File(FileRef::new("beep.wav", "", vec![1]))),
        ("package.dsn", text(MANIFEST)),
        ("packages/loose.dsn", text("thing loose\n")),
    ]);
    let parsed = parse_package(&files);
    let codes: Vec<(Value, Value)> = match field(&parsed, "diagnostics") {
        Value::List(items) => items.iter().map(|d| (field(d, "file"), field(d, "code"))).collect(),
        _ => panic!(),
    };
    assert_eq!(
        codes,
        [
            (text("assets/images/anim.gif"), text("D6001")),
            (text("assets/images/logo.png"), text("D6005")),
            (text("assets/images/photo.jpeg"), text("D6001")),
            (text("assets/sounds/beep.wav"), text("D6001")),
            (text("packages/loose.dsn"), text("D6001")),
        ]
    );
    assert_eq!(
        field(&parsed, "unparsed"),
        texts(&[
            "assets/images/anim.gif",
            "assets/images/logo.png",
            "assets/images/photo.jpeg",
            "assets/sounds/beep.wav",
            "packages/loose.dsn",
        ])
    );
    let images = field(&field(&parsed, "document"), "images");
    assert_eq!(eval(&[("i", images)], "count($i)"), Ok(num(1.0)), "only `Logo.png` is an image");
}

// ---- `format-package`'s refusals --------------------------------------------------------

/// 08 §5.2: a node without a normal form writes nothing; a value that is not
/// a `desen::Package` is R7006, as its cast would be.
#[test]
fn format_package_refuses_what_it_cannot_write() {
    let document = field(&parse_package(&drafts_files()), "document");
    let renamed =
        eval(&[("d", document.clone())], "put($d, [\"pages\", \"drafts\", \"name\"], \"Not a name\")")
            .unwrap();
    let empty = record(&[("files", record(&[])), ("lines", record(&[]))]);
    assert_eq!(format_package(&renamed), empty);
    let moved = eval(&[("d", document.clone())], "put($d, [\"pages\", \"other\"], $d.pages.drafts)").unwrap();
    assert_eq!(format_package(&moved), empty, "a key that is not its node's name");
    let half = eval(&[("d", document.clone())], "put($d, [\"language\"], 1.5)").unwrap();
    assert_eq!(format_package(&half), empty);
    assert_eq!(eval(&[], "format-package({ language: 1 })").unwrap_err().code, "R7006");
    let broken =
        eval(&[("d", document)], "put($d, [\"pages\", \"drafts\", \"things\", 0, \"children\"], 3)").unwrap();
    let error = eval(&[("d", broken)], "format-package($d)").unwrap_err();
    assert_eq!(error.code, "R7006");
    assert!(error.message.contains("document.pages.drafts.things[0].children"), "{}", error.message);
    assert_eq!(eval(&[], "parse-package({ \"package.dsn\": 1 })").unwrap_err().code, "R7006");
}

/// 05 §15.9 `check`: the diagnostics of every check this engine build
/// makes (docs/mvp-subset.md) and the computed required engine (09 §8.4).
/// The smallest app checks clean; a stale engine and an entry that names
/// no screen are reported where they are written.
#[test]
fn check_reports_the_diagnostics_and_the_required_engine() {
    let app = text_files(&[
        (
            "package.dsn",
            "desen 1\n\npackage acme/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        ),
        ("screens/home.dsn", "thing home\n"),
    ]);
    let checked = eval(&[("f", app)], "check(parse-package($f).document)").unwrap();
    assert_eq!(field(&checked, "diagnostics"), Value::list(Vec::new()));
    assert_eq!(field(&checked, "engine"), text("1.0"));
    let broken = text_files(&[
        (
            "package.dsn",
            "desen 1\n\npackage acme/app\n  version: \"0.0.0\"\n  engine: \"1.3\"\n  entry: away\n",
        ),
        ("screens/home.dsn", "thing home\n"),
    ]);
    let found = eval(
        &[("f", broken)],
        "map(check(parse-package($f).document).diagnostics, $d -> [$d.code, $d.file, $d.identity])",
    )
    .unwrap();
    let row = |code: &str, identity: &str| Value::list(vec![text(code), text("package.dsn"), text(identity)]);
    assert_eq!(
        found,
        Value::list(vec![
            row("D6101", "package.dsn#manifest/option:engine"),
            row("D6106", "package.dsn#manifest/option:entry"),
        ])
    );
    assert!(crate::eval::unimplemented_call("check", &[]).is_none());
    // An argument that does not fit its type is the call's own failure.
    assert_eq!(eval(&[], "check({})").unwrap_err().code, "R7006");
    let document =
        eval(&[("f", text_files(&[("screens/home.dsn", "thing home\n")]))], "parse-package($f).document");
    assert_eq!(
        eval(&[("d", document.unwrap())], "check($d, 1)").unwrap_err().code,
        "R7006",
        "bindings are a text"
    );
    assert_eq!(eval(&[], "expand({}, \"home\", {})").unwrap_err().code, "R7006");
}

/// 05 §15.9 `check`: a `bindings.json` text adds the deploy check's
/// diagnostics (04 §12); without one the D45 checks are skipped.
#[test]
fn check_with_bindings_adds_the_deploy_check() {
    let files = text_files(&[
        (
            "package.dsn",
            "desen 1\n\npackage acme/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        ),
        ("screens/home.dsn", "thing home\n"),
    ]);
    let codes = |bindings: &str| {
        eval(
            &[("f", files.clone())],
            &format!("map(check(parse-package($f).document, {bindings}).diagnostics, $d -> $d.code)"),
        )
        .unwrap()
    };
    assert_eq!(codes("none"), Value::list(Vec::new()));
    let Value::List(found) = codes("\"not json\"") else { panic!("a list") };
    assert!(
        !found.is_empty() && found.iter().all(|c| matches!(c, Value::Text(t) if t.starts_with("D45"))),
        "{found:?}"
    );
}

/// 05 §14.8 item 1: `check` steps once per 16 bytes of the canonical text
/// it checks.
#[test]
fn check_costs_the_canonical_bytes() {
    let manifest = "desen 1\n\npackage acme/drafts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
    let document = parse_package(&text_files(&[("package.dsn", manifest)]));
    let document = field(&document, "document");
    let mut env = FakeEnv::new().var("d", document);
    run_in(&mut env, "check($d)").unwrap();
    assert_eq!(env.steps, 2 + (manifest.len() as u64).div_ceil(16));
}

/// 05 §14.8 item 1: the call, its argument, and a step per 16 bytes read.
#[test]
fn parse_package_costs_its_bytes() {
    let manifest = "desen 1\n\npackage acme/drafts\n";
    let files = text_files(&[
        (".notes/todo.dsn", "not read"),
        ("package.dsn", manifest),
        ("screens/a.dsn", "thing a\n"),
    ]);
    let mut env = FakeEnv::new().var("files", files);
    run_in(&mut env, "parse-package($files)").unwrap();
    let bytes = (manifest.len() + "thing a\n".len()) as u64;
    assert_eq!(env.steps, 2 + bytes.div_ceil(16));
}

/// 05 §15.9: assets are `file` values; a text given for one is the file
/// of its UTF-8 bytes.
#[test]
fn a_text_given_for_an_asset_is_the_file_of_its_bytes() {
    let files = text_files(&[
        ("assets/vectors/dot.svg", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"/>"#),
        ("package.dsn", MANIFEST),
    ]);
    let dot = eval(&[("f", files)], "parse-package($f).document.vectors[0].data");
    let Ok(Value::File(dot)) = dot else { panic!("{dot:?}") };
    assert_eq!(
        (dot.name(), dot.mime_type(), dot.bytes()),
        (
            "dot.svg",
            "image/svg+xml",
            Some(&br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"/>"#[..])
        )
    );
}

#[test]
fn empty_and_multi_root_pages_survive_the_document_value_round_trip() {
    let files = text_files(&[
        ("package.dsn", "desen 1\n\npackage acme/study\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ("pages/empty.dsn", "page empty\n"),
        (
            "pages/work.dsn",
            "page work\n  placements: { home: { x: 40, y: 80 }, study: { x: -20, y: 400 } }\n\nthing home\n  structure.screen: true\n\nthing study\n  content.text.value: \"Work in progress\"\n",
        ),
    ]);
    let parsed = parse_package(&files);
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    let document = field(&parsed, "document");
    assert!(!keys(&document).iter().any(|name| name == "screens"));
    assert_eq!(field(&document, "templates"), record(&[]));
    let pages = field(&document, "pages");
    assert_eq!(field(&field(&pages, "empty"), "things"), list(vec![]));
    let work = field(&pages, "work");
    assert_eq!(
        eval(&[("p", work.clone())], "map($p.things, $thing -> $thing.name)"),
        Ok(texts(&["home", "study"]))
    );
    assert_eq!(field(&field(&field(&work, "placements"), "study"), "x"), num(-20.0));
    let formatted = format_package(&document);
    assert_eq!(field(&formatted, "files"), files);
    assert_same(&field(&parse_package(&field(&formatted, "files")), "document"), &document);
}

#[test]
fn template_values_keep_their_source_and_file_comments_beside_same_named_pages() {
    let template = "// Reusable composition.\n\nthing card\n  structure.template: true\n\n  thing label\n    content.text.value: \"Card\"\n\n// Definition tail.\n";
    let files = text_files(&[
        ("package.dsn", "desen 1\n\npackage acme/study\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ("pages/card.dsn", "page card\n\nthing card\n"),
        ("templates/card.dsn", template),
    ]);
    let parsed = parse_package(&files);
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    let document = field(&parsed, "document");
    assert_eq!(keys(&field(&document, "pages")), ["card"]);
    let definition = field(&field(&document, "templates"), "card");
    assert_eq!(field(&definition, "name"), text("card"));
    assert_eq!(field(&field(&definition, "file"), "head"), texts(&["Reusable composition."]));
    assert_eq!(field(&field(&definition, "file"), "tail"), texts(&["Definition tail."]));
    let formatted = format_package(&document);
    assert_eq!(field(&formatted, "files"), files);
    assert_eq!(
        field(&field(&formatted, "lines"), "templates/card.dsn#card/label"),
        text("templates/card.dsn:6")
    );
    assert_same(&field(&parse_package(&field(&formatted, "files")), "document"), &document);
}

#[test]
fn document_check_tracks_changed_vendored_axes() {
    let make = |axis: &str| {
        text_files(&[
            (
                "package.dsn",
                "desen 1\n\npackage acme/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@0.1.0\"\n",
            ),
            (
                "pages/home.dsn",
                "page home\nthing home\n  structure.screen: true\n  state.mode: { density: wide }\n",
            ),
            (
                "packages/ui/package.dsn",
                "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
            ),
            (
                "packages/ui/variables/tone.dsn",
                &format!(
                    "variables tone: number\n  mode {axis}: compact | wide\n  base\n    compact: 4\n    wide: 8\n"
                ),
            ),
        ])
    };
    let codes = |files| {
        eval(&[("f", files)], "map(check(parse-package($f).document).diagnostics, $d -> $d.code)").unwrap()
    };
    assert_eq!(codes(make("density")), Value::list(Vec::new()));
    assert_eq!(codes(make("brand")), Value::list(vec![text("D2207")]));
    assert_eq!(codes(make("density")), Value::list(Vec::new()));
}

const A3_MERGE_MANIFEST: &str = "desen 1\n\npackage acme/merge\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";

fn a3_merge_doc(label: &str) -> Value {
    let page = format!("page home\n\nthing home\n  content.text.value: \"{label}\"\n");
    field(
        &parse_package(&text_files(&[("package.dsn", A3_MERGE_MANIFEST), ("pages/home.dsn", &page)])),
        "document",
    )
}

#[test]
fn a3_merge_package_is_in_the_native_catalog_and_has_a_structural_result_type() {
    let entry = crate::schema::function("merge-package");
    assert!(entry.is_some(), "merge-package must be discoverable through the native function catalog");
    let entry = entry.unwrap();
    let signature = entry.ty.unwrap();
    let signatures = crate::check::sig::signatures(signature).expect("native signature must parse");
    assert_eq!(signatures.len(), 1);
    assert_eq!(
        signatures[0].params.iter().map(|p| &*p.name).collect::<Vec<_>>(),
        ["base", "ours", "theirs", "resolutions"]
    );
    assert!(
        signature.contains("document: desen::Package?") && signature.contains("conflicts: list<"),
        "{signature}"
    );
    let good =
        crate::check::check_value("geometry.size.width", "count(merge-package($b, $o, $t, {}).conflicts)");
    assert!(!good.has_errors(), "{:?}", good.diagnostics);
    let wrong = crate::check::check_value("geometry.size.width", "merge-package($b, $o, $t, {}).document");
    assert!(wrong.diagnostics.iter().any(|d| d.code == "D2406"), "{:?}", wrong.diagnostics);
    assert!(!wrong.diagnostics.iter().any(|d| d.code == "D2602"));
}

#[test]
fn a3_merge_package_merges_source_and_uses_the_same_required_engine_as_check() {
    let base = a3_merge_doc("Base");
    let ours = a3_merge_doc("Agent");
    let page = "page home\n\nthing home\n  content.text.value: \"Base\"\n  geometry.size.width: 20\n";
    let stale = A3_MERGE_MANIFEST.replace("engine: \"1.0\"", "engine: \"1.8\"");
    let theirs =
        field(&parse_package(&text_files(&[("package.dsn", &stale), ("pages/home.dsn", page)])), "document");
    let merged = eval(&[("b", base), ("o", ours.clone()), ("t", theirs)], "merge-package($b, $o, $t, {})");
    assert!(merged.is_ok(), "{merged:?}");
    let merged = merged.unwrap();
    assert_eq!(field(&merged, "conflicts"), list(Vec::new()));
    let document = field(&merged, "document");
    assert!(!document.is_none());
    let files = field(&format_package(&document), "files");
    let page = String::from_utf8(bytes(&field(&files, "pages/home.dsn")).to_vec()).unwrap();
    assert!(page.contains("\"Agent\"") && page.contains("geometry.size.width: 20"), "{page}");
    let checked = eval(&[("d", document)], "check($d)").unwrap();
    assert_eq!(field(&checked, "engine"), text("1.0"));
    let manifest = String::from_utf8(bytes(&field(&files, "package.dsn")).to_vec()).unwrap();
    assert!(manifest.contains("engine: \"1.0\""), "{manifest}");
    let original = field(&format_package(&ours), "files");
    assert!(
        !String::from_utf8_lossy(bytes(&field(&original, "pages/home.dsn"))).contains("geometry.size.width")
    );
}

#[test]
fn a3_merge_package_never_exposes_a_provisional_document_until_choices_are_complete() {
    let vars = [("b", a3_merge_doc("Base")), ("o", a3_merge_doc("Agent")), ("t", a3_merge_doc("Human"))];
    let preview = eval(&vars, "merge-package($b, $o, $t, {})");
    assert!(preview.is_ok(), "{preview:?}");
    let preview = preview.unwrap();
    assert!(field(&preview, "document").is_none());
    let Value::List(conflicts) = field(&preview, "conflicts") else { panic!("not a conflict list") };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(field(&conflicts[0], "identity"), text("pages/home.dsn#home@content.text.value"));
    let resolved =
        eval(&vars, "merge-package($b, $o, $t, { \"pages/home.dsn#home@content.text.value\": theirs })")
            .unwrap();
    assert!(!field(&resolved, "document").is_none());
    assert_eq!(field(&resolved, "conflicts"), list(Vec::new()));
    let files = field(&format_package(&field(&resolved, "document")), "files");
    assert!(String::from_utf8_lossy(bytes(&field(&files, "pages/home.dsn"))).contains("\"Human\""));
}

#[test]
fn a3_merge_package_refuses_unknown_resolution_identities_and_values() {
    let vars = [("b", a3_merge_doc("Base")), ("o", a3_merge_doc("Agent")), ("t", a3_merge_doc("Human"))];
    for source in [
        "merge-package($b, $o, $t, { missing: ours })",
        "merge-package($b, $o, $t, { \"pages/home.dsn#home@content.text.value\": \"theirs\" })",
    ] {
        let failure = eval(&vars, source).unwrap_err();
        assert_eq!(failure.code, "R7006", "{source}: {failure:?}");
    }
}

#[test]
fn a3_merge_package_uses_real_file_bytes_for_budget_and_cache_warmth_does_not_reduce_them() {
    let stale = A3_MERGE_MANIFEST.replace("1.0", "1.1234");
    let document = field(
        &parse_package(&text_files(&[
            ("package.dsn", &stale),
            ("pages/home.dsn", "page home\n\nthing home\n  content.text.value: \"A\"\n"),
            (
                "assets/vectors/dot.svg",
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><path d="M0 0L1 1"/></svg>"#,
            ),
        ])),
        "document",
    );
    let files = field(&format_package(&document), "files");
    let Value::Record(files) = files else { panic!("not files") };
    let bytes = files.iter().map(|(_, value)| bytes(value).len() as u64).sum::<u64>();
    let mut env =
        FakeEnv::new().var("b", document.clone()).var("o", document.clone()).var("t", document.clone());
    // A call and this list each have one VM node and the same arguments.
    run_in(&mut env, "[$b, $o, $t, {}]").unwrap();
    let syntax_steps = env.steps;
    // Real input has a wider stale minor; the produced source has the
    // actual schema-derived 1.0 requirement. Charge both exact widths.
    let produced_bytes = bytes - ("1.1234".len() - "1.0".len()) as u64;
    let normalized = field(
        &parse_package(&text_files(&[
            ("package.dsn", A3_MERGE_MANIFEST),
            ("pages/home.dsn", "page home\n\nthing home\n  content.text.value: \"A\"\n"),
            (
                "assets/vectors/dot.svg",
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><path d="M0 0L1 1"/></svg>"#,
            ),
        ])),
        "document",
    );
    let checked = eval(&[("d", normalized.clone())], "check($d)").unwrap();
    let expected_result = record(&[
        ("document", normalized),
        ("conflicts", list(Vec::new())),
        ("diagnostics", field(&checked, "diagnostics")),
    ]);
    // Independent oracle uses the existing native expr->field producer,
    // never the new work helper or the merge implementation.
    let normalized_document = field(&expected_result, "document");
    let normalized_files = field(&format_package(&normalized_document), "files");
    let Value::Record(normalized_files) = normalized_files else { panic!("not files") };
    let manifest_bytes = self::bytes(normalized_files.get("package.dsn").unwrap()).len() as u64;
    let identity_bytes = normalized_files
        .iter()
        .filter(|(p, _)| p.ends_with(".dsn") && !p.starts_with("packages/") && !p.starts_with("embedded/"))
        .map(|(_, v)| self::bytes(v).len() as u64)
        .sum::<u64>();
    // Real source work also includes each stale manifest's normalized
    // comparison form and the three native identity-scan source versions.
    let source_bytes = 3 * bytes + 3 * manifest_bytes + 3 * identity_bytes + produced_bytes;
    let expected = syntax_steps
        + 3 * a3_logical_value_work(&document)
        + a3_logical_value_work(&expected_result)
        + source_bytes.div_ceil(16);
    for _ in 0..2 {
        env.steps = 0;
        let merged = run_in(&mut env, "merge-package($b, $o, $t, {})");
        assert!(merged.is_ok(), "{merged:?}");
        assert_eq!(env.steps, expected, "three real inputs plus their produced candidate");
    }
    env.steps = 0;
    env.budget = expected - 1;
    let failure = run_in(&mut env, "merge-package($b, $o, $t, {})").unwrap_err();
    assert_eq!(failure.code, "R7201");
}

#[test]
fn a3_merge_package_preserves_native_document_type_errors() {
    let vars = [("o", a3_merge_doc("Agent")), ("t", a3_merge_doc("Human"))];
    let failure = eval(&vars, "merge-package(none, $o, $t, {})").unwrap_err();
    assert_eq!(failure.code, "R7006", "{failure:?}");
}

/// Native canonical field costs for these bounded oracle fixtures. Node
/// metadata comes from the pre-existing public node_fields producer.
fn a3_logical_value_work(value: &Value) -> u64 {
    match value {
        Value::Text(t) | Value::Symbol(t) | Value::Path(t) => (t.chars().count() as u64).div_ceil(16),
        Value::List(v) => v.len() as u64 + v.iter().map(a3_logical_value_work).sum::<u64>(),
        Value::Record(v) => {
            v.len() as u64
                + v.iter()
                    .map(|(k, v)| (k.chars().count() as u64).div_ceil(16) + a3_logical_value_work(v))
                    .sum::<u64>()
        }
        Value::Expr(node) => a3_logical_value_work(&Value::record(crate::eval::node_map::node_fields(node))),
        _ => 0,
    }
}

#[test]
fn a3_merge_package_stops_on_the_live_budget_before_source_conversion_or_printing() {
    let document = a3_merge_doc("Budget");
    let mut env = FakeEnv::new().var("b", document.clone()).var("o", document.clone()).var("t", document);
    run_in(&mut env, "[$b, $o, $t, {}]").unwrap();
    let syntax_steps = env.steps;
    env.steps = 0;
    env.budget = syntax_steps + 1;
    crate::syntax::printer::FILE_PRINTS.with(|n| n.set(0));
    let failure = run_in(&mut env, "merge-package($b, $o, $t, {})").unwrap_err();
    assert_eq!(failure.code, "R7201");
    assert_eq!(
        crate::syntax::printer::FILE_PRINTS.with(|n| n.get()),
        0,
        "the old late-only charge completes source printing before consulting the live VM"
    );
}

#[test]
fn a3_merge_package_type_body_conversion_is_one_resolvable_owner_conflict() {
    let make = |types: &str| {
        field(
            &parse_package(&text_files(&[("package.dsn", A3_MERGE_MANIFEST), ("types.dsn", types)])),
            "document",
        )
    };
    let base = "type T = number\n\ntype Other\n  keep: number\n";
    let ours = "type T\n  a: number\n\ntype Other\n  keep: number\n  x: text\n";
    let theirs = "type T = text\n\ntype Other\n  keep: number\n  y: boolean\n";
    let vars = [("b", make(base)), ("o", make(ours)), ("t", make(theirs))];
    let preview = eval(&vars, "merge-package($b, $o, $t, {})").unwrap();
    let Value::List(conflicts) = field(&preview, "conflicts") else { panic!("not conflicts") };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(field(&conflicts[0], "identity"), text("types.dsn#type:T"));
    for side in ["ours", "theirs"] {
        let result =
            eval(&vars, &format!("merge-package($b, $o, $t, {{ \"types.dsn#type:T\": {side} }})")).unwrap();
        assert_eq!(field(&result, "conflicts"), list(Vec::new()));
        let document = field(&result, "document");
        assert!(!document.is_none(), "{side} must complete without a new whole-file conflict");
        let files = field(&format_package(&document), "files");
        let source = String::from_utf8_lossy(bytes(&field(&files, "types.dsn"))).into_owned();
        assert!(source.contains("x: text") && source.contains("y: boolean"), "{source}");
        if side == "ours" {
            assert!(source.contains("a: number") && !source.contains("type T ="), "{source}");
        } else {
            assert!(source.contains("type T = text") && !source.contains("a: number"), "{source}");
        }
    }
}

#[test]
fn a3_merge_package_uses_the_native_value_limit_error_before_document_conversion() {
    // 257 actual nested lists are small; no over-million collection or huge
    // metadata fixture is constructed to exercise the generic preflight.
    let mut too_deep = Value::None;
    for _ in 0..=crate::eval::limits::VALUE_NESTING {
        too_deep = list(vec![too_deep]);
    }
    let valid = a3_merge_doc("Limits");
    let failure =
        eval(&[("b", too_deep), ("o", valid.clone()), ("t", valid)], "merge-package($b, $o, $t, {})")
            .unwrap_err();
    assert_eq!(failure.code, "R7008");
}

#[test]
fn a3_merge_package_alias_key_race_stays_at_the_type_owner_in_either_direction() {
    let make = |types: &str| {
        field(
            &parse_package(&text_files(&[("package.dsn", A3_MERGE_MANIFEST), ("types.dsn", types)])),
            "document",
        )
    };
    let base = "type T\n  id: text\n\ntype Other\n  keep: number\n";
    let alias = "type T = text\n\ntype Other\n  keep: number\n  x: text\n";
    let keyed = "type T key id\n  id: text\n\ntype Other\n  keep: number\n  y: boolean\n";
    for (ours, theirs, ours_is_alias) in [(alias, keyed, true), (keyed, alias, false)] {
        let vars = [("b", make(base)), ("o", make(ours)), ("t", make(theirs))];
        let preview = eval(&vars, "merge-package($b, $o, $t, {})").unwrap();
        assert!(field(&preview, "document").is_none());
        let Value::List(conflicts) = field(&preview, "conflicts") else { panic!("not conflicts") };
        assert_eq!(conflicts.len(), 1, "a representation race must not widen to the file");
        assert_eq!(field(&conflicts[0], "identity"), text("types.dsn#type:T"));
        assert_eq!(field(&conflicts[0], "reason"), Value::symbol("content"));
        for side in ["ours", "theirs"] {
            let result =
                eval(&vars, &format!("merge-package($b, $o, $t, {{ \"types.dsn#type:T\": {side} }})"))
                    .unwrap();
            assert_eq!(field(&result, "conflicts"), list(Vec::new()));
            let document = field(&result, "document");
            assert!(!document.is_none(), "{side}: a complete representation must be selectable");
            let files = field(&format_package(&document), "files");
            let source = String::from_utf8_lossy(bytes(&field(&files, "types.dsn"))).into_owned();
            let (native, diagnostics) = crate::syntax::parse_file("types.dsn", source.as_bytes());
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:?}");
            let native = native.unwrap();
            assert_eq!(crate::syntax::printer::format_file(&native).as_deref(), Some(source.as_str()));
            let crate::syntax::document::File::Types(types) = native else { panic!("not types") };
            let selected = types.types.iter().find(|decl| decl.name == "T").unwrap();
            let expect_alias = if side == "ours" { ours_is_alias } else { !ours_is_alias };
            if expect_alias {
                assert!(selected.alias.is_some() && selected.key.is_none() && selected.fields.is_empty());
                assert!(source.contains("type T = text"), "{source}");
            } else {
                assert!(selected.alias.is_none());
                assert_eq!(selected.key.as_deref(), Some("id"));
                assert_eq!(selected.fields.len(), 1);
                assert_eq!(selected.fields[0].name, "id");
            }
            let other = types.types.iter().find(|decl| decl.name == "Other").unwrap();
            for name in ["keep", "x", "y"] {
                assert_eq!(
                    other.fields.iter().filter(|f| f.name == name).count(),
                    1,
                    "both independent changes must survive either owner selection: {source}"
                );
            }
        }
    }
}

#[test]
fn a3_merge_package_keeps_the_authored_axis_order_for_disjoint_mode_edits() {
    let base = "variables size: number\n  mode theme: light | dark\n  space\n    light: 1\n    dark: 2\n";
    let light = base.replace("light: 1", "light: 10");
    let dark = base.replace("dark: 2", "dark: 20");
    let make = |source: &str| {
        let (package, diagnostics) = crate::check::check_files(&[
            ("package.dsn".to_string(), A3_MERGE_MANIFEST.as_bytes().to_vec()),
            ("variables/size.dsn".to_string(), source.as_bytes().to_vec()),
        ]);
        assert!(package.is_some());
        assert!(!diagnostics.iter().any(|d| d.severity == crate::diag::Severity::Error), "{diagnostics:?}");
        field(
            &parse_package(&text_files(&[
                ("package.dsn", A3_MERGE_MANIFEST),
                ("variables/size.dsn", source),
            ])),
            "document",
        )
    };
    let base = make(base);
    let light = make(&light);
    let dark = make(&dark);
    for (ours, theirs) in [(light.clone(), dark.clone()), (dark, light)] {
        let result =
            eval(&[("b", base.clone()), ("o", ours), ("t", theirs)], "merge-package($b, $o, $t, {})")
                .unwrap();
        assert_eq!(field(&result, "conflicts"), list(Vec::new()));
        let document = field(&result, "document");
        assert!(!document.is_none());
        let files = field(&format_package(&document), "files");
        let source = String::from_utf8_lossy(bytes(&field(&files, "variables/size.dsn"))).into_owned();
        let (package, diagnostics) = crate::check::check_files(&[
            ("package.dsn".to_string(), A3_MERGE_MANIFEST.as_bytes().to_vec()),
            ("variables/size.dsn".to_string(), source.as_bytes().to_vec()),
        ]);
        assert!(!diagnostics.iter().any(|d| d.code == "D2205"), "{source}\n{diagnostics:?}");
        let package = package.unwrap();
        let collection = &package.variables["size"];
        assert_eq!(collection.axis.as_ref().unwrap().modes, ["light", "dark"]);
        let modes = collection.entries[0].modes.as_ref().unwrap();
        assert_eq!(modes.iter().map(|m| m.mode.as_str()).collect::<Vec<_>>(), ["light", "dark"]);
        assert_eq!(modes[0].value, Value::Number(10.0));
        assert_eq!(modes[1].value, Value::Number(20.0));
    }
}

#[test]
fn a3_merge_package_spends_the_live_budget_inside_the_first_duplicate_identity_scan() {
    let document = a3_merge_doc("Guard");
    let files = field(&format_package(&document), "files");
    let Value::Record(files) = files else { panic!("not files") };
    let input_bytes = files.iter().map(|(_, v)| bytes(v).len() as u64).sum::<u64>();
    let input_file_count = files
        .iter()
        .filter(|(p, _)| p.ends_with(".dsn") && !p.starts_with("packages/") && !p.starts_with("embedded/"))
        .count();
    let empty_result = record(&[
        ("document", Value::None),
        ("conflicts", list(Vec::new())),
        ("diagnostics", list(Vec::new())),
    ]);
    let mut env =
        FakeEnv::new().var("b", document.clone()).var("o", document.clone()).var("t", document.clone());
    run_in(&mut env, "[$b, $o, $t, {}]").unwrap();
    let syntax_steps = env.steps;
    env.steps = 0;
    // Afford all actual input ValueWork and canonical input files, but no
    // complete next identity-scan source. No product constant is changed.
    env.budget = syntax_steps
        + 3 * a3_logical_value_work(&document)
        + a3_logical_value_work(&empty_result)
        + (3 * input_bytes).div_ceil(16);
    crate::syntax::printer::FILE_PRINTS.with(|n| n.set(0));
    let failure = run_in(&mut env, "merge-package($b, $o, $t, {})").unwrap_err();
    assert_eq!(failure.code, "R7201");
    assert_eq!(
        crate::syntax::printer::FILE_PRINTS.with(|n| n.get()),
        3 * input_file_count + 1,
        "the first guard source must stop; unmetered scans run all three versions before the later failure"
    );
}
