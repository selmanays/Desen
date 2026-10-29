use super::*;
use crate::leaf;
use crate::syntax::parse_package;

pub(crate) fn package_of(files: &[(&str, &str)]) -> Package {
    let files: Vec<(String, Vec<u8>)> =
        files.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

fn find(program: &Program, path: &str) -> DefId {
    program
        .defs
        .iter()
        .find(|d| program.identity(d.id) == path)
        .map(|d| d.id)
        .unwrap_or_else(|| panic!("no def {path}"))
}

#[test]
fn covers_composite_leaves() {
    let border = prop_line("appearance.border", &Value::None).unwrap();
    assert!(border.whole.is_empty());
    assert!(
        border
            .composite
            .iter()
            .any(|t| t.leaf == leaf!("appearance.border.color") && t.field == Some("color"))
    );
    assert!(border.covers(leaf!("appearance.border.width.top")));
}

/// A template root with lines and a spread, and an instance of it with its
/// own lines and spread: every rank of 03 §11.1.
fn chip_package() -> Package {
    package_of(&[
        ("package.dsn", "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n"),
        (
            "templates/chip.dsn",
            "thing chip\n  layout.distribution.padding: 8\n  layout.distribution.padding.top: 4\n  \
             appearance.border: { width: 1, color: #000000 }\n  structure.template: true\n  \
             structure.spread: { appearance.fill.color: #FF0000 }\n",
        ),
        (
            "screens/s.dsn",
            "thing s\n  state.local: { $text = \"\" }\n  input.value: $text\n\n  thing tag\n    \
             layout.distribution.padding: 12\n    layout.distribution.padding.horizontal: 2\n    \
             structure.instance: chip\n    structure.spread: { content.text.value: \"spread\" }\n",
        ),
    ])
}

/// The sources of a leaf found by scanning a def's two layers, as the
/// runtime did on every leaf read before `Def::leaves`.
fn sources_by_scan(program: &Program, def: &Def, leaf: Leaf) -> Vec<Source> {
    let mut out = Vec::new();
    let template = def.instance_of.and_then(|t| program.def(t));
    for (kind, d) in [(LayerKind::Own, Some(def)), (LayerKind::Template, template)] {
        let Some(d) = d else { continue };
        let mut lines: Vec<(u32, usize)> = d
            .layer
            .props
            .iter()
            .enumerate()
            .filter(|(_, l)| l.covers(leaf))
            .map(|(i, l)| (l.coverage, i))
            .collect();
        lines.sort();
        out.extend(lines.into_iter().map(|(_, i)| Source::Line(kind, i)));
        let spread_takes = !leaf.path().starts_with("structure.") && leaf.path() != "existence.mounted";
        if d.layer.spread.is_some() && spread_takes {
            out.push(Source::Spread(kind));
        }
    }
    out
}

#[test]
fn leaf_sources_are_what_a_scan_of_both_layers_finds() {
    for package in [chip_package()] {
        let program = Program::new(&package).unwrap();
        for def in &program.defs {
            for leaf in Leaf::all() {
                let scanned = sources_by_scan(&program, def, leaf);
                let identity = program.identity(def.id);
                assert_eq!(def.leaves.of(leaf), scanned.as_slice(), "{identity} {}", leaf.path());
                let slot = def.leaves.slot(leaf);
                assert_eq!(
                    slot.is_some(),
                    !scanned.is_empty() || leaf.is_bind(),
                    "{identity} {}",
                    leaf.path()
                );
                if let Some(slot) = slot {
                    assert_eq!(def.leaves.leaves().get(slot), Some(&leaf));
                    assert_eq!(def.leaves.sources(slot), scanned.as_slice());
                }
            }
        }
    }
}

#[test]
fn leaf_sources_rank_own_lines_own_spread_then_the_template() {
    let program = Program::new(&chip_package()).unwrap();
    let tag = program.def(find(&program, "pages/s.dsn#s/tag")).unwrap();
    let chip = program.template_of(tag.id).unwrap();
    let own = |key: &str| tag.layer.props.iter().position(|l| &*l.key == key).unwrap();
    let template = |key: &str| chip.layer.props.iter().position(|l| &*l.key == key).unwrap();
    assert_eq!(
        tag.leaves.of(leaf!("layout.distribution.padding.start")),
        [
            Source::Line(LayerKind::Own, own("layout.distribution.padding.horizontal")),
            Source::Line(LayerKind::Own, own("layout.distribution.padding")),
            Source::Spread(LayerKind::Own),
            Source::Line(LayerKind::Template, template("layout.distribution.padding")),
            Source::Spread(LayerKind::Template),
        ],
        "a smaller coverage first, then own spread, then the template's lines and spread"
    );
    assert_eq!(
        tag.leaves.of(leaf!("appearance.border.color")),
        [
            Source::Spread(LayerKind::Own),
            Source::Line(LayerKind::Template, template("appearance.border")),
            Source::Spread(LayerKind::Template),
        ],
        "a composite line is a source of its fields' leaves"
    );
    assert!(tag.leaves.slot(leaf!("existence.mounted")).is_none(), "no spread takes it");
    assert!(tag.leaves.slot(leaf!("structure.template")).is_none());

    let s = program.def(program.entry.unwrap()).unwrap();
    let input = s.layer.props.iter().position(|l| &*l.key == "input.value").unwrap();
    assert_eq!(s.leaves.of(leaf!("input.value")), [Source::Line(LayerKind::Own, input)]);
    let scroll = s.leaves.slot(leaf!("scroll.offset")).expect("a bind leaf always has a slot");
    assert!(s.leaves.sources(scroll).is_empty());
    assert!(s.leaves.slot(leaf!("appearance.fill.color")).is_none(), "no line or spread assigns it");
    assert_eq!(s.leaves.len(), Leaf::all().filter(|l| l.is_bind()).count() + 1);
    assert!(!s.leaves.of(leaf!("structure.screen")).is_empty(), "the marked screen reads its role");
}

#[test]
fn resolves_names_statically() {
    let package = package_of(&[
        ("package.dsn", "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n"),
        (
            "screens/s.dsn",
            "thing s\n  thing a\n    thing x\n  thing b\n    thing c\n      thing y\n  thing y\n",
        ),
    ]);
    let program = Program::new(&package).unwrap();
    let x = find(&program, "pages/s.dsn#s/a/x");
    let y = program.resolve_name(x, "y").unwrap();
    assert_eq!(program.identity(y.target), "pages/s.dsn#s/y", "the shallower match wins");
    assert_eq!(y.up, 2);
    assert_eq!(program.resolve_name(x, "s").unwrap().up, 2);
    assert_eq!(program.resolve_name(x, "missing"), None);
}

#[test]
fn keys_filters_and_triggers() {
    let package = package_of(&[
        ("package.dsn", "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n"),
        (
            "screens/s.dsn",
            "thing s\n  interaction.keyboard.key(\"Enter\"): set $n = 1\n  state.local: { $n = 0 }\n  \
             logic.when($n > 9): set $n = 0\n  logic.when($n, changes): set $n = 2\n  \
             events.capture.interaction.pointer.press: set $n = 3\n",
        ),
    ]);
    let program = Program::new(&package).unwrap();
    let s = program.def(program.entry.unwrap()).unwrap();
    let kinds: Vec<&HandlerKind> = s.layer.handlers.iter().map(|h| &h.kind).collect();
    let HandlerKind::Event { path, filters } = kinds[0] else { panic!("{kinds:?}") };
    assert_eq!(*path, "interaction.keyboard.key");
    assert_eq!(filters[0], (Rc::from("name"), Value::text("Enter")));
    assert_eq!(filters[1].1, Value::symbol("press"));
    // Canonical key order: `$n` sorts before `$n > 9` (08 §3.2).
    assert!(matches!(kinds[1], HandlerKind::When { changes: true, .. }));
    assert!(matches!(kinds[2], HandlerKind::When { changes: false, .. }));
    assert!(matches!(
        kinds[3],
        HandlerKind::Capture(CaptureTarget::Event { path: "interaction.pointer.press", .. })
    ));
}

#[test]
fn an_each_source_that_reads_its_own_alias_lowers() {
    // 05 §6.1 item 8: the source does not see the line's own aliases, so
    // `$x` is D1006 here; lowering still ends, with no static element type.
    let package = package_of(&[
        ("package.dsn", "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n"),
        (
            "screens/s.dsn",
            "thing s\n  state.local: { $x: list<text> = [] }\n\n  thing row\n    structure.each: $x.items as $x\n\n  \
             thing cell\n    state.derived: { $d = $y }\n    structure.each: $d as $y\n",
        ),
    ]);
    let program = Program::new(&package).unwrap();
    let row = program.def(find(&program, "pages/s.dsn#s/row")).unwrap();
    assert_eq!(row.repeat.as_ref().unwrap().default_key, DefaultKey::Dynamic);
    let cell = program.def(find(&program, "pages/s.dsn#s/cell")).unwrap();
    assert_eq!(cell.repeat.as_ref().unwrap().default_key, DefaultKey::Dynamic);
}

const APP: &str = "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n";

/// An R7403 of `Program::new`: file, line and column, identity, message.
type Refusal = (String, Option<(u32, u32)>, String, String);

/// What `Program::new` refuses in a package of canonical files.
fn refused(files: &[(&str, &str)]) -> Vec<Refusal> {
    let package = package_of(files);
    let printed = crate::syntax::format_package(&package);
    let sources: Vec<(&str, &str)> =
        printed.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    assert_eq!(crate::syntax::format_package(&package_of(&sources)), printed);
    match Program::new(&package) {
        Ok(_) => Vec::new(),
        Err(CompileError::Unimplemented(uses)) => uses
            .into_iter()
            .map(|d| {
                assert_eq!(d.code, "R7403");
                let at = d.location.map(|l| (l.line, l.column));
                (d.file, at, d.identity.unwrap_or_default(), d.message)
            })
            .collect(),
        Err(other) => panic!("{other:?}"),
    }
}

fn refusal(file: &str, at: Option<(u32, u32)>, identity: &str, what: &str) -> Refusal {
    let message = format!("{what} is not implemented by this engine build.");
    (file.to_string(), at, identity.to_string(), message)
}

#[test]
fn actions_this_build_does_not_run_stop_the_program() {
    let screen = "thing s\n  interaction.pointer.click: [\n    set $n = 1,\n    navigate s,\n    \
                  if $n > 1 then close else [\n      stop,\n      focus self,\n    ],\n  ]\n  \
                  state.local: { $n = 0, $t: handle<none>? }\n  \
                  lifecycle.mount: set $t = after 1s do set $n = 2\n";
    let click = "pages/s.dsn#s@interaction.pointer.click";
    let mount = "pages/s.dsn#s@lifecycle.mount";
    assert_eq!(
        refused(&[("package.dsn", APP), ("screens/s.dsn", screen)]),
        [
            refusal(
                "pages/s.dsn",
                Some((6, 5)),
                click,
                "Navigation with a transition other than literal `instant`",
            ),
            refusal("pages/s.dsn", Some((7, 20)), click, "The action `close`"),
            refusal("pages/s.dsn", Some((13, 29)), mount, "The action `after`"),
        ]
    );
}

#[test]
fn functions_keys_and_dependencies_this_build_lacks_stop_the_program() {
    let manifest = format!("{APP}  uses\n    ui: \"acme/ui@1.0.0\"\n");
    let screen = "thing s\n  content.text.value: \"{upper($a)} {parse($a, json)} {time-parts($t, utc).year}\"\n  \
                  state.local: { $a = \"a\", $t: time = time(\"2026-01-01\") }\n  state.history: { $a }\n  \
                  logic.when(lower($a) == \"x\"): set $a = \"y\"\n\n  \
                  thing zoned\n    content.text.value: \"{time-parts($t).year} {parse($a, url)}\"\n";
    let s = "pages/s.dsn#s";
    let text = format!("{s}@content.text.value");
    let when = format!("{s}@logic.when(lower($a) == \"x\")");
    let zoned = format!("{s}/zoned@content.text.value");
    assert_eq!(
        refused(&[("package.dsn", &manifest), ("screens/s.dsn", screen)]),
        [
            refusal("package.dsn", None, "", "The manifest item `uses`"),
            refusal("pages/s.dsn", Some((4, 25)), &text, "The function `upper`"),
            refusal("pages/s.dsn", Some((7, 3)), &when, "The function `lower`"),
            refusal("pages/s.dsn", Some((11, 27)), &zoned, "`time-parts` in the `local` zone"),
            refusal("pages/s.dsn", Some((11, 49)), &zoned, "`parse` in the `url` format"),
        ]
    );
    let screen = "thing s\n  data.binding: { $m = messages() }\n";
    assert!(
        refused(&[
            ("package.dsn", APP),
            ("screens/s.dsn", screen),
            ("contract.dsn", "data messages(): list<text>\n"),
        ])
        .is_empty()
    );
    // A zone that is not written as `utc` may be `local` when it runs.
    let screen = "thing s\n  content.text.value: \"{time-parts($t, $z).year}\"\n  \
                  state.local: { $t: time = time(\"2026-01-01\"), $z: local | utc = utc }\n";
    assert_eq!(
        refused(&[("package.dsn", APP), ("screens/s.dsn", screen)]),
        [refusal("pages/s.dsn", Some((4, 25)), &text, "`time-parts` in a zone not written as `utc`")]
    );
}

#[test]
fn what_this_build_implements_lowers() {
    let screen = "thing s\n  content.text.value: \"{time-parts($t, utc).year} {parse($a, json)}\"\n  \
                  interaction.pointer.click: [\n    set $a = \"b\",\n    prevent,\n  ]\n  \
                  state.local: { $a = \"a\", $t: time = time(\"2026-01-01\") }\n";
    assert!(refused(&[("package.dsn", APP), ("screens/s.dsn", screen)]).is_empty());
}
