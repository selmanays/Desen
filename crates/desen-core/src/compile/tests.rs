use std::path::Path;

use super::*;
use crate::syntax::parse_package;

pub(crate) fn playground_package() -> Package {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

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
fn lowers_the_playground() {
    let program = Program::new(&playground_package()).unwrap();
    assert_eq!((&*program.owner, &*program.name), ("desen", "playground"));
    let entry = program.entry.unwrap();
    assert_eq!(program.identity(entry), "screens/playground.dsn#playground");

    let page = find(&program, "screens/playground.dsn#playground/sidebar/pages-panel/page");
    let def = program.def(page).unwrap();
    assert_eq!(program.identity(def.instance_of.unwrap()), "templates/page-item.dsn#page-item");
    let names: Vec<&str> = def.arguments.iter().map(|(n, _)| &**n).collect();
    assert_eq!(names, ["current", "label", "selected"]);
    let repeat = def.repeat.as_ref().unwrap();
    assert_eq!((&*repeat.item, repeat.index.as_deref()), ("pageItem", Some("pageOrder")));
    assert_eq!(repeat.default_key, DefaultKey::Field(Rc::from("id")));

    // The instance's `events.on.press` resolves to the template's interface.
    let HandlerKind::On { name, event } = &def.layer.handlers[0].kind else { panic!() };
    assert_eq!(&**name, "press");
    let event = program.event(event.unwrap()).unwrap();
    assert_eq!(program.identity(event.def), "templates/page-item.dsn#page-item");

    let root = program.def(entry).unwrap();
    let locals: Vec<&str> = root.layer.locals.iter().map(|l| &*l.name).collect();
    assert_eq!(locals, ["birth", "document", "pageId", "selection", "tool"]);
    let document = &root.layer.locals[1];
    assert_eq!(document.persist.as_deref(), Some("document"));
    assert!(matches!(&root.layer.handlers[0].kind, HandlerKind::When { changes: true, .. }));
    assert!(matches!(&root.layer.handlers[1].kind, HandlerKind::Event { path: "lifecycle.mount", .. }));
}

#[test]
fn covers_leaves_through_groups_aliases_and_composites() {
    let program = Program::new(&playground_package()).unwrap();
    let playground = program.def(program.entry.unwrap()).unwrap();
    let size = playground.layer.props.iter().find(|l| &*l.key == "geometry.size").unwrap();
    assert_eq!(size.whole, ["geometry.size.width", "geometry.size.height"]);
    assert_eq!(size.coverage, 2);
    let title = find(&program, "screens/playground.dsn#playground/sidebar/pages-panel/title");
    let padding = program
        .def(title)
        .unwrap()
        .layer
        .props
        .iter()
        .find(|l| &*l.key == "layout.distribution.padding.horizontal")
        .unwrap();
    assert!(padding.covers("layout.distribution.padding.start"));
    assert!(padding.covers("layout.distribution.padding.end"));
    assert!(!padding.covers("layout.distribution.padding.top"));

    let border = prop_line("appearance.border", &Value::None).unwrap();
    assert!(border.whole.is_empty());
    assert!(border.composite.iter().any(|t| t.leaf == "appearance.border.color" && t.field == Some("color")));
    assert!(border.covers("appearance.border.width.top"));
}

#[test]
fn resolves_names_statically() {
    let program = Program::new(&playground_package()).unwrap();
    let overlay = find(&program, "screens/playground.dsn#playground/stage/overlay");
    let path = program.resolve_name(overlay, "workspace").unwrap();
    assert_eq!(path.up, 1);
    assert_eq!(program.identity(path.target), "screens/playground.dsn#playground/stage/workspace");
    assert_eq!(path.down, vec![path.target]);

    let package = package_of(&[
        ("package.dsn", "desen 1\n\npackage a/b\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: s\n"),
        (
            "screens/s.dsn",
            "thing s\n  thing a\n    thing x\n  thing b\n    thing c\n      thing y\n  thing y\n",
        ),
    ]);
    let program = Program::new(&package).unwrap();
    let x = find(&program, "screens/s.dsn#s/a/x");
    let y = program.resolve_name(x, "y").unwrap();
    assert_eq!(program.identity(y.target), "screens/s.dsn#s/y", "the shallower match wins");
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
    let row = program.def(find(&program, "screens/s.dsn#s/row")).unwrap();
    assert_eq!(row.repeat.as_ref().unwrap().default_key, DefaultKey::Dynamic);
    let cell = program.def(find(&program, "screens/s.dsn#s/cell")).unwrap();
    assert_eq!(cell.repeat.as_ref().unwrap().default_key, DefaultKey::Dynamic);
}
