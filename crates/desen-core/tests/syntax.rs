//! Parser, note attachment, normal form and printer tests (spec 01, 08 §1–§5).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::diag::Diagnostic;
use desen_core::syntax::document::Content;
use desen_core::syntax::document::{File, LineNote, Note, Thing};
use desen_core::syntax::node::{BinaryOp, MatchSubject, NameOrHole, Node, UnaryOp};
use desen_core::syntax::{
    format_file, format_value, parse_expr, parse_file, parse_folder, parse_key, parse_package, parse_value,
    read_folder,
};
use desen_core::value::{Color, Value};

const SCREEN: &str = "screens/a.dsn";

fn parse(path: &str, src: &str) -> File {
    let (file, diagnostics) = parse_file(path, src.as_bytes());
    file.unwrap_or_else(|| panic!("{src:?} does not parse: {diagnostics:#?}"))
}

fn fmt(path: &str, src: &str) -> String {
    format_file(&parse(path, src)).unwrap_or_else(|| panic!("{src:?} has no canonical text"))
}

/// Asserts that `src` is canonical and round-trips.
fn canonical(path: &str, src: &str) {
    let file = parse(path, src);
    let printed = format_file(&file).unwrap();
    assert_eq!(printed, src);
    assert_eq!(parse(path, &printed), file);
}

fn error(path: &str, src: &str) -> Diagnostic {
    let (file, diagnostics) = parse_file(path, src.as_bytes());
    assert!(file.is_none(), "{src:?} parsed");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    diagnostics.into_iter().next().unwrap()
}

fn code(path: &str, src: &str) -> &'static str {
    error(path, src).code
}

/// The code of a line `x.y: {src}` in a screen.
fn value_code(src: &str) -> &'static str {
    code(SCREEN, &format!("thing a\n  x.y: {src}\n"))
}

fn at(d: &Diagnostic) -> (u32, u32, u32, u32) {
    let l = d.location.unwrap();
    (l.line, l.column, l.end_line, l.end_column)
}

fn root(file: &File) -> &Thing {
    let File::Thing(tree) = file else { panic!("not a thing file") };
    tree.root().unwrap()
}

/// The value of property `key` of the root of a one-thing screen.
fn prop(src: &str, key: &str) -> Value {
    root(&parse(SCREEN, src)).property(key).unwrap_or_else(|| panic!("no {key}")).value.clone()
}

fn value(src: &str) -> Value {
    prop(&format!("thing a\n  x.y: {src}\n"), "x.y")
}

fn node(v: &Value) -> &Node {
    v.as_node().unwrap_or_else(|| panic!("{v:?} is plain"))
}

/// The canonical text of a property value written as `src`.
fn one_line(src: &str) -> String {
    let text = fmt(SCREEN, &format!("thing a\n  x.y: {src}\n"));
    text.strip_prefix("thing a\n  x.y: ").unwrap().strip_suffix('\n').unwrap().to_string()
}

// ---- Files and grammars (01 §6.2, 02 §3) -----------------------------------------

#[test]
fn every_file_kind_parses() {
    canonical(
        "package.dsn",
        "desen 1\n\npackage acme/drafts\n  version: \"1.2.0\"\n  engine: \"1.0\"\n  entry: drafts\n  uses\n    ui: \"acme/ui@2.1.0\"\n",
    );
    canonical(
        "contract.dsn",
        "type Draft key id\n  id: text\n  title: text\n\ndata drafts(): list<Draft>\n\naction saveDraft(id: text, title: text): Draft\n  errors: [conflict]\n",
    );
    canonical("types.dsn", "type Size = sm | md | lg\n");
    canonical(
        "variables/color.dsn",
        "variables color: color\n  mode scheme: light | dark\n  background\n    light: #FFFFFF\n    dark: #1E1E1E\n  primary: #0D99FF\n  surface: var(color.background)\n",
    );
    canonical(
        "samples/drafts.dsn",
        "sample drafts\n  value: [{ id: \"d1\", title: \"Welcome\" }, { id: \"d2\", title: \"Notes\" }]\n  delay: 300ms\n",
    );
    canonical("templates/button.dsn", "thing button\n  structure.template: true\n");
}

#[test]
fn file_level_errors() {
    assert_eq!(code(SCREEN, ""), "D6006");
    assert_eq!(code(SCREEN, "// only a comment\n"), "D6006");
    assert_eq!(code("contract.dsn", "\n"), "D6006");
    assert_eq!(code(SCREEN, "type X = text\n"), "D6002");
    assert_eq!(code(SCREEN, "thing a\nthing b\n"), "D6002");
    assert_eq!(code("types.dsn", "data x(): text\n"), "D6002");
    assert_eq!(code("contract.dsn", "thing a\n"), "D6002");
    assert_eq!(code("samples/a.dsn", "sample a\nsample b\n"), "D6002");
    assert_eq!(code(SCREEN, "x.y: 1\n"), "D0105");
    assert_eq!(code(SCREEN, "desen 1\n"), "D0114");
    let d = error("screens/b.dsn", "thing a\n");
    assert_eq!(d.code, "D6004");
    assert_eq!(d.fixes[0].edits[0].name.as_deref(), Some("screens/a.dsn"));
    assert_eq!(parse_file("screens/a/b.dsn", b"thing b\n").1[0].code, "D6001");
    assert_eq!(parse_file("other/a.dsn", b"thing a\n").1[0].code, "D6001");
}

#[test]
fn header_mini_reader() {
    assert_eq!(code("package.dsn", "desen 1"), "D0114");
    assert_eq!(code("package.dsn", "// c\ndesen 1\n\npackage a/b\n"), "D0114");
    assert_eq!(code("package.dsn", "desen 1 // c\n\npackage a/b\n"), "D0114");
    assert_eq!(code("package.dsn", "desen 01\n\npackage a/b\n"), "D0114");
    assert_eq!(code("package.dsn", "desen  1\n\npackage a/b\n"), "D0114");
    assert_eq!(code("package.dsn", "desen 1\n\ndesen 1\n"), "D0114");
    assert_eq!(code("package.dsn", "desen 2\n\npackage a/b\n"), "D6009");
    assert_eq!(code("package.dsn", "\u{FEFF}desen 1\n\npackage a/b\n"), "D0010");
    // CRLF line ends read like LF; the printer writes LF.
    assert_eq!(fmt("package.dsn", "desen 1\r\n\r\npackage a/b\r\n"), "desen 1\n\npackage a/b\n");
}

#[test]
fn manifest_rules() {
    assert_eq!(code("package.dsn", "desen 1\n\npackage Acme/x\n"), "D6103");
    assert_eq!(code("package.dsn", "desen 1\n\npackage acme\n"), "D6103");
    assert_eq!(code("package.dsn", "desen 1\n\npackage\n"), "D6103");
    let long = "a".repeat(65);
    assert_eq!(code("package.dsn", &format!("desen 1\n\npackage {long}/x\n")), "D6103");
    assert_eq!(code("package.dsn", "desen 1\n\npackage a/b\n  overrides\n"), "D6102");
    assert_eq!(code("package.dsn", "desen 1\n\npackage a/b\n  version: \"1\"\n  version: \"2\"\n"), "D6102");
    assert_eq!(code("package.dsn", "desen 1\n\npackage a/b\n  version: \"{x}\"\n"), "D0111");
    assert_eq!(
        code("package.dsn", "desen 1\n\npackage a/b\n  uses\n    ui: \"x\"\n    ui: \"y\"\n"),
        "D0106"
    );
    // Items and uses entries are sorted; an empty section disappears.
    assert_eq!(
        fmt(
            "package.dsn",
            "desen 1\n\npackage a/b\n  uses\n    z: \"a/z@1.0.0\"\n    b: \"a/b@1.0.0\"\n  entry: home\n  engine: \"1.0\"\n  version: \"0.0.0\"\n  renames\n",
        ),
        "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    b: \"a/b@1.0.0\"\n    z: \"a/z@1.0.0\"\n"
    );
    canonical(
        "package.dsn",
        "desen 1\n\npackage acme/ui\n  version: \"2.1.0\"\n  engine: \"1.2\"\n  renames\n    template chip -> tag\n    parameter button.$label -> button.$text\n    event menu.select -> menu.choose\n",
    );
    // A package name may start with a digit (01 §6.3 item 1).
    canonical("package.dsn", "desen 1\n\npackage 3d-tools/x\n");
}

// ---- Lines and bodies (01 §7.2–§7.3) ------------------------------------------------

#[test]
fn thing_body_lines() {
    let file = parse(SCREEN, "thing a\n  thing: 1\n  on: 2\n  x.y: 3\n  thing if\n");
    let thing = root(&file);
    assert_eq!(thing.arguments.keys().collect::<Vec<_>>(), ["on", "thing"]);
    assert_eq!(thing.children.len(), 1);
    assert_eq!(code(SCREEN, "thing a\n  $x: 1\n"), "D0105");
    assert_eq!(code(SCREEN, "thing a\n  if $x\n"), "D0105");
    assert_eq!(code(SCREEN, "thing a\n  on press\n"), "D0105");
    assert_eq!(code(SCREEN, "thing a\n  x.y\n"), "D0103");
    assert_eq!(code(SCREEN, "thing a\n  x.y 1\n"), "D0103");
    assert_eq!(code(SCREEN, "thing a\n  label 1\n"), "D0103");
    assert_eq!(code(SCREEN, "thing a\n  x.y: 1\n    z.w: 2\n"), "D0119");
    assert_eq!(code(SCREEN, "thing a\n  x .y: 1\n"), "D0102");
    assert_eq!(code("types.dsn", "type A = text\n  x: text\n"), "D0119");
    assert_eq!(code("types.dsn", "type A\n  x.y: text\n"), "D0105");
    assert_eq!(code("variables/c.dsn", "variables c: color\n  red: #F00\n  mode s: a | b\n"), "D0105");
    assert_eq!(code("variables/c.dsn", "variables c: color\n  red: #F00\n  red: #0F0\n"), "D0106");
}

#[test]
fn thing_head_and_template_fixes() {
    let d = error(SCREEN, "thing a: ui::button\n  x.y: 1\n");
    assert_eq!(d.code, "D0102");
    assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some("\n  structure.instance: ui::button"));
    let d = error(SCREEN, "template a\n");
    assert_eq!(d.code, "D0105");
    assert_eq!(d.fixes[0].edits.len(), 2);
}

#[test]
fn duplicate_keys() {
    let d = error(SCREEN, "thing a\n  x.y: 1\n  x.y: 2\n");
    assert_eq!(d.code, "D0106");
    assert_eq!(at(&d), (3, 3, 3, 4));
    assert_eq!(d.related[0].location.map(|l| l.line), Some(2));
    assert_eq!(
        d.fixes[0].edits[0].location.map(|l| (l.line, l.column, l.end_line, l.end_column)),
        Some((3, 1, 4, 1))
    );
    // Canonical key text decides identity (01 §7.13).
    assert_eq!(code(SCREEN, "thing a\n  logic.when($x>1): 1\n  logic.when($x > 1): 2\n"), "D0106");
    assert_eq!(code(SCREEN, "thing a\n  b: 1\n  b: 2\n"), "D0106");
    assert_eq!(value_code("{ a: 1, \"a\": 2 }"), "D0106");
    assert_eq!(value_code("{ a.b: 1, \"a.b\": 2 }"), "D0106");
    assert_eq!(code(SCREEN, "thing a\n  state.local: { $a = 1, $a = 2 }\n"), "D0106");
    assert_eq!(code(SCREEN, "thing a\n  events.custom: [a, a]\n"), "D0106");
    assert_eq!(value_code("invoke m(a: 1, a: 2)"), "D0106");
    assert_eq!(code("contract.dsn", "type A\n  x: text\n  x: text\n"), "D0106");
    assert_eq!(code("samples/a.dsn", "sample a\n  delay: 1ms\n  delay: 2ms\n"), "D0106");
}

// ---- Values (01 §6.8, §7.4) -------------------------------------------------------------

#[test]
fn declaration_values() {
    let v = prop(
        "thing a\n  state.local: { $model: text? key \"model\", $count = 0, $tool: select | add = select }\n",
        "state.local",
    );
    let Node::Declarations { entries } = node(&v) else { panic!() };
    assert_eq!(entries.len(), 3);
    assert_eq!(&*entries[0].name, "model");
    assert_eq!(entries[0].key.as_deref(), Some("model"));
    assert!(matches!(node(entries[0].ty.as_ref().unwrap()), Node::TOptional { .. }));
    assert_eq!(entries[1].value, Some(Value::Number(0.0)));
    // `key` may be a union member (01 §6.8 item 3).
    let v = prop("thing a\n  state.local: { $k: a | key = a }\n", "state.local");
    let Node::Declarations { entries } = node(&v) else { panic!() };
    assert!(matches!(node(entries[0].ty.as_ref().unwrap()), Node::TUnion { members } if members.len() == 2));
    // Empty declaration values are plain (01 §7.4 item 4).
    assert_eq!(prop("thing a\n  state.local: {}\n", "state.local"), Value::record(Default::default()));
    assert_eq!(prop("thing a\n  events.custom: []\n", "events.custom"), Value::list(Vec::new()));
    assert_eq!(prop("thing a\n  data.binding: {}\n", "data.binding"), Value::record(Default::default()));
    // A declaration record inside an item is D0102 with a hint.
    let d = error(SCREEN, "thing a\n  x.y: [{ $a = 1 }]\n");
    assert_eq!(d.code, "D0102");
    assert_eq!(d.related.len(), 1);
    assert!(d.related[0].location.is_none());
}

#[test]
fn bindings_events_and_repeat() {
    let v = prop("thing a\n  data.binding: { $m = messages(sessionId: $s), $n = ? }\n", "data.binding");
    let Node::Declarations { entries } = node(&v) else { panic!() };
    assert!(
        matches!(node(entries[0].value.as_ref().unwrap()), Node::MemberCall { member, args } if &**member == "messages" && args.len() == 1)
    );
    assert!(matches!(node(entries[1].value.as_ref().unwrap()), Node::Hole));
    assert_eq!(code(SCREEN, "thing a\n  data.binding: { $m = 1 }\n"), "D0102");
    assert_eq!(code(SCREEN, "thing a\n  data.binding: { $m: text = m() }\n"), "D0102");
    assert_eq!(code(SCREEN, "thing a\n  data.binding($x): {}\n"), "D0102");
    assert_eq!(code(SCREEN, "thing a\n  structure.each(1): $x\n"), "D0102");
    let v = prop("thing a\n  events.custom: [submit, add-file: { file: file }]\n", "events.custom");
    let Node::EventDeclarations { entries } = node(&v) else { panic!() };
    assert_eq!(&*entries[1].name, "add-file");
    assert!(entries[1].payload.is_some());
    let v = prop("thing a\n  structure.each: $items as $item, $i key $item.id\n", "structure.each");
    let Node::Repeat { item, index, key, .. } = node(&v) else { panic!() };
    assert_eq!((item.as_deref(), index.as_deref()), (Some("item"), Some("i")));
    assert!(key.is_some());
    let v = prop("thing a\n  structure.each: [a, b]\n", "structure.each");
    assert!(matches!(node(&v), Node::Repeat { source: Value::List(_), item: None, .. }));
}

#[test]
fn written_none_operands() {
    for (src, fix) in [
        ("if a then b else none", true),
        ("increment $a by none", true),
        ("add 1 to $a at none", true),
        ("toggle none in $a", false),
        ("if a then b else (none)", true),
    ] {
        let d = error(SCREEN, &format!("thing a\n  x.y: {src}\n"));
        assert_eq!(d.code, "D0120", "{src}");
        assert_eq!(!d.fixes.is_empty(), fix, "{src}");
    }
    assert_eq!(code(SCREEN, "thing a\n  structure.each: $a key none\n"), "D0120");
    let d = error(SCREEN, "thing a\n  state.local: { $a: text = none }\n");
    assert_eq!(d.code, "D0120");
    assert_eq!(at(&d), (2, 27, 2, 33));
    assert_eq!(d.fixes[0].edits[0].location.map(|l| (l.column, l.end_column)), Some((26, 33)));
    // Writing `none` elsewhere is fine.
    assert_eq!(value("none"), Value::None);
    assert!(matches!(node(&value("focus none")), Node::Focus { thing: Value::None }));
}

// ---- Items and actions (01 §6.9, §7.5–§7.8) ---------------------------------------------

#[test]
fn action_or_expression() {
    assert_eq!(value("copy"), Value::symbol("copy"));
    assert!(matches!(node(&value("copy $message.text")), Node::Copy { .. }));
    assert_eq!(value("[add, remove]"), Value::list(vec![Value::symbol("add"), Value::symbol("remove")]));
    assert!(matches!(node(&value("copy in $modes")), Node::Binary { operator: BinaryOp::In, .. }));
    assert!(matches!(node(&value("copy not in $modes")), Node::Binary { operator: BinaryOp::NotIn, .. }));
    assert!(matches!(node(&value("copy - 1")), Node::Binary { operator: BinaryOp::Sub, .. }));
    assert!(matches!(node(&value("copy -1")), Node::Copy { value: Value::Number(n) } if *n == -1.0));
    assert!(matches!(node(&value("navigate back")), Node::Navigate { back: true, .. }));
    assert!(matches!(node(&value("open url \"x\"")), Node::Open { url: true, .. }));
    assert!(matches!(node(&value("focus none")), Node::Focus { .. }));
    let v = value("if c then set $x = copy else emit y");
    let Node::If { then, .. } = node(&v) else { panic!() };
    assert!(matches!(node(then), Node::Set { value: Value::Symbol(s), .. } if &**s == "copy"));
}

#[test]
fn all_action_forms_round_trip() {
    for src in [
        "set $a.b[0][f: 1][tree id: 2] = 1",
        "let $x = 1",
        "toggle $open",
        "toggle event.id in $selection",
        "toggle ($a ?? $b) in $list",
        "increment $count",
        "increment $count by 2",
        "add $tag to $tags",
        "add $tag to $tags at 0",
        "remove $tag from $tags",
        "show @menu",
        "hide @menu[1]",
        "focus @{$id}",
        "focus none",
        "scroll @thread to end",
        "scroll self to end animated",
        "navigate back",
        "navigate chat",
        "navigate chat { sessionId: $id } replace",
        "navigate ?",
        "open settings",
        "open settings { tab: general }",
        "open url \"https://example.com\"",
        "open ?",
        "copy $text",
        "invoke saveDraft(id: $id, title: $title)",
        "invoke loadProfile()",
        "invoke system.clipboard.write(text: $t)",
        "invoke ?",
        "cancel $generation",
        "reload $messages",
        "reload ?",
        "emit press",
        "emit choose { id: $item.id }",
        "emit ?",
        "undo $document",
        "redo ?",
        "clear-history $document",
        "clear-history ?",
        "if $a then emit x else emit y",
        "each event.files as $file, $i do emit pick { file: $file }",
        "after 1500ms do set $saving = false",
        "every 1s do increment $tick",
        "debounce 500ms do invoke save()",
        "throttle 100ms do emit move",
        "prevent",
    ] {
        assert_eq!(one_line(src), src);
    }
}

#[test]
fn action_errors() {
    assert_eq!(value_code("toggle f(x)"), "D0112");
    assert_eq!(value_code("toggle $a + 1"), "D0112");
    assert_eq!(value_code("emit a else emit b"), "D0104");
    assert_eq!(value_code("set f(x) = 1"), "D0102");
    assert_eq!(value_code("show $x"), "D0102");
    assert_eq!(value_code("clear-history @x"), "D0102");
    assert_eq!(value_code("clear-history $x.field"), "D0102");
    assert_eq!(value_code("invoke m"), "D0102");
    assert_eq!(value_code("navigate s { $a = 1 }"), "D0102");
}

#[test]
fn dangling_else() {
    let v = value("if p then if q then a else b");
    let Node::If { then, otherwise, .. } = node(&v) else { panic!() };
    assert!(otherwise.is_none());
    assert!(matches!(node(then), Node::If { otherwise: Some(_), .. }));
    // A wrapped then item keeps its list; the canonical text is unchanged.
    let src = "thing menu-row\n  interaction.keyboard.key(\"Escape\"): if $open then [if $nested then emit collapse] else emit dismiss\n";
    canonical("screens/menu-row.dsn", src);
}

// ---- Expressions (01 §6.10) ------------------------------------------------------------

#[test]
fn precedence() {
    let v = value("a or b and not c == d ?? e + f * -g");
    let Node::Binary { operator: BinaryOp::Or, right, .. } = node(&v) else { panic!() };
    let Node::Binary { operator: BinaryOp::And, right, .. } = node(right) else { panic!() };
    let Node::Unary { operator: UnaryOp::Not, operand } = node(right) else { panic!() };
    let Node::Binary { operator: BinaryOp::Eq, right, .. } = node(operand) else { panic!() };
    let Node::Binary { operator: BinaryOp::Coalesce, right, .. } = node(right) else { panic!() };
    let Node::Binary { operator: BinaryOp::Add, right, .. } = node(right) else { panic!() };
    let Node::Binary { operator: BinaryOp::Mul, right, .. } = node(right) else { panic!() };
    assert!(matches!(node(right), Node::Unary { operator: UnaryOp::Minus, .. }));
    // `? :` and `??` are right-associative; others left.
    let v = value("a ? b : c ? d : e");
    assert!(matches!(node(&v), Node::Cond { otherwise, .. } if matches!(node(otherwise), Node::Cond { .. })));
    let v = value("a ?? b ?? c");
    assert!(matches!(node(&v), Node::Binary { right, .. } if matches!(node(right), Node::Binary { .. })));
    let v = value("a - b - c");
    assert!(matches!(node(&v), Node::Binary { left, .. } if matches!(node(left), Node::Binary { .. })));
    assert_eq!(value_code("a == b == c"), "D0101");
    assert_eq!(value_code("a < b in c"), "D0101");
}

#[test]
fn minus_spacing() {
    let d = error(SCREEN, "thing a\n  geometry.size.width: $w-1\n");
    assert_eq!(d.code, "D0003");
    assert_eq!(at(&d), (2, 26, 2, 27));
    assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some(" - "));
    assert_eq!(d.fixes[0].label, "Write ` - `");
    for src in ["3-1", "a -b", "a- b", "- x", "$a -1"] {
        assert_eq!(value_code(src), "D0003", "{src}");
    }
    assert_eq!(value("x-1"), Value::symbol("x-1"));
}

#[test]
fn postfix_chains_and_names() {
    assert!(matches!(node(&value("self.a.$b")), Node::StateOf { .. }));
    assert!(matches!(node(&value("$a[tree id: 1]")), Node::Select { tree: true, .. }));
    assert!(matches!(node(&value("$a[id: 1]")), Node::Select { tree: false, .. }));
    assert!(matches!(node(&value("$a[i]")), Node::Index { .. }));
    assert!(matches!(node(&value("$a.bounds(viewport)")), Node::Apply { .. }));
    assert!(matches!(node(&value("@x[0][1]")), Node::Thing { keys, .. } if keys.len() == 2));
    assert!(matches!(node(&value("@x[0].y")), Node::Member { .. }));
    assert!(matches!(node(&value("@{$id}")), Node::ThingId { .. }));
    assert!(matches!(node(&value("ui::check")), Node::Qualified { .. }));
    assert_eq!(value("geometry.size.width"), Value::path("geometry.size.width"));
    assert_eq!(value("vertical"), Value::symbol("vertical"));
    for src in ["a.b(x)", "ui::x.y", "sym[0]"] {
        assert_eq!(value_code(src), "D0107", "{src}");
    }
    assert_eq!(value_code("$a . b"), "D0102");
    assert_eq!(value_code("f(a: 1)"), "D0108");
    assert!(matches!(node(&value("var(space.4)")), Node::Variable { entry, .. } if &**entry == "4"));
    assert_eq!(value_code("var(ui::a.b)"), "D0102");
    assert_eq!(value_code("var(a)"), "D0102");
}

#[test]
fn lambdas() {
    let v = value("f($x -> $x + 1, ($a, $b) -> $a)");
    let Node::Call { args, .. } = node(&v) else { panic!() };
    assert!(matches!(node(&args[0]), Node::Lambda { params, .. } if params.len() == 1));
    assert!(matches!(node(&args[1]), Node::Lambda { params, .. } if params.len() == 2));
    for src in
        ["$a.f($x -> 1)", "[$x -> 1]", "f(($x) -> 1)", "f(($a, $b, $c) -> 1)", "f(($a, b) -> 1)", "($a, $b)"]
    {
        assert_eq!(value_code(src), "D0109", "{src}");
    }
}

#[test]
fn match_forms_and_patterns() {
    let v = value("match $size { sm: 28, md: 36, lg: 44 }");
    assert!(matches!(node(&v), Node::Match { subject: MatchSubject::Subject(_), arms } if arms.len() == 3));
    let v = value("match ($a, $b) { (a, _): 1, (b | c, 1): 2, _: 3 }");
    let Node::Match { subject: MatchSubject::Tuple(items), arms } = node(&v) else { panic!() };
    assert_eq!(items.len(), 2);
    assert!(matches!(node(&arms[0].pattern), Node::Tuple { .. }));
    assert!(matches!(node(&arms[2].pattern), Node::Wild));
    let v = value("match { $a: 1, _: 2 }");
    assert!(matches!(node(&v), Node::Match { subject: MatchSubject::Guard, .. }));
    let v = value("match ($a).b ?? c { x: 1 }");
    assert!(
        matches!(node(&v), Node::Match { subject: MatchSubject::Subject(s), .. } if matches!(node(s), Node::Binary { .. }))
    );
    let v = value(
        "match $x { number: 1, list: 2, Draft: 3, ui::Chip: 4, ui::chip: 5, -1: 6, \"s\": 7, none: 8, a.b: 9, ?: 10 }",
    );
    let Node::Match { arms, .. } = node(&v) else { panic!() };
    assert!(matches!(node(&arms[0].pattern), Node::TypeTest { .. }));
    assert!(matches!(node(&arms[1].pattern), Node::TypeTest { .. }));
    assert!(matches!(node(&arms[2].pattern), Node::TypeTest { .. }));
    assert!(matches!(node(&arms[3].pattern), Node::TypeTest { .. }));
    assert!(matches!(node(&arms[4].pattern), Node::Qualified { .. }));
    assert_eq!(arms[5].pattern, Value::Number(-1.0));
    assert_eq!(arms[6].pattern, Value::text("s"));
    assert_eq!(arms[7].pattern, Value::None);
    assert_eq!(arms[8].pattern, Value::path("a.b"));
    assert!(matches!(node(&arms[9].pattern), Node::Hole));
    assert_eq!(value_code("match $x { \"{$y}\": 1 }"), "D0111");
    assert_eq!(value_code("match $x { (a): 1 }"), "D0102");
    // A guard arm is read at `or` level, so `? :` cannot take its `:`.
    assert_eq!(value_code("match { a ? b : c: 1 }"), "D0102");
    assert_eq!(one_line("match { (a ? b : c): 1 }"), "match { (a ? b : c): 1 }");
}

#[test]
fn holes() {
    assert!(matches!(node(&value("?")), Node::Hole));
    let v = value("c ? ? : ?");
    assert!(matches!(node(&v), Node::Cond { then, .. } if matches!(node(then), Node::Hole)));
    assert_eq!(one_line("c ? ? : ?"), "c ? ? : ?");
    let v = prop("thing a\n  state.local: { $a: ? = ? }\n", "state.local");
    let Node::Declarations { entries } = node(&v) else { panic!() };
    assert!(matches!(node(entries[0].ty.as_ref().unwrap()), Node::Hole));
    assert_eq!(code(SCREEN, "thing a\n  logic.when(?): 1\n"), "D0102");
    assert_eq!(code(SCREEN, "thing a\n  logic.when(f([?])): 1\n"), "D0102");
    assert_eq!(code(SCREEN, "thing a\n  logic.when(): 1\n"), "D0102");
}

#[test]
fn texts_and_interpolation() {
    assert_eq!(value("\"e\u{301}\""), Value::text("\u{E9}"));
    let v = value("\"{count($items)} items\"");
    let Node::Text { parts } = node(&v) else { panic!() };
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1], Value::text(" items"));
    assert_eq!(value_code("\"{copy $x}\""), "D0102");
    assert_eq!(one_line("\"a\\u{41}\\u{200B}\\{\\}\\\\\\\"\\n\\t\""), "\"aA\\u{200B}\\{\\}\\\\\\\"\\n\\t\"");
    assert_eq!(one_line("\"{$a}{$b}\""), "\"{$a}{$b}\"");
}

// ---- Literals and folding (01 §5, 08 §4.4, §5.1) ---------------------------------------

#[test]
fn literal_folding() {
    assert_eq!(value("-4"), Value::Number(-4.0));
    assert_eq!(value("-(-5)"), Value::Number(5.0));
    assert_eq!(value("-0"), Value::Number(0.0));
    assert_eq!(value("100% - 16"), Value::Length { px: -16.0, pct: 100.0 });
    assert_eq!(value("-50% + 8"), Value::Length { px: 8.0, pct: -50.0 });
    assert!(matches!(node(&value("100% + -16")), Node::Binary { .. }));
    assert!(matches!(node(&value("100% - 16 + 4")), Node::Binary { .. }));
    assert!(matches!(node(&value("1 + 1")), Node::Binary { .. }));
    assert_eq!(
        value("[1, [2]]"),
        Value::list(vec![Value::Number(1.0), Value::list(vec![Value::Number(2.0)])])
    );
    assert!(matches!(node(&value("[1, $a]")), Node::List { .. }));
    assert!(matches!(node(&value("{ a: $a }")), Node::Record { .. }));
    assert_eq!(value("-1h"), Value::Duration(-3_600_000.0));
    assert_eq!(value("1.5s"), Value::Duration(1500.0));
    assert_eq!(value("3min"), Value::Duration(180_000.0));
    assert_eq!(value("1fr"), Value::Flex(1.0));
    assert_eq!(value("180deg"), Value::Angle(180.0));
    assert_eq!(value("#fff"), Value::Color(Color { r: 255, g: 255, b: 255, a: 255 }));
    assert_eq!(value("0.1"), Value::Number(0.1));
}

fn node_value(operator: BinaryOp, left: Value, right: Value) -> Value {
    Value::expr(Node::Binary { operator, left, right })
}

#[test]
fn a_zero_percentage_folds_like_any_percentage() {
    // `0% + 5` is the mixed length (5, 0), which is the number 5 (01 §5.5
    // item 1, 08 §2.2, §5.1 item 3).
    assert_eq!(value("0% + 5"), Value::Number(5.0));
    assert_eq!(value("0% - 16"), Value::Number(-16.0));
    assert_eq!(value("-0% + 8"), Value::Number(8.0));
    assert_eq!(value("(0%) + 5"), Value::Number(5.0));
    assert_eq!(value("-(0.0%) - 1"), Value::Number(-1.0));
    assert_eq!(parse_value("geometry.size.width", "0% + 5"), Ok(Value::Number(5.0)));
    assert_eq!(parse_expr("0% - 5"), Ok(Value::Number(-5.0)));
    assert_eq!(one_line("0% + 5"), "5");
    assert_eq!(format_value("geometry.size.width", &value("0% + 5"), true).unwrap(), "5");
    // Only the percentage's own sum folds, as for any other percentage.
    let zero = Value::Number(0.0);
    assert_eq!(value("0 + 5"), node_value(BinaryOp::Add, zero.clone(), Value::Number(5.0)));
    assert_eq!(
        value("0% + $a"),
        node_value(BinaryOp::Add, zero.clone(), Value::expr(Node::Var { name: "a".into() }))
    );
    assert_eq!(value("0% * 2"), node_value(BinaryOp::Mul, zero.clone(), Value::Number(2.0)));
    assert_eq!(value("(0% + 0) + 5"), node_value(BinaryOp::Add, zero, Value::Number(5.0)));
    assert_eq!(value("0% + 5 + 1"), node_value(BinaryOp::Add, Value::Number(5.0), Value::Number(1.0)));
    assert!(matches!(node(&value("0% + -5")), Node::Binary { .. }));
    assert!(matches!(node(&value("1 + 0% + 5")), Node::Binary { .. }));
    let matched = value("match (0%) + 5 { _: 1 }");
    let Node::Match { subject: MatchSubject::Subject(subject), .. } = node(&matched) else { panic!() };
    assert_eq!(subject, &Value::Number(5.0));
}

#[test]
fn literal_text() {
    let cases = [
        ("1e21", None),
        ("1000000000000000000000", Some("1000000000000000000000")),
        ("0.0000001", Some("0.0000001")),
        ("12.50", Some("12.5")),
        ("7200000ms", Some("2h")),
        ("90000ms", Some("90s")),
        ("120s", Some("2min")),
        ("1500ms", Some("1500ms")),
        ("0.5ms", Some("0.5ms")),
        ("0s", Some("0ms")),
        ("-60min", Some("-1h")),
        ("#0d99ff", Some("#0D99FF")),
        ("#0000001a", Some("#0000001A")),
        ("#FFFF", Some("#FFFFFF")),
        ("50%", Some("50%")),
        ("0%", Some("0")),
        ("2.0fr", Some("2fr")),
        ("-90deg", Some("-90deg")),
    ];
    for (src, expected) in cases {
        match expected {
            Some(text) => assert_eq!(one_line(src), text, "{src}"),
            None => assert_eq!(value_code(src), "D0008"),
        }
    }
}

#[test]
fn record_keys() {
    assert_eq!(
        one_line("{ label: \"Save\", \"a b\": 1, a.b: 2, \"c.d\": 3 }"),
        "{ label: \"Save\", \"a b\": 1, a.b: 2, c.d: 3 }"
    );
    let v = value("{ geometry.size: 100 }");
    let Value::Record(record) = v else { panic!() };
    assert!(record.get("geometry.size").is_some());
}

#[test]
fn types_normalize() {
    let v = prop(
        "thing a\n  state.local: { $a: vector | none, $b: none | T, $c: (a?)? | c, $d: ((a | b) | c)?, $e: none? }\n",
        "state.local",
    );
    let text = format_value("state.local", &v, true).unwrap();
    assert_eq!(text, "{ $a: vector?, $b: T?, $c: (a | c)?, $d: (a | b | c)?, $e: none }");
    assert_eq!(code(SCREEN, "thing a\n  state.local: { $a: list }\n"), "D0116");
    assert_eq!(code(SCREEN, "thing a\n  state.local: { $a: list<text>= [] }\n"), "D0110");
    assert_eq!(code(SCREEN, "thing a\n  state.local: { $a: list<bind text> }\n"), "D0118");
    assert_eq!(code(SCREEN, "thing a\n  state.local: { $a: text?? }\n"), "D0102");
    assert_eq!(code("types.dsn", "type A = bind text\n"), "D0118");
    assert_eq!(code("types.dsn", "type a = text\n"), "D0102");
    assert_eq!(code("types.dsn", "type A = ui::chip\n"), "D0102");
    // A simple name with arguments is left to the checker (D2402).
    canonical("types.dsn", "type A = text<number>\n");
    canonical("types.dsn", "type A = { a: text, b: list<desen::Point> }?\n");
    canonical("types.dsn", "type A = handle<stream<Chunk>>\n");
}

// ---- Nesting (01 §2 item 8) -----------------------------------------------------------

#[test]
fn nesting_limit() {
    let deep = format!("{}1{}", "[".repeat(130), "]".repeat(130));
    assert_eq!(value_code(&deep), "D0009");
    let parens = format!("{}1{}", "(".repeat(300), ")".repeat(300));
    assert_eq!(value_code(&parens), "D0009");
    let chain = format!("$a{}", ".b".repeat(200));
    assert_eq!(value_code(&chain), "D0009");
    let sum = vec!["1"; 200].join(" + ");
    assert_eq!(value_code(&sum), "D0009");
    let nots = format!("{}a", "not ".repeat(300));
    assert_eq!(value_code(&nots), "D0009");
    let fine = format!("{}1{}", "[".repeat(100), "]".repeat(100));
    assert!(parse_file(SCREEN, format!("thing a\n  x.y: {fine}\n").as_bytes()).0.is_some());
}

#[test]
fn deep_nesting_stays_on_a_small_stack() {
    let cases: Vec<String> = vec![
        format!("{}1{}", "(".repeat(400), ")".repeat(400)),
        format!("{}a", "not ".repeat(400)),
        format!("{}1", "-".repeat(400)),
        "a ? b : ".repeat(400) + "c",
        "a ?? ".repeat(400) + "b",
        "if a then ".repeat(400) + "stop",
        "set $a = ".repeat(400) + "1",
        format!("{}1{}", "f(".repeat(400), ")".repeat(400)),
        format!("{}1{}", "match a { b: ".repeat(400), " }".repeat(400)),
        format!("{}1{}", "@{".repeat(400), "}".repeat(400)),
        format!("$a{}", "[0]".repeat(400)),
        vec!["a"; 400].join(" or "),
    ];
    let types = format!("thing a\n  state.local: {{ $a: {}text{} }}\n", "list<".repeat(400), ">".repeat(400));
    let handle = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            for case in &cases {
                let src = format!("thing a\n  x.y: {case}\n");
                let (file, diagnostics) = parse_file(SCREEN, src.as_bytes());
                assert!(file.is_none(), "{case}");
                assert_eq!(diagnostics[0].code, "D0009", "{case}");
            }
            assert_eq!(parse_file(SCREEN, types.as_bytes()).1[0].code, "D0009");
            // Just under the limits, values parse and print.
            for case in [
                format!("{}1{}", "(".repeat(120), ")".repeat(120)),
                "a ? b : ".repeat(60) + "c",
                format!("{}1{}", "[".repeat(120), "]".repeat(120)),
            ] {
                let src = format!("thing a\n  x.y: {case}\n");
                let file = parse(SCREEN, &src);
                let text = format_file(&file).unwrap();
                assert_eq!(parse(SCREEN, &text), file);
            }
        })
        .unwrap();
    handle.join().unwrap();
}

// ---- Keys and canonical order (01 §7.13, 08 §3) ----------------------------------------

#[test]
fn key_text_and_order() {
    let file = parse(
        SCREEN,
        "thing a\n  structure.template: true\n  logic.when($x>5): 1\n  zeta.unknown: 1\n  events.on.press: 1\n  layout.flow: vertical\n  interaction.keyboard.key(\"Space\",release): 1\n  alpha.unknown: 1\n  b: 1\n  a: 1\n",
    );
    let thing = root(&file);
    let keys: Vec<&str> = thing.properties.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "layout.flow",
            "interaction.keyboard.key(\"Space\", release)",
            "logic.when($x > 5)",
            "events.on.press",
            "structure.template",
            "alpha.unknown",
            "zeta.unknown",
        ]
    );
    assert_eq!(parse_key("logic.when( $x>5 , changes )").unwrap(), "logic.when($x > 5, changes)");
    assert_eq!(
        parse_key("logic.when(match $x { a: [1, 2, 3, 4, 5] })").unwrap(),
        "logic.when(match $x { a: [1, 2, 3, 4, 5] })"
    );
    assert_eq!(parse_key("x").unwrap_err()[0].code, "D0103");
    assert_eq!(parse_key("x.y()").unwrap_err()[0].code, "D0102");
}

#[test]
fn declaration_file_order() {
    assert_eq!(
        fmt(
            "contract.dsn",
            "action b(): none\ndata z(): text\ntype B = text\naction a(): none\ntype A = text\ndata y(): text\n"
        ),
        "type A = text\n\ntype B = text\n\ndata y(): text\n\ndata z(): text\n\naction a(): none\n\naction b(): none\n"
    );
    assert_eq!(
        fmt(
            "contract.dsn",
            "data a(): text\n  progress: true\n  zeta: 1\n  errors: [x]\n  alpha: 2\n  paginated: true\n"
        ),
        "data a(): text\n  paginated: true\n  errors: [x]\n  progress: true\n  alpha: 2\n  zeta: 1\n"
    );
    assert_eq!(
        fmt("samples/a.dsn", "sample a\n  error: 1\n  delay: 2ms\n  value: 3\n"),
        "sample a\n  value: 3\n  delay: 2ms\n  error: 1\n"
    );
    // Five or more parameters break (08 §4.5 item 7).
    canonical("contract.dsn", "data m(a: text, b: text, c: text, d: text): text\n");
    canonical(
        "contract.dsn",
        "action m(\n  a: text,\n  b: text,\n  c: text,\n  d: text,\n  e: text,\n): stream<Chunk>\n",
    );
}

// ---- Notes (01 §3, 08 §1.5, §4.6) --------------------------------------------------------

#[test]
fn canonical_example_08_4_7() {
    let src = "// The drafts screen.
// Autosaves while typing.

thing drafts
  layout.flow: vertical
  layout.distribution.gap: 8
  interaction.keyboard.shortcut(\"mod+s\"): invoke saveDraft(id: $id, title: $title)
  state.local: { $id = \"d1\", $title = \"\" } // the open draft
  // autosave half a second after the last keystroke
  logic.when($title, changes): debounce 500ms do invoke saveDraft(id: $id, title: $title)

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
    canonical("screens/drafts.dsn", src);
    let file = parse("screens/drafts.dsn", src);
    let File::Thing(tree) = &file else { panic!() };
    let drafts = tree.root().unwrap();
    let head = &drafts.file.as_ref().unwrap().head;
    assert_eq!(head, &["The drafts screen.", "Autosaves while typing."]);
    assert!(drafts.file.as_ref().unwrap().tail.is_empty());
    let local = drafts.property("state.local").unwrap();
    assert_eq!(local.note, Some(LineNote { before: vec![], after: Some("the open draft".into()) }));
    let when = drafts.property("logic.when($title, changes)").unwrap();
    assert_eq!(when.note.as_ref().unwrap().before, ["autosave half a second after the last keystroke"]);
    let save = tree.get(drafts.children[1]).unwrap();
    assert_eq!(save.arguments["label"].value, Value::text("Save"));
    assert!(save.arguments["label"].note.is_none());
    assert_eq!(
        save.note,
        Some(Note {
            before: vec!["saves and returns to the title".into()],
            after: None,
            end: vec!["more actions come here".into()],
        })
    );
    let press = &save.property("events.on.press").unwrap().value;
    let Node::List { items } = node(press) else { panic!() };
    assert!(
        matches!(node(&items[0]), Node::Invoke { target: NameOrHole::Name(t), arguments } if &**t == "saveDraft" && arguments.len() == 2)
    );
    assert!(
        matches!(node(&items[1]), Node::Focus { thing } if matches!(node(thing), Node::Thing { name, keys } if &**name == "title" && keys.is_empty()))
    );
    assert_eq!(save.property("structure.instance").unwrap().value, Value::symbol("button"));
}

#[test]
fn line_breaking_example_08_4_5() {
    let src = "thing size-menu
  geometry.size.height: match $size {
    xs: 20,
    sm: 28,
    md: 36,
    lg: 44,
    xl: 52,
  }
  appearance.fill.color: $open ? #F5F5F5 : #FFFFFF
  interaction.keyboard.key(\"Escape\"): if $open then [
    set $open = false,
    set $size = md,
  ] else emit dismiss
  state.local: { $open = false, $size: xs | sm | md | lg | xl = md }
  events.custom: [dismiss]
  structure.template: true
  structure.parameters: { $owner: { name: text, tags: list<text> } }
  structure.example: {
    owner: { name: \"Ada\", tags: [\"admin\"] },
  }
";
    canonical("templates/size-menu.dsn", src);
    // The parser reads either layout: the one-line form prints the same.
    let flat = "thing size-menu\n  geometry.size.height: match $size { xs: 20, sm: 28, md: 36, lg: 44, xl: 52 }\n  appearance.fill.color: $open ? #F5F5F5 : #FFFFFF\n  interaction.keyboard.key(\"Escape\"): if $open then [set $open = false, set $size = md] else emit dismiss\n  state.local: {\n    $open = false,\n    $size: xs | sm | md | lg | xl = md,\n  }\n  events.custom: [dismiss]\n  structure.template: true\n  structure.parameters: { $owner: { name: text, tags: list<text> } }\n  structure.example: { owner: { name: \"Ada\", tags: [\"admin\"] } }\n";
    assert_eq!(fmt("templates/size-menu.dsn", flat), src);
}

#[test]
fn line_breaking_rules() {
    assert_eq!(one_line("[1, 2, 3, 4]"), "[1, 2, 3, 4]");
    assert_eq!(one_line("[1, 2, 3, 4, 5]"), "[\n    1,\n    2,\n    3,\n    4,\n    5,\n  ]");
    assert_eq!(one_line("[[1], 2]"), "[[1], 2]");
    assert_eq!(one_line("[[[1]]]"), "[\n    [[1]],\n  ]");
    assert_eq!(one_line("[set $a = 1]"), "[set $a = 1]");
    assert_eq!(one_line("[prevent, stop]"), "[\n    prevent,\n    stop,\n  ]");
    assert_eq!(one_line("[match $x { a: stop }, emit b]"), "[\n    match $x { a: stop },\n    emit b,\n  ]");
    // An element that breaks breaks its container; key arguments and
    // interpolations stay on one line.
    assert_eq!(one_line("f([1, 2, 3, 4, 5]) + 1"), "f([\n    1,\n    2,\n    3,\n    4,\n    5,\n  ]) + 1");
    assert_eq!(one_line("\"{f([1, 2, 3, 4, 5])}\""), "\"{f([1, 2, 3, 4, 5])}\"");
    assert_eq!(one_line("[]"), "[]");
    assert_eq!(one_line("{}"), "{}");
    let v = value("[1, 2, 3, 4, 5]");
    assert_eq!(format_value("x.y", &v, true).unwrap(), "[1, 2, 3, 4, 5]");
    assert_eq!(format_value("x.y", &v, false).unwrap(), "[\n  1,\n  2,\n  3,\n  4,\n  5,\n]");
}

#[test]
fn parentheses() {
    for src in [
        "($clipboard.result ?? \"\") != \"\"",
        "2 * (100% - 16)",
        "a - (b - c)",
        "a - b - c",
        "(a ? b : c) ? d : e",
        "a ? b : c ? d : e",
        "(not a) == b",
        "not a == b",
        "-(a + b)",
        "--$a",
        "(-1).x",
        "(1).x",
        "(a).b(1)",
        "(ui::x)[0]",
        "a ?? b ?? c",
        "(a ?? b) ?? c",
        "(a or b) and c",
        "a or b and c",
        "(a == b) == c",
        "-(100% - 16)",
        "(a + b).c",
    ] {
        assert_eq!(one_line(src), src);
    }
    assert_eq!(one_line("((a))"), "a");
    assert_eq!(one_line("(a) + (b * c)"), "a + b * c");
    assert_eq!(one_line("toggle ($a ?? $b) in $list"), "toggle ($a ?? $b) in $list");
    // An expression item that would read as an action takes parentheses.
    assert_eq!(one_line("(copy) ? a : b"), "(copy ? a : b)");
}

#[test]
fn note_attachment() {
    let src = "// head one

// before a
thing a // after a
  // before x
  x.y: 1 // after x
  // before b
  thing b
    // end of b
  // before c
  thing c
    z.w: [
      1,
    ] // after z
  // end of a
    // deeper than a's body, so the end of c
// tail
";
    let file = parse(SCREEN, src);
    let File::Thing(tree) = &file else { panic!() };
    let a = tree.root().unwrap();
    assert_eq!(a.file.as_ref().unwrap().head, ["head one"]);
    assert_eq!(a.note.as_ref().unwrap().before, ["before a"]);
    assert_eq!(a.note.as_ref().unwrap().after.as_deref(), Some("after a"));
    let x = a.property("x.y").unwrap().note.as_ref().unwrap();
    assert_eq!((x.before.as_slice(), x.after.as_deref()), (&["before x".to_string()][..], Some("after x")));
    let b = tree.get(a.children[0]).unwrap();
    assert_eq!(b.note.as_ref().unwrap().before, ["before b"]);
    assert_eq!(b.note.as_ref().unwrap().end, ["end of b"]);
    let c = tree.get(a.children[1]).unwrap();
    assert_eq!(c.note.as_ref().unwrap().before, ["before c"]);
    assert_eq!(c.property("z.w").unwrap().note.as_ref().unwrap().after.as_deref(), Some("after z"));
    assert_eq!(c.note.as_ref().unwrap().end, ["deeper than a's body, so the end of c"]);
    assert_eq!(a.note.as_ref().unwrap().end, ["end of a"]);
    assert_eq!(a.file.as_ref().unwrap().tail, ["tail"]);
    // The printed text is canonical and keeps every comment.
    let printed = format_file(&file).unwrap();
    assert_eq!(parse(SCREEN, &printed), file);
    assert_eq!(format_file(&parse(SCREEN, &printed)).unwrap(), printed);
}

#[test]
fn note_placement_and_text() {
    // `//x` and `// x` store `x`; `//  x` stores ` x`; `//` stores "".
    let file = parse(SCREEN, "thing a\n  //x\n  //  y\n  //\n  x.y: 1 //\n");
    let note = root(&file).property("x.y").unwrap().note.clone().unwrap();
    assert_eq!(note.before, ["x", " y", ""]);
    assert_eq!(note.after.as_deref(), Some(""));
    assert_eq!(
        fmt(SCREEN, "thing a\n  //x\n  //  y\n  //\n  x.y: 1 //\n"),
        "thing a\n  // x\n  //  y\n  //\n  x.y: 1 //\n"
    );
    // Comments without a blank line after them belong to the first node.
    let file = parse(SCREEN, "// c\nthing a\n");
    assert!(root(&file).file.is_none());
    assert_eq!(root(&file).note.as_ref().unwrap().before, ["c"]);
    // In package.dsn the comments after the header are the manifest's.
    let file = parse("package.dsn", "desen 1\n\n// about\n\npackage a/b\n");
    let File::Package { manifest, .. } = &file else { panic!() };
    assert_eq!(manifest.note.as_ref().unwrap().before, ["about"]);
    assert_eq!(format_file(&file).unwrap(), "desen 1\n\n// about\npackage a/b\n");
    // A comment inside brackets is D0002 with a fix that moves it.
    let d = error(SCREEN, "thing a\n  x.y: [\n    1, // one\n  ]\n");
    assert_eq!(d.code, "D0002");
    assert_eq!(d.fixes[0].edits[0].value.as_deref(), Some("  // one\n"));
    // Blank lines between comments are not kept.
    assert_eq!(fmt(SCREEN, "thing a\n  // a\n\n  // b\n  x.y: 1\n"), "thing a\n  // a\n  // b\n  x.y: 1\n");
}

#[test]
fn blank_lines() {
    assert_eq!(
        fmt(SCREEN, "thing a\n  thing b\n  x.y: 1\n  thing c\n"),
        "thing a\n  x.y: 1\n\n  thing b\n\n  thing c\n"
    );
    assert_eq!(
        fmt(SCREEN, "\n\nthing a\n\n\n  thing b\n\n  thing c\n\n\n"),
        "thing a\n  thing b\n\n  thing c\n"
    );
    assert_eq!(fmt("types.dsn", "type B = x\ntype A = y\n"), "type A = y\n\ntype B = x\n");
}

// ---- Single values (01 §7.17) ---------------------------------------------------------------

#[test]
fn single_value_functions() {
    assert!(matches!(node(&parse_value("state.local", "{ $a = 1 }").unwrap()), Node::Declarations { .. }));
    assert!(matches!(node(&parse_value("label", "copy $x").unwrap()), Node::Copy { .. }));
    assert!(matches!(node(&parse_value("structure.each", "$a as $x").unwrap()), Node::Repeat { .. }));
    assert!(matches!(node(&parse_value("logic.when($x)", "set $a = 1").unwrap()), Node::Set { .. }));
    assert!(matches!(node(&parse_expr("1 + 2").unwrap()), Node::Binary { .. }));
    assert_eq!(parse_expr("copy $x").unwrap_err()[0].code, "D0102");
    let d = parse_value("x.y", "$w-1").unwrap_err();
    assert_eq!(d[0].code, "D0003");
    assert_eq!(d[0].file, "");
    assert_eq!(at(&d[0]), (1, 3, 1, 4));
    assert_eq!(parse_value("x.y", "[\n1,\n2]").unwrap(), value("[1, 2]"));
    assert_eq!(parse_value("x.y", "").unwrap_err()[0].code, "D0102");
    assert_eq!(parse_value("x.y", "1 2").unwrap_err()[0].code, "D0102");
    let v = parse_value("state.local", "{ $a = 1 }").unwrap();
    assert_eq!(format_value("state.local", &v, false).unwrap(), "{ $a = 1 }");
    assert_eq!(format_value("x.y", &parse_value("x.y", "copy").unwrap(), true).unwrap(), "copy");
}

#[test]
fn unprintable_documents() {
    assert!(format_value("x.y", &Value::Number(f64::NAN), true).is_none());
    assert!(format_value("x.y", &Value::symbol("true"), true).is_none());
    assert!(format_value("x.y", &Value::symbol("Not A Name"), true).is_none());
    let lambda = Value::expr(Node::Lambda { params: vec!["x".into()], body: Value::Number(1.0) });
    assert!(format_value("x.y", &lambda, true).is_none());
    let action_in_expr = Value::expr(Node::Binary {
        operator: BinaryOp::Add,
        left: Value::expr(Node::Copy { value: Value::Number(1.0) }),
        right: Value::Number(1.0),
    });
    assert!(format_value("x.y", &action_in_expr, true).is_none());
    let repeat = Value::expr(Node::Repeat { source: Value::Number(1.0), item: None, index: None, key: None });
    assert!(format_value("x.y", &repeat, true).is_none());
    assert_eq!(format_value("structure.each", &repeat, true).as_deref(), Some("1"));
    let text_in_interpolation = Value::expr(Node::Text {
        parts: vec![
            Value::text("a"),
            Value::expr(Node::Call { function: "f".into(), args: vec![Value::text("b")] }),
        ],
    });
    assert!(format_value("x.y", &text_in_interpolation, true).is_none());
    let mut file = parse(SCREEN, "thing a\n  x.y: 1\n");
    if let File::Thing(tree) = &mut file {
        tree.things[0].name = "not a name".into();
    }
    assert!(format_file(&file).is_none());
}

#[test]
fn normal_form_of_built_documents() {
    // Nodes built by hand print as their normal form.
    let built =
        Value::expr(Node::List { items: vec![Value::Number(-0.0), Value::Length { px: 5.0, pct: 0.0 }] });
    assert_eq!(format_value("x.y", &built, true).unwrap(), "[0, 5]");
    let unfolded = Value::expr(Node::Unary { operator: UnaryOp::Minus, operand: Value::Number(3.0) });
    assert_eq!(format_value("x.y", &unfolded, true).unwrap(), "-3");
    let parts = Value::expr(Node::Text { parts: vec![Value::text("a"), Value::text(""), Value::text("b")] });
    assert_eq!(format_value("x.y", &parts, true).unwrap(), "\"ab\"");
    let union = Value::expr(Node::TUnion {
        members: vec![
            Value::expr(Node::TSymbol { name: "a".into() }),
            Value::expr(Node::TBuiltin { name: "none".into(), args: vec![] }),
        ],
    });
    let decl = Value::expr(Node::Declarations {
        entries: vec![desen_core::syntax::node::DeclEntry {
            name: "a".into(),
            ty: Some(union),
            range: None,
            value: None,
            key: None,
        }],
    });
    assert_eq!(format_value("state.local", &decl, true).unwrap(), "{ $a: a? }");
    // The dangling `else` is wrapped (08 §5.1 item 9).
    let inner =
        Value::expr(Node::If { test: Value::symbol("q"), then: Value::symbol("stop"), otherwise: None });
    let outer = Value::expr(Node::If {
        test: Value::symbol("p"),
        then: inner,
        otherwise: Some(Value::symbol("close")),
    });
    assert_eq!(format_value("x.y", &outer, true).unwrap(), "if p then [if q then stop] else close");
}

#[test]
fn packages() {
    let files = vec![
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("screens/home.dsn".to_string(), b"thing home\n".to_vec()),
        ("screens/bad.dsn".to_string(), b"thing bad\n  x: [\n".to_vec()),
        ("templates/Home.dsn".to_string(), b"thing Home\n".to_vec()),
        ("templates/home.dsn".to_string(), b"thing home\n".to_vec()),
        ("templates/con.dsn".to_string(), b"thing con\n".to_vec()),
        (".DS_Store".to_string(), b"\x00\x01".to_vec()),
        (
            "assets/vectors/x.svg".to_string(),
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"/>"#.to_vec(),
        ),
        ("notes.txt".to_string(), b"x".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    let package = package.unwrap();
    let codes: Vec<(&str, &str)> = diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(
        codes,
        [
            ("notes.txt", "D6001"),
            ("screens/bad.dsn", "D0007"),
            ("templates/con.dsn", "D6005"),
            ("templates/home.dsn", "D6005")
        ]
    );
    assert_eq!(package.screens().map(|(name, _)| name).collect::<Vec<_>>(), ["home"]);
    let (package, diagnostics) = parse_package(&[("screens/a.dsn".to_string(), b"thing a\n".to_vec())]);
    assert!(package.is_none());
    assert_eq!(diagnostics[0].code, "D6007");
    assert!(diagnostics[0].location.is_none());
}

#[test]
fn parse_folder_reports_entries_that_are_not_regular_files() {
    let manifest = b"desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec();
    let files = vec![("package.dsn".to_string(), manifest)];
    let links = ["assets/images/logo.png".to_string(), "screens/home.dsn".to_string()];
    let (package, diagnostics) = parse_folder(&files, &links);
    assert!(package.is_some());
    let codes: Vec<(&str, &str)> = diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(codes, [("assets/images/logo.png", "D6001"), ("screens/home.dsn", "D6001")]);
    // A linked manifest is not also missing.
    let (package, diagnostics) = parse_folder(&[], &["package.dsn".to_string()]);
    assert!(package.is_none());
    let codes: Vec<(&str, &str)> = diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(codes, [("package.dsn", "D6001")]);
}

/// 02 §1–§2, 10 §4 item 2: assets are read by their paths and vendored
/// folders as packages of their own, whose parse diagnostics name their
/// files, fixes included, by their full paths. A file a diagnostic names,
/// itself or through its folder, adds nothing and is unparsed.
#[test]
fn a_folder_reads_assets_and_vendored_folders_by_path() {
    let file = |path: &str, bytes: &[u8]| (path.to_string(), Content::from_bytes(path, bytes.to_vec()));
    let files = vec![
        file("package.dsn", b"desen 1\n\npackage a/b\n"),
        file("assets/images/logo@2x.png", b"png"),
        file("assets/images/logo.png", b"png"),
        file("assets/fonts/inter/700-italic.ttf", b"ttf"),
        file("assets/vectors/logo.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"/>"#),
        file("assets/images/clip.gif", b"gif"),
        file("packages/ui/package.dsn", b"desen 1\n\npackage a/ui\n"),
        file("packages/ui/templates/chip.dsn", b"thing tag\n"),
        file("embedded/a/chat@1.0.0/package.dsn", b"desen 1\n\npackage a/chat\n"),
        file("embedded/a/chat/package.dsn", b"desen 1\n"),
    ];
    let folder = read_folder(files.clone(), &[]);
    let assets = |list: &[desen_core::syntax::document::Asset]| {
        list.iter().map(|a| (a.name.clone(), a.variant.clone(), a.format.name())).collect::<Vec<_>>()
    };
    let named = |n: &str, v: Option<&str>, f: &'static str| (n.to_string(), v.map(str::to_string), f);
    assert_eq!(assets(&folder.images), [named("logo", None, "png"), named("logo", Some("2x"), "png")]);
    assert_eq!(assets(&folder.vectors), [named("logo", None, "svg")]);
    assert_eq!(assets(&folder.fonts), [named("inter", Some("700-italic"), "ttf")]);
    let found: Vec<(&str, &str)> = folder.diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(
        found,
        [
            ("assets/images/clip.gif", "D6001"),
            ("embedded/a/chat", "D6001"),
            ("packages/ui/templates/chip.dsn", "D6004"),
        ]
    );
    let rename = &folder.diagnostics[2].fixes[0].edits[0];
    assert_eq!(rename.target, "packages/ui/templates/chip.dsn");
    assert_eq!(rename.name.as_deref(), Some("packages/ui/templates/tag.dsn"));
    assert_eq!(
        folder.unparsed,
        ["assets/images/clip.gif", "embedded/a/chat/package.dsn", "packages/ui/templates/chip.dsn"]
    );
    let ui = &folder.dependencies["ui"];
    assert_eq!(ui.folder.unparsed, ["templates/chip.dsn"]);
    assert_eq!(ui.folder.package.manifest.name, "ui");
    let kept: Vec<&str> = ui.files.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(kept, ["package.dsn", "templates/chip.dsn"], "a vendored folder keeps every file");
    assert_eq!(folder.embedded.keys().collect::<Vec<_>>(), ["a/chat@1.0.0"]);
    // The loader and `desen check` read a folder the same way.
    let bytes: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, c)| (p.clone(), c.bytes().expect("syntax fixture includes actual file bytes").to_vec()))
        .collect();
    let (package, diagnostics) = parse_package(&bytes);
    assert_eq!(package.map(|p| p.manifest.name), Some("b".to_string()));
    assert_eq!(diagnostics, folder.diagnostics);
}

#[test]
fn an_empty_page_is_a_canonical_document_without_a_thing() {
    let (file, diagnostics) = parse_file("pages/sketch.dsn", b"page sketch\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(format_file(&file.unwrap()).as_deref(), Some("page sketch\n"));
}

#[test]
fn a_page_preserves_independent_roots_and_canvas_placements() {
    let source = "page sketch\n  placements: { home: { x: 40, y: -20 }, note: { x: 720, y: 40 } }\n\nthing home\n  structure.screen: true\n\nthing note\n  content.text.value: \"Study\"\n";
    let (file, diagnostics) = parse_file("pages/sketch.dsn", source.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(format_file(&file.unwrap()).as_deref(), Some(source));
}

#[test]
fn page_comments_and_placement_comments_round_trip() {
    let source = "// Workspace file.\n\n// A study.\npage study // independent roots\n  // Authoring coordinates.\n  placements: { card: { x: -12.5, y: 0 } } // keep the offset\n  // Page metadata ends.\n\n// A plain thing.\nthing card // no runtime role\n  content.text.value: \"Card\"\n\nthing other\n  // Still an independent tree.\n\n// File tail.\n";
    let (file, diagnostics) = parse_file("pages/study.dsn", source.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let file = file.unwrap();
    let printed = format_file(&file).unwrap();
    assert_eq!(printed, source);
    let (again, diagnostics) = parse_file("pages/study.dsn", printed.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(again, Some(file));
}

#[test]
fn page_placement_coordinates_are_finite_numeric_metadata() {
    for value in
        ["{ card: { x: 2 } }", "{ card: { x: 1, y: \"up\" } }", "{ card: { x: 1, y: 2, z: 3 } }", "$position"]
    {
        let source = format!("page study\n  placements: {value}\n\nthing card\n");
        let (file, diagnostics) = parse_file("pages/study.dsn", source.as_bytes());
        assert!(file.is_none());
        assert_eq!(diagnostics[0].code, "D2406", "{value}: {diagnostics:?}");
    }
}

#[test]
fn template_files_stay_separate_from_page_workspaces() {
    let template =
        "// Reusable definition.\n\nthing card\n  structure.template: true\n\n// Template file tail.\n";
    let files = [
        ("package.dsn".to_string(), b"desen 1\n\npackage a/b\n".to_vec()),
        ("pages/work.dsn".to_string(), b"page work\n".to_vec()),
        ("templates/card.dsn".to_string(), template.as_bytes().to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    assert_eq!(package.pages.keys().map(String::as_str).collect::<Vec<_>>(), ["work"]);
    let printed = desen_core::syntax::format_package(&package);
    assert!(printed.iter().any(|(path, text)| path == "templates/card.dsn" && text == template));
    assert!(!printed.iter().any(|(path, _)| path == "pages/card.dsn"));
}

#[test]
fn page_and_template_file_names_have_separate_namespaces() {
    let files = [
        ("package.dsn".to_string(), b"desen 1\n\npackage a/b\n".to_vec()),
        ("pages/card.dsn".to_string(), b"page card\n\nthing card\n".to_vec()),
        ("templates/card.dsn".to_string(), b"thing card\n  structure.template: true\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    assert_eq!(package.pages.len(), 1);
    assert_eq!(package.templates.len(), 1);
    assert_eq!(
        package.source_trees().map(|(path, _)| path).collect::<Vec<_>>(),
        ["pages/card.dsn", "templates/card.dsn"]
    );
}

#[test]
fn packages_keep_templates_separate_and_derive_screens_from_pages() {
    let files = [
        ("package.dsn".to_string(), b"desen 1\n\npackage a/b\n".to_vec()),
        (
            "pages/work.dsn".to_string(),
            b"page work\n\nthing home\n  structure.screen: true\n\nthing study\n".to_vec(),
        ),
        ("templates/button.dsn".to_string(), b"thing button\n  structure.template: true\n".to_vec()),
        ("pages/empty.dsn".to_string(), b"page empty\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    assert!(package.pages["empty"].trees.is_empty());
    assert_eq!(package.pages["work"].trees.len(), 2);
    assert_eq!(package.screens().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["home"]);
    assert_eq!(package.templates().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["button"]);
    assert_eq!(package.trees().count(), 2);
    assert_eq!(package.source_trees().count(), 3);
    assert!(package.pages["work"].trees.iter().all(|tree| tree.root().unwrap().file.is_none()));
    let printed = desen_core::syntax::format_package(&package);
    assert_eq!(
        printed.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(),
        ["package.dsn", "pages/empty.dsn", "pages/work.dsn", "templates/button.dsn"]
    );
}

/// L02 §7.2 / L10 parse: the same SVG subset guard owns package admission.
#[test]
fn package_parse_reports_svg_subset_errors_and_keeps_valid_file_identity() {
    use desen_core::value::FileRef;
    let invalid = FileRef::new(
        "bad.svg",
        "image/svg+xml",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><filter/></svg>"##.to_vec(),
    );
    let valid = FileRef::new(
        "good.svg",
        "image/svg+xml",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><rect width="4" height="4" fill="#f00"/></svg>"##.to_vec(),
    );
    let files = vec![
        ("package.dsn".to_string(), Content::from_bytes("package.dsn", b"desen 1\n\npackage a/b\n".to_vec())),
        ("assets/vectors/bad.svg".to_string(), Content::File(invalid.clone())),
        ("assets/vectors/good.svg".to_string(), Content::File(valid.clone())),
    ];
    let folder = read_folder(files, &[]);
    let codes: Vec<_> = folder.diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(
        codes,
        [("assets/vectors/bad.svg", "D6301")],
        "a well-formed unsupported SVG must fail during package parsing"
    );
    assert_eq!(folder.unparsed, ["assets/vectors/bad.svg"]);
    assert_eq!(folder.vectors.len(), 1, "the rejected file contributes no native asset");
    let asset = &folder.vectors[0];
    assert_eq!(asset.name, "good");
    assert!(FileRef::ptr_eq(&asset.data, &valid), "admission keeps the actual input file alias");
    assert_eq!(asset.data.bytes(), valid.bytes());
    assert_eq!(asset.data.mime_type(), valid.mime_type());
    let (_, diagnostics) = parse_package(&[
        ("package.dsn".into(), b"desen 1\n\npackage a/b\n".to_vec()),
        ("assets/vectors/bad.svg".into(), invalid.bytes().unwrap().to_vec()),
        ("assets/vectors/good.svg".into(), valid.bytes().unwrap().to_vec()),
    ]);
    let codes: Vec<_> = diagnostics.iter().map(|d| (d.file.as_str(), d.code)).collect();
    assert_eq!(codes, [("assets/vectors/bad.svg", "D6301")], "parse_package uses the same parse guard");
}
