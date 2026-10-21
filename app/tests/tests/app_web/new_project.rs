//! New project is an authored dialog; drafting and cancelling leave the session intact.
use super::*;

fn open_dialog(p: &mut Direct) {
    p.press(part(p, "sidebar/project-panel/header/new"));
    assert!(p.engine.find(&format!("{ROOT}/new-project")).is_some(), "New project opens its dialog");
}

fn package(p: &Direct) -> u64 {
    part(p, "new-project/.package/text")
}

fn type_identity(p: &mut Direct, identity: &str) {
    let field = package(p);
    p.press(field);
    p.input(InputKind::SelectAll { token: None });
    p.input(InputKind::Text(TextEvent::Insert { text: identity.into() }));
    p.tick();
}

fn create(p: &mut Direct) {
    p.press(part(p, "new-project/.actions/create"));
}

fn undo(p: &mut Direct) {
    let (x, y) = p.on_canvas(10.0, 10.0);
    p.click(x, y);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    p.tick();
}

#[test]
fn opening_and_cancelling_new_project_preserves_the_document_and_session_history() {
    let mut p = Direct::start();
    let before = p.engine.state(ROOT, "document").unwrap();
    p.press(part(&p, "sidebar/layers-panel/add-root"));
    let edited = p.engine.state(ROOT, "document").unwrap();
    assert!(edited != before);
    let stored = p.stored.clone();
    open_dialog(&mut p);
    assert!(p.engine.state(ROOT, "document") == Some(edited.clone()));
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/project-controls/package")).is_none());
    let field = package(&p);
    let initial = p.tree().node(&p.engine.identity(field).unwrap()).value.clone();
    type_identity(&mut p, "desen/discarded");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(
        p.tree().node(&p.engine.identity(field).unwrap()).value,
        initial,
        "the field undoes its own draft"
    );
    assert!(p.engine.state(ROOT, "document") == Some(edited.clone()));
    for control in ["cancel", "create"] {
        p.key_with("Tab", Modifiers::default());
        p.tick();
        assert_eq!(
            p.engine.focused(),
            Some(part(&p, &format!("new-project/.actions/{control}"))),
            "Tab stays in the dialog"
        );
        p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
        p.tick();
        assert!(
            p.engine.state(ROOT, "document") == Some(edited.clone()),
            "a dialog button never undoes the background document"
        );
    }
    type_identity(&mut p, "desen/discarded");
    let backdrop = part(&p, "new-project-backdrop");
    let b = p.engine.bounds(backdrop).unwrap();
    p.click((b.x + 2.0) as f32, (b.y + 2.0) as f32);
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert!(
        p.engine.find(&format!("{ROOT}/new-project")).is_none(),
        "Escape closes after clicking the backdrop"
    );
    assert!(p.engine.state(ROOT, "document") == Some(edited.clone()));
    open_dialog(&mut p);
    type_identity(&mut p, "desen/discarded");
    p.press(part(&p, "new-project/.actions/cancel"));
    assert!(p.engine.find(&format!("{ROOT}/new-project")).is_none());
    assert!(p.engine.state(ROOT, "document") == Some(edited));
    assert_eq!(open_page(&p), "templates/editor-workspace.dsn");
    assert_eq!(p.stored, stored, "drafting and cancellation request no storage action");
    undo(&mut p);
    assert!(p.engine.state(ROOT, "document") == Some(before), "Cancel preserves the old undo history");
}

#[test]
fn creating_new_project_refuses_invalid_identity_then_starts_an_empty_session() {
    let mut p = Direct::start();
    p.add_root("old-work");
    let old = p.engine.state(ROOT, "document").unwrap();
    open_dialog(&mut p);
    type_identity(&mut p, "Desen/Demo");
    create(&mut p);
    assert!(p.engine.state(ROOT, "document") == Some(old.clone()));
    assert!(
        p.engine.find(&format!("{ROOT}/new-project")).is_some(),
        "an invalid draft leaves the dialog open"
    );
    assert_eq!(p.project_error().as_deref(), Some("The `package` line names the package as `owner/name`."));
    let field = package(&p);
    assert_eq!(p.tree().node(&p.engine.identity(field).unwrap()).value.as_deref(), Some("Desen/Demo"));
    type_identity(&mut p, "desen/demo");
    create(&mut p);
    assert!(p.engine.find(&format!("{ROOT}/new-project")).is_none());
    assert_eq!(page_rows(&p), [("pages/page-1.dsn".to_string(), true)]);
    assert!(layer_names(&p).is_empty());
    assert_eq!(p.engine.state(EDITOR_ROOT, "selection"), Some(desen_core::value::Value::None));
    assert_eq!(
        p.tree().node(&format!("{EDITOR_ROOT}/.sidebar/project-panel/entry/.field/text")).value.as_deref(),
        Some("")
    );
    let created = p.engine.state(ROOT, "document").unwrap();
    assert!(created != old);
    undo(&mut p);
    assert!(p.engine.state(ROOT, "document") == Some(created), "Undo cannot cross a new working session");
}
