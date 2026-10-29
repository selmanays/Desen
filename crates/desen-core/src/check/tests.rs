//! Checker tests: one negative case per code, and cases that must stay
//! clean.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::{check_files, check_package, check_value};
use crate::diag::{Diagnostic, Severity};

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

fn run(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let mut all: Vec<(String, Vec<u8>)> =
        files.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect();
    if !all.iter().any(|(p, _)| p == "package.dsn") {
        all.push(("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()));
    }
    check_files(&all).1
}

fn show(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|d| {
            let place = d.location.map_or(String::new(), |l| {
                format!("{}:{}-{}:{}", l.line, l.column, l.end_line, l.end_column)
            });
            format!(
                "{} {place} {} {} [{}]",
                d.file,
                d.code,
                d.message,
                d.identity.clone().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A screen `home` whose root body is `body` (already indented by two).
fn home(body: &str) -> String {
    format!("thing home\n{body}")
}

fn expect(code: &str, files: &[(&str, &str)]) {
    let diagnostics = run(files);
    assert!(
        diagnostics.iter().any(|d| d.code == code),
        "expected {code}, got:\n{}\nfor:\n{}",
        show(&diagnostics),
        files.iter().map(|(p, t)| format!("--- {p}\n{t}")).collect::<String>()
    );
    // A parse error would mean the case tests the parser, not the checker.
    assert!(
        !diagnostics.iter().any(|d| d.code.starts_with("D0") && d.code != "D0118"),
        "parse error:\n{}",
        show(&diagnostics)
    );
}

fn expect_home(code: &str, body: &str) {
    expect(code, &[("screens/home.dsn", &home(body))]);
}

fn clean(files: &[(&str, &str)]) {
    let diagnostics = run(files);
    assert!(diagnostics.is_empty(), "expected no diagnostics, got:\n{}", show(&diagnostics));
}

fn clean_home(body: &str) {
    clean(&[("screens/home.dsn", &home(body))]);
}

// ---- Names and scopes --------------------------------------------------------

#[test]
fn names_and_scopes() {
    expect_home("D1001", "  state.local: { $a = 1 }\n\n  thing child\n    state.local: { $a = 2 }\n");
    expect_home(
        "D1001",
        "  state.local: { $a = 1 }\n  content.text.value: \"{count(filter([1], $a -> $a > 0))}\"\n",
    );
    expect_home("D1001", "  state.local: { $a = 1 }\n  interaction.pointer.click: let $a = 2\n");
    expect_home("D1005", "  state.local: { $item = 1 }\n");
    expect_home("D1006", "  content.text.value: $missing\n");
    expect_home("D1007", "  accessibility.relations.controls: @nowhere\n");
    expect_home(
        "D1002",
        "  accessibility.relations.controls: @x\n\n  thing a\n\n    thing x\n\n  thing b\n\n    thing x\n",
    );
    expect_home(
        "D1003",
        "  accessibility.relations.controls: @row\n\n  thing row\n    structure.each: [a, b]\n",
    );
    expect_home(
        "D1605",
        "  accessibility.relations.controls: @cell[a][b]\n\n  thing row\n    structure.each: [a, b]\n\n    thing cell\n",
    );
    expect_home("D1008", "  thing a\n\n  thing a\n");
}

#[test]
fn let_scopes_and_unread_lets() {
    expect_home("D2105", "  interaction.pointer.click: [\n    let $a = 1,\n    focus self,\n  ]\n");
    expect_home("D2105", "  interaction.pointer.click: let $a = 1\n");
    let unread = run(&[(
        "screens/home.dsn",
        "thing home\n  interaction.pointer.click: [\n    let $a = 1,\n    focus self,\n  ]\n",
    )]);
    let d = unread.iter().find(|d| d.code == "D2105").unwrap();
    assert_eq!(d.location.map(|l| (l.line, l.column)), Some((5, 5)));
    let events = run(&[("screens/home.dsn", "thing home\n  events.custom: [else]\n")]);
    let d = events.iter().find(|d| d.code == "D1005").unwrap();
    assert_eq!(d.identity.as_deref(), Some("pages/home.dsn#home@events.custom:else"));
    clean_home(
        "  state.local: { $n = 0 }\n  interaction.pointer.click: [\n    let $a = 1,\n    set $n = $a,\n  ]\n",
    );
    // Sibling lists and lambdas may reuse a name.
    clean_home(
        "  state.local: { $n = 0 }\n  interaction.pointer.click: [\n    if $n > 0 then [\n      let $a = 1,\n      set $n = $a,\n    ] else [\n      let $a = 2,\n      set $n = $a,\n    ],\n  ]\n",
    );
}

// ---- Keys and paths ------------------------------------------------------------

#[test]
fn keys_and_classes() {
    expect_home("D2101", "  appearance.fill: #FFFFFF\n");
    expect_home("D2102", "  geometry.sizes: 1\n");
    expect_home("D2104", "  geometry.space.bounds: 1\n");
    expect_home("D2701", "  state.local: { $n = 0 }\n  interaction.keyboard.shortcut: set $n = 1\n");
    expect_home("D2701", "  state.local: { $n = 0 }\n  interaction.pointer.click(primary): set $n = 1\n");
    expect_home("D2108", "  state.local: { $n = 0 }\n  interaction.keyboard.key(\"Return\"): set $n = 1\n");
    expect_home(
        "D2108",
        "  state.local: { $n = 0 }\n  interaction.keyboard.shortcut(\"mod+cmd+s\"): set $n = 1\n",
    );
    expect_home(
        "D3706",
        "  state.local: { $n = 0 }\n  interaction.keyboard.key(\"Enter\", press): set $n = 1\n",
    );
    expect_home(
        "D3707",
        "  state.local: { $n = 0 }\n  interaction.keyboard.key(\"Enter\"): set $n = 1\n  interaction.keyboard.key(\"Enter\", release): set $n = 2\n  interaction.keyboard.key(\"Enter\", press): set $n = 3\n",
    );
    expect_home(
        "D3703",
        "  state.local: { $n = 0 }\n  events.capture.interaction.pointer.hover: set $n = 1\n",
    );
}

#[test]
fn line_values() {
    expect_home("D2106", "  structure.spread: { geometry.space.bounds: 1 }\n");
    expect_home("D2106", "  structure.spread: { geometry.size.width: \"wide\" }\n");
    expect_home(
        "D2103",
        "  structure.spread: { appearance.border.radius.top: 1, appearance.border.radius.start: 2 }\n",
    );
    expect_home("D2103", "  appearance.border.radius.top: 1\n  appearance.border.radius.start: 2\n");
    clean_home("  layout.distribution.padding: 8\n  layout.distribution.padding.top: 4\n");
    expect_home("D2108", "  existence.opacity: 2\n");
    expect_home("D2108", "  layout.distribution.padding: 50%\n");
    expect_home("D2108", "  content.vector.path: \"L 0 0\"\n");
    expect_home("D2108", "  input.formatting.mask: \"##\\\\\"\n");
    expect_home("D2108", "  content.image.source: \"http://example.com/a.png\"\n");
    expect_home("D2108", "  accessibility.semantics.shortcut: \"shift+shift+a\"\n");
    expect_home("D2111", "  geometry.size.width: { height: 1 }\n");
    expect_home("D2112", "  geometry.size.width: none\n");
    expect_home("D2406", "  geometry.size.width: \"wide\"\n");
    expect_home("D2406", "  content.text.weight: bold\n");
    expect_home("D2107", "  state.local: { $n = 0 }\n  input.value: $n\n");
    clean_home(
        "  state.local: { $t = \"\" }\n  input.value: $t\n  input.type: line\n  accessibility.label: \"Name\"\n",
    );
    clean_home(
        "  geometry.size: fit\n  layout.distribution.padding.horizontal: 8\n  appearance.border.radius: 4\n  content.text.font: mono\n  interaction.cursor: pointer\n",
    );
}

/// 03 §9 item 9: a literal spread map whose every value is a constant is
/// property lines written as data, a D2113 warning; a spread whose values
/// come from data is not.
#[test]
fn constant_spread_maps_are_lines_written_as_data() {
    clean_home("  state.local: { $props: map<any> = {} }\n  structure.spread: $props\n");
    clean_home(
        "  state.local: { $color = #FF0000 }\n  \
         structure.spread: { appearance.fill.color: $color, content.text.value: \"Hi\" }\n",
    );
    clean_home("  structure.spread: {}\n");
    let body = home("  structure.spread: { appearance.fill.color: #FFFFFF, content.text.value: \"Hi\" }\n");
    let constants = run(&[("screens/home.dsn", body.as_str())]);
    let codes: Vec<&str> = constants.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D2113"], "{}", show(&constants));
    assert_eq!(constants[0].severity, Severity::Warning);
    assert_eq!(constants[0].identity.as_deref(), Some("pages/home.dsn#home@structure.spread"));
    // `var()` and constant calls are constants (05 §5.9).
    expect(
        "D2113",
        &[
            (
                "screens/home.dsn",
                "thing home\n  structure.spread: { appearance.fill.color: var(color.ink) }\n",
            ),
            ("variables/color.dsn", "variables color: color\n  ink: #111111\n"),
        ],
    );
    expect_home("D2113", "  structure.spread: { appearance.fill.color: rgb(13, 153, 255) }\n");
    // `check-value` sees the same map (05 §15.9).
    assert_eq!(value_codes("structure.spread", "{ appearance.fill.color: #FFFFFF }"), ["D2113"]);
}

/// 03 §9 item 10: a key of a literal spread map whose every leaf the lines
/// of the same layer always set never applies, a D2114 warning (§11.1). A
/// line that can be `none` falls through to the key (§11.2), and a line
/// that sets only some of the key's leaves leaves the others to it.
#[test]
fn spread_keys_that_lines_always_set_never_apply() {
    clean_home(
        "  appearance.fill.color: $dark ? #000000 : none\n  state.local: { $dark = false, $c = #FF0000 }\n  \
         structure.spread: { appearance.fill.color: $c }\n",
    );
    clean_home(
        "  layout.distribution.padding.top: 4\n  state.local: { $n = 8 }\n  \
         structure.spread: { layout.distribution.padding: $n }\n",
    );
    let body = home(
        "  appearance.fill.color: #000000\n  state.local: { $c = #FF0000 }\n  \
         structure.spread: { appearance.fill.color: $c }\n",
    );
    let overridden = run(&[("screens/home.dsn", body.as_str())]);
    let codes: Vec<&str> = overridden.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D2114"], "{}", show(&overridden));
    let d = &overridden[0];
    assert_eq!(d.severity, Severity::Warning);
    assert_eq!(d.identity.as_deref(), Some("pages/home.dsn#home@structure.spread"));
    // At the key's value, `$c`.
    let l = d.location.unwrap();
    assert_eq!((l.end_line, l.end_column - l.column), (l.line, 2));
    // Rank comes before coverage (§11.3 item 1), and several lines can
    // set a group key's leaves together.
    expect_home(
        "D2114",
        "  layout.distribution.padding: 8\n  state.local: { $n = 4 }\n  \
         structure.spread: { layout.distribution.padding.top: $n }\n",
    );
    expect_home(
        "D2114",
        "  layout.distribution.padding.horizontal: 8\n  layout.distribution.padding.vertical: 4\n  \
         state.local: { $n = 4 }\n  structure.spread: { layout.distribution.padding: $n }\n",
    );
    let both = run(&[(
        "screens/home.dsn",
        "thing home\n  appearance.fill.color: #000000\n  structure.spread: { appearance.fill.color: #FFFFFF }\n",
    )]);
    let codes: Vec<&str> = both.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D2113", "D2114"], "{}", show(&both));
    // A `var()` is never `none` when its collection's type is not optional.
    let token_line = |ty: &str| {
        run(&[
            (
                "screens/home.dsn",
                "thing home\n  appearance.fill.color: var(color.ink)\n  state.local: { $c = #FF0000 }\n  \
                 structure.spread: { appearance.fill.color: $c }\n",
            ),
            ("variables/color.dsn", &format!("variables color: {ty}\n  ink: #111111\n")),
        ])
    };
    let solid = token_line("color");
    assert!(solid.iter().any(|d| d.code == "D2114"), "{}", show(&solid));
    let optional = token_line("color?");
    assert!(!optional.iter().any(|d| d.code == "D2114" || d.is_error()), "{}", show(&optional));
    // Only lines of the same layer: an instance's spread is stronger than
    // its template root's lines, the root's own spread is not.
    let layers = run(&[
        (
            "screens/home.dsn",
            "thing home\n  state.local: { $c = #FF0000 }\n\n  thing tag\n    structure.instance: chip\n    \
             structure.spread: { appearance.fill.color: $c }\n",
        ),
        (
            "templates/chip.dsn",
            "thing chip\n  appearance.fill.color: #000000\n  structure.template: true\n  \
             structure.parameters: { $tint: color = #FF0000 }\n  structure.spread: { appearance.fill.color: $tint }\n",
        ),
    ]);
    assert!(!layers.iter().any(Diagnostic::is_error), "{}", show(&layers));
    let files: Vec<&str> = layers.iter().filter(|d| d.code == "D2114").map(|d| d.file.as_str()).collect();
    assert_eq!(files, ["templates/chip.dsn"], "{}", show(&layers));
}

#[test]
fn screen_root_sizes_reject_fill_through_their_contextual_type() {
    for key in ["geometry.size", "geometry.size.width", "geometry.size.height"] {
        for source in ["fill", "true ? 200 : fill"] {
            expect_home("D2406", &format!("  {key}: {source}\n"));
        }
        expect_home(
            "D2406",
            &format!("  structure.parameters: {{ $size: length | fill | fit = 200 }}\n  {key}: $size\n"),
        );
        expect_home(
            "D2406",
            &format!("  state.local: {{ $size: (length | fill | fit)? = 200 }}\n  {key}: $size\n"),
        );
        expect_home("D2106", &format!("  structure.spread: {{ {key}: fill }}\n"));
        clean_home(&format!("  {key}: self.responsive.viewport.width\n"));
        clean_home(&format!("  {key}: 50%\n"));
        clean_home(&format!(
            "  structure.parameters: {{ $size: length | fill | fit = fill }}\n  {key}: 200\n\n  thing child\n    {key}: $size\n"
        ));
        clean_home(&format!(
            "  structure.parameters: {{ $size: length | fit = 200 }}\n  {key}: $size\n\n  thing child\n    {key}: fill\n"
        ));
    }
    clean(&[
        ("screens/home.dsn", "thing home\n\n  thing child\n    structure.instance: panel\n"),
        (
            "templates/panel.dsn",
            "thing panel\n  structure.template: true\n  structure.parameters: { $size: length | fill | fit = fill }\n  geometry.size: $size\n",
        ),
    ]);
}

/// The ranges of engine record fields (schema/00 §13.2 item 4).
#[test]
fn engine_field_ranges() {
    expect_home(
        "D2108",
        "  appearance.fill.gradient: { kind: linear, stops: [{ at: 2, color: #000000 }] }\n",
    );
    // The diagnostic points at the field's value.
    let shadow = check_value("appearance.effect.shadow", "[{ blur: -4, color: #000000 }]");
    let [d] = shadow.diagnostics.as_slice() else { panic!("{}", show(&shadow.diagnostics)) };
    assert_eq!(d.location.map(|l| (l.line, l.column, l.end_column)), Some((1, 10, 12)));
    for (key, source) in [
        ("appearance.fill.gradient", "{ kind: linear, stops: [{ at: 2, color: #000000 }] }"),
        ("appearance.border.color", "{ kind: radial, stops: [{ at: -0.5, color: #000000 }] }"),
        ("appearance.effect.mask", "{ kind: linear, stops: [{ at: 1.5, color: #000000 }] }"),
        ("motion.animation.easing", "{ x1: 2, y1: 0, x2: 0.5, y2: 1 }"),
        ("motion.transition.easing", "{ x1: 0.5, y1: 0, x2: -1, y2: 1 }"),
        ("motion.keyframes", "[{ at: 0, values: {}, easing: { x1: 3, y1: 0, x2: 0, y2: 1 } }]"),
        ("motion.keyframes", "[{ at: 2, values: {} }]"),
        ("appearance.effect.shadow", "[{ y: 2, blur: -4, color: #000000 }]"),
        ("appearance.effect.filter", "[{ kind: grayscale, amount: 2 }]"),
        ("appearance.effect.filter", "[{ kind: brightness, amount: -1 }]"),
        ("content.canvas", "[{ kind: rect, opacity: 2 }]"),
        ("content.canvas", "[{ kind: rect, stroke-width: -1 }]"),
        ("content.canvas", "[{ kind: rect, radius: -2 }]"),
        ("content.canvas", "[{ kind: rect, fill: { kind: linear, stops: [{ at: 3, color: #000000 }] } }]"),
        ("appearance.effect.shadow", "[{ blur: -4, color: $c }]"),
        ("appearance.effect.shadow", "[{ color: #000000, x: 10% }]"),
        ("content.text.runs", "[{ start: 0, end: 1, size: -2 }]"),
        ("content.canvas", "[{ kind: label, size: -2 }]"),
    ] {
        let codes = value_codes(key, source);
        assert_eq!(codes, ["D2108"], "{key}: {source}");
    }
    for (key, source) in [
        (
            "appearance.fill.gradient",
            "{ kind: linear, stops: [{ at: 0, color: #000000 }, { at: 1, color: #FFFFFF }] }",
        ),
        ("motion.animation.easing", "{ x1: 0.2, y1: -1, x2: 0.8, y2: 2 }"),
        ("appearance.effect.shadow", "[{ x: -2, y: -2, blur: 0, spread: -1, color: #000000 }]"),
        ("appearance.effect.filter", "[{ kind: brightness, amount: 2 }, { kind: hue-rotate, amount: -400 }]"),
        ("content.canvas", "[{ kind: rect, opacity: 1, radius: 0, stroke-width: 2 }]"),
    ] {
        let codes = value_codes(key, source);
        assert!(codes.is_empty(), "{key}: {source}: {codes:?}");
    }
}

#[test]
fn static_leaves() {
    expect(
        "D2110",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: $x\n  structure.parameters: { $x: boolean = true }\n",
            ),
        ],
    );
    expect(
        "D2110",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.example: { n: now() }\n  structure.parameters: { $n: time? }\n",
            ),
        ],
    );
    expect_home("D3404", "  navigation.route: \"/{1}\"\n");
    expect_home("D3401", "  thing child\n    navigation.route: \"/a\"\n");
}

// ---- Types ------------------------------------------------------------------------

#[test]
fn written_types() {
    expect_home("D2402", "  state.local: { $l: list<text, number>? }\n");
    expect_home("D2402", "  state.local: { $n: number<text>? }\n");
    // `none` alone, at any depth, only as a contract action result or in
    // `handle<none>` (05 §3.1 item 4).
    expect_home("D2402", "  state.local: { $l: list<none> = [] }\n");
    expect_home("D2402", "  state.local: { $r: { a: none }? }\n");
    expect_home("D2402", "  state.local: { $m: map<list<none>>? }\n");
    expect("D2402", &[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A\n  a: list<none>\n")]);
    clean_home("  state.local: { $h: handle<none>?, $t: text | none, $s: handle<stream<text>>? }\n");
    expect_home("D2404", "  state.local: { $u: number | length = 1 }\n");
    expect_home("D2405", "  state.local: { $u: Missing? }\n");
    expect_home("D2405", "  state.local: { $u: desen::Missing? }\n");
    expect_home("D2410", "  state.local: { $f: action? }\n");
    expect_home("D2410", "  state.local: { $t: thing = self }\n");
    expect_home("D2411", "  state.local: { $l = [1] }\n");
    expect_home("D0118", "  state.local: { $a: bind text? }\n");
    expect("D2408", &[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A\n  a: A\n")]);
    expect("D2408", &[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A = B\n\ntype B = A\n")]);
    clean(&[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A\n  a: list<A>\n  b: A?\n")]);
    expect("D2409", &[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A key b\n  a: text\n")]);
    expect("D2409", &[("screens/home.dsn", "thing home\n"), ("types.dsn", "type A key a\n  a: text?\n")]);
}

#[test]
fn records() {
    expect_home("D2401", "  state.local: { $p: desen::Point = { x: 1, y: 2, z: 3 } }\n");
    expect_home("D2407", "  state.local: { $p: desen::Point = { x: 1 } }\n");
    expect_home("D2412", "  state.local: { $p: desen::Point = { x: 1, a.b: 2 } }\n");
    clean_home("  state.local: { $p: desen::Point = { x: 1, y: 2 } }\n  geometry.position.x: $p.x\n");
}

// ---- Expressions ------------------------------------------------------------------

#[test]
fn optionals_and_tests() {
    expect_home("D2301", "  state.local: { $n: number? }\n  geometry.size.width: $n + 1\n");
    expect_home("D2303", "  state.local: { $b: boolean? }\n  existence.visible: $b ? true : false\n");
    expect_home("D2303", "  state.local: { $n = 1 }\n  existence.visible: $n ? true : false\n");
    expect_home("D2304", "  state.local: { $t: text? }\n  existence.visible: $t and true\n");
    expect_home("D2308", "  state.local: { $t = \"\" }\n  content.text.value: $t ?? \"x\"\n");
    expect_home("D2308", "  state.local: { $t = \"\" }\n  existence.visible: $t != none\n");
    expect_home("D2309", "  content.text.value: event.value\n");
    // Narrowing lets an optional through where it is known present.
    clean_home("  state.local: { $n: number? }\n  geometry.size.width: $n != none ? $n + 1 : 0\n");
    clean_home("  state.local: { $p: desen::Point? }\n  geometry.size.width: $p == none ? 0 : $p.x\n");
}

#[test]
fn match_rules() {
    let states = "  state.local: { $s: a | b = a, $n = 0 }\n";
    expect_home("D2302", &format!("{states}  content.text.value: match $s {{ a: \"A\" }}\n"));
    expect_home("D2302", &format!("{states}  content.text.value: match {{ $n > 1: \"A\" }}\n"));
    expect_home("D2305", &format!("{states}  interaction.pointer.click: match $s {{ a: set $n = 1 }}\n"));
    expect_home(
        "D2306",
        &format!("{states}  content.text.value: match $s {{ a: \"A\", b: \"B\", _: \"C\" }}\n"),
    );
    expect_home("D2307", &format!("{states}  content.text.value: match $s {{ c: \"C\", _: \"\" }}\n"));
    clean_home(&format!("{states}  content.text.value: match $s {{ a: \"A\", b: \"B\" }}\n"));
    clean_home(&format!("{states}  interaction.pointer.click: match {{ $n > 1: set $n = 0, _: [] }}\n"));
}

#[test]
fn operators() {
    expect_home("D2403", "  state.local: { $b = true }\n  state.derived: { $x = $b ? 1deg : 1% }\n");
    expect_home("D2501", "  content.text.value: \"a\" + \"b\"\n");
    expect_home("D2501", "  state.local: { $c = #FFFFFF }\n  geometry.size.width: $c * 2\n");
    expect_home("D2502", "  state.local: { $s: a | b = a }\n  existence.visible: $s == c\n");
    expect_home("D2502", "  state.local: { $t = \"\" }\n  existence.visible: $t == 1\n");
    expect_home("D2504", "  state.local: { $b = true }\n  content.text.value: \"{$b}\"\n");
    expect_home(
        "D2505",
        "  state.local: { $p: desen::Point = { x: 1, y: 2 } }\n  geometry.position.x: $p.z\n",
    );
    expect_home("D2505", "  state.local: { $x = 0 }\n  interaction.pointer.click: set $x = event.position\n");
    expect_home("D2506", "  state.local: { $t = \"abc\" }\n  content.text.value: $t[0] ?? \"\"\n");
    expect_home("D2507", "  state.local: { $a: any, $b: any }\n  state.derived: { $c = $a + $b }\n");
    expect_home("D2508", "  content.text.value: uid()\n");
    expect_home("D2509", "  content.text.value: Foo\n");
    expect_home("D2503", "  state.derived: { $a = $b + 1, $b = $a + 1 }\n");
    expect_home("D2503", "  geometry.size.width: self.geometry.size.width\n");
    // `.parent` is the parent relation: its leaf is not this line's (05 §6.11).
    clean_home("  thing child\n    geometry.size.width: self.parent.geometry.size.width\n");
    expect_home(
        "D2704",
        "  state.local: { $l: list<text> = [] }\n  content.text.value: $l[tree id: \"x\"] ?? \"\"\n",
    );
}

/// A node that does not resolve or type is `any` only for the checks that
/// contain it: no D2507 or D2302 has it as its only cause (10 §2.5 item 4).
#[test]
fn unresolved_operands_cause_nothing_more() {
    let codes = |body: &str| -> Vec<&'static str> {
        run(&[("screens/home.dsn", &home(body))]).iter().map(|d| d.code).collect()
    };
    for (body, want) in [
        ("  existence.visible: $nope > $nada\n", vec!["D1006", "D1006"]),
        ("  geometry.size.height: match $nope { sm: 28, md: 36, lg: 44 }\n", vec!["D1006"]),
        (
            "  state.local: { $a: any }\n  state.derived: { $d = $nope, $e = $d + $a }\n  geometry.size.width: $e ?? 0\n",
            vec!["D1006"],
        ),
        (
            "  state.local: { $a: any, $u: Unknown? }\n  state.derived: { $e = $u + $a }\n  geometry.size.width: $e ?? 0\n",
            vec!["D2405"],
        ),
        ("  geometry.size.width: count(filter($nope, $i -> $i.a > $i.b))\n", vec!["D1006"]),
        (
            "  state.local: { $n = 0, $a: any }\n  interaction.pointer.click: [\n    let $x = $nope,\n    if $x < $a then set $n = 1,\n  ]\n",
            vec!["D1006"],
        ),
        (
            "  thing row\n    state.derived: { $s = $item.a + $item.b }\n    structure.each: $nope as $item\n",
            vec!["D1006"],
        ),
        // A D2507 is not repeated where its result is read.
        (
            "  state.local: { $a: any, $b: any }\n  state.derived: { $c = $a + $b, $d = $c + $a }\n  geometry.size.width: $d ?? 0\n",
            vec!["D2507"],
        ),
    ] {
        let mut got = codes(body);
        got.sort_unstable();
        assert_eq!(got, want, "{body}");
    }
}

#[test]
fn functions() {
    expect_home("D2601", "  content.text.value: trim(1)\n");
    expect_home("D2602", "  content.text.value: nothing(1)\n");
    expect_home(
        "D2603",
        "  state.local: { $f = \"numeric\", $s = \"1\" }\n  content.text.value: \"{parse($s, $f)}\"\n",
    );
    expect_home("D2604", "  content.text.value: trim($x -> $x)\n");
    expect_home("D2605", "  geometry.size.width: round(1.5, 0)\n");
    expect_home("D2605", "  content.text.value: format-shortcut(\"mod+cmd+s\")\n");
    expect_home("D2605", "  geometry.size.width: sqrt(-1)\n");
    expect_home("D2605", "  content.text.value: \"{now(1ms)}\"\n");
    // A constant call runs as it would at runtime: the forms the checker
    // chose (05 §14.2 item 3), and `put` and `merge` on the record type of
    // their value (§15.8).
    expect_home("D2605", "  geometry.size.width: count(get({ a: \"ab\" }, [\"a\"]))\n");
    expect_home("D2605", "  content.text.value: format-json(put({ a: 1 }, [\"b\"], 2))\n");
    expect_home("D2605", "  content.text.value: format-json(put({ a: 1 }, [\"a\"], \"x\"))\n");
    expect_home("D2605", "  content.text.value: format-json(merge({ a: 1 }, [], { b: 2 }))\n");
    clean_home("  content.text.value: format-json(put({ a: 1 }, [\"a\"], 2))\n");
    clean_home("  geometry.size.width: count(get({ a: [1] }, [\"a\"]))\n");
    // A constant call whose `T?` result is present is a `T` (05 §5.9 item 2).
    clean_home("  state.local: { $t: time = time(\"2026-01-01T00:00:00Z\"), $w: number = max([12, 14]) }\n");
    expect_home("D2301", "  state.local: { $t: time = time(\"tomorrow\") }\n");
    expect_home("D2301", "  state.local: { $l: list<number> = [], $w: number = max($l) }\n");
    clean_home(
        "  state.local: { $l: list<text> = [], $p = \"a\" }\n  geometry.size.width: count(filter($l, $t -> starts-with($t, $p)))\n",
    );
    clean_home("  state.local: { $l: list<number> = [] }\n  geometry.size.width: first(reverse($l)) ?? 0\n");
}

#[test]
fn lambda_numeric_result_is_checked_after_binding() {
    expect_home(
        "D2601",
        "  state.local: { $values: list<number> = [1, 2] }\n  geometry.size.width: sum($values, $value -> \"not numeric\")\n",
    );
    clean_home(
        "  state.local: { $values: list<number> = [1, 2] }\n  geometry.size.width: sum($values, $value -> $value)\n",
    );
    clean_home(
        "  state.local: { $values: list<any> = [] }\n  geometry.size.width: sum($values, $value -> $value)\n",
    );
}

#[test]
fn lambda_numeric_result_rejects_optional_body_values() {
    expect_home(
        "D2301",
        "  state.local: { $values: list<number> = [1, 2], $maybe: number? }\n  geometry.size.width: sum($values, $value -> $maybe)\n",
    );
    clean_home(
        "  state.local: { $values: list<number> = [1, 2], $maybe: number? }\n  geometry.size.width: sum($values, $value -> $maybe ? $maybe : $value)\n",
    );
}

#[test]
fn lambda_result_keeps_variables_already_bound_by_the_source() {
    expect_home(
        "D2406",
        "  state.local: { $root: { children: list<{ value: number, children: list<any> }> } = { children: [] } }\n  content.text.value: format-json(tree-map($root, $node -> 1))\n",
    );
    clean_home(
        "  state.local: { $root: { children: list<{ value: number, children: list<any> }> } = { children: [] } }\n  content.text.value: format-json(tree-map($root, $node -> $node))\n",
    );
}

#[test]
fn sort_requires_orderable_elements_without_a_key_callback() {
    expect_home(
        "D2601",
        "  state.local: { $rows: list<{ n: number }> = [{ n: 1 }] }\n  state.derived: { $ordered = sort($rows) }\n",
    );
    clean_home(
        "  state.local: { $flags: list<boolean> = [true, false], $names: list<low | high> = [low, high], $numbers: list<number?> = [none, 1] }\n  state.derived: { $a = sort($flags), $b = sort($names), $c = sort($numbers, descending) }\n",
    );
}

#[test]
fn tree_call_roots_require_present_values() {
    for expression in [
        "tree-find(ROOT, $node -> true)",
        "tree-path(ROOT, $node -> true)",
        "tree-flatten(ROOT)",
        "tree-entries(ROOT)",
        "tree-map(ROOT, $node -> $node)",
        "tree-filter(ROOT, $node -> true)",
        "tree-insert(ROOT, { value: 1, children: [] })",
    ] {
        let states = "  state.local: { $good: { children: list<{ value: number, children: list<any> }> } = { children: [] }, $maybe: { children: list<{ value: number, children: list<any> }> }? }\n";
        let body =
            |root| format!("{states}  state.derived: {{ $result = {} }}\n", expression.replace("ROOT", root));
        expect_home("D2301", &body("$maybe"));
        clean_home(&body("$good"));
        clean_home(&body("$maybe ?? $good"));
        expect_home(
            "D2601",
            &format!(
                "  state.local: {{ $bad: {{ children: list<number> }} = {{ children: [] }} }}\n  state.derived: {{ $result = {} }}\n",
                expression.replace("ROOT", "$bad")
            ),
        );
    }
}

#[test]
fn tree_call_roots_resolve_optional_aliases_before_binding() {
    let types = "type Node\n  value: number\n  children: list<Node>?\n\ntype Root\n  children: list<Node>\n\ntype MaybeRoot = Root?\ntype Wrapped = MaybeRoot\n";
    let states = "  state.local: { $good: Root = { children: [] }, $maybe: Wrapped }\n";
    expect(
        "D2301",
        &[
            ("types.dsn", types),
            (
                "screens/home.dsn",
                &home(&format!(
                    "{states}  state.derived: {{ $result = tree-map($maybe, $node -> $node) }}\n"
                )),
            ),
        ],
    );
    for root in ["$good", "$maybe ?? $good"] {
        clean(&[
            ("types.dsn", types),
            (
                "screens/home.dsn",
                &home(&format!(
                    "{states}  state.derived: {{ $result: Root = tree-map({root}, $node -> $node) }}\n"
                )),
            ),
        ]);
    }
}

#[test]
fn tree_call_dynamic_aliases_use_the_same_runtime_cast_as_any() {
    for ty in ["Dynamic", "any"] {
        clean(&[
            ("types.dsn", "type Dynamic = any\n"),
            (
                "screens/home.dsn",
                &home(&format!(
                    "  state.local: {{ $root: {ty} = {{ children: [] }} }}\n  state.derived: {{ $nodes = tree-flatten($root) }}\n"
                )),
            ),
        ]);
    }
}

#[test]
fn tree_insert_keeps_the_node_type_bound_by_its_root() {
    let types = "type Node\n  value: number\n  children: list<any>\n\ntype RichNode\n  value: number\n  children: list<any>\n  label: text\n\ntype Root\n  children: list<Node>\n";
    let states = "  state.local: { $root: Root = { children: [] }, $rich: RichNode = { value: 7, children: [], label: \"Extra\" }, $wrong: { title: text } = { title: \"Wrong\" }, $maybe: Node? }\n";
    for node in ["$wrong", "$root"] {
        expect(
            "D2601",
            &[
                ("types.dsn", types),
                (
                    "screens/home.dsn",
                    &home(&format!("{states}  state.derived: {{ $result = tree-insert($root, {node}) }}\n")),
                ),
            ],
        );
    }
    expect(
        "D2301",
        &[
            ("types.dsn", types),
            (
                "screens/home.dsn",
                &home(&format!("{states}  state.derived: {{ $result = tree-insert($root, $maybe) }}\n")),
            ),
        ],
    );
    clean(&[
        ("types.dsn", types),
        (
            "screens/home.dsn",
            &home(&format!("{states}  state.derived: {{ $result: Root = tree-insert($root, $rich) }}\n")),
        ),
    ]);
}

#[test]
fn sort_requires_an_orderable_callback_result_without_restricting_equality_keys() {
    expect_home(
        "D2601",
        "  state.local: { $rows: list<{ n: number }> = [{ n: 1 }] }\n  state.derived: { $ordered = sort($rows, $row -> { n: $row.n }) }\n",
    );
    clean_home(
        "  state.local: { $rows: list<{ n: number }> = [{ n: 1 }] }\n  state.derived: { $ordered = sort($rows, $row -> $row.n), $unique = unique($rows, $row -> { n: $row.n }), $groups = group-by($rows, $row -> { n: $row.n }) }\n",
    );
}

#[test]
fn numeric_call_variables_resolve_named_aliases() {
    clean(&[
        ("types.dsn", "type Amount = number\ntype Price = Amount\n"),
        (
            "screens/home.dsn",
            &home("  state.local: { $values: list<Price> = [1, 2] }\n  geometry.size.width: sum($values)\n"),
        ),
    ]);
}

#[test]
fn modular_call_variables_resolve_named_aliases() {
    clean(&[
        ("types.dsn", "type Pulse = duration\ntype Interval = Pulse\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $period: Interval = 100ms, $step: Interval = 30ms }\n  state.derived: { $remainder = mod($period, $step) }\n",
            ),
        ),
    ]);
}

#[test]
fn named_optional_call_arguments_keep_the_required_value_diagnostic() {
    let types = "type Amount = number\ntype Values = list<Amount>\ntype MaybeValues = Values?\ntype Pulse = duration\ntype MaybePulse = Pulse?\n";
    expect(
        "D2301",
        &[
            ("types.dsn", types),
            (
                "screens/home.dsn",
                &home("  state.local: { $values: MaybeValues }\n  geometry.size.width: sum($values)\n"),
            ),
        ],
    );
    expect(
        "D2301",
        &[
            ("types.dsn", types),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $period: MaybePulse, $step: Pulse = 30ms }\n  state.derived: { $remainder = mod($period, $step) }\n",
                ),
            ),
        ],
    );
}

/// 05 §14.2 item 3: an overload checks its arguments as its own call
/// would, so a record literal with a field its parameter lacks does not
/// pass that form, and one given for a map is a map (§5.5 item 3).
#[test]
fn an_overload_takes_record_literals_as_its_call_would() {
    clean_home(
        "  state.local: { $m: map<number> = { a: 1 }, $name: text = \"x\" }\n  \
         state.derived: { $n = merge($m, [], { b: 2 }) }\n  content.text.value: fill(\"[name]\", { name: $name })\n",
    );
    expect_home(
        "D2601",
        "  state.local: { $m: map<number> = { a: 1 } }\n  state.derived: { $n = merge($m, [], 1) }\n",
    );
    clean_home("  existence.visible: inside({ x: 1, y: 2 }, rect(0, 0, 10, 10))\n");
    clean_home("  existence.visible: inside({ x: 1, y: 2, width: 3, height: 4 }, rect(0, 0, 10, 10))\n");
    expect_home("D2601", "  existence.visible: inside({ x: 1, y: 2, z: 3 }, rect(0, 0, 10, 10))\n");
    expect_home("D2601", "  existence.visible: inside({ x: 1, y: 2, width: 3 }, rect(0, 0, 10, 10))\n");
    expect_home("D2601", "  geometry.size.width: union([{ x: 0, y: 0, width: 1, height: 1, z: 0 }]).width\n");
    clean_home("  geometry.size.width: union([{ x: 0, y: 0, width: 1, height: 1 }]).width\n");
}

// ---- Actions -------------------------------------------------------------------------

#[test]
fn actions() {
    expect_home("D2706", "  state.derived: { $d = 1 }\n  interaction.pointer.click: set $d = 2\n");
    expect_home("D2706", "  interaction.pointer.click: [\n    let $a = 1,\n    set $a = 2,\n  ]\n");
    expect_home("D2707", "  interaction.pointer.click: 1\n");
    expect_home(
        "D2707",
        "  state.local: { $n = 0 }\n  interaction.pointer.click: [\n    [\n      set $n = 1,\n    ],\n  ]\n",
    );
    expect_home("D2707", "  state.local: { $n = 0 }\n  content.text.value: set $n = 1\n");
    expect_home("D3701", "  lifecycle.mount: stop\n");
    expect_home("D3702", "  interaction.pointer.move: prevent\n");
    expect_home("D3306", "  interaction.pointer.click: []\n");
    expect_home("D2406", "  state.local: { $n = 0 }\n  interaction.pointer.click: set $n = \"a\"\n");
    expect_home(
        "D2406",
        "  state.local: { $m: map<text> = {} }\n  interaction.pointer.click: add \"a\" to $m\n",
    );
    expect_home("D2501", "  state.local: { $t = \"\" }\n  interaction.pointer.click: increment $t\n");
    expect_home("D3112", "  state.local: { $n = 0 }\n  interaction.pointer.click: undo $n\n");
    clean_home(
        "  state.local: { $n = 0, $l: list<text> = [], $m: map<number> = {} }\n  interaction.pointer.click: [\n    increment $n,\n    add \"a\" to $l,\n    remove \"a\" from $l,\n    set $m[\"a\"] = 1,\n    remove \"a\" from $m,\n    toggle \"b\" in $l,\n  ]\n",
    );
}

#[test]
fn clear_history_requires_a_listed_local_in_the_visible_scope() {
    clean_home(
        "  state.local: { $document = 0 }\n  state.history: { $document }\n\n  thing child\n    interaction.pointer.click: clear-history $document\n",
    );
    expect_home(
        "D3112",
        "  state.local: { $document = 0 }\n  interaction.pointer.click: clear-history $document\n",
    );
    expect_home(
        "D3112",
        "  state.derived: { $document = 0 }\n  interaction.pointer.click: clear-history $document\n",
    );
    expect_home("D3112", "  interaction.pointer.click: [let $document = 0, clear-history $document]\n");
    expect_home("D6203", "  interaction.pointer.click: clear-history ?\n");
    expect_home(
        "D2707",
        "  state.local: { $document = 0 }\n  state.history: { $document }\n  content.text.value: clear-history $document\n",
    );
}

// ---- Events ------------------------------------------------------------------------------

#[test]
fn custom_events() {
    expect_home("D1601", "  state.local: { $n = 0 }\n  events.on.nothing: set $n = 1\n");
    expect_home("D1603", "  interaction.pointer.click: emit nothing\n");
    expect_home(
        "D1602",
        "  state.local: { $n = 0 }\n  events.on.press: set $n = 1\n\n  thing a\n    events.custom: [press]\n\n  thing b\n    events.custom: [press]\n",
    );
    expect_home("D3601", "  events.custom: [pick: text]\n");
    expect_home("D1005", "  events.custom: [else]\n");
    expect_home(
        "D2401",
        "  events.custom: [pick: { id: text }]\n  interaction.pointer.click: emit pick { id: \"a\", extra: 1 }\n",
    );
    expect_home(
        "D2407",
        "  events.custom: [pick: { id: text }]\n  interaction.pointer.click: emit pick { }\n",
    );
    expect_home("D2406", "  events.custom: [done]\n  interaction.pointer.click: emit done { id: \"a\" }\n");
    clean_home(
        "  state.local: { $id = \"\" }\n  events.custom: [pick: { id: text }]\n  events.on.pick: set $id = event.id\n  interaction.pointer.click: emit pick { id: \"a\" }\n  interaction.focus.focusable: true\n  accessibility.label: \"Pick\"\n",
    );
}

// ---- Templates and instances -----------------------------------------------------------

const CARD: &str = "thing card\n  content.text.value: $label\n  events.custom: [press]\n  structure.template: true\n  structure.parameters: { $label: text, $size: sm | md = sm }\n  structure.example: { label: \"Card\" }\n";

fn with_card(body: &str) -> Vec<(&'static str, String)> {
    vec![("screens/home.dsn", home(body)), ("templates/card.dsn", CARD.to_string())]
}

fn expect_card(code: &str, body: &str) {
    let files = with_card(body);
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    expect(code, &refs);
}

#[test]
fn templates_and_instances() {
    expect_card("D3001", "  thing c\n    structure.instance: card\n");
    expect_card("D3009", "  thing c\n    label: \"a\"\n    color: 1\n    structure.instance: card\n");
    expect_card("D3009", "  thing c\n    label: \"a\"\n");
    expect_card("D2406", "  thing c\n    label: 1\n    structure.instance: card\n");
    expect_card("D2406", "  thing c\n    label: \"a\"\n    size: lg\n    structure.instance: card\n");
    expect_card("D2112", "  thing c\n    label: \"a\"\n    size: none\n    structure.instance: card\n");
    expect_card(
        "D3004",
        "  thing c\n    label: $mine\n    state.local: { $mine = \"a\" }\n    structure.instance: card\n",
    );
    expect_card(
        "D3008",
        "  thing c\n    label: \"a\"\n    structure.instance: card\n    structure.parameters: { $x: text? }\n",
    );
    expect_card("D3014", "  thing c\n    structure.instance: nope\n");
    expect_card("D3014", "  structure.instance: card\n");
    expect_card("D3015", "  thing c\n    structure.parameters: { $x: text? }\n");
    expect_card("D3801", "  thing c\n    structure.example: { x: 1 }\n");
    expect_card("D3012", "  existence.mounted: true\n");
    expect_card("D3004", "  thing c\n    existence.mounted: $open\n    state.local: { $open = true }\n");
    expect_card("D3302", "  structure.each: [a]\n");
    expect_card("D3302", "  thing c\n    structure.each: [{ a: 1 }]\n");
    expect_card("D3304", "  thing c\n    structure.each: [\"a\"] as $x key $x\n");
    expect_card("D3302", "  state.local: { $l: list<any> = [] }\n\n  thing c\n    structure.each: $l\n");
    expect_card("D1005", "  thing _\n");
    expect(
        "D3013",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "pages/card.dsn",
                "page card\n\nthing card\n  structure.screen: true\n  structure.template: true\n",
            ),
        ],
    );
    expect(
        "D3303",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/loop.dsn",
                "thing loop\n  structure.template: true\n\n  thing again\n    structure.instance: loop\n",
            ),
        ],
    );
    expect(
        "D3010",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $a: text? = \"x\" }\n",
            ),
        ],
    );
    expect(
        "D3010",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $a: text = trim($b), $b: text = \"\" }\n",
            ),
        ],
    );
    expect(
        "D3804",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $t: thing }\n",
            ),
        ],
    );
    expect(
        "D3011",
        &[("screens/home.dsn", "thing home\n  structure.parameters: { $a: bind text = \"\" }\n")],
    );
    // Recursion through `structure.each` is guarded.
    clean(&[
        ("screens/home.dsn", "thing home\n"),
        ("types.dsn", "type Node key id\n  id: text\n  children: list<Node>\n"),
        (
            "templates/tree.dsn",
            "thing tree\n  content.text.value: $node.id\n  structure.template: true\n  structure.parameters: { $node: Node }\n  structure.example: { node: { id: \"a\", children: [] } }\n\n  thing child\n    node: $child\n    structure.instance: tree\n    structure.each: $node.children as $child\n",
        ),
    ]);
    // A good instance with an event handler.
    let files = with_card(
        "  state.local: { $n = 0 }\n\n  thing c\n    label: \"a\"\n    events.on.press: set $n = 1\n    structure.instance: card\n",
    );
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    clean(&refs);
}

// ---- Examples (03 §6) --------------------------------------------------------------

/// A template `tab` with two parameters, a local state on its root and on
/// a child, and `example` as its `structure.example`.
fn tab_example(example: &str) -> Vec<Diagnostic> {
    let tab = format!(
        "thing tab\n  state.local: {{ $text = \"\" }}\n  structure.template: true\n  \
         structure.parameters: {{ $label: text, $active: boolean = false }}\n  structure.example: {example}\n\n  \
         thing field\n    state.local: {{ $error: text? }}\n\n  \
         thing list\n    state.local: {{ $n = 0 }}\n    structure.each: [\"a\", \"b\"]\n"
    );
    run(&[("screens/home.dsn", "thing home\n"), ("templates/tab.dsn", &tab)])
}

/// The example gives exactly one diagnostic, `code`.
fn expect_tab_example(code: &str, example: &str) {
    let found = tab_example(example);
    let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
    assert_eq!(codes, [code], "for {example}:\n{}", show(&found));
}

#[test]
fn a_list_example_is_checked_like_a_scope() {
    let good = "[{ name: inactive, arguments: { label: \"Select\" } }, { name: active, arguments: { active: true, \
                label: \"Select\" }, states: { \"tab@state.local:$text\": \"x\", \"tab/field@state.local:$error\": \
                \"Bad\" }, forced: { tab: { interaction.pointer.hovered: true }, \"tab/field\": { \
                geometry.space.bounds: { x: 0, y: 0, width: 10, height: 10 } }, \"*\": { \
                interaction.pointer.pressed: false } } }, { name: at, arguments: { label: \"At\" }, \
                states: { \"tab/list[\\\"a\\\"]@state.local:$n\": 1 }, forced: { \
                \"tab/list[\\\"b\\\"]\": { interaction.pointer.hovered: true } } }, { name: plain, \
                arguments: none, states: none, forced: none }]";
    let found = tab_example(good);
    assert!(found.is_empty(), "{}", show(&found));
    let args = "arguments: { label: \"A\" }";
    expect_tab_example("D3805", &format!("[{{ name: a, {args} }}, {{ name: a, {args} }}]"));
    expect_tab_example("D2401", &format!("[{{ name: a, {args}, label: \"A\" }}]"));
    expect_tab_example("D2401", "[{ name: a, arguments: { label: \"A\", size: 1 } }]");
    expect_tab_example("D2406", &format!("[{{ {args} }}]"));
    expect_tab_example("D2406", &format!("[{{ name: \"a\", {args} }}]"));
    expect_tab_example("D2406", "[{ name: a, arguments: { label: 1 } }]");
    expect_tab_example("D2406", "[{ name: a, arguments: [1] }]");
    expect_tab_example("D2406", "[1]");
    expect_tab_example(
        "D2406",
        &format!("[{{ name: a, {args}, states: {{ \"tab@state.local:$text\": 1 }} }}]"),
    );
    expect_tab_example(
        "D2406",
        &format!("[{{ name: a, {args}, forced: {{ tab: {{ interaction.pointer.hovered: 1 }} }} }}]"),
    );
    expect_tab_example(
        "D2104",
        &format!("[{{ name: a, {args}, forced: {{ tab: {{ appearance.fill.color: #FFFFFF }} }} }}]"),
    );
    expect_tab_example(
        "D2102",
        &format!("[{{ name: a, {args}, forced: {{ tab: {{ interaction.nope: true }} }} }}]"),
    );
    expect_tab_example("D3806", &format!("[{{ name: a, {args}, forced: {{ \"tab/nope\": {{}} }} }}]"));
    expect_tab_example("D3806", &format!("[{{ name: a, {args}, forced: {{ other: {{}} }} }}]"));
    expect_tab_example(
        "D3806",
        &format!("[{{ name: a, {args}, states: {{ \"tab/nope@state.local:$x\": 1 }} }}]"),
    );
    expect_tab_example(
        "D3806",
        &format!("[{{ name: a, {args}, states: {{ \"tab@state.local:$error\": none }} }}]"),
    );
    expect_tab_example("D3806", &format!("[{{ name: a, {args}, states: {{ \"tab\": 1 }} }}]"));
    // A step carries a copy key exactly when its thing is repeated.
    expect_tab_example(
        "D3806",
        &format!("[{{ name: a, {args}, states: {{ \"tab/list@state.local:$n\": 1 }} }}]"),
    );
    expect_tab_example(
        "D3806",
        &format!("[{{ name: a, {args}, states: {{ \"tab/field[\\\"q\\\"]@state.local:$error\": none }} }}]"),
    );
    expect_tab_example("D3806", &format!("[{{ name: a, {args}, forced: {{ \"tab[\\\"k\\\"]\": {{}} }} }}]"));
    expect_tab_example("D2110", "[{ name: a, arguments: { label: $text } }]");
    expect_tab_example("D2110", "[{ name: a, arguments: { label: format-time(now(), \"yyyy\") } }]");
    // D3806 is a warning: the canvas ignores the key.
    let ignored =
        tab_example(&format!("[{{ name: a, {args}, states: {{ \"tab/nope@state.local:$x\": 1 }} }}]"));
    assert!(
        ignored.iter().all(|d| d.code == "D3806" && d.severity == Severity::Warning),
        "{}",
        show(&ignored)
    );
    // An error names the line, so the canvas drops it whole (08 §11.1 item 1).
    let named = tab_example("[{ name: a, arguments: { label: 1 } }]");
    assert!(named.iter().any(|d| d.identity.as_deref() == Some("templates/tab.dsn#tab@structure.example")));
    // Without a site (`check-value`) the checks that need no page are the
    // same.
    let codes = |source: &str| -> Vec<&str> {
        check_value("structure.example", source).diagnostics.iter().map(|d| d.code).collect()
    };
    assert_eq!(codes("[{ name: a }, { name: a }]"), ["D3805"]);
    assert_eq!(codes("[{ arguments: {} }]"), ["D2406"]);
    assert_eq!(codes("[{ name: a, forced: { x: { appearance.fill.color: #FFFFFF } } }]"), ["D2104"]);
    assert_eq!(codes("[{ name: a, forced: { x: { interaction.pointer.hovered: 1 } } }]"), ["D2406"]);
    assert_eq!(codes("[{ name: a, arguments: none, states: none, forced: none }]"), Vec::<&str>::new());
    assert_eq!(codes("{ label: \"A\" }"), Vec::<&str>::new());
    // Only a template or screen root has examples, in either form.
    expect_card("D3801", "  thing c\n    structure.example: [{ name: a }]\n");
    // A screen root's examples.
    clean_home(
        "  state.local: { $open = false }\n  structure.example: [{ name: closed }, { name: open, states: { \
         \"home@state.local:$open\": true } }]\n",
    );
}

#[test]
fn a_record_example_checks_as_before() {
    assert!(tab_example("{ label: \"Select\" }").is_empty());
    assert!(tab_example("{}").is_empty());
    assert!(tab_example("[]").iter().all(|d| d.code != "D2406"));
    expect_tab_example("D2401", "{ size: 1 }");
    expect_tab_example("D2406", "{ label: 1 }");
    expect_tab_example("D2110", "{ label: $text }");
    expect_tab_example("D2406", "1");
}

#[test]
fn d3804_is_reported_per_example() {
    let template = |example: &str| {
        run(&[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                &format!(
                    "thing card\n  structure.template: true\n  structure.parameters: {{ $t: symbol, $u: symbol }}\n  \
                     structure.example: {example}\n"
                ),
            ),
        ])
    };
    let messages = |found: &[Diagnostic]| -> Vec<String> {
        found.iter().filter(|d| d.code == "D3804").map(|d| d.message.clone()).collect()
    };
    // An open `symbol` has no zero value. `a` gives neither parameter a
    // value, `b` gives `$t` one, and `none` gives none, so `c` gives
    // neither: each drawing without children is reported.
    let found = template(
        "[{ name: a }, { name: b, arguments: { t: x } }, { name: c, arguments: { t: none, u: none } }]",
    );
    let found = messages(&found);
    assert_eq!(found.len(), 5, "{found:?}");
    assert_eq!(found.iter().filter(|m| m.contains("example `a`")).count(), 2, "{found:?}");
    assert_eq!(found.iter().filter(|m| m.contains("example `b`")).count(), 1, "{found:?}");
    assert!(found.iter().any(|m| m.contains("`$u`") && m.contains("example `b`")), "{found:?}");
    assert_eq!(found.iter().filter(|m| m.contains("example `c`")).count(), 2, "{found:?}");
    // No examples, or a record that gives only `none`: the root is drawn
    // once.
    assert_eq!(messages(&template("[]")).len(), 2);
    assert_eq!(messages(&template("{ t: none }")).len(), 2);
    assert_eq!(messages(&template("{ t: x, u: y }")).len(), 0);
}

/// A parameter type that is `any` only because a name in it does not
/// resolve is not an optional type (10 §2.5 item 4, 05 §15.9).
#[test]
fn unresolved_parameter_types_take_defaults() {
    let template = |parameters: &str| {
        format!("thing card\n  structure.template: true\n  structure.parameters: {parameters}\n")
    };
    let unknown = run(&[
        ("screens/home.dsn", "thing home\n"),
        ("templates/card.dsn", &template("{ $other: Unknown = 1 }")),
    ]);
    let codes: Vec<&str> = unknown.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D2405"], "{}", show(&unknown));
    expect(
        "D3010",
        &[
            ("screens/home.dsn", "thing home\n"),
            ("templates/card.dsn", &template("{ $other: Unknown? = 1 }")),
        ],
    );
    expect(
        "D3010",
        &[("screens/home.dsn", "thing home\n"), ("templates/card.dsn", &template("{ $other: any = 1 }"))],
    );
    for source in ["{ $size: Size = md }", "{ $owner: User = { name: \"Ada\" } }", "{ $on: bind Mode = on }"]
    {
        let codes = value_codes("structure.parameters", source);
        assert!(codes.is_empty(), "{source}: {codes:?}");
    }
    for source in ["{ $size: Size? = md }", "{ $v: any = 1 }", "{ $v: bind Size? = md }"] {
        let codes = value_codes("structure.parameters", source);
        assert!(codes.contains(&"D3010"), "{source}: {codes:?}");
    }
}

#[test]
fn bind_parameters() {
    let switch = "thing switch\n  interaction.pointer.click: toggle $on\n  interaction.focus.focusable: true\n  accessibility.label: \"Switch\"\n  structure.template: true\n  structure.parameters: { $on: bind boolean = false }\n";
    let files = |body: &str| {
        vec![
            ("screens/home.dsn".to_string(), home(body)),
            ("templates/switch.dsn".to_string(), switch.to_string()),
        ]
    };
    let check = |body: &str| {
        let f = files(body);
        let refs: Vec<(&str, &str)> = f.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        run(&refs)
    };
    let bad = check("  thing s\n    on: true\n    structure.instance: switch\n");
    assert!(bad.iter().any(|d| d.code == "D3002"), "{}", show(&bad));
    let wrong = check("  state.local: { $n = 0 }\n\n  thing s\n    on: $n\n    structure.instance: switch\n");
    assert!(wrong.iter().any(|d| d.code == "D3002"), "{}", show(&wrong));
    let good =
        check("  state.local: { $on = true }\n\n  thing s\n    on: $on\n    structure.instance: switch\n");
    assert!(good.is_empty(), "{}", show(&good));
}

// ---- Declarations -----------------------------------------------------------------------

#[test]
fn declarations() {
    expect_home("D3104", "  state.local: { $a: text }\n");
    expect_home("D3105", "  state.derived: { $a: text }\n");
    expect_home("D3110", "  state.local: { $a = 1 }\n  state.persistence: { $a = 1 key \"k\" }\n");
    expect_home("D3113", "  state.local: { $a: number = $b, $b = 1 }\n");
    expect_home("D3102", "  state.derived: { $a = 1 }\n  state.persistence: { $a key \"k\" }\n");
    expect_home("D3103", "  state.local: { $a = 1 }\n  state.persistence: { $a }\n");
    expect_home("D3103", "  state.local: { $a = 1 }\n  state.persistence: { $a key \"a b\" }\n");
    expect_home(
        "D3103",
        "  state.local: { $a = 1, $b = 2 }\n  state.persistence: { $a key \"k\", $b key \"k\" }\n",
    );
    expect_home("D3101", "  state.derived: { $a = 1 }\n  state.history: { $a }\n");
    expect_home("D3306", "  state.local: {}\n");
    expect_home("D2406", "  state.local: 1\n");
    expect_home("D2406", "  content.text.value: { $a = 1 }\n");
    expect_home("D2406", "  interaction.pointer.click: { $a = 1 }\n");
    expect(
        "D3007",
        &[
            ("screens/home.dsn", "thing home\n"),
            (
                "templates/card.dsn",
                "thing card\n  state.local: { $a = 1 }\n  state.persistence: { $a key \"a\" }\n  structure.template: true\n",
            ),
        ],
    );
    clean_home(
        "  state.local: { $a = 1, $b: number = $a }\n  state.derived: { $c = $b + 1 }\n  state.persistence: { $a key \"a\" }\n  state.history: { $b }\n  geometry.size.width: $c\n",
    );
}

#[test]
fn history_retains_files_while_persistence_still_requires_storable_types() {
    for ty in ["file", "list<file>", "map<file>", "{ data: file?, files: list<file> }", "file | text"] {
        let body = format!("  state.local: {{ $value: {ty}? }}\n  state.history: {{ $value }}\n");
        clean_home(&body);
        let persisted =
            format!("  state.local: {{ $value: {ty}? }}\n  state.persistence: {{ $value key \"value\" }}\n");
        expect_home("D2410", &persisted);
    }
    clean(&[
        ("types.dsn", "type Saved\n  data: file?\n  children: list<Saved>\n"),
        (
            "screens/home.dsn",
            "thing home\n  state.local: { $saved: Saved?, $document: desen::Package? }\n  state.history: { $saved, $document }\n",
        ),
    ]);
    for ty in ["thing", "handle<number>", "list<thing?>", "map<handle<number>>", "{ data: thing? }"] {
        expect_home("D2410", &format!("  state.local: {{ $value: {ty}? }}\n  state.history: {{ $value }}\n"));
    }
}

/// 05 §3.4: a type with `var(c)` anywhere in it is not storable, so a
/// persisted state of that type is D2410; history keeps the value in
/// memory, and a state typed by the collection's own type persists.
#[test]
fn a_state_limited_to_a_collections_tokens_is_not_persisted() {
    let radius = ("variables/radius.dsn", "variables radius: length\n  sm: 4\n");
    for ty in ["var(radius) = var(radius.sm)", "var(radius)?", "list<var(radius)>?", "{ r: var(radius) }?"] {
        let persisted =
            home(&format!("  state.local: {{ $r: {ty} }}\n  state.persistence: {{ $r key \"r\" }}\n"));
        expect("D2410", &[radius, ("screens/home.dsn", &persisted)]);
        let history = home(&format!("  state.local: {{ $r: {ty} }}\n  state.history: {{ $r }}\n"));
        clean(&[radius, ("screens/home.dsn", &history)]);
    }
    let plain =
        home("  state.local: { $r: length = var(radius.sm) }\n  state.persistence: { $r key \"r\" }\n");
    clean(&[radius, ("screens/home.dsn", &plain)]);
}

#[test]
fn history_checks_deep_types_and_recursive_definitions() {
    let prefix: String = (0..40).map(|i| format!("type Chain{i} = list<Chain{}>\n", i + 1)).collect();
    for leaf in ["thing?", "handle<number>"] {
        let types = format!("{prefix}type Chain40 = {leaf}\n");
        expect(
            "D2410",
            &[
                ("types.dsn", &types),
                (
                    "screens/home.dsn",
                    "thing home\n  state.local: { $value: Chain0? }\n  state.history: { $value }\n",
                ),
            ],
        );
    }
    let nested = format!("{}thing?{}", "list<".repeat(40), ">".repeat(40));
    expect_home("D2410", &format!("  state.local: {{ $value: {nested}? }}\n  state.history: {{ $value }}\n"));
    for leaf in ["number", "file"] {
        let types = format!("{prefix}type Chain40\n  data: {leaf}?\n  children: list<Chain0>\n");
        let history = "thing home\n  state.local: { $value: Chain0? }\n  state.history: { $value }\n";
        clean(&[("types.dsn", &types), ("screens/home.dsn", history)]);
        let persisted =
            "thing home\n  state.local: { $value: Chain0? }\n  state.persistence: { $value key \"value\" }\n";
        if leaf == "file" {
            expect("D2410", &[("types.dsn", &types), ("screens/home.dsn", persisted)]);
        } else {
            clean(&[("types.dsn", &types), ("screens/home.dsn", persisted)]);
        }
    }
}

// ---- Manifest ------------------------------------------------------------------------------

#[test]
fn manifest() {
    let with = |manifest: &str| run(&[("package.dsn", manifest), ("screens/home.dsn", "thing home\n")]);
    let has = |manifest: &str, code: &str| {
        let d = with(manifest);
        assert!(d.iter().any(|d| d.code == code), "expected {code}:\n{}", show(&d));
    };
    has("desen 1\n\npackage acme/a\n  version: \"0.0.0\"\n  engine: \"1.4\"\n", "D6101");
    has("desen 1\n\npackage acme/a\n  version: \"1.0\"\n  engine: \"1.0\"\n", "D6104");
    has("desen 1\n\npackage acme/a\n  version: \"01.0.0\"\n  engine: \"1.0\"\n", "D6104");
    has("desen 1\n\npackage acme/a\n  version: \"0.0.0\"\n  engine: \"2.0\"\n", "D6105");
    has("desen 1\n\npackage acme/a\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: nowhere\n", "D6106");
    has("desen 1\n\npackage acme/a\n  engine: \"1.0\"\n", "D6102");
    let required = run(&[
        ("package.dsn", MANIFEST),
        (
            "screens/home.dsn",
            "thing home\n  structure.parameters: { $id: text }\n  structure.example: { id: \"a\" }\n",
        ),
    ]);
    assert!(required.iter().any(|d| d.code == "D6106"), "{}", show(&required));
    let d = with(MANIFEST);
    assert!(d.is_empty(), "{}", show(&d));
    let fixed = with("desen 1\n\npackage acme/a\n  version: \"0.0.0\"\n  engine: \"1.3\"\n");
    let stale = fixed.iter().find(|d| d.code == "D6101").unwrap();
    assert_eq!(stale.fixes.len(), 1);
    assert_eq!(stale.identity.as_deref(), Some("package.dsn#manifest/option:engine"));
}

// ---- Accessibility --------------------------------------------------------------------------

#[test]
fn accessibility() {
    expect_home(
        "D5002",
        "  thing icon\n    interaction.focus.focusable: true\n    accessibility.role: button\n",
    );
    expect_home(
        "D5006",
        "  state.local: { $n = 0 }\n  content.text.value: \"Go\"\n  interaction.pointer.click: set $n = 1\n",
    );
    clean_home(
        "  state.local: { $n = 0 }\n\n  thing go\n    content.text.value: \"Go\"\n    interaction.pointer.click: set $n = 1\n    interaction.focus.focusable: true\n    accessibility.role: button\n",
    );
}

// ---- Holes and normal form --------------------------------------------------------------------

#[test]
fn holes_and_normal_form() {
    expect_home("D6203", "  content.text.value: ?\n");
    expect_home("D6203", "  interaction.pointer.click: ?\n");
    // A document built with a non-normal node: a list node of plain items.
    let (package, _) = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        ("screens/home.dsn".to_string(), b"thing home\n  identity.tags: [a, b]\n".to_vec()),
    ]);
    let mut package = package.unwrap();
    let tree = package.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.root.0 as usize;
    let member = &mut tree.things[root].properties[0].1;
    member.value = crate::value::Value::expr(crate::syntax::node::Node::List {
        items: vec![crate::value::Value::symbol("a"), crate::value::Value::symbol("b")],
    });
    let diagnostics = check_package(&package);
    let d =
        diagnostics.iter().find(|d| d.code == "D6202").unwrap_or_else(|| panic!("{}", show(&diagnostics)));
    assert_eq!(d.severity, Severity::Warning);
    assert_eq!(d.identity.as_deref(), Some("pages/home.dsn#home@identity.tags"));
    assert_eq!(d.fixes.len(), 1);
}

/// 10 §2.2 items 3–4: a rule about a line points at the line and names it,
/// so an editor command that writes the line sees the error as its own
/// (08 §8.4 item 1); a rule about a thing names the thing.
#[test]
fn a_rule_about_a_line_names_the_line() {
    let diagnostics = run(&[
        (
            "screens/home.dsn",
            "thing home\n  existence.mounted: true\n  structure.each: [a]\n\n  thing c\n    \
             structure.example: { x: 1 }\n    structure.template: true\n",
        ),
        ("pages/card.dsn", "page card\n\nthing card\n  structure.screen: true\n  structure.template: true\n"),
    ]);
    let named = |code: &str, message: &str| {
        let d = diagnostics.iter().find(|d| {
            d.code == code
                && d.message.starts_with(message)
                && (code != "D3013"
                    || message == "A screen"
                    || d.identity.as_deref().is_some_and(|id| id.contains("#home/")))
        });
        d.unwrap_or_else(|| panic!("{code}: {}", show(&diagnostics))).identity.clone().unwrap_or_default()
    };
    assert_eq!(named("D3012", "A screen root"), "pages/home.dsn#home@existence.mounted");
    assert_eq!(named("D3302", "A screen or template"), "pages/home.dsn#home@structure.each");
    assert_eq!(named("D3801", "Only the root"), "pages/home.dsn#home/c@structure.example");
    assert_eq!(
        named("D3013", "Only the root of a `templates/` file"),
        "pages/home.dsn#home/c@structure.template"
    );
    assert_eq!(named("D3013", "A screen"), "pages/card.dsn#card@structure.screen");
}

#[test]
fn locations_are_on_canonical_text() {
    let diagnostics = run(&[("screens/home.dsn", "thing home\n  geometry.size.width: \"wide\"\n")]);
    let d = diagnostics.iter().find(|d| d.code == "D2406").unwrap();
    let l = d.location.unwrap();
    assert_eq!((l.line, l.column, l.end_line, l.end_column), (4, 24, 4, 30));
    assert_eq!(d.identity.as_deref(), Some("pages/home.dsn#home@geometry.size.width"));
    let entry = run(&[("screens/home.dsn", "thing home\n  state.local: { $a: text }\n")]);
    let d = entry.iter().find(|d| d.code == "D3104").unwrap();
    assert_eq!(d.identity.as_deref(), Some("pages/home.dsn#home@state.local:$a"));
    let l = d.location.unwrap();
    assert_eq!((l.line, l.column, l.end_column), (4, 18, 26));
}

// ---- check-value --------------------------------------------------------------------------------

fn value_codes(key: &str, source: &str) -> Vec<&'static str> {
    check_value(key, source).diagnostics.iter().map(|d| d.code).collect()
}

/// schema/00 §14 item 5: px distances are `length`, so a `length` token
/// fits a px row and a px field of an engine record (no D2406).
#[test]
fn length_tokens_fit_px_rows_and_shadow_fields() {
    clean(&[
        ("variables/space.dsn", "variables space: length\n  m: 8\n"),
        (
            "screens/home.dsn",
            &home(
                "  content.text.size: var(space.m)\n  appearance.effect.blur: var(space.m)\n  \
                 appearance.effect.backdrop-blur: var(space.m)\n  \
                 appearance.effect.shadow: [{ color: #000000, y: var(space.m), blur: var(space.m), spread: -var(space.m) }]\n",
            ),
        ),
    ]);
}

/// A `%` part on a px row or a px field is a range error, not a type error.
#[test]
fn percent_on_px_rows_and_fields_is_a_range_error() {
    for (key, source) in [
        ("content.text.size", "50%"),
        ("appearance.effect.blur", "10%"),
        ("appearance.effect.shadow", "[{ color: #000000, x: 10% }]"),
        ("content.text.runs", "[{ start: 0, end: 1, size: 50% }]"),
    ] {
        assert_eq!(value_codes(key, source), ["D2108"], "{key}: {source}");
    }
}

/// schema/00 §7.3: the typography composite takes a `length` size and
/// a tracking, and `desen::Typography` carries both.
#[test]
fn typography_tokens_carry_length_size_and_tracking() {
    clean(&[
        (
            "variables/type.dsn",
            "variables type: { font: font, size: length, line-height: number, tracking: length }\n  \
             body: { font: sans, size: 16, line-height: 1.5, tracking: 1 }\n",
        ),
        ("screens/home.dsn", &home("  content.text: var(type.body)\n")),
    ]);
    clean_home("  state.local: { $t: desen::Typography = { size: 16, tracking: 1 } }\n");
}

/// schema/05 M3: `motion.transition` is a composite group whose type is
/// `desen::Transition`; a record literal on it is still D2101.
#[test]
fn transition_composite_and_engine_type() {
    clean(&[
        (
            "variables/motion.dsn",
            "variables motion: { duration: duration, delay: duration, easing: desen::Easing }\n  \
             quick: { duration: 150ms, delay: 0ms, easing: ease-out }\n",
        ),
        ("screens/home.dsn", &home("  motion.transition: var(motion.quick)\n")),
    ]);
    clean_home("  state.local: { $t: desen::Transition = { duration: 200ms, easing: ease-out } }\n");
    expect_home("D2101", "  motion.transition: { duration: 200ms }\n");
}

/// schema/00 §14 item 4: Easing rows take `desen::Easing` tokens.
#[test]
fn easing_rows_take_easing_tokens() {
    for path in [
        "motion.transition.easing",
        "motion.transition.enter.easing",
        "motion.transition.exit.easing",
        "motion.animation.easing",
        "navigation.transition.easing",
    ] {
        assert!(crate::schema::entry(path).is_some_and(|e| e.tokens), "{path}");
    }
}

/// 05 §7: a number divided by a length widens to a length, so the
/// quotient is a number; `length * length` is still D2501. The readout
/// of a px row is `length` once the row is.
#[test]
fn a_number_divides_a_length() {
    clean_home("  state.local: { $l: length = 16 }\n  content.text.line-height: 24 / $l\n");
    clean_home("  content.text.size: 16\n  content.text.line-height: 24 / self.content.text.size\n");
    expect_home("D2501", "  state.local: { $l: length = 16 }\n  content.text.line-height: $l * $l\n");
    // A now-length readout no longer interpolates as a number (05 §11).
    expect_home("D2406", "  content.text.size: 16\n  content.text.weight: self.content.text.size\n");
}

/// schema/00 §7.3 item 5: each composite group's type, derived from
/// its child rows, is its named engine type.
#[test]
fn composite_types_are_their_engine_types() {
    use crate::check::PackageTypes;
    use crate::types::assignable;
    let env = PackageTypes::new();
    for (group, name) in
        [("appearance.border", "Border"), ("content.text", "Typography"), ("motion.transition", "Transition")]
    {
        let derived = crate::schema::entry(group)
            .filter(|e| !e.composite.is_empty())
            .and_then(crate::check::members::plain_type);
        let named = env.engine().get(name).map(|t| t.definition.clone());
        assert!(derived.is_some(), "{group} is a composite");
        assert!(named.is_some(), "desen::{name}");
        if let (Some(derived), Some(named)) = (derived, named) {
            assert!(assignable(&derived, &named, &env), "{group} → {name}");
            assert!(assignable(&named, &derived, &env), "{name} → {group}");
        }
    }
}

#[test]
fn check_value_accepts_panel_values() {
    for (key, source) in [
        ("appearance.fill.color", "#0D99FF"),
        ("geometry.size.width", "120"),
        ("geometry.size.width", "fill"),
        ("geometry.size", "100% - 16"),
        ("layout.distribution.padding", "8"),
        ("layout.flow", "horizontal"),
        ("content.text.value", "\"Hello\""),
        ("content.text.value", "\"Hello {$name}\""),
        ("content.text.weight", "600"),
        ("content.text.font", "mono"),
        ("interaction.cursor", "pointer"),
        ("interaction.pointer.click", "toggle $open"),
        ("interaction.pointer.click", "[set $a = 1, emit press]"),
        ("state.local", "{ $count: number = 0 }"),
        ("state.local", "{ $open = false }"),
        ("state.local", "{ $h: handle<none>?, $t: text | none }"),
        ("state.derived", "{ $double = $count * 2 }"),
        ("events.custom", "[press, choose: { id: text }]"),
        ("structure.parameters", "{ $label: text, $size: sm | md = sm }"),
        ("structure.each", "$items as $item"),
        ("existence.visible", "$open"),
        ("appearance.fill.color", "self.interaction.pointer.hovered ? #F5F5F5 : #FFFFFF"),
        ("geometry.size.width", "self.geometry.space.bounds(viewport).width"),
        ("accessibility.role", "button"),
        ("identity.metadata", "{ label: \"Card\" }"),
        ("logic.when($a, changes)", "set $b = event.value"),
        ("label", "\"Save\""),
    ] {
        let checked = check_value(key, source);
        assert!(checked.value.is_some(), "{key}: {source}");
        assert!(checked.diagnostics.is_empty(), "{key}: {source}:\n{}", show(&checked.diagnostics));
    }
}

/// 05 §15.9 check-value (pin): a one-segment key is an argument. Its value
/// is read as an argument value and its kind is checked, but with no
/// package the parameter's type is unknown, so it is `any`: every value
/// fits and the key gets no D2102. A value that does not parse, or a whole
/// `none`, is still an error.
#[test]
fn check_value_reads_an_argument_without_its_type() {
    for source in ["\"Save\"", "12", "true", "$tool == select", "{ a: 1 }", "[1, 2]", "#0D99FF", "fill"] {
        let checked = check_value("label", source);
        assert!(checked.value.is_some(), "{source}");
        assert!(checked.diagnostics.is_empty(), "{source}:\n{}", show(&checked.diagnostics));
    }
    for (source, code) in [("\"open", "D0014"), ("1 +", "D0102"), ("none", "D2112"), ("trim(1)", "D2601")] {
        let checked = check_value("label", source);
        let codes: Vec<&str> = checked.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&code), "{source}: {codes:?}");
    }
}

/// Every schema default is a valid value of its own row (schema/00 §6.2).
#[test]
fn every_schema_default_checks() {
    let mut failures = Vec::new();
    for entry in crate::schema::entries() {
        if !matches!(entry.class, crate::schema::Class::Leaf | crate::schema::Class::ModeGroup)
            || entry.default == "none"
        {
            continue;
        }
        let checked = check_value(entry.path, entry.default);
        if checked.has_errors() {
            failures.push(format!("{}: {}\n{}", entry.path, entry.default, show(&checked.diagnostics)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every symbol member a row's type lists is a valid value of the row.
#[test]
fn every_symbol_member_checks() {
    let types = super::PackageTypes::new();
    let empty = super::locate::TextMap::empty();
    let checker = super::Checker::new(None, &types, &empty);
    let mut failures = Vec::new();
    for entry in crate::schema::entries() {
        if !matches!(entry.class, crate::schema::Class::Leaf | crate::schema::Class::ModeGroup) {
            continue;
        }
        let Some(ty) = entry.ty.and_then(super::sig::plain_type) else { continue };
        for member in checker.symbol_members(&ty).unwrap_or_default() {
            let checked = check_value(entry.path, &member);
            if checked.has_errors() {
                failures.push(format!("{}: {member}\n{}", entry.path, show(&checked.diagnostics)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn check_value_reports_panel_errors() {
    let cases = [
        ("appearance.fill.color", "12", "D2406"),
        ("appearance.fill.color", "red", "D2406"),
        ("appearance.fill.color", "#0D99FZ", "D0013"),
        ("content.text.value", "12", "D2406"),
        ("geometry.position", "diagonal", "D2406"),
        ("geometry.size.width", "\"wide\"", "D2406"),
        ("layout.distribution.padding", "-5", "D2108"),
        ("existence.opacity", "2", "D2108"),
        ("content.text.weight", "0", "D2108"),
        ("layout.distribution.padding", "10%", "D2108"),
        ("content.text.value", "1 +", "D0102"),
        ("appearance.fill", "#FFFFFF", "D2101"),
        ("geometry.sizes", "1", "D2102"),
        ("geometry.space.bounds", "1", "D2104"),
        ("interaction.keyboard.shortcut", "toggle $a", "D2701"),
        ("state.local", "{ $items = [] }", "D2411"),
        ("state.local", "{ $a: text }", "D3104"),
        ("state.derived", "{ $a: text }", "D3105"),
        ("state.persistence", "{ $a key \"a b\" }", "D3103"),
        ("structure.parameters", "{ $a }", "D3010"),
        ("events.custom", "[pick: text]", "D3601"),
        ("lifecycle.mount", "stop", "D3701"),
        ("interaction.pointer.move", "prevent", "D3702"),
        ("interaction.pointer.click", "1", "D2707"),
        ("content.text.value", "set $a = 1", "D2707"),
        ("content.text.value", "?", "D6203"),
        ("content.text.value", "trim(1)", "D2601"),
        ("content.text.value", "uid()", "D2508"),
        ("geometry.size.width", "none", "D2112"),
        ("label", "none", "D2112"),
        ("content.text.value", "\"a\" + \"b\"", "D2501"),
        ("state.local", "{ $p: desen::Point = { x: 1 } }", "D2407"),
        ("state.local", "{ $a: list<none> = [] }", "D2402"),
        ("state.local", "{ $a: { b: none }? }", "D2402"),
        // What holds whatever the names' types are (05 §15.9).
        ("appearance.fill.color", "$a ?? 12", "D2406"),
        ("geometry.position", "$a ?? diagonal", "D2406"),
        ("content.text.value", "trim($a) + 1", "D2501"),
        ("content.text.value", "slice($a, 0, \"x\")", "D2601"),
        ("existence.visible", "count($a) > \"b\"", "D2501"),
        ("geometry.size.width", "count($a ?? []) + \"b\"", "D2501"),
        ("content.text.value", "$a ?? (1 + \"b\")", "D2501"),
        ("geometry.size.width", "$a + true", "D2501"),
        ("geometry.size.width", "\"x\" * $a", "D2501"),
        ("geometry.size.width", "$a / $b.c - \"x\"", "D2501"),
        ("interaction.pointer.click", "set $a = trim(1)", "D2601"),
    ];
    for (key, source, code) in cases {
        let codes = value_codes(key, source);
        assert!(codes.contains(&code), "{key}: {source}: expected {code}, got {codes:?}");
    }
}

/// A constant that uses what this engine build does not carry is not
/// evaluated, so it gives no D2605 (docs/mvp-subset.md, Diagnostics).
#[test]
fn constants_this_build_cannot_evaluate_are_unknown() {
    for (key, source) in [
        ("content.text.value", "upper(\"a\")"),
        ("content.text.value", "format-number(1, 30)"),
        ("content.text.value", "trim(lower(\"A\"))"),
        ("geometry.size.width", "count(ui::star)"),
    ] {
        let codes = value_codes(key, source);
        assert!(codes.is_empty(), "{key}: {source}: {codes:?}");
    }
    clean_home("  content.text.value: upper(\"a\")\n");
    // A function the build carries is still evaluated.
    assert_eq!(value_codes("geometry.size.width", "round(1.5, 0)"), ["D2605"]);
}

#[test]
fn check_value_names_are_any() {
    for (key, source) in [
        ("content.text.value", "$anything"),
        ("content.text.value", "@thing.content.text.value"),
        ("geometry.size.width", "$a.b.c + 1"),
        ("events.on.press", "emit anything { x: 1 }"),
        ("content.text.value", "event.value"),
        ("geometry.size.width", "@x.geometry.size.width + 1"),
        ("geometry.size.width", "@x[1].geometry.size.width + 1"),
        ("existence.visible", "@{$id}.existence.visible and true"),
        ("content.text.value", "@x"),
        ("geometry.size.width", "@x.geometry.size.width + @y.geometry.size.width"),
    ] {
        let codes = value_codes(key, source);
        assert!(codes.is_empty(), "{key}: {source}: {codes:?}");
    }
}

/// Names and scopes are `check`'s job: `check-value` reports no D10xx,
/// D11xx, D16xx or D40xx (05 §15.9).
#[test]
fn check_value_reports_no_name_codes() {
    for (key, source) in [
        ("state.local", "{ $item = 1 }"),
        ("interaction.pointer.click", "[let $x = 1, let $x = 2, emit go { x: $x }]"),
        ("a", "[a, b, list]"),
        ("events.custom", "[else]"),
        ("content.text.value", "_"),
        ("state.local", "{ $a: ui::Item? }"),
        ("state.local", "{ $a: { _: text }? }"),
    ] {
        let codes = value_codes(key, source);
        assert!(
            !codes.iter().any(|c| ["D10", "D11", "D16", "D40"].iter().any(|f| c.starts_with(f))),
            "{key}: {source}: {codes:?}"
        );
    }
}

/// Names `check-value` does not resolve cause no D2507 and no
/// exhaustiveness error (05 §15.9); an `any` of its own still does.
#[test]
fn check_value_unresolved_names_are_not_any_operands() {
    for (key, source) in [
        ("existence.visible", "$count > $limit"),
        ("existence.visible", "var(c.e) > var(c.f)"),
        ("x", "$a + $b"),
        ("x", "$a.w * $b.w"),
        ("interaction.pointer.click", "if $a < $b then emit go"),
        ("interaction.pointer.click", "[let $x = $a, let $y = $b, if $x < $y then emit go]"),
        ("geometry.size.width", "count(filter($items, $i -> $i.a > $i.b))"),
        ("geometry.size.height", "match $size { sm: 28, md: 36, lg: 44 }"),
        ("geometry.size.height", "match ($size, $dense) { (sm, true): 24, (sm, false): 28 }"),
    ] {
        let codes = value_codes(key, source);
        assert!(codes.is_empty(), "{key}: {source}: {codes:?}");
    }
    let codes = value_codes("x", "parse(\"1\", json) + parse(\"2\", json)");
    assert_eq!(codes, ["D2507"]);
}

#[test]
fn check_value_locations_are_in_the_source() {
    let checked = check_value("geometry.size.width", "\"wide\"");
    let d = checked.diagnostics.first().unwrap();
    assert_eq!(d.file, "");
    let l = d.location.unwrap();
    assert_eq!((l.line, l.column, l.end_column), (1, 1, 7));
    // A non-canonical source is located as a whole.
    let checked = check_value("geometry.size.width", "(  \"wide\" )");
    let l = checked.diagnostics.first().unwrap().location.unwrap();
    assert_eq!((l.column, l.end_column), (1, 12));
    // Whitespace around the value is not part of it.
    for (source, at) in [
        ("  \"wide\"", (1, 3, 1, 9)),
        ("\"wide\"  ", (1, 1, 1, 7)),
        ("\n  \"wide\"\n", (2, 3, 2, 9)),
        ("  (  \"wide\" )  ", (1, 3, 1, 14)),
        ("\n(  \"wide\" )\n", (2, 1, 2, 12)),
    ] {
        let checked = check_value("geometry.size.width", source);
        let l = checked.diagnostics.first().unwrap().location.unwrap();
        assert_eq!((l.line, l.column, l.end_line, l.end_column), at, "{source:?}");
    }
}

/// A declaration value on a key that is not a declaration key is D2406
/// (01 §7.4 item 5), located on the whole value.
#[test]
fn check_value_locates_declaration_values_on_other_keys() {
    for key in ["interaction.pointer.click", "logic.when($a)", "events.on.go", "geometry.size.width"] {
        let checked = check_value(key, "{ $a = 1 }");
        let codes: Vec<&str> = checked.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["D2406"], "{key}");
        let l = checked.diagnostics.first().unwrap().location.unwrap();
        assert_eq!((l.line, l.column, l.end_line, l.end_column), (1, 1, 1, 11), "{key}");
    }
}

#[test]
fn diagnostics_are_values() {
    let checked = check_value("appearance.fill.color", "12");
    let value = checked.to_value();
    let crate::value::Value::Record(record) = &value else { panic!() };
    let Some(crate::value::Value::List(list)) = record.get("diagnostics") else { panic!() };
    let crate::value::Value::Record(d) = &list[0] else { panic!() };
    assert_eq!(d.get("severity"), Some(&crate::value::Value::symbol("error")));
    assert!(matches!(d.get("message"), Some(crate::value::Value::Text(_))));
    assert_eq!(d.get("line"), Some(&crate::value::Value::Number(1.0)));
    assert_eq!(record.get("value"), Some(&crate::value::Value::Number(12.0)));
    // The record fits `desen::Diagnostic`.
    let types = super::PackageTypes::new();
    let ty = crate::types::Type::Named(crate::types::TypeName::engine("Diagnostic"));
    let empty = super::locate::TextMap::empty();
    let mut checker = super::Checker::new(None, &types, &empty);
    let cx = super::Cx::new(None, super::EventTy::Any);
    assert!(checker.fits(&list[0], &ty, &cx), "{:?}", list[0]);
}

// ---- Contract (04 §8) --------------------------------------------------------

const CONTRACT: &str = "type Task key id
  id: text
  title: text

data task(id: text): Task?

data tasks(folder: text, done: boolean?): list<Task>

action createTask(title: text, note: text?): none
  errors: [duplicate]
";

/// A package with `contract` and a screen `home` whose root body is `body`.
fn with_contract(contract: &str, body: &str) -> Vec<(&'static str, String)> {
    vec![("contract.dsn", contract.to_string()), ("screens/home.dsn", home(body))]
}

fn as_files<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    files.iter().map(|(p, t)| (*p, t.as_str())).collect()
}

fn expect_contract(code: &str, contract: &str, body: &str) {
    expect(code, &as_files(&with_contract(contract, body)));
}

fn clean_contract(contract: &str, body: &str) {
    clean(&as_files(&with_contract(contract, body)));
}

fn contract_codes(contract: &str, body: &str) -> Vec<&'static str> {
    run(&as_files(&with_contract(contract, body))).iter().map(|d| d.code).collect()
}

/// D4009 and D4010: a call names a member of its kind with its named
/// parameters; each argument is checked against its parameter's type
/// (04 §5.1, §8.5).
#[test]
fn contract_calls() {
    clean_contract(
        CONTRACT,
        "  state.local: { $h: handle<none>? }\n  data.binding: { $tasks = tasks(folder: \"inbox\") }\n  \
         interaction.pointer.click: set $h = invoke createTask(title: \"Buy milk\")\n",
    );
    // A `data.binding` argument may be `T?` for a `T` parameter: it gates
    // the source (§5.1 item 3).
    clean_contract(
        CONTRACT,
        "  state.local: { $folder: text? }\n  data.binding: { $tasks = tasks(folder: $folder, done: true) }\n",
    );
    expect_contract("D4009", CONTRACT, "  data.binding: { $tasks = taskz(folder: \"x\") }\n");
    expect_contract("D4009", CONTRACT, "  data.binding: { $tasks = createTask(title: \"x\") }\n");
    expect_contract("D4009", CONTRACT, "  interaction.pointer.click: invoke tasks(folder: \"x\")\n");
    expect_contract("D4009", CONTRACT, "  interaction.pointer.click: invoke creatTask(title: \"x\")\n");
    expect_contract("D4010", CONTRACT, "  data.binding: { $tasks = tasks(name: \"x\") }\n");
    expect_contract("D4010", CONTRACT, "  data.binding: { $tasks = tasks() }\n");
    expect_contract("D4010", CONTRACT, "  interaction.pointer.click: invoke createTask()\n");
    expect_contract(
        "D4010",
        CONTRACT,
        "  interaction.pointer.click: invoke createTask(title: \"a\", due: 1)\n",
    );
    expect_contract("D2406", CONTRACT, "  data.binding: { $tasks = tasks(folder: 1) }\n");
    expect_contract("D2406", CONTRACT, "  interaction.pointer.click: invoke createTask(title: 1)\n");
    // `invoke` takes no gated argument.
    let gated = contract_codes(
        CONTRACT,
        "  state.local: { $t: text? }\n  interaction.pointer.click: invoke createTask(title: $t)\n",
    );
    assert!(!gated.is_empty() && gated.iter().all(|c| c.starts_with("D23") || *c == "D2406"), "{gated:?}");
    // With no contract, no member exists; with one that does not parse,
    // every member is assumed (10 §2.5 item 4).
    expect("D4009", &[("screens/home.dsn", &home("  interaction.pointer.click: invoke createTask()\n"))]);
    let unparsed = run(&[
        ("contract.dsn", "data tasks(: list<Task>\n"),
        ("screens/home.dsn", &home("  interaction.pointer.click: invoke anything(x: 1)\n")),
    ]);
    assert!(unparsed.iter().all(|d| !d.code.starts_with("D40")), "{}", show(&unparsed));
}

/// Named types are structural (05 §3.3 item 4): a parameter whose type
/// names an optional type is optional, so a call may leave it out
/// (04 §5.1 item 2, §8.5 item 3).
#[test]
fn a_parameter_of_an_optional_alias_is_optional() {
    let contract = format!(
        "{CONTRACT}\ntype Maybe = text?\n\ndata find(query: Maybe): list<Task>\n\naction note(body: Maybe): none\n"
    );
    clean_contract(
        &contract,
        "  data.binding: { $found = find() }\n  interaction.pointer.click: invoke note()\n",
    );
}

#[test]
fn record_fields_of_named_optional_types_may_be_omitted() {
    clean(&[
        ("types.dsn", "type Maybe = text?\n\ntype Payload\n  title: text\n  note: Maybe\n"),
        ("screens/home.dsn", &home("  state.local: { $payload: Payload = { title: \"Chosen\" } }\n")),
    ]);
}

#[test]
fn write_indices_keep_read_facts_and_declared_destination_types() {
    clean_home(
        "  state.local: { $rows: list<number?> = [none], $i: number? = 0 }\n\n  thing edit\n    lifecycle.mount: if $i != none then set $rows[$i] = none\n",
    );
    clean_home(
        "  state.local: { $values: map<text?> = {}, $key: text? = \"chosen\" }\n\n  thing edit\n    lifecycle.mount: if $key != none then set $values[$key] = none\n",
    );
    clean_home(
        "  state.local: { $rows: list<{ key: number, value: text? }> = [], $key: number? = 1 }\n\n  thing edit\n    lifecycle.mount: if $key != none then set $rows[key: $key + 1].value = none\n",
    );
}

#[test]
fn unguarded_optional_write_indices_report_presence_diagnostics() {
    expect_home(
        "D2301",
        "  state.local: { $rows: list<number> = [1], $i: number? }\n\n  thing edit\n    lifecycle.mount: set $rows[$i] = 2\n",
    );
    expect_home(
        "D2301",
        "  state.local: { $values: map<text> = {}, $key: text? }\n\n  thing edit\n    lifecycle.mount: set $values[$key] = \"chosen\"\n",
    );
    expect_home(
        "D2506",
        "  state.local: { $rows: list<number> = [1] }\n\n  thing edit\n    lifecycle.mount: set $rows[\"wrong\"] = 2\n",
    );
}

#[test]
fn named_optional_receivers_preserve_field_reads_and_presence_narrowing() {
    let types = "type User key id\n  id: text\n  name: text\n\ntype Maybe = User?\ntype Layer = Maybe?\n";
    clean(&[
        ("types.dsn", types),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $user: Layer }\n\n  thing name\n    content.text.value: $user.name ?? \"No user\"\n",
            ),
        ),
    ]);
    clean(&[
        ("types.dsn", types),
        (
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text }\n",
        ),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $user: Layer }\n\n  thing name\n    structure.instance: card\n    title: $user != none ? $user.name : \"No user\"\n",
            ),
        ),
    ]);
}

#[test]
fn named_optional_receivers_preserve_declared_index_and_selector_write_types() {
    clean(&[
        (
            "types.dsn",
            "type Values = list<number?>?\ntype Wrapped = Values?\ntype Labels = map<text?>?\ntype Rows = list<{ key: number, value: text? }>?\n",
        ),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $values: Wrapped, $labels: Labels, $rows: Rows }\n\n  thing edit\n    lifecycle.mount: [set $values[0] = none, set $labels[\"chosen\"] = none, set $rows[key: 1].value = none]\n",
            ),
        ),
    ]);
}

#[test]
fn named_boolean_tests_use_the_same_optional_and_logic_rules() {
    clean(&[
        ("types.dsn", "type Flag = boolean\ntype MaybeFlag = Flag?\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $ready: Flag = true }\n\n  thing edit\n    logic.when($ready): focus none\n    interaction.pointer.click: if not $ready then focus none\n",
            ),
        ),
    ]);
    expect(
        "D2303",
        &[
            ("types.dsn", "type MaybeFlag = boolean?\n"),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $ready: MaybeFlag }\n\n  thing edit\n    logic.when($ready): focus none\n",
                ),
            ),
        ],
    );
}

#[test]
fn file_fields_are_readonly_through_every_write_receiver() {
    expect_home(
        "D2706",
        "  state.local: { $file: file? }\n\n  thing edit\n    lifecycle.mount: set $file.name = \"Renamed\"\n",
    );
    expect_home(
        "D2706",
        "  state.local: { $row: { file: file? } = {} }\n\n  thing edit\n    lifecycle.mount: increment $row.file.size\n",
    );
    clean_home("  state.local: { $file: file? }\n\n  thing edit\n    lifecycle.mount: set $file = none\n");
}

#[test]
fn handle_fields_are_readonly_while_the_reference_cell_remains_writable() {
    expect_home(
        "D2706",
        "  state.local: { $pending: handle<number>? }\n\n  thing edit\n    lifecycle.mount: set $pending.status = success\n",
    );
    expect_home(
        "D2706",
        "  state.local: { $pending: handle<{ value: number }>? }\n\n  thing edit\n    lifecycle.mount: set $pending.result.value = 2\n",
    );
    clean_home(
        "  state.local: { $pending: handle<number>? }\n\n  thing edit\n    lifecycle.mount: set $pending = none\n",
    );
}

#[test]
fn bind_arguments_require_distinct_writable_host_cells() {
    let pair = "thing pair\n  structure.template: true\n  structure.parameters: { $left: bind text = \"\", $right: bind text = \"\" }\n";
    expect(
        "D1103",
        &[
            ("templates/pair.dsn", pair),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $first = \"one\" }\n\n  thing field\n    structure.instance: pair\n    left: $first\n    right: $first\n",
                ),
            ),
        ],
    );
    clean(&[
        ("templates/pair.dsn", pair),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $first = \"one\", $second = \"two\" }\n\n  thing field\n    structure.instance: pair\n    left: $first\n    right: $second\n",
            ),
        ),
    ]);
    expect(
        "D2706",
        &[
            ("templates/pair.dsn", pair),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $first = \"one\", $second = \"two\" }\n  state.derived: { $computed = $first }\n\n  thing field\n    structure.instance: pair\n    left: $computed\n    right: $second\n",
                ),
            ),
        ],
    );
    let arbitrary = "thing pair\n  structure.template: true\n  structure.parameters: { $left: bind any, $right: bind any }\n";
    expect(
        "D1103",
        &[
            ("templates/pair.dsn", arbitrary),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $profile: { name: text } = { name: \"one\" } }\n\n  thing field\n    structure.instance: pair\n    left: $profile\n    right: $profile.name\n",
                ),
            ),
        ],
    );
    expect(
        "D1103",
        &[
            ("templates/pair.dsn", arbitrary),
            (
                "screens/home.dsn",
                &home(
                    "  state.local: { $values: map<text> = { key: \"one\" } }\n\n  thing field\n    structure.instance: pair\n    left: $values.key\n    right: $values[\"key\"]\n",
                ),
            ),
        ],
    );
}

#[test]
fn contract_call_diagnostics_name_the_call() {
    let diagnostics = run(&as_files(&with_contract(
        CONTRACT,
        "  data.binding: { $tasks = createTask(title: \"x\") }\n  interaction.pointer.click: invoke createTask(titel: \"x\")\n",
    )));
    let found: Vec<(&str, &str, String)> = diagnostics
        .iter()
        .map(|d| (d.code, d.message.as_str(), d.identity.clone().unwrap_or_default()))
        .collect();
    // In the canonical text the handler comes first: the missing argument
    // is at the call, the unknown one at its value.
    assert_eq!(
        found,
        [
            (
                "D4010",
                "`createTask` needs the argument `title`.",
                "pages/home.dsn#home@interaction.pointer.click".to_string()
            ),
            (
                "D4010",
                "`createTask` has no parameter `titel`.",
                "pages/home.dsn#home@interaction.pointer.click".to_string()
            ),
            (
                "D4009",
                "`createTask` is an `action` member; `data.binding` binds a `data` member.",
                "pages/home.dsn#home@data.binding:$tasks".to_string()
            ),
        ],
        "{}",
        show(&diagnostics)
    );
}

/// D4001, D4002, D4004, D4006 and D4008: what the contract's types may be
/// (04 §8.2).
#[test]
fn contract_types() {
    let with = |extra: &str| format!("{CONTRACT}\n{extra}");
    clean_contract(
        &with("action upload(content: file, meta: { tags: list<text> }): desen::Point\n  progress: true\n"),
        "",
    );
    clean_contract(&with("data size(): (sm | md | lg | { px: number })?\n"), "");
    expect_contract("D4001", &with("type Extra\n  a: text\n"), "");
    expect(
        "D4002",
        &[
            ("types.dsn", "type Size = sm | md\n"),
            ("contract.dsn", &with("data sizes(): list<Size>\n")),
            ("screens/home.dsn", &home("")),
        ],
    );
    for member in [
        "data d(): thing",
        "data d(): stream<Task>",
        "data d(): none",
        "action a(x: expr): none",
        "action a(x: handle<none>): none",
        "action a(x: none): none",
        "action a(): list<stream<Task>>",
        "action a(): stream<{ f: file }>",
        "action a(x: low | text): none",
        "action a(x: number | boolean): none",
        "action a(x: symbol | time): none",
        "action a(x: low | path): none",
        "action a(x: desen::Shape): none",
    ] {
        expect_contract("D4004", &with(&format!("{member}\n")), "");
    }
    // A union inside another union's member is checked on its own.
    clean_contract(&with("data nested(): low | list<high | { n: number }>\n"), "");
    for member in ["action a(x: low | list<text | number>): none", "data d(): low | { v: high | text }"] {
        assert_eq!(contract_codes(&with(&format!("{member}\n")), ""), ["D4004"], "{member}");
    }
    // A misplaced `stream` or `none` in the contract is D4004, not D2402.
    let codes = contract_codes(&with("type Bad\n  s: stream<text>\n\ndata bad(): Bad\n"), "");
    assert_eq!(codes, ["D4004"]);
    expect_contract("D4004", &with("type Picture\n  i: image\n\ndata pictures(): list<Picture>\n"), "");
    // `any?` is `any` (05 §12 item 1).
    for raw in [
        "data raw(): any\n",
        "type Raw = any\n\ndata raw(): Raw\n",
        "data raw(): any?\n",
        "type Raw = any?\n\ndata raw(): Raw\n",
    ] {
        let warning = run(&as_files(&with_contract(&with(raw), "")));
        assert_eq!(
            warning.iter().map(|d| (d.code, d.severity)).collect::<Vec<_>>(),
            [("D4008", Severity::Warning)],
            "{raw}"
        );
    }
    // An alias whose definition does not resolve is not `any`: D4008
    // would only repeat D2405 (10 §2.5 item 4).
    assert_eq!(contract_codes(&with("type Raw = Missing\n\ndata raw(): Raw\n"), ""), ["D2405"]);
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@1.0.0\"\n";
    let dependency = run(&[
        ("package.dsn", manifest),
        ("contract.dsn", &with("data sizes(): list<ui::Size>\n")),
        ("screens/home.dsn", &home("")),
        ("packages/ui/package.dsn", "desen 1\n\npackage acme/ui\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ("packages/ui/types.dsn", "type Size = sm | md\n"),
    ]);
    assert_eq!(dependency.iter().map(|d| d.code).collect::<Vec<_>>(), ["D4006"], "{}", show(&dependency));
}

/// D4005: `paginated` and `progress` are `true` on the members that take
/// them; `errors` lists distinct kinds that are not built in (04 §8.3).
#[test]
fn contract_options() {
    let with = |member: &str| format!("{CONTRACT}\n{member}\n");
    clean_contract(&with("data pages(): list<Task>\n  paginated: true"), "");
    for member in [
        "data pages(): list<Task>\n  paginated: false",
        "data pages(): list<Task>\n  paginated: 1",
        "data one(): Task\n  paginated: true",
        "action pages(): list<Task>\n  paginated: true",
        "data pages(): list<Task>\n  retries: 3",
        "action a(): none\n  errors: []",
        "action a(): none\n  errors: [network]",
        "action a(): none\n  errors: [cancelled]",
        "action a(): none\n  errors: [late, late]",
        "action a(): none\n  errors: late",
        "action a(): none\n  progress: true",
        "data files(): list<file>\n  progress: true",
        "action up(f: file): none\n  progress: false",
    ] {
        expect_contract("D4005", &with(member), "");
    }
}

/// D4003: the document keeps parameters as a list, so a name written
/// twice parses and prints, and the checker reports it (04 §8.3 item 1).
#[test]
fn duplicate_contract_parameters() {
    let codes = contract_codes(&format!("{CONTRACT}\naction a(x: text, x: number): none\n"), "");
    assert_eq!(codes, ["D4003"]);
}

/// A contract like the Tasks trial's and a screen that uses it as the
/// rules ask: nothing is reported.
#[test]
fn a_contract_the_design_uses_checks_clean() {
    let contract = "type Task key id\n  id: text\n  title: text\n\ndata tasks(): list<Task>\n\naction createTask(title: text): none\n  errors: [duplicate]\n";
    clean_contract(
        contract,
        "  state.local: { $title = \"\", $saving: handle<none>? }\n  data.binding: { $tasks = tasks() }\n  \
         interaction.pointer.click: set $saving = invoke createTask(title: trim($title))\n  \
         interaction.focus.focusable: true\n  accessibility.role: button\n  \
         content.text.value: \"{count($tasks.value)}\"\n",
    );
}

/// `checked` gives what `check_package` gives, for the document as written
/// and as printed: a document that is not in normal form is not taken for
/// its normal form, which prints the same, and a document equal to another
/// but printed in another order is not taken for it.
#[test]
fn the_check_cache_tells_documents_apart() {
    let home = |source: &str| {
        let (package, _) = crate::syntax::parse_package(&[
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("screens/home.dsn".to_string(), source.as_bytes().to_vec()),
        ]);
        package.unwrap()
    };
    let normal = home("thing home\n  identity.tags: [a, b]\n");
    let mut written = normal.clone();
    let tree = written.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.root.0 as usize;
    tree.things[root].properties[0].1.value = crate::value::Value::expr(crate::syntax::node::Node::List {
        items: vec![crate::value::Value::symbol("a"), crate::value::Value::symbol("b")],
    });
    let first = home("thing home\n  identity.tags: { b: 1, a: 2 }\n  content.text.value: nope(1)\n");
    let second = home("thing home\n  identity.tags: { a: 2, b: 1 }\n  content.text.value: nope(1)\n");
    assert_eq!(first, second, "records compare in any order");
    let nested_first = home("thing home\n  content.text.value: format-json([{ b: 1, a: 2 }])\n");
    let nested_second = home("thing home\n  content.text.value: format-json([{ a: 2, b: 1 }])\n");
    assert_eq!(nested_first, nested_second);
    assert_ne!(
        crate::syntax::lines::print_package(&nested_first),
        crate::syntax::lines::print_package(&nested_second),
        "plain records keep their key order inside expressions and lists"
    );
    let noted = home("thing home // note\n  identity.tags: [a, b]\n");
    let ordered = home("thing home\n  geometry.size.width: 40\n  geometry.size.height: 20\n");
    let mut reordered = ordered.clone();
    let tree = reordered.pages.get_mut("home").unwrap().tree_mut("home").unwrap();
    let root = tree.root.0 as usize;
    tree.things[root].properties.reverse();
    // What checking costs is the canonical text, also for a document that
    // is not in normal form (05 §14.8 item 1).
    let printed = crate::syntax::lines::print_package(&written).unwrap();
    let bytes = printed.files.iter().map(|(_, text)| text.len() as u64).sum::<u64>();
    assert_eq!(crate::check::checked(&written).1, Some(bytes));
    assert_eq!(crate::editor::Editor::new(&written).canonical_bytes(), Some(bytes));
    for pair in [[&normal, &written], [&first, &second]] {
        assert_ne!(check_package(pair[0]), check_package(pair[1]));
    }
    for pair in [
        [&normal, &written],
        [&first, &second],
        [&nested_first, &nested_second],
        [&normal, &noted],
        [&ordered, &reordered],
    ] {
        crate::check::clear_cache();
        let prints = super::CACHE_PRINTS.with(std::cell::Cell::get);
        for package in [pair[0], pair[1], pair[0]] {
            let checked = crate::check::checked(package);
            let printed = crate::syntax::lines::print_package(package).unwrap();
            assert_eq!(&*checked.0, check_package(package).as_slice());
            assert_eq!(checked.1, Some(printed.files.iter().map(|(_, text)| text.len() as u64).sum()));
        }
        assert_eq!(
            super::CACHE_PRINTS.with(std::cell::Cell::get) - prints,
            2,
            "the repeated written document reuses the check and canonical byte count before printing"
        );
    }
}

/// 05 §15.9: `check-value` reports no diagnostic that follows from a
/// name's unknown type. A type computed from a name (`??`, an operator, a
/// call whose form or type variable the name decides) is unknown too.
#[test]
fn check_value_reports_nothing_from_a_name_type() {
    for (key, source) in [
        // The playground's own lines.
        (
            "state.derived",
            "{ $texts = to-map(concat(entries($edited.arguments ?? {}), entries($edited.properties ?? {})), $e -> $e.key, $e -> format-value($e.key, $e.value.value, true)) }",
        ),
        (
            "input.commit",
            "if not starts-with($parsed.key, \"{$key}{slice($form, 0, 1)}\") then set $open = true",
        ),
        ("content.text.value", "\"{$a ?? [1]}\""),
        ("content.text.value", "\"{$a.b ?? []}\""),
        ("content.text.value", "slice($a, 0, 1)"),
        ("content.text.value", "\"{first(concat($a, [1]))}\""),
        ("geometry.size.width", "count(entries(@x.state ?? {}))"),
        ("motion.transition.duration", "$d * 2"),
        ("motion.transition.duration", "max($d, 1) * 2"),
        ("content.text.value", "event.value + 1"),
        ("content.text.value", "\"{$a + [1]}\""),
        ("geometry.size.width", "$t - $a"),
    ] {
        let codes = value_codes(key, source);
        assert!(codes.is_empty(), "{key}: {source}: {codes:?}");
    }
}

/// A call whose form an unresolved argument leaves open records no form,
/// so the evaluator fits the values; a form no unresolved argument decides
/// is still recorded.
#[test]
fn a_form_an_unresolved_argument_leaves_open_is_not_chosen() {
    let body = "  geometry.size.width: count($nope ?? \"ab\")\n  geometry.size.height: count(\"ab\")\n";
    let files: Vec<(String, Vec<u8>)> =
        [("package.dsn", MANIFEST.to_string()), ("screens/home.dsn", home(body))]
            .into_iter()
            .map(|(p, t)| (p.to_string(), t.into_bytes()))
            .collect();
    let (package, diagnostics) = check_files(&files);
    assert!(diagnostics.iter().any(|d| d.code == "D1006"), "{}", show(&diagnostics));
    let package = package.unwrap();
    let statics = super::type_package(&package).into_statics();
    let root = package.screen("home").unwrap().root().unwrap();
    let form = |key: &str| {
        let value = &root.property(key).unwrap().value;
        statics.get(value.as_node().unwrap()).and_then(|s| s.call.as_ref()).map(|c| c.form)
    };
    assert_eq!(form("geometry.size.width"), None);
    assert!(form("geometry.size.height").is_some());
}

#[test]
fn generic_collection_patterns_accept_bare_type_names() {
    let checked = check_value(
        "value",
        "match $value { list: count($value), map: count(keys($value)), source: 0, handle: 0, _: 0 }",
    );
    assert!(!checked.has_errors(), "{}", show(&checked.diagnostics));
    let declaration = check_value("state.local", "{ $items: list = [] }");
    assert!(declaration.diagnostics.iter().any(|d| d.code == "D0116"));
}

/// Documents that are clean, have errors, nest calls, are not normal, name
/// a file otherwise than its node, do not print, nest values too deep, fold
/// a deep expression, reorder a record, and nest an expression deeper than
/// a written document may though it folds: all but the parsed ones clones
/// sharing their values.
fn cache_fixtures() -> [crate::syntax::document::Package; 10] {
    use crate::syntax::document::Member;
    use crate::syntax::node::Node;
    use crate::value::Value;
    use std::rc::Rc;

    let parsed = |source: &str| {
        crate::syntax::parse_package(&[
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/home.dsn".to_string(), source.as_bytes().to_vec()),
        ])
        .0
        .unwrap()
    };
    let clean = parsed("page home\n\nthing home\n  structure.screen: true\n  content.text.value: \"é\"\n");
    let errors = parsed(
        "page home\n\nthing home\n  structure.screen: true\n  content.text.value: nope(1)\n  identity.tags: { b: 1, a: 2 }\n",
    );
    let nested = parsed(
        "page home // page\n\nthing home // source\n  structure.screen: true\n  content.text.value: format-json([{ b: 1, a: 2 }])\n",
    );
    let mut nonnormal = clean.clone();
    nonnormal.pages.get_mut("home").unwrap().trees[0].things[0].properties.push((
        "identity.tags".to_string(),
        Member::new(Value::expr(Node::List { items: vec![Value::symbol("a"), Value::symbol("b")] })),
    ));
    let mut wrong_name = clean.clone();
    wrong_name.pages.get_mut("home").unwrap().name = "other".to_string();
    let mut unprintable = clean.clone();
    unprintable.pages.get_mut("home").unwrap().trees[0].things[0]
        .properties
        .push(("geometry.position.z".to_string(), Member::new(Value::Number(f64::INFINITY))));
    let mut deep = clean.clone();
    let mut value = Value::None;
    for _ in 0..257 {
        value = Value::list(vec![value]);
    }
    deep.pages.get_mut("home").unwrap().trees[0].things[0]
        .properties
        .push(("identity.tags".to_string(), Member::new(value)));
    let mut folded = clean.clone();
    let mut value = Value::Number(1.0);
    for _ in 0..129 {
        value = Value::expr(Node::Unary { operator: crate::syntax::node::UnaryOp::Minus, operand: value });
    }
    folded.pages.get_mut("home").unwrap().trees[0].things[0]
        .properties
        .push(("geometry.position.x".to_string(), Member::new(value)));
    let mut plain_reordered = nested.clone();
    let target = &mut plain_reordered.pages.get_mut("home").unwrap().trees[0].things[0];
    target.property("content.text.value").unwrap();
    for (key, member) in &mut target.properties {
        if key == "content.text.value" {
            member.value = Value::expr(Node::Call {
                function: Rc::from("format-json"),
                args: vec![Value::list(vec![Value::record(
                    [(Rc::from("a"), Value::Number(2.0)), (Rc::from("b"), Value::Number(1.0))]
                        .into_iter()
                        .collect(),
                )])],
            });
        }
    }
    assert_eq!(nested, plain_reordered, "plain record equality omits key order");
    // Deeper than a written document may be, though its normal form folds.
    let mut too_deep_folded = clean.clone();
    let mut value = Value::Number(1.0);
    for _ in 0..257 {
        value = Value::expr(Node::Unary { operator: crate::syntax::node::UnaryOp::Minus, operand: value });
    }
    too_deep_folded.pages.get_mut("home").unwrap().trees[0].things[0]
        .properties
        .push(("geometry.position.x".to_string(), Member::new(value)));
    [
        clean,
        errors,
        nested,
        nonnormal,
        wrong_name,
        unprintable,
        deep,
        folded,
        plain_reordered,
        too_deep_folded,
    ]
}

/// A new check gets diagnostics, static facts and its canonical byte cost
/// from one set of printed files. Unprintable raw inputs remain uncached.
#[test]
fn checked_misses_prepare_canonical_files_once() {
    use std::rc::Rc;

    let [
        clean,
        errors,
        nested,
        nonnormal,
        wrong_name,
        unprintable,
        deep,
        folded,
        plain_reordered,
        too_deep_folded,
    ] = cache_fixtures();
    let mut work = Vec::new();
    for package in [
        &clean,
        &errors,
        &nested,
        &nonnormal,
        &wrong_name,
        &unprintable,
        &deep,
        &folded,
        &plain_reordered,
        &too_deep_folded,
    ] {
        super::clear_cache();
        let before = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
        let (diagnostics, bytes) = super::checked(package);
        let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get) - before;
        assert_eq!(&*diagnostics, check_package(package).as_slice());
        let printed = crate::syntax::lines::print_package(package);
        assert_eq!(bytes, printed.as_ref().map(|p| p.files.iter().map(|(_, t)| t.len() as u64).sum()));
        if let Some(printed) = &printed {
            work.push((prints, printed.files.len()));
            let checked = super::checked_typed(package, printed);
            assert!(Rc::ptr_eq(&diagnostics, &checked.diagnostics));
            assert_eq!(checked.normal, crate::syntax::normal::normalize_package(package));
            let before = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
            assert_eq!(&*super::checked(package).0, &*diagnostics);
            assert_eq!(crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get), before);
        } else {
            let before = super::CHECKS.with(std::cell::Cell::get);
            assert_eq!(&*super::checked(package).0, &*diagnostics);
            assert_eq!(
                super::CHECKS.with(std::cell::Cell::get),
                before + 1,
                "unprintable raw documents are not cached"
            );
        }
    }
    assert!(
        work.iter().all(|(prints, files)| prints == files),
        "one canonical print per file on a miss: {work:?}"
    );
}

/// 08 §8.1 item 3: checks one after another reuse the files the check
/// before prepared, and still give what whole checks give, and their files
/// what the whole documents gave, for documents that are not normal, name
/// a file otherwise than its node, do not print or nest values too deep.
#[test]
fn checks_reusing_files_give_what_whole_checks_give() {
    super::VERIFY_CHECKS.with(|on| on.set(true));
    super::clear_cache();
    let verified = super::VERIFIED.with(std::cell::Cell::get);
    for package in cache_fixtures() {
        super::checked(&package);
        if let Some(printed) = crate::syntax::lines::print_package(&package) {
            super::checked_typed(&package, &printed);
        }
    }
    super::VERIFY_CHECKS.with(|on| on.set(false));
    assert!(super::VERIFIED.with(std::cell::Cell::get) > verified, "no check reused an earlier one");
}

/// 08 §8.1 item 3: a check walks again only the trees of the files an edit
/// changed and of the files whose walk read one of them; an edit of the
/// package's types walks every file. Each check gives what a whole check
/// gives.
#[test]
fn a_check_walks_again_only_what_an_edit_can_change() {
    use crate::syntax::document::Package;
    use crate::value::Value;

    let parsed = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  structure.screen: true\n\n  thing child\n    label: \"x\"\n    structure.instance: b\n"
                .to_vec(),
        ),
        (
            "templates/b.dsn".to_string(),
            b"thing b\n  structure.template: true\n  structure.parameters: { $label: text }\n  content.text.value: $label\n\n  thing inner\n    size: 1\n    structure.instance: a\n"
                .to_vec(),
        ),
        (
            "templates/a.dsn".to_string(),
            b"thing a\n  structure.template: true\n  structure.parameters: { $size: number }\n  content.text.size: $size\n"
                .to_vec(),
        ),
        ("templates/c.dsn".to_string(), b"thing c\n  structure.template: true\n  content.text.value: \"c\"\n".to_vec()),
        ("types.dsn".to_string(), b"type Point\n  x: number\n".to_vec()),
    ])
    .0
    .unwrap();
    let set = |package: &Package, file: &str, key: &str, value: Value| {
        let mut edited = package.clone();
        let tree = edited.templates.get_mut(file).unwrap();
        let root = tree.things.iter_mut().find(|thing| &*thing.name == file).unwrap();
        let member = root.properties.iter_mut().find(|(k, _)| k == key).unwrap();
        member.1.value = value;
        edited
    };
    let walked = |package: &Package| {
        let before = super::WALKED_FILES.with(std::cell::Cell::get);
        let diagnostics = super::checked(package).0;
        (super::WALKED_FILES.with(std::cell::Cell::get) - before, diagnostics)
    };
    super::VERIFY_CHECKS.with(|on| on.set(true));
    super::clear_cache();
    let (whole, _) = walked(&parsed);
    assert_eq!(whole, 4, "a first check walks every file with trees");
    // An edit of a file no other walk reads.
    let unrelated = set(&parsed, "c", "content.text.value", Value::text("c2"));
    assert_eq!(walked(&unrelated).0, 1);
    // An edit of `a`'s parameters: `b`, which instances `a`, is walked
    // again and reports the argument that no longer fits; the page, which
    // reads only `b`, is not.
    let Some(crate::syntax::document::File::Thing(retyped)) = crate::syntax::parse_file(
        "templates/a.dsn",
        b"thing a\n  structure.template: true\n  structure.parameters: { $size: text }\n  content.text.size: $size\n",
    )
    .0 else {
        panic!("a template")
    };
    let mut interface = unrelated.clone();
    interface.templates.insert("a".to_string(), retyped);
    let (count, diagnostics) = walked(&interface);
    assert_eq!(count, 2, "{diagnostics:?}");
    assert!(diagnostics.iter().any(|d| d.file == "templates/b.dsn" && d.is_error()), "{diagnostics:?}");
    // An edit of the package's types.
    let mut types = interface.clone();
    let Some(crate::syntax::document::File::Types(retyped)) =
        crate::syntax::parse_file("types.dsn", b"type Point\n  x: number\n  y: number\n").0
    else {
        panic!("types")
    };
    types.types = Some(retyped);
    assert_eq!(walked(&types).0, 4);
    super::VERIFY_CHECKS.with(|on| on.set(false));
}

/// 08 §8.1 item 3: a walk is walked again when a name it read gives
/// another file than it gave, a screen, template or collection that was
/// missing included, or when a file it read changed; a walk reused reports
/// what it reported. Each check gives what a whole check gives.
#[test]
fn a_check_walks_again_where_a_name_it_read_changes() {
    use crate::syntax::document::{File, Package};

    let parse = |path: &str, text: &str| crate::syntax::parse_file(path, text.as_bytes()).0;
    let parsed = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  structure.screen: true\n  interaction.pointer.click: navigate other\n\n  thing child\n    structure.instance: d\n"
                .to_vec(),
        ),
        (
            "templates/c.dsn".to_string(),
            b"thing c\n  structure.template: true\n  content.text.size: var(color.size)\n  content.text.value: var(words.hello)\n"
                .to_vec(),
        ),
        ("templates/e.dsn".to_string(), b"thing e\n  structure.template: true\n  content.text.value: \"e\"\n".to_vec()),
        ("variables/color.dsn".to_string(), b"variables color: number\n  size: 1\n  gap: 2\n".to_vec()),
    ])
    .0
    .unwrap();
    let walked = |package: &Package| {
        let before = super::WALKED_FILES.with(std::cell::Cell::get);
        let diagnostics = super::checked(package).0;
        (super::WALKED_FILES.with(std::cell::Cell::get) - before, diagnostics)
    };
    let errors = |diagnostics: &[Diagnostic], file: &str| {
        diagnostics.iter().filter(|d| d.file == file && d.is_error()).count()
    };
    let home_errors = |diagnostics: &[Diagnostic]| errors(diagnostics, "pages/home.dsn");
    super::VERIFY_CHECKS.with(|on| on.set(true));
    super::clear_cache();
    let (whole, diagnostics) = walked(&parsed);
    assert_eq!(whole, 3, "a first check walks every file with trees");
    assert_eq!(home_errors(&diagnostics), 2, "{diagnostics:?}");
    // An edit of a file no other walk reads: the page's walk is reused
    // with what it reported.
    let mut unrelated = parsed.clone();
    let Some(File::Thing(e)) =
        parse("templates/e.dsn", "thing e\n  structure.template: true\n  content.text.value: \"f\"\n")
    else {
        panic!("a template")
    };
    unrelated.templates.insert("e".to_string(), e);
    let (count, diagnostics) = walked(&unrelated);
    assert_eq!((count, home_errors(&diagnostics)), (1, 2), "{diagnostics:?}");
    assert_eq!(errors(&diagnostics, "templates/c.dsn"), 1, "{diagnostics:?}");
    // The template the page instances comes to exist: the page is walked
    // again, and so is the new file.
    let mut template = unrelated.clone();
    let Some(File::Thing(d)) = parse("templates/d.dsn", "thing d\n  structure.template: true\n") else {
        panic!("a template")
    };
    template.templates.insert("d".to_string(), d);
    let (count, diagnostics) = walked(&template);
    assert_eq!((count, home_errors(&diagnostics)), (2, 1), "{diagnostics:?}");
    // So does the screen it navigates to.
    let mut screen = template.clone();
    let Some(File::Page(other)) =
        parse("pages/other.dsn", "page other\n\nthing other\n  structure.screen: true\n")
    else {
        panic!("a page")
    };
    screen.pages.insert("other".to_string(), other);
    let (count, diagnostics) = walked(&screen);
    assert_eq!((count, home_errors(&diagnostics)), (2, 0), "{diagnostics:?}");
    // A second screen named `other`, later in path order, is the one the
    // name gives now: the page needs its argument.
    let mut moved = screen.clone();
    let Some(File::Page(zz)) = parse(
        "pages/zz.dsn",
        "page zz\n\nthing other\n  structure.screen: true\n  structure.parameters: { $id: number }\n",
    ) else {
        panic!("a page")
    };
    moved.pages.insert("zz".to_string(), zz);
    let (count, diagnostics) = walked(&moved);
    assert_eq!((count, home_errors(&diagnostics)), (2, 1), "{diagnostics:?}");
    // The collection a template reads comes to exist: only the template
    // is walked again.
    let mut words = moved.clone();
    let Some(File::Variables(added)) =
        parse("variables/words.dsn", "variables words: text\n  hello: \"hi\"\n")
    else {
        panic!("a collection")
    };
    words.variables.insert("words".to_string(), added);
    let (count, diagnostics) = walked(&words);
    assert_eq!((count, errors(&diagnostics, "templates/c.dsn")), (1, 0), "{diagnostics:?}");
    // A collection a walk read loses the entry it read.
    let mut collection = words.clone();
    let Some(File::Variables(color)) = parse("variables/color.dsn", "variables color: number\n  gap: 2\n")
    else {
        panic!("a collection")
    };
    collection.variables.insert("color".to_string(), color);
    let (count, diagnostics) = walked(&collection);
    assert_eq!(count, 1);
    assert!(diagnostics.iter().any(|d| d.file == "templates/c.dsn" && d.code == "D1104"), "{diagnostics:?}");
    super::VERIFY_CHECKS.with(|on| on.set(false));
}

/// 08 §8.1 item 3: a file that instances a template or navigates to a
/// screen reads that root through its interface: its parameters, its
/// custom events, the lines it reads and whether it writes others. An edit
/// of the rest of the root leaves the file's walk standing; an edit of
/// what it read walks it again, and so does a second root with the name.
/// Each check gives what a whole check gives.
#[test]
fn a_check_walks_again_only_where_a_root_it_read_changes() {
    use crate::syntax::document::{File, Package};

    let parse = |path: &str, text: &str| crate::syntax::parse_file(path, text.as_bytes()).0;
    let parsed = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $n = 0 }\n  interaction.keyboard.key(\"n\"): navigate detail\n\n  thing card\n    label: \"x\"\n    events.on.picked: set $n = 1\n    structure.instance: a\n"
                .to_vec(),
        ),
        ("pages/detail.dsn".to_string(), b"page detail\n\nthing detail\n  structure.screen: true\n".to_vec()),
    ])
    .0
    .unwrap();
    // Template `a`: its parameters, its events (the click emits `go`), a
    // focusable line and the rest.
    let with = |package: &Package, params: &str, events: &str, rest: &str| {
        let text = format!(
            "thing a\n  structure.template: true\n  structure.parameters: {{ {params} }}\n  events.custom: [go, {events}]\n  interaction.pointer.click: emit go\n{rest}"
        );
        let Some(File::Thing(tree)) = parse("templates/a.dsn", &text) else { panic!("a template") };
        let mut edited = package.clone();
        edited.templates.insert("a".to_string(), tree);
        edited
    };
    let page = |package: &Package, text: &str| {
        let Some(File::Page(page)) = parse("pages/detail.dsn", text) else { panic!("a page") };
        let mut edited = package.clone();
        edited.pages.insert("detail".to_string(), page);
        edited
    };
    let walked = |package: &Package| {
        let before = super::WALKED_FILES.with(std::cell::Cell::get);
        let diagnostics = super::checked(package).0;
        (super::WALKED_FILES.with(std::cell::Cell::get) - before, diagnostics)
    };
    let home = |diagnostics: &[Diagnostic]| {
        diagnostics.iter().filter(|d| d.file == "pages/home.dsn").map(|d| d.code).collect::<Vec<_>>()
    };
    // Each step changes one kind of read of the template's root.
    super::VERIFY_CHECKS.with(|on| on.set(true));
    super::clear_cache();
    let first =
        with(&parsed, "$label: text", "picked", "  content.text.value: \"Go\"\n  content.text.size: 12\n");
    let (count, diagnostics) = walked(&first);
    assert_eq!((count, home(&diagnostics)), (3, vec!["D5006"]), "{diagnostics:?}");
    // Lines the page does not read, the value of a line it reads only to
    // know it is written, and a declaration that is not a parameter.
    let rest = "  content.text.size: 14\n  state.local: { $k = 0 }\n";
    let unread = with(&parsed, "$label: text", "picked", &format!("  content.text.value: \"Run\"\n{rest}"));
    let (count, diagnostics) = walked(&unread);
    assert_eq!((count, home(&diagnostics)), (1, vec!["D5006"]), "{diagnostics:?}");
    // Only whether a line is written: the instance shows nothing now.
    let hidden = with(&parsed, "$label: text", "picked", rest);
    let (count, diagnostics) = walked(&hidden);
    assert_eq!((count, home(&diagnostics)), (2, Vec::<&str>::new()), "{diagnostics:?}");
    // A line the page reads: the instance can be focused but is unnamed.
    let reached = format!("  interaction.focus.focusable: true\n{rest}");
    let focusable = with(&parsed, "$label: text", "picked", &reached);
    let (count, diagnostics) = walked(&focusable);
    assert_eq!((count, home(&diagnostics)), (2, vec!["D5002"]), "{diagnostics:?}");
    // The custom events alone: the page handles one no longer declared.
    let errors = |diagnostics: &[Diagnostic]| {
        diagnostics.iter().filter(|d| d.file == "pages/home.dsn" && d.is_error()).count()
    };
    let renamed = with(&parsed, "$label: text", "chosen", &reached);
    let (count, diagnostics) = walked(&renamed);
    assert_eq!((count, home(&diagnostics).contains(&"D1601")), (2, true), "{diagnostics:?}");
    let before = errors(&diagnostics);
    // A parameter's type alone: the page's argument no longer fits.
    let retyped = with(&parsed, "$label: number", "chosen", &reached);
    let (count, diagnostics) = walked(&retyped);
    assert_eq!((count, errors(&diagnostics)), (2, before + 1), "{diagnostics:?}");
    // The screen the page navigates to, edited outside its parameters.
    let shown = page(
        &retyped,
        "page detail\n\nthing detail\n  structure.screen: true\n  content.text.value: \"z\"\n",
    );
    let (count, diagnostics) = walked(&shown);
    assert_eq!((count, home(&diagnostics).contains(&"D3001")), (1, false), "{diagnostics:?}");
    // A second screen of that name, which the name now gives: the page
    // needs its argument.
    let doubled = page(
        &shown,
        "page detail\n\nthing detail\n  structure.screen: true\n  content.text.value: \"z\"\n\nthing detail\n  structure.screen: true\n  structure.parameters: { $id: number }\n",
    );
    let (count, diagnostics) = walked(&doubled);
    assert_eq!((count, home(&diagnostics).contains(&"D3001")), (2, true), "{diagnostics:?}");
    super::VERIFY_CHECKS.with(|on| on.set(false));
}

// ---- Variables files (02 §8, 04 §7) ----------------------------------------------

const HOME: (&str, &str) = ("screens/home.dsn", "thing home\n");

const SCHEME: (&str, &str) = (
    "variables/color.dsn",
    "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #FFFFFF\n    dark: #000000\n",
);

fn identities(diagnostics: &[Diagnostic], code: &str) -> Vec<String> {
    diagnostics.iter().filter(|d| d.code == code).map(|d| d.identity.clone().unwrap_or_default()).collect()
}

/// 02 §8.5 item 5, 10 §2.4 item 1: every entry of a `var()` cycle is D2201,
/// through aliases in one collection and through a mode line of another;
/// an entry that only reads the cycle is not part of it.
#[test]
fn every_entry_of_a_variable_cycle_is_d2201() {
    let diagnostics = run(&[
        HOME,
        (
            "variables/size.dsn",
            "variables size: number\n  a: var(size.b)\n  b: var(size.a)\n  c: var(size.a)\n",
        ),
    ]);
    assert_eq!(
        identities(&diagnostics, "D2201"),
        ["variables/size.dsn#size/entry:a", "variables/size.dsn#size/entry:b"],
        "{}",
        show(&diagnostics)
    );
    let diagnostics = run(&[
        HOME,
        (
            "variables/color.dsn",
            "variables color: color\n  mode scheme: light | dark\n  primary\n    light: var(alias.focus)\n    dark: #000000\n",
        ),
        ("variables/alias.dsn", "variables alias: color\n  focus: var(color.primary)\n"),
    ]);
    assert_eq!(
        identities(&diagnostics, "D2201"),
        ["variables/alias.dsn#alias/entry:focus", "variables/color.dsn#color/entry:primary/mode:light"],
        "{}",
        show(&diagnostics)
    );
}

/// 02 §8.2–§8.5: the collection type, the axis, the mode lines of each
/// entry and each entry value are checked; a value is a constant of the
/// collection's type and its `var()`s name existing entries.
#[test]
fn variables_files_are_checked() {
    let collection = |text: &str| run(&[HOME, ("variables/size.dsn", text)]);
    let codes = |text: &str| {
        let diagnostics = collection(text);
        diagnostics.iter().map(|d| d.code.to_string()).collect::<Vec<_>>()
    };
    // A mode missing, the modes out of order, a per-mode entry without an axis.
    for text in [
        "variables size: number\n  mode density: compact | wide\n  gap\n    compact: 4\n",
        "variables size: number\n  mode density: compact | wide\n  gap\n    wide: 8\n    compact: 4\n",
        "variables size: number\n  gap\n    compact: 4\n",
    ] {
        assert_eq!(codes(text), ["D2205"], "{text}");
    }
    assert_eq!(codes("variables size: number\n  mode density: compact | compact\n  gap: 4\n"), ["D2204"]);
    assert_eq!(codes("variables size: time\n"), ["D2203"]);
    assert_eq!(codes("variables size: number\n  gap: 1 + 2\n"), ["D2209"]);
    assert_eq!(codes("variables size: number\n  gap: \"wide\"\n"), ["D2406"]);
    assert_eq!(
        codes(
            "variables size: number\n  mode density: compact | wide\n  gap\n    compact: 4\n    wide: #FFFFFF\n"
        ),
        ["D2406"]
    );
    assert_eq!(codes("variables size: number\n  gap: var(size.missing)\n"), ["D1104"]);
    assert_eq!(codes("variables size: number\n  gap: var(color.primary)\n"), ["D1104"]);
    // One axis with other modes in another collection of the package.
    let diagnostics = run(&[
        HOME,
        SCHEME,
        ("variables/shade.dsn", "variables shade: color\n  mode scheme: dark | light\n  base: #FFFFFF\n"),
    ]);
    assert_eq!(identities(&diagnostics, "D2202").len(), 1, "{}", show(&diagnostics));
    clean(&[
        HOME,
        SCHEME,
        (
            "variables/alias.dsn",
            "variables alias: color\n  focus: var(color.primary)\n  soft: alpha(#0D99FF, 0.5)\n",
        ),
        (
            "variables/size.dsn",
            "variables size: number\n  mode density: compact | wide\n  gap\n    compact: 4\n    wide: 8\n  base: var(size.gap)\n",
        ),
    ]);
}

#[test]
fn variables_report_written_disallowed_parts_beside_unresolved_types() {
    let codes = |ty: &str| {
        let source = format!("variables size: {ty}\n");
        let mut codes: Vec<_> =
            run(&[HOME, ("variables/size.dsn", &source)]).into_iter().map(|d| d.code).collect();
        codes.sort();
        codes
    };
    assert_eq!(codes("{ at: time, size: Missing }"), ["D2203", "D2405"]);
    assert_eq!(codes("{ at: time, size: ? }"), ["D2203", "D6203"]);
    assert_eq!(codes("list<Missing>"), ["D2405"]);
    assert_eq!(codes("{ size: ? }"), ["D6203"]);
}

#[test]
fn variables_named_types_do_not_turn_unresolved_parts_into_value_type_errors() {
    let codes = |types: &str| {
        let mut codes: Vec<_> =
            run(&[HOME, ("types.dsn", types), ("variables/size.dsn", "variables size: Raw\n")])
                .into_iter()
                .map(|d| d.code)
                .collect();
        codes.sort();
        codes
    };
    assert_eq!(codes("type Raw = Missing\n"), ["D2405"]);
    assert_eq!(codes("type Raw = ?\n"), ["D6203"]);
    assert_eq!(codes("type Inner = Missing\n\ntype Raw = list<Inner>\n"), ["D2405"]);
    assert_eq!(codes("type Raw\n  size: Missing\n  at: time\n"), ["D2203", "D2405"]);
    assert_eq!(codes("type Raw\n  size: ?\n  at: time\n"), ["D2203", "D6203"]);
    assert_eq!(codes("type Raw = any\n"), ["D2203"]);
    assert_eq!(codes("type Raw\n  size: length\n"), Vec::<String>::new());
}

/// 04 §7.3 items 2–3: a `state.mode` key names a declared axis (D2207) and
/// a literal mode is one its axis declares (D2208); both are warnings.
#[test]
fn state_mode_keys_and_literal_modes_name_declared_axes_and_modes() {
    let warnings = |body: &str| {
        let diagnostics = run(&[SCHEME, ("screens/home.dsn", &home(body))]);
        assert!(diagnostics.iter().all(|d| d.severity == Severity::Warning), "{}", show(&diagnostics));
        diagnostics.iter().map(|d| d.code.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(warnings("  state.mode: { brand: dark }\n"), ["D2207"]);
    assert_eq!(warnings("  state.mode: { scheme: dim }\n"), ["D2208"]);
    assert_eq!(warnings("  state.mode: { scheme: dark }\n"), Vec::<String>::new());
}

/// 04 §7.3: complete vendored folders contribute axes; a missing folder
/// or an unparsed variables file may still declare an unknown axis.
#[test]
fn state_mode_sees_the_axes_and_modes_of_vendored_packages() {
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@0.1.0\"\n";
    let ui =
        ("packages/ui/package.dsn", "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n");
    let tone = (
        "packages/ui/variables/tone.dsn",
        "variables tone: color\n  mode density: compact | wide\n  base\n    compact: #FFFFFF\n    wide: #000000\n",
    );
    let warnings = |body: &str, vendored: &[(&str, &str)]| {
        let screen = home(body);
        let mut files = vec![("package.dsn", manifest), SCHEME, ("screens/home.dsn", screen.as_str())];
        files.extend_from_slice(vendored);
        run(&files)
            .into_iter()
            .filter(|d| matches!(d.code, "D2207" | "D2208"))
            .map(|d| d.code)
            .collect::<Vec<_>>()
    };
    assert_eq!(warnings("  state.mode: { brand: dark }\n", &[ui, tone]), ["D2207"]);
    assert_eq!(warnings("  state.mode: { scheme: dim }\n", &[ui, tone]), ["D2208"]);
    assert_eq!(warnings("  state.mode: { density: dim }\n", &[ui, tone]), ["D2208"]);
    assert!(warnings("  state.mode: { density: wide, scheme: dark }\n", &[ui, tone]).is_empty());
    assert!(warnings("  state.mode: { brand: dark }\n", &[]).is_empty());
    assert!(
        warnings("  state.mode: { brand: dark }\n", &[ui, ("packages/ui/variables/tone.dsn", "variables\n")])
            .is_empty()
    );
}

/// schema/00 §13.2 item 2: a `var()` whose value in some mode is outside
/// the line's range is D2108, through an alias too; one in range in every
/// mode is not.
#[test]
fn a_variable_outside_a_rows_range_in_some_mode_is_d2108() {
    let alpha = (
        "variables/alpha.dsn",
        "variables alpha: number\n  mode scheme: light | dark\n  soft\n    light: 0.5\n    dark: 2\n  \
         same: var(alpha.soft)\n  full: 1\n",
    );
    for token in ["soft", "same"] {
        let body = format!("  existence.opacity: var(alpha.{token})\n");
        let diagnostics = run(&[alpha, ("screens/home.dsn", &home(&body))]);
        assert_eq!(
            identities(&diagnostics, "D2108"),
            ["pages/home.dsn#home@existence.opacity"],
            "{token}: {}",
            show(&diagnostics)
        );
    }
    clean(&[alpha, ("screens/home.dsn", &home("  existence.opacity: var(alpha.full)\n"))]);
}

/// 08 §8.1 item 3: an edit of a collection walks the files that read it
/// again; a value that leaves a reader's range reports there. Each check
/// gives what a whole check gives.
#[test]
fn an_edit_of_a_collection_checks_its_readers_again() {
    use crate::syntax::document::File;

    let parsed = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  structure.screen: true\n  existence.opacity: var(alpha.soft)\n"
                .to_vec(),
        ),
        ("variables/alpha.dsn".to_string(), b"variables alpha: number\n  soft: 0.5\n".to_vec()),
    ])
    .0
    .unwrap();
    let ranged = |diagnostics: &[Diagnostic]| {
        diagnostics.iter().filter(|d| d.file == "pages/home.dsn" && d.code == "D2108").count()
    };
    super::VERIFY_CHECKS.with(|on| on.set(true));
    super::clear_cache();
    assert_eq!(ranged(&super::checked(&parsed).0), 0);
    let mut edited = parsed.clone();
    let Some(File::Variables(alpha)) =
        crate::syntax::parse_file("variables/alpha.dsn", b"variables alpha: number\n  soft: 2\n").0
    else {
        panic!("a collection")
    };
    edited.variables.insert("alpha".to_string(), alpha);
    let diagnostics = super::checked(&edited).0;
    assert_eq!(ranged(&diagnostics), 1, "{diagnostics:?}");
    assert_eq!(ranged(&super::checked(&parsed).0), 0);
    super::VERIFY_CHECKS.with(|on| on.set(false));
}

// ---- Token scope, strict sets, `var(c)` and parameter ranges (02 §8.10, 04 §1.2) ----

const RADIUS_STRICT: (&str, &str) = (
    "variables/radius.dsn",
    "variables radius: length\n  scope strict appearance.border.radius\n  sm: 4\n  md: 8\n",
);
const SPACE: (&str, &str) = ("variables/space.dsn", "variables space: length\n  2: 2\n  big: 96\n");

/// 02 §8.10: a value on a line a strict collection covers is one of its
/// tokens (D2210); a token of another collection, a literal and a read of a
/// plain-typed parameter are not; a collection without `strict` limits
/// nothing. A scope path names a schema path (D2102) its type can serve
/// (D2105).
#[test]
fn a_strict_collection_takes_only_its_tokens_on_the_lines_it_covers() {
    let strict = |body: &str| {
        let diagnostics = run(&[RADIUS_STRICT, SPACE, ("screens/home.dsn", &home(body))]);
        assert!(
            !diagnostics.iter().any(|d| d.code.starts_with("D0")),
            "parse error:\n{}",
            show(&diagnostics)
        );
        identities(&diagnostics, "D2210")
    };
    for body in [
        "  appearance.border.radius: 4\n",
        "  appearance.border.radius: var(space.2)\n",
        "  appearance.border.radius.top-start: 4\n",
    ] {
        assert_eq!(strict(body).len(), 1, "{body}");
    }
    for body in [
        "  appearance.border.radius: var(radius.sm)\n",
        "  appearance.border.radius.top-start: var(radius.md)\n",
        "  appearance.fill.color: #FFFFFF\n",
    ] {
        assert_eq!(strict(body), Vec::<String>::new(), "{body}");
    }
    let template = |parameters: &str| {
        let card = format!(
            "thing card\n  structure.template: true\n  structure.parameters: {{ {parameters} }}\n  appearance.border.radius: $r\n"
        );
        let diagnostics = run(&[RADIUS_STRICT, HOME, ("templates/card.dsn", &card)]);
        identities(&diagnostics, "D2210")
    };
    assert_eq!(template("$r: length = 4").len(), 1);
    assert_eq!(template("$r: var(radius) = var(radius.sm)"), Vec::<String>::new());
    clean(&[
        ("variables/radius.dsn", "variables radius: length\n  scope appearance.border.radius\n  sm: 4\n"),
        ("screens/home.dsn", &home("  appearance.border.radius: 4\n")),
    ]);
    expect(
        "D2102",
        &[
            HOME,
            ("variables/radius.dsn", "variables radius: length\n  scope appearance.border.radiu\n  sm: 4\n"),
        ],
    );
    expect(
        "D2105",
        &[HOME, ("variables/tint.dsn", "variables tint: color\n  scope layout.flow\n  a: #FFFFFF\n")],
    );
}

/// 04 §1.2, 05 §3: a `var(c)` parameter takes the tokens of `c` (D2406 for a
/// literal, D1104 for an unknown collection) and a parameter `range` holds
/// its default and its constant arguments (D3016); a range is a clamping
/// range on a numeric type (D3017) and only parameters have one (D3110).
#[test]
fn collection_typed_parameters_and_parameter_ranges_are_checked() {
    let card = |parameters: &str, argument: &str| {
        let card = format!(
            "thing card\n  structure.template: true\n  structure.parameters: {{ {parameters} }}\n  layout.distribution.gap: $gap\n"
        );
        let page = home(&format!("  thing c\n    structure.instance: card\n{argument}"));
        let diagnostics = run(&[SPACE, ("screens/home.dsn", &page), ("templates/card.dsn", &card)]);
        assert!(
            !diagnostics.iter().any(|d| d.code.starts_with("D0")),
            "parse error:\n{}",
            show(&diagnostics)
        );
        let mut codes: Vec<String> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code.to_string())
            .collect();
        codes.sort();
        codes
    };
    assert_eq!(card("$gap: var(space)", "    gap: var(space.2)\n"), Vec::<String>::new());
    assert_eq!(card("$gap: var(space)", "    gap: 12\n"), ["D2406"]);
    assert_eq!(card("$gap: var(nope)", "    gap: 12\n"), ["D1104"]);
    assert_eq!(card("$gap: length range \"0..64\" = 8", ""), Vec::<String>::new());
    assert_eq!(card("$gap: length range \"0..64\" = 8", "    gap: 32\n"), Vec::<String>::new());
    assert_eq!(card("$gap: length range \"0..64\" = 80", ""), ["D3016"]);
    assert_eq!(card("$gap: length range \"0..64\" = 8", "    gap: 80\n"), ["D3016"]);
    assert_eq!(card("$gap: length range \"0..64\" = 8", "    gap: var(space.big)\n"), ["D3016"]);
    assert_eq!(card("$gap: length range \"> 0\" = 8", ""), ["D3017"]);
    assert_eq!(card("$gap: length = 8, $t: text range \"0..1\" = \"a\"", ""), ["D3017"]);
    expect_home("D3110", "  state.local: { $n: number range \"0..1\" = 0 }\n");
}

/// 02 §8.4, §8.5 item 4, §8.11: a collection, a group and an entry carry a description,
/// a deprecation and vendor extensions; an entry path names groups with
/// dots, and `var()` names a whole entry path. The canonical form orders
/// the metadata first and the groups by path.
#[test]
fn token_metadata_groups_and_entry_paths_parse_and_resolve() {
    let color = "variables color: color\n  description \"Brand colors\"\n  deprecated false\n  extension \"com.acme\": { figma: \"1:2\" }\n  group brand\n    description \"The brand\"\n  brand.primary: #0D99FF\n    description \"Primary\"\n    deprecated \"Use brand.main\"\n  brand.main: var(color.brand.primary)\n  ink.1: #111111\n";
    clean(&[
        ("variables/color.dsn", color),
        ("screens/home.dsn", &home("  appearance.fill.color: var(color.brand.main)\n")),
    ]);
    expect(
        "D1104",
        &[
            ("variables/color.dsn", color),
            ("screens/home.dsn", &home("  appearance.fill.color: var(color.brand)\n")),
        ],
    );
    let twice = run(&[
        HOME,
        ("variables/color.dsn", "variables color: color\n  group brand\n  group brand\n  brand.a: #FFFFFF\n"),
    ]);
    assert_eq!(twice.iter().map(|d| d.code).collect::<Vec<_>>(), ["D0106"], "{}", show(&twice));
    let written = "variables color: color\n  group ink\n  group brand\n  extension \"z.v\": 1\n  description \"Colors\"\n  brand.a: #FFFFFF\n";
    let (parsed, diagnostics) = crate::syntax::parse_package(&[
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        ("variables/color.dsn".to_string(), written.as_bytes().to_vec()),
    ]);
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
    let files = crate::syntax::format_package(&parsed.unwrap());
    let printed = files.iter().find(|(path, _)| path == "variables/color.dsn").map(|(_, text)| text.as_str());
    assert_eq!(
        printed,
        Some(
            "variables color: color\n  description \"Colors\"\n  extension \"z.v\": 1\n  group brand\n  group ink\n  brand.a: #FFFFFF\n"
        )
    );
}

/// Plan A: the design-value class is derived from the `data.schema` type,
/// composite and range columns, never from names; this pins the list.
#[test]
fn the_token_class_is_derived_from_schema_columns() {
    let class = super::tokens::token_class();
    for path in [
        "appearance.fill.color",
        "layout.distribution.gap",
        "appearance.border.radius.top-start",
        "content.text.size",
    ] {
        assert!(class.contains(&path), "{path}: {class:?}");
    }
    for path in ["geometry.size.width", "geometry.position.x", "layout.child.grow", "content.text.value"] {
        assert!(!class.contains(&path), "{path}: {class:?}");
    }
    assert_eq!(class.join("\n"), PINNED_TOKEN_CLASS.trim(), "{class:#?}");
}

const PINNED_TOKEN_CLASS: &str = "
geometry.position.sticky.offset
geometry.position.anchor.offset
geometry.position.anchor.cross-offset
geometry.transform.perspective
layout.flow.wrap.line-gap
layout.flow.grid.row-gap
layout.distribution.gap
layout.distribution.padding
layout.distribution.padding.horizontal
layout.distribution.padding.vertical
layout.distribution.padding.top
layout.distribution.padding.end
layout.distribution.padding.bottom
layout.distribution.padding.start
appearance.fill.color
appearance.border
appearance.border.width
appearance.border.width.horizontal
appearance.border.width.vertical
appearance.border.width.top
appearance.border.width.end
appearance.border.width.bottom
appearance.border.width.start
appearance.border.color
appearance.border.radius
appearance.border.radius.top
appearance.border.radius.end
appearance.border.radius.bottom
appearance.border.radius.start
appearance.border.radius.top-start
appearance.border.radius.top-end
appearance.border.radius.bottom-end
appearance.border.radius.bottom-start
appearance.effect.blur
appearance.effect.backdrop-blur
content.text.font
content.text.weight
content.text.size
content.text.line-height
content.text.tracking
content.text.fill
content.text.stroke.width
content.text.stroke.color
content.text.decoration.color
content.text.decoration.thickness
content.text.selection.color
content.vector.fill
content.vector.stroke.color
content.vector.stroke.width
scroll.scrollbar.color
scroll.scrollbar.thickness
input.placeholder-fill
input.caret.color
input.caret.width
data.pagination.threshold
";

#[test]
fn variable_part_references_preserve_declared_types_modes_and_policy() {
    let source = "var(palette.values, [0, \"color\"])";
    let parsed = crate::syntax::parse_value("existence.opacity", source).expect("native token part syntax");
    assert_eq!(crate::syntax::printer::inline_text(&parsed).as_deref(), Some(source));
    let node = parsed.as_node().unwrap();
    let fields = crate::eval::node_map::node_fields(node);
    assert_eq!(crate::eval::node_map::node_from_fields(node.op(), &fields).unwrap(), *node);
    for bad in ["var(c.e, $path)", "var(c.e, [true])", "var(c.e, [-1])", "var(c.e, [0.5])"] {
        assert!(crate::syntax::parse_value("existence.opacity", bad).is_err(), "{bad}");
    }
    let series = (
        "variables/series.dsn",
        "variables series: list<number>\n  mode scheme: light | dark\n  sizes\n    light: [4, 8]\n    dark: [12]\n",
    );
    let selected = (
        "variables/selected.dsn",
        "variables selected: number\n  mode scheme: light | dark\n  size\n    light: var(series.sizes, [1])\n    dark: var(series.sizes, [0])\n",
    );
    clean(&[HOME, series, selected]);
    assert!(crate::syntax::parse_value("value", "var(series.sizes, [4294967296])").is_ok());
    expect(
        "D2506",
        &[
            HOME,
            series,
            (
                "variables/selected.dsn",
                "variables selected: number\n  size: var(series.sizes, [4294967296])\n",
            ),
        ],
    );
    clean(&[
        HOME,
        ("variables/mapping.dsn", "variables mapping: map<number>\n  value: { x: 4 }\n"),
        ("variables/selected.dsn", "variables selected: number\n  size: var(mapping.value, [\"x\"])\n"),
    ]);

    expect(
        "D2506",
        &[
            HOME,
            series,
            ("variables/selected.dsn", "variables selected: number\n  size: var(series.sizes, [1])\n"),
        ],
    );
    expect(
        "D2209",
        &[
            HOME,
            series,
            (
                "variables/selected.dsn",
                "variables selected: number\n  size: get(var(series.sizes, [0]), [])\n",
            ),
        ],
    );
    expect(
        "D2506",
        &[
            HOME,
            ("variables/record.dsn", "variables record: { a: number }\n  value: { a: 1, hidden: 2 }\n"),
            (
                "variables/selected.dsn",
                "variables selected: number\n  size: var(record.value, [\"hidden\"])\n",
            ),
        ],
    );
    let optional =
        ("variables/record.dsn", "variables record: { maybe: number? }\n  value: { maybe: none }\n");
    clean(&[
        HOME,
        optional,
        ("variables/selected.dsn", "variables selected: number?\n  size: var(record.value, [\"maybe\"])\n"),
    ]);
    expect(
        "D2506",
        &[
            HOME,
            optional,
            (
                "variables/selected.dsn",
                "variables selected: number\n  size: var(record.value, [\"maybe\", 0])\n",
            ),
        ],
    );
    let alpha = ("variables/alpha.dsn", "variables alpha: list<number>\n  values: [0.5, 2]\n");
    expect("D2108", &[alpha, ("screens/home.dsn", &home("  existence.opacity: var(alpha.values, [1])\n"))]);
    clean(&[
        HOME,
        ("variables/series.dsn", "variables series: list<number>\n  sizes: reverse([1, 2])\n"),
        ("variables/selected.dsn", "variables selected: number\n  size: var(series.sizes, [0])\n"),
    ]);
    expect(
        "D2201",
        &[
            HOME,
            ("variables/series.dsn", "variables series: list<number>\n  sizes: [var(selected.size)]\n"),
            ("variables/selected.dsn", "variables selected: number\n  size: var(series.sizes, [0])\n"),
        ],
    );
    let mut aliases = "variables alpha: number\n  n0: 2\n".to_string();
    for i in 1..=450 {
        aliases.push_str(&format!("  n{i}: var(alpha.n{})\n", i - 1));
    }
    expect(
        "D2108",
        &[
            ("variables/alpha.dsn", &aliases),
            ("screens/home.dsn", &home("  existence.opacity: var(alpha.n450)\n")),
        ],
    );
    clean(&[
        ("variables/alpha.dsn", &aliases.replace("n0: 2", "n0: 0.5")),
        ("screens/home.dsn", &home("  existence.opacity: var(alpha.n450)\n")),
    ]);
    let mut files =
        vec![("screens/home.dsn".to_string(), home("  content.text.size: var(bundle.all, [\"a0\"])\n"))];
    let mut record = String::new();
    for i in 0..14 {
        files.push((
            format!("variables/c{i}.dsn"),
            format!("variables c{i}: number\n  mode axis{i}: one | two\n  item\n    one: 1\n    two: 2\n"),
        ));
        if i > 0 {
            record.push_str(", ");
        }
        record.push_str(&format!("a{i}: var(c{i}.item)"));
    }
    let ty = (0..14).map(|i| format!("a{i}: number")).collect::<Vec<_>>().join(", ");
    files.push((
        "variables/bundle.dsn".to_string(),
        format!("variables bundle: {{ {ty} }}\n  all: {{ {record} }}\n"),
    ));
    let borrowed = files.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect::<Vec<_>>();
    expect("D2506", &borrowed);
    let types = ("types.dsn", "type Bundle = { items: list<number> }\n");
    clean(&[
        HOME,
        types,
        ("variables/record.dsn", "variables record: Bundle\n  value: { items: [3] }\n"),
        ("variables/selected.dsn", "variables selected: number\n  size: var(record.value, [\"items\", 0])\n"),
    ]);
    expect(
        "D3016",
        &[
            alpha,
            ("screens/home.dsn", &home("  structure.instance: control\n  value: var(alpha.values, [1])\n")),
            (
                "templates/control.dsn",
                "thing control\n  structure.template: true\n  structure.parameters: { $value: number range \"0..1\" }\n",
            ),
        ],
    );
}

#[test]
fn named_optional_types_overlap_at_none() {
    clean(&[
        ("types.dsn", "type Count = number?\ntype Label = text?\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $count: Count = 1, $label: Label = \"Ready\" }\n\n  thing edit\n    logic.when($count == $label): focus none\n",
            ),
        ),
    ]);
}

#[test]
fn named_receivers_coalesce_with_the_present_type_and_any_cast() {
    clean(&[
        ("types.dsn", "type Label = text?\ntype Wrapped = Label?\ntype Raw = any\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $label: Wrapped = \"Ready\", $raw: Raw = 1, $text = \"\", $number = 0 }\n\n  thing edit\n    lifecycle.mount: [set $text = $label ?? \"Fallback\", set $number = $raw ?? 2]\n",
            ),
        ),
    ]);
}

#[test]
fn named_any_receiver_accepts_membership() {
    clean(&[
        ("types.dsn", "type Raw = any\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $items: Raw = [1], $found = false }\n\n  thing edit\n    lifecycle.mount: set $found = 1 in $items\n",
            ),
        ),
    ]);
}

#[test]
fn named_optional_membership_receiver_reports_presence_diagnostic() {
    let d = run(&[
        ("types.dsn", "type Values = list<number>?\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $items: Values = [1], $found = false }\n\n  thing edit\n    lifecycle.mount: set $found = 1 in $items\n",
            ),
        ),
    ]);
    assert_eq!(d.iter().map(|d| d.code).collect::<Vec<_>>(), ["D2301"], "{}", show(&d));
}

#[test]
fn named_boolean_and_optional_subjects_have_finite_match_spaces() {
    clean(&[
        ("types.dsn", "type Flag = boolean\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $flag: Flag = true, $text = \"\" }\n\n  thing edit\n    lifecycle.mount: set $text = match $flag { true: \"Yes\", false: \"No\" }\n",
            ),
        ),
    ]);
    clean(&[
        ("types.dsn", "type Flag = boolean?\ntype Wrapped = Flag?\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $flag: Wrapped = true, $text = \"\" }\n\n  thing edit\n    lifecycle.mount: set $text = match $flag { true: \"Yes\", false: \"No\", none: \"Unset\" }\n",
            ),
        ),
    ]);
}

#[test]
fn named_optional_argument_reports_presence_diagnostic() {
    let d = run(&[
        ("types.dsn", "type Label = text?\n"),
        (
            "templates/card.dsn",
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text }\n",
        ),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $label: Label = \"Ready\" }\n\n  thing edit\n    structure.instance: card\n    title: $label\n",
            ),
        ),
    ]);
    assert_eq!(d.iter().map(|d| d.code).collect::<Vec<_>>(), ["D2301"], "{}", show(&d));
}

#[test]
fn tree_selector_resolves_named_optional_children_lists() {
    clean(&[
        ("types.dsn", "type Children = list<Node>?\ntype Node\n  name: text\n  children: Children\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $tree: Node = { name: \"root\", children: [] } }\n\n  thing label\n    content.text.value: $tree[tree name: \"chosen\"].name\n",
            ),
        ),
    ]);
}

#[test]
fn named_symbol_receiver_keeps_open_symbol_comparisons_and_patterns() {
    clean(&[
        ("types.dsn", "type Tag = symbol\n"),
        (
            "screens/home.dsn",
            &home(
                "  state.local: { $tag: Tag = idle, $found = false, $text = \"\" }\n\n  thing edit\n    lifecycle.mount: [set $found = $tag == idle, set $text = match $tag { idle: \"Idle\", _: \"Other\" }]\n",
            ),
        ),
    ]);
}

#[test]
fn match_whole_type_tests_cover_open_domains() {
    for (state, subject, pattern) in [
        ("$word: text = \"one\"", "$word", "text"),
        ("$count: number = 1", "$count", "number"),
        ("$items: list<number> = [1]", "$items", "list"),
        ("$items: map<number> = { one: 1 }", "$items", "map"),
    ] {
        clean_home(&format!(
            "  state.local: {{ {state} }}\n  content.text.value: match {subject} {{ {pattern}: \"all\" }}\n"
        ));
    }
    // A type test observes the original input, including an extra field
    // which a narrower cast would project away.
    let page = home(
        "  state.local: { $value: any = { x: 1, y: \"bad\" } }\n  content.text.value: match $value { Wide: \"wide\", Small: \"small\", _: \"other\" }\n",
    );
    let diagnostics = run(&[
        ("screens/home.dsn", &page),
        ("types.dsn", "type Small\n  x: number\n\ntype Wide\n  x: number\n  y: number?\n"),
    ]);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn match_whole_type_arm_subsumes_later_infinite_literal() {
    expect_home(
        "D2306",
        "  state.local: { $word: text = \"one\" }\n  content.text.value: match $word { text: \"all\", \"one\": \"repeat\" }\n",
    );
}

#[test]
fn match_repeated_infinite_literals_are_unreachable() {
    expect_home(
        "D2306",
        "  state.local: { $word: text = \"one\" }\n  content.text.value: match $word { \"one\": \"first\", \"one\": \"repeat\", _: \"other\" }\n",
    );
    clean_home(
        "  state.local: { $word: text = \"one\" }\n  content.text.value: match $word { \"one\": \"first\", \"two\": \"second\", _: \"other\" }\n",
    );
    clean_home(
        "  state.local: { $n: number = 1 }\n  content.text.value: match $n { 1deg: \"one\", _: \"other\" }\n",
    );
}

#[test]
fn match_tuple_usefulness_follows_written_order() {
    for arms in [
        "(true, _): \"first\", (true, false): \"repeat\", _: \"other\"",
        "(true, false): \"first\", (true, false): \"repeat\", _: \"other\"",
        "_: \"first\", (false, true): \"repeat\"",
    ] {
        expect_home(
            "D2306",
            &format!(
                "  state.local: {{ $a = true, $b = false }}\n  content.text.value: match ($a, $b) {{ {arms} }}\n"
            ),
        );
    }
    clean_home(
        "  state.local: { $a = true, $b = false }\n  content.text.value: match ($a, $b) { (true, _): \"first\", (false, _): \"second\" }\n",
    );
}

#[test]
fn match_wide_tuple_coverage_uses_symbolic_rows() {
    for width in [9, 65] {
        let subject = vec!["$flag"; width].join(", ");
        let pattern = vec!["_"; width].join(", ");
        clean_home(&format!(
            "  state.local: {{ $flag = false }}\n  content.text.value: match ({subject}) {{ ({pattern}): \"all\" }}\n"
        ));
    }
}

#[test]
fn match_boolean_type_patterns_keep_union_constructor_identity() {
    clean_home(
        "  state.local: { $value: boolean | text = true }\n  content.text.value: match $value { boolean: \"flag\", text: \"word\" }\n",
    );
}

#[test]
fn named_assignability_discards_failed_union_assumptions() {
    use crate::types::{Type, TypeName, assignable, equivalent};
    let named = |name: &str| Type::Named(TypeName::local(name));
    let mut env = super::PackageTypes::new();
    env.insert_local("TextAlias", None, Type::Text);
    env.insert_local("NumberAlias", None, Type::Number);
    env.insert_local("Choice", None, Type::Union(vec![named("TextAlias"), named("NumberAlias")].into()));
    env.insert_local("Input", None, Type::record([("a".into(), Type::Number), ("b".into(), Type::Number)]));
    env.insert_local(
        "Target",
        None,
        Type::record([("a".into(), named("Choice")), ("b".into(), named("TextAlias"))]),
    );
    assert!(!assignable(&named("Input"), &named("Target"), &env));
    assert!(!equivalent(&named("Input"), &named("Target"), &env));
}

#[test]
fn a_parse_error_does_not_hide_a_manifest_missing_vendor_boundary() {
    let manifest = "desen 1\n\npackage test/recovery\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: app\n  uses\n    ui: \"acme/ui@0.1.0\"\n";
    let files = [
        ("package.dsn".to_string(), manifest.as_bytes().to_vec()),
        ("pages/app.dsn".to_string(), b"page app\n\nthing app\n  structure.screen: true\n".to_vec()),
        ("pages/broken.dsn".to_string(), b"page broken\n\nthing broken\n  geometry.size: (((\n".to_vec()),
    ];
    let (_, diagnostics) = crate::check::check_files(&files);
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic.file == "pages/broken.dsn" && diagnostic.is_error()),
        "actual parse evidence is retained: {diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic.code == "D6111" && diagnostic.file == "package.dsn"),
        "the independently valid manifest still requires its vendor: {diagnostics:#?}"
    );
    // Later GREEN obligation: an unreadable manifest supplies no invented
    // owner/name/version for a mismatch or unused-alias diagnostic.
    let unknown = [
        ("package.dsn".to_string(), b"desen 1\n\npackage (((\n".to_vec()),
        (
            "packages/ui/package.dsn".to_string(),
            b"desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
    ];
    let (_, unknown) = crate::check::check_files(&unknown);
    assert!(
        !unknown.iter().any(|diagnostic| diagnostic.code == "D6111"),
        "unknown manifest metadata cannot establish a pin mismatch: {unknown:#?}"
    );
}

#[test]
fn a_parse_error_does_not_hide_an_actual_vendor_pin_mismatch() {
    let manifest = "desen 1\n\npackage test/recovery\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: app\n  uses\n    ui: \"acme/ui@0.1.0\"\n";
    let files = [
        ("package.dsn".to_string(), manifest.as_bytes().to_vec()),
        ("pages/app.dsn".to_string(), b"page app\n\nthing app\n  structure.screen: true\n".to_vec()),
        ("pages/broken.dsn".to_string(), b"page broken\n\nthing broken\n  geometry.size: (((\n".to_vec()),
        (
            "packages/ui/package.dsn".to_string(),
            b"desen 1\n\npackage acme/ui\n  version: \"0.2.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
    ];
    let (_, diagnostics) = crate::check::check_files(&files);
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic.file == "pages/broken.dsn" && diagnostic.is_error())
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "D6111" && diagnostic.file == "packages/ui/package.dsn"),
        "actual pin metadata is still checked despite an unrelated parse failure: {diagnostics:#?}"
    );
}

mod pagination;
