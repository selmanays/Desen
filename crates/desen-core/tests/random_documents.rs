//! Random documents and random text (docs/engineering.md, "Testler"): a
//! seeded generator builds documents, and for every printable one
//! parse(format(d)) = N(d) and format is idempotent (08 §5.3). Mutated
//! sample texts must never make the lexer or parser panic, and any mutated
//! text that parses must round-trip.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use desen_core::syntax::document::{
    Axis, Collection, Contract, Field, File, FileNote, LineNote, Member, MemberDecl, ModeValue, Note, Param,
    Sample, Thing, ThingId, ThingTree, TypeDecl, VarEntry,
};
use desen_core::syntax::node::{
    BinaryOp, DeclEntry, EventDecl, MatchArm, MatchSubject, NameOrHole, Node, TimerOp, UnaryOp,
};
use desen_core::syntax::normal::normalize_file;
use desen_core::syntax::{format_file, parse_file};
use desen_core::value::{Color, Record, Value};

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

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const NAMES: [&str; 14] = [
    "a",
    "item",
    "focus-visible",
    "x-1",
    "on",
    "if",
    "thing",
    "copy",
    "to",
    "_b",
    "label",
    "size",
    "end",
    "v2",
];
const VARS: [&str; 6] = ["a", "item", "count", "b_2", "x", "selection"];
const KEYS: [&str; 16] = [
    "layout.flow",
    "geometry.size.width",
    "appearance.fill.color",
    "content.text.value",
    "interaction.pointer.click",
    "interaction.keyboard.key(\"Enter\")",
    "events.on.press",
    "events.listen.list.interaction.pointer.press",
    "lifecycle.mount",
    "structure.instance",
    "state.local",
    "state.derived",
    "logic.when($a > 1)",
    "zeta.unknown",
    "alpha.beta.gamma",
    "accessibility.label",
];
const FUNCTIONS: [&str; 5] = ["count", "filter", "to-map", "f", "format-value"];

fn name(rng: &mut Rng) -> Rc<str> {
    Rc::from(*rng.pick(&NAMES))
}

fn var(rng: &mut Rng) -> Rc<str> {
    Rc::from(*rng.pick(&VARS))
}

fn text(rng: &mut Rng) -> Rc<str> {
    const PIECES: [&str; 12] =
        ["a", "Hello", " ", "{", "}", "\"", "\\", "\n", "\t", "\u{200B}", "é", "e\u{301}"];
    let n = rng.below(4);
    let mut s = String::new();
    for _ in 0..n {
        let piece: &&str = rng.pick(&PIECES);
        s.push_str(piece);
    }
    Rc::from(s.as_str())
}

fn comment(rng: &mut Rng) -> String {
    const PIECES: [&str; 6] = ["note", " x", "é", "a b", "//", "{"];
    let n = rng.below(3);
    let mut s = String::new();
    for _ in 0..n {
        let piece: &&str = rng.pick(&PIECES);
        s.push_str(piece);
    }
    s.trim_end().to_string()
}

fn comments(rng: &mut Rng) -> Vec<String> {
    if rng.chance(80) { Vec::new() } else { (0..1 + rng.below(2)).map(|_| comment(rng)).collect() }
}

fn line_note(rng: &mut Rng) -> Option<LineNote> {
    let note = LineNote { before: comments(rng), after: rng.chance(15).then(|| comment(rng)) };
    Some(note)
}

fn note(rng: &mut Rng) -> Option<Note> {
    Some(Note { before: comments(rng), after: rng.chance(15).then(|| comment(rng)), end: comments(rng) })
}

fn number(rng: &mut Rng) -> f64 {
    match rng.below(6) {
        0 => rng.below(100) as f64,
        1 => rng.below(1000) as f64 / 8.0,
        2 => -(rng.below(50) as f64),
        3 => 0.1 * rng.below(30) as f64,
        4 => {
            let x = f64::from_bits(rng.next());
            if x.is_finite() { x } else { 1.5 }
        }
        _ => 1e21,
    }
}

fn expr(node: Node) -> Value {
    Value::expr(node)
}

fn literal(rng: &mut Rng) -> Value {
    match rng.below(12) {
        0 => Value::Number(number(rng)),
        1 => Value::Length {
            px: if rng.chance(50) { 0.0 } else { number(rng) },
            pct: 1.0 + rng.below(100) as f64,
        },
        2 => Value::Flex(rng.below(4) as f64),
        3 => Value::Duration([0.0, 1500.0, 90_000.0, 7_200_000.0, 0.5, -3_600_000.0][rng.below(6)]),
        4 => Value::Angle(number(rng)),
        5 => Value::Color(Color {
            r: rng.next() as u8,
            g: rng.next() as u8,
            b: rng.next() as u8,
            a: rng.next() as u8,
        }),
        6 => Value::Text(text(rng)),
        7 => Value::Boolean(rng.chance(50)),
        8 => Value::None,
        9 => Value::Symbol(name(rng)),
        10 => Value::Path(Rc::from("geometry.size.width")),
        _ => Value::symbol("prevent"),
    }
}

fn lvalue(rng: &mut Rng, depth: usize) -> Value {
    let mut v = expr(Node::Var { name: var(rng) });
    for _ in 0..rng.below(3) {
        v = match rng.below(3) {
            0 => expr(Node::Member { target: v, name: name(rng) }),
            1 => expr(Node::Index { target: v, index: expression(rng, depth + 1) }),
            _ => expr(Node::Select {
                target: v,
                field: name(rng),
                value: expression(rng, depth + 1),
                tree: rng.chance(50),
            }),
        };
    }
    v
}

fn thingref(rng: &mut Rng, depth: usize) -> Value {
    match rng.below(5) {
        0 => expr(Node::Thing {
            name: name(rng),
            keys: (0..rng.below(2)).map(|_| expression(rng, depth + 1)).collect(),
        }),
        1 => expr(Node::ThingId { id: expression(rng, depth + 1) }),
        2 => expr(Node::SelfRef),
        3 => expr(Node::Parent),
        _ => expr(Node::Hole),
    }
}

fn record(rng: &mut Rng, depth: usize) -> Value {
    let n = rng.below(4);
    let mut entries: Vec<(Rc<str>, Value)> = Vec::new();
    for i in 0..n {
        let key: Rc<str> = match rng.below(3) {
            0 => name(rng),
            1 => Rc::from(format!("k{i}.x").as_str()),
            _ => Rc::from(format!("key {i}").as_str()),
        };
        if entries.iter().any(|(k, _)| *k == key) {
            continue;
        }
        entries.push((key, expression(rng, depth + 1)));
    }
    if entries.iter().all(|(_, v)| v.is_plain()) {
        Value::record(entries.into_iter().collect::<Record>())
    } else {
        expr(Node::Record { entries })
    }
}

fn pattern(rng: &mut Rng, depth: usize) -> Value {
    match rng.below(9) {
        0 => expr(Node::Wild),
        1 => Value::Number(rng.below(9) as f64 - 4.0),
        2 => Value::Text(text(rng)),
        3 => Value::symbol("sm"),
        4 => expr(Node::TypeTest { ty: expr(Node::TBuiltin { name: Rc::from("number"), args: Vec::new() }) }),
        5 => expr(Node::TypeTest { ty: expr(Node::TNamed { package: None, name: Rc::from("Draft") }) }),
        6 if depth < 5 => expr(Node::Alt { options: vec![Value::symbol("a"), Value::symbol("b")] }),
        7 => expr(Node::Hole),
        _ => Value::Boolean(true),
    }
}

fn expression(rng: &mut Rng, depth: usize) -> Value {
    if depth > 4 || rng.chance(35) {
        return if rng.chance(70) { literal(rng) } else { expr(Node::Var { name: var(rng) }) };
    }
    let d = depth + 1;
    match rng.below(19) {
        0 => expr(Node::Var { name: var(rng) }),
        1 => thingref(rng, depth),
        2 => expr(Node::Variable {
            collection: Rc::from("color"),
            entry: Rc::from(if rng.chance(50) { "primary" } else { "4" }),
        }),
        3 => expr(Node::Qualified { package: Rc::from("ui"), name: name(rng) }),
        4 => {
            let mut args: Vec<Value> = (0..rng.below(3)).map(|_| expression(rng, d)).collect();
            if rng.chance(30) {
                args.push(expr(Node::Lambda { params: vec![var(rng)], body: expression(rng, d) }));
            }
            expr(Node::Call { function: Rc::from(*rng.pick(&FUNCTIONS)), args })
        }
        5 => expr(Node::Member { target: expression(rng, d), name: name(rng) }),
        6 => expr(Node::StateOf { target: expr(Node::SelfRef), name: var(rng) }),
        7 => expr(Node::Apply { target: expr(Node::Event), args: vec![expression(rng, d)] }),
        8 => expr(Node::Index { target: expression(rng, d), index: expression(rng, d) }),
        9 => expr(Node::Unary {
            operator: if rng.chance(50) { UnaryOp::Minus } else { UnaryOp::Not },
            operand: expression(rng, d),
        }),
        10 | 11 => {
            const OPS: [BinaryOp; 15] = [
                BinaryOp::Add,
                BinaryOp::Sub,
                BinaryOp::Mul,
                BinaryOp::Div,
                BinaryOp::Eq,
                BinaryOp::Ne,
                BinaryOp::Lt,
                BinaryOp::Le,
                BinaryOp::Gt,
                BinaryOp::Ge,
                BinaryOp::In,
                BinaryOp::NotIn,
                BinaryOp::And,
                BinaryOp::Or,
                BinaryOp::Coalesce,
            ];
            expr(Node::Binary {
                operator: *rng.pick(&OPS),
                left: expression(rng, d),
                right: expression(rng, d),
            })
        }
        12 => expr(Node::Cond {
            test: expression(rng, d),
            then: expression(rng, d),
            otherwise: expression(rng, d),
        }),
        13 => {
            let items: Vec<Value> = (0..rng.below(6)).map(|_| expression(rng, d)).collect();
            if items.iter().all(Value::is_plain) { Value::list(items) } else { expr(Node::List { items }) }
        }
        14 => record(rng, depth),
        15 => {
            let mut parts = vec![Value::Text(text(rng))];
            parts.push(match rng.below(3) {
                0 => expr(Node::Var { name: var(rng) }),
                1 => Value::Number(3.0),
                _ => expr(Node::Call {
                    function: Rc::from("count"),
                    args: vec![expr(Node::Var { name: var(rng) })],
                }),
            });
            parts.push(Value::Text(text(rng)));
            expr(Node::Text { parts })
        }
        16 => {
            let arms: Vec<MatchArm> = (0..rng.below(6))
                .map(|i| MatchArm {
                    pattern: if i == 0 { pattern(rng, d) } else { expr(Node::Wild) },
                    value: item(rng, d),
                })
                .collect();
            expr(Node::Match { subject: MatchSubject::Subject(expression(rng, d)), arms })
        }
        17 => {
            let arms = vec![
                MatchArm { pattern: expression(rng, d), value: item(rng, d) },
                MatchArm { pattern: expr(Node::Wild), value: item(rng, d) },
            ];
            expr(Node::Match { subject: MatchSubject::Guard, arms })
        }
        _ => expr(Node::Match {
            subject: MatchSubject::Tuple(vec![expression(rng, d), expression(rng, d)]),
            arms: vec![MatchArm {
                pattern: expr(Node::Tuple { items: vec![pattern(rng, d), pattern(rng, d)] }),
                value: item(rng, d),
            }],
        }),
    }
}

fn some_expr(rng: &mut Rng, depth: usize) -> Value {
    loop {
        let v = expression(rng, depth);
        if !v.is_none() {
            return v;
        }
    }
}

fn item(rng: &mut Rng, depth: usize) -> Value {
    if depth > 4 || rng.chance(40) {
        return expression(rng, depth);
    }
    let d = depth + 1;
    let node = match rng.below(25) {
        0 => Node::Set { target: lvalue(rng, d), value: item(rng, d) },
        1 => Node::Let { name: var(rng), value: item(rng, d) },
        2 => Node::Toggle { target: lvalue(rng, d), item: rng.chance(50).then(|| some_expr(rng, d)) },
        3 => Node::Increment { target: lvalue(rng, d), by: rng.chance(50).then(|| some_expr(rng, d)) },
        4 => Node::Add {
            value: expression(rng, d),
            target: lvalue(rng, d),
            at: rng.chance(50).then(|| some_expr(rng, d)),
        },
        5 => Node::Remove { value: expression(rng, d), target: lvalue(rng, d) },
        6 => Node::Show { thing: thingref(rng, d) },
        7 => Node::Hide { thing: thingref(rng, d) },
        8 => Node::Focus { thing: if rng.chance(30) { Value::None } else { thingref(rng, d) } },
        9 => Node::Scroll { thing: thingref(rng, d), to: expression(rng, d), animated: rng.chance(50) },
        10 => {
            if rng.chance(30) {
                Node::Navigate { screen: None, arguments: None, replace: false, back: true }
            } else {
                Node::Navigate {
                    screen: Some(NameOrHole::Name(Rc::from("chat"))),
                    arguments: rng.chance(50).then(|| record(rng, d)),
                    replace: rng.chance(50),
                    back: false,
                }
            }
        }
        11 => {
            if rng.chance(50) {
                Node::Open { url: true, target: expression(rng, d), arguments: None }
            } else {
                Node::Open {
                    url: false,
                    target: Value::Text(Rc::from("settings")),
                    arguments: rng.chance(50).then(|| record(rng, d)),
                }
            }
        }
        12 => Node::Copy { value: expression(rng, d) },
        13 => {
            let target_name = Rc::from(if rng.chance(50) { "save" } else { "system.clipboard.write" });
            let target = hole_or(rng, target_name);
            let arguments = if target == NameOrHole::Hole {
                Vec::new()
            } else {
                vec![(Rc::from("id"), expression(rng, d)), (Rc::from("title"), expression(rng, d))]
            };
            Node::Invoke { target, arguments }
        }
        14 => Node::Cancel { handle: expression(rng, d) },
        15 => {
            let n = var(rng);
            Node::Reload { source: hole_or(rng, n) }
        }
        16 => {
            let n = name(rng);
            Node::Emit { event: hole_or(rng, n), payload: rng.chance(50).then(|| record(rng, d)) }
        }
        17 => {
            let n = var(rng);
            Node::Undo { state: hole_or(rng, n) }
        }
        18 => {
            let n = var(rng);
            Node::Redo { state: hole_or(rng, n) }
        }
        19 | 20 => Node::If {
            test: expression(rng, d),
            then: item(rng, d),
            otherwise: rng.chance(50).then(|| some_item(rng, d)),
        },
        21 => Node::Each {
            source: expression(rng, d),
            item: var(rng),
            index: rng.chance(50).then(|| var(rng)),
            body: item(rng, d),
        },
        22 => Node::Timer {
            op: *rng.pick(&[TimerOp::After, TimerOp::Every, TimerOp::Debounce, TimerOp::Throttle]),
            delay: Value::Duration(500.0),
            body: item(rng, d),
        },
        23 => {
            let n = var(rng);
            Node::ClearHistory { state: hole_or(rng, n) }
        }
        _ => {
            let items: Vec<Value> = (0..rng.below(4)).map(|_| item(rng, d)).collect();
            return if items.iter().all(Value::is_plain) {
                Value::list(items)
            } else {
                expr(Node::List { items })
            };
        }
    };
    expr(node)
}

fn hole_or(rng: &mut Rng, name: Rc<str>) -> NameOrHole {
    if rng.chance(15) { NameOrHole::Hole } else { NameOrHole::Name(name) }
}

fn some_item(rng: &mut Rng, depth: usize) -> Value {
    loop {
        let v = item(rng, depth);
        if !v.is_none() {
            return v;
        }
    }
}

fn type_value(rng: &mut Rng, depth: usize) -> Value {
    let d = depth + 1;
    match rng.below(if depth > 2 { 3 } else { 7 }) {
        0 => expr(Node::TBuiltin {
            name: Rc::from(*rng.pick(&["text", "number", "boolean", "color"])),
            args: Vec::new(),
        }),
        1 => {
            expr(Node::TNamed { package: rng.chance(30).then(|| Rc::from("desen")), name: Rc::from("Point") })
        }
        2 => expr(Node::TSymbol { name: Rc::from(*rng.pick(&["sm", "md", "lg"])) }),
        3 => expr(Node::TBuiltin { name: Rc::from("list"), args: vec![type_value(rng, d)] }),
        4 => expr(Node::TRecord {
            fields: vec![(Rc::from("a"), type_value(rng, d)), (Rc::from("b"), type_value(rng, d))],
        }),
        5 => expr(Node::TUnion { members: vec![type_value(rng, d), type_value(rng, d), type_value(rng, d)] }),
        _ => expr(Node::TOptional { ty: type_value(rng, d) }),
    }
}

fn property_value(rng: &mut Rng, key: &str) -> Value {
    match key {
        "state.local" | "state.derived" if rng.chance(80) => {
            let entries = (0..1 + rng.below(3))
                .map(|i| DeclEntry {
                    name: Rc::from(format!("v{i}").as_str()),
                    ty: rng.chance(50).then(|| {
                        let t = type_value(rng, 0);
                        if rng.chance(20) { expr(Node::TBind { ty: t }) } else { t }
                    }),
                    value: rng.chance(60).then(|| some_expr(rng, 1)),
                    key: rng.chance(20).then(|| text(rng)),
                })
                .collect();
            expr(Node::Declarations { entries })
        }
        _ => item(rng, 0),
    }
}

fn thing(rng: &mut Rng, things: &mut Vec<Thing>, level: usize) -> ThingId {
    let id = ThingId(things.len() as u32);
    things.push(Thing::new(&name(rng)));
    let mut arguments = BTreeMap::new();
    for _ in 0..rng.below(3) {
        arguments.insert(name(rng).to_string(), Member { value: item(rng, 0), note: line_note(rng) });
    }
    let mut properties: Vec<(String, Member)> = Vec::new();
    for _ in 0..rng.below(5) {
        let key = *rng.pick(&KEYS);
        if properties.iter().any(|(k, _)| k == key) {
            continue;
        }
        properties.push((key.to_string(), Member { value: property_value(rng, key), note: line_note(rng) }));
    }
    if rng.chance(20) {
        let entries = vec![
            EventDecl { name: Rc::from("press"), payload: None },
            EventDecl { name: Rc::from("pick"), payload: Some(type_value(rng, 0)) },
        ];
        properties
            .push(("events.custom".to_string(), Member::new(expr(Node::EventDeclarations { entries }))));
    }
    if rng.chance(20) {
        let entries = vec![DeclEntry {
            name: Rc::from("m"),
            ty: None,
            value: Some(expr(Node::MemberCall {
                member: Rc::from("messages"),
                args: vec![(Rc::from("id"), expr(Node::Var { name: Rc::from("a") }))],
            })),
            key: None,
        }];
        properties.push(("data.binding".to_string(), Member::new(expr(Node::Declarations { entries }))));
    }
    if rng.chance(20) {
        let repeat = Node::Repeat {
            source: expression(rng, 1),
            item: Some(var(rng)),
            index: rng.chance(50).then(|| var(rng)),
            key: rng.chance(50).then(|| some_expr(rng, 1)),
        };
        properties.push(("structure.each".to_string(), Member::new(expr(repeat))));
    }
    let mut children = Vec::new();
    if level < 3 {
        for _ in 0..rng.below(3) {
            children.push(thing(rng, things, level + 1));
        }
    }
    let t = &mut things[id.0 as usize];
    t.arguments = arguments;
    t.properties = properties;
    t.children = children;
    t.note = note(rng);
    id
}

fn thing_file(rng: &mut Rng) -> File {
    let mut things = Vec::new();
    let root = thing(rng, &mut things, 0);
    things[0].file = Some(FileNote { head: comments(rng), tail: comments(rng) });
    File::Thing(ThingTree { things, root })
}

fn contract_file(rng: &mut Rng) -> File {
    let types = (0..1 + rng.below(3))
        .map(|i| TypeDecl {
            name: format!("T{}", rng.below(5) + i),
            key: None,
            fields: if rng.chance(50) {
                Vec::new()
            } else {
                vec![Field { name: "a".to_string(), ty: type_value(rng, 0), note: line_note(rng) }]
            },
            alias: None,
            note: note(rng),
        })
        .collect();
    let data = (0..rng.below(3))
        .map(|i| MemberDecl {
            name: format!("m{i}"),
            params: (0..rng.below(7))
                .map(|p| Param { name: format!("p{p}"), ty: type_value(rng, 0) })
                .collect(),
            result: type_value(rng, 0),
            options: vec![(
                "errors".to_string(),
                Member { value: Value::list(vec![Value::symbol("conflict")]), note: line_note(rng) },
            )],
            note: note(rng),
        })
        .collect();
    File::Contract(Contract {
        types,
        data,
        actions: Vec::new(),
        file: Some(FileNote { head: comments(rng), tail: comments(rng) }),
    })
}

fn variables_file(rng: &mut Rng) -> File {
    let entries = (0..rng.below(4))
        .map(|i| {
            if rng.chance(50) {
                VarEntry {
                    name: format!("e{i}"),
                    value: expression(rng, 1),
                    modes: None,
                    note: Some(Note { before: comments(rng), after: None, end: Vec::new() }),
                }
            } else {
                VarEntry {
                    name: i.to_string(),
                    value: Value::None,
                    modes: Some(vec![ModeValue {
                        mode: "light".to_string(),
                        value: literal(rng),
                        note: line_note(rng),
                    }]),
                    note: note(rng),
                }
            }
        })
        .collect();
    File::Variables(Collection {
        name: "color".to_string(),
        ty: type_value(rng, 0),
        axis: rng.chance(50).then(|| Axis {
            name: "scheme".to_string(),
            modes: vec!["light".into(), "dark".into()],
            note: line_note(rng),
        }),
        entries,
        note: note(rng),
        file: None,
    })
}

fn sample_file(rng: &mut Rng) -> File {
    File::Sample(Sample {
        name: "drafts".to_string(),
        options: vec![("value".to_string(), Member { value: item(rng, 0), note: line_note(rng) })],
        note: note(rng),
        file: Some(FileNote { head: comments(rng), tail: comments(rng) }),
    })
}

fn path_of(file: &File) -> &'static str {
    match file {
        File::Thing(_) => "templates/doc.dsn",
        File::Contract(_) => "contract.dsn",
        File::Variables(_) => "variables/color.dsn",
        File::Sample(_) => "samples/drafts.dsn",
        _ => "types.dsn",
    }
}

fn with_root_name(file: File) -> File {
    match file {
        File::Thing(mut tree) => {
            tree.things[0].name = "doc".to_string();
            File::Thing(tree)
        }
        other => other,
    }
}

#[test]
fn random_documents_round_trip() {
    let seed = std::env::var("DESEN_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0xDE5E_0001);
    let mut rng = Rng(seed);
    let mut printed_count = 0;
    let total = std::env::var("DESEN_COUNT").ok().and_then(|s| s.parse().ok()).unwrap_or(1500);
    for n in 0..total {
        let file = with_root_name(match n % 5 {
            0 | 1 => thing_file(&mut rng),
            2 => contract_file(&mut rng),
            3 => variables_file(&mut rng),
            _ => sample_file(&mut rng),
        });
        let Some(text) = format_file(&file) else { continue };
        printed_count += 1;
        let path = path_of(&file);
        let (parsed, diagnostics) = parse_file(path, text.as_bytes());
        let parsed = parsed.unwrap_or_else(|| {
            panic!("document {n} prints text that does not parse:\n{text}\n{diagnostics:#?}")
        });
        if parsed != normalize_file(&file) {
            if let Ok(dir) = std::env::var("DESEN_DEBUG_DIR") {
                std::fs::write(format!("{dir}/parsed.txt"), format!("{parsed:#?}")).unwrap();
                std::fs::write(format!("{dir}/normal.txt"), format!("{:#?}", normalize_file(&file))).unwrap();
            }
            panic!("document {n}: parse(format(d)) != N(d)\n{text}");
        }
        assert_eq!(
            format_file(&parsed).as_deref(),
            Some(text.as_str()),
            "document {n}: format is not idempotent"
        );
    }
    eprintln!("{printed_count} of {total} printable");
    assert!(printed_count * 10 >= total * 9, "only {printed_count} of {total} documents were printable");
}

fn corpus() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/project/desen.package");
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn mutated_texts_never_panic_and_round_trip() {
    let corpus = corpus();
    let seed = std::env::var("DESEN_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x0BAD_5EED);
    let mut rng = Rng(seed);
    const INSERTS: [&[u8]; 16] = [
        b" ", b"\n", b"  ", b"-", b"//", b"\"", b"{", b"}", b"[", b"]", b"(", b")", b"$", b"?", b"\t",
        b"\xFF",
    ];
    let mut parsed_count = 0;
    let count = std::env::var("DESEN_COUNT").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    for n in 0..count {
        let (path, text) = &corpus[n % corpus.len()];
        let mut bytes = text.as_bytes().to_vec();
        for _ in 0..1 + rng.below(3) {
            if bytes.is_empty() {
                break;
            }
            let at = rng.below(bytes.len());
            match rng.below(4) {
                0 => {
                    bytes.remove(at);
                }
                1 => {
                    let insert = rng.pick(&INSERTS);
                    bytes.splice(at..at, insert.iter().copied());
                }
                2 => bytes[at] = rng.next() as u8,
                _ => {
                    let end = (at + rng.below(40)).min(bytes.len());
                    let chunk: Vec<u8> = bytes[at..end].to_vec();
                    let to = rng.below(bytes.len());
                    bytes.splice(to..to, chunk);
                }
            }
        }
        let (file, diagnostics) = parse_file(path, &bytes);
        match file {
            None => assert_eq!(diagnostics.len(), 1),
            Some(file) => {
                parsed_count += 1;
                let text = format_file(&file)
                    .unwrap_or_else(|| panic!("mutant {n} of {path} parses but has no text"));
                let (again, d) = parse_file(path, text.as_bytes());
                let again = again
                    .unwrap_or_else(|| panic!("mutant {n}: printed text does not parse\n{text}\n{d:#?}"));
                assert!(again == file, "mutant {n} of {path}: parse(fmt(t)) != parse(t)\n{text}");
                assert_eq!(format_file(&again).as_deref(), Some(text.as_str()));
            }
        }
    }
    assert!(parsed_count > 100, "only {parsed_count} mutants parsed");
}

#[test]
fn random_bytes_never_panic() {
    let mut rng = Rng(42);
    const ALPHABET: &[u8] =
        b"thing a:.$@{}[]()\"\\-+*/<>=!?|,# \n  0123456789 ifthenelse match not in // \t\r%&;'`~^_xyzT";
    for n in 0..4000 {
        let len = rng.below(120);
        let bytes: Vec<u8> = (0..len)
            .map(|_| if rng.chance(95) { ALPHABET[rng.below(ALPHABET.len())] } else { rng.next() as u8 })
            .collect();
        for path in ["screens/a.dsn", "package.dsn", "contract.dsn", "variables/c.dsn", "samples/a.dsn"] {
            let (file, diagnostics) = parse_file(path, &bytes);
            if let Some(file) = file {
                let text = format_file(&file).unwrap_or_else(|| panic!("case {n}: parses but has no text"));
                assert!(parse_file(path, text.as_bytes()).0.as_ref() == Some(&file), "case {n}: {text}");
            } else {
                assert_eq!(diagnostics.len(), 1);
            }
        }
        let source = String::from_utf8_lossy(&bytes);
        let _ = desen_core::syntax::parse_value("x.y", &source);
        let _ = desen_core::syntax::parse_expr(&source);
        let _ = desen_core::syntax::parse_key(&source);
    }
}
