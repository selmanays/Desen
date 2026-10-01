#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use desen_core::editor::{Editor, InputKind, LineRef, Page, Pick, Query, ThingRef};
use desen_core::syntax::parse_package;

fn editor() -> Editor {
    let files = [
        ("package.dsn".to_string(), b"desen 1\n\npackage acme/dead-ends\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".to_string(), b"page home\n\nthing home\n  state.local: { $count: number = 0, $title: text = \"hello\", $shown = true, $optional: boolean? }\n\n  thing target\n    state.local: { $own = true }\n    structure.each: [true, false]\n\n  thing other\n    state.local: { $alien = false }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty());
    Editor::new(&package.unwrap())
}

#[test]
fn debug_trails() {
    let base = editor();
    let target = ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] };
    let trails = std::env::var("TRAILS").unwrap();
    for entry in trails.lines() {
        let Some((key, trail)) = entry.split_once(": ") else { continue };
        let mut draft = base.begin_value(&LineRef::new(&target, key)).unwrap();
        eprintln!("== {key}: {trail}");
        for label in trail.split(" > ") {
            let options = base.options(&Query::ValuePart(draft.clone()));
            let Some(choice) = options.iter().find(|c| c.label == label) else {
                eprintln!(
                    "   label {label:?} not offered; offered {:?}",
                    options.iter().map(|c| &c.label).collect::<Vec<_>>()
                );
                break;
            };
            let next = match &choice.pick {
                Pick::Input(i) => {
                    let text = match i.kind {
                        InputKind::Number => "1",
                        InputKind::Length => "10",
                        InputKind::Duration => "100ms",
                        InputKind::Angle => "90deg",
                        InputKind::Color => "#FF0000",
                        InputKind::Fraction => "1fr",
                        InputKind::Path => "existence.visible",
                        InputKind::Text => "a",
                        InputKind::Name => "x1",
                    };
                    base.complete_value_input(&draft, i, text)
                }
                p => base.choose_value(&draft, p),
            };
            match next {
                Ok(n) => draft = n,
                Err(e) => {
                    eprintln!("   {label:?} rejected: {}", e.message);
                }
            }
        }
        let options = base.options(&Query::ValuePart(draft.clone()));
        eprintln!(
            "   final offered: {:?}; complete {}",
            options.iter().map(|c| &c.label).collect::<Vec<_>>(),
            draft.is_complete()
        );
        eprintln!("   value: {:?}", draft.value());
    }
}
