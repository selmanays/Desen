//! Pages and Templates share the same authored, inline name editor.
use super::*;

fn field(p: &Direct, name: &str) -> u64 {
    let row = p.page_row(name);
    p.engine.find(&format!("{}/.body/name/label", p.engine.identity(row).unwrap())).unwrap()
}

fn begin(p: &mut Direct, name: &str) -> u64 {
    let field = field(p, name);
    p.reveal_sidebar_control(field);
    let (x, y) = p.center(field);
    p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
    for _ in 0..2 {
        p.click(x, y);
        p.tick();
    }
    assert_eq!(p.engine.focused(), Some(field), "double-click focuses the workspace name");
    field
}

fn type_name(p: &mut Direct, name: &str) {
    p.input(InputKind::Text(TextEvent::Insert { text: name.into() }));
    p.tick();
}

fn enter(p: &mut Direct) {
    p.key_with("Enter", Modifiers::default());
    p.tick();
    p.tick();
}

fn label(p: &Direct, name: &str) -> String {
    let row = p.engine.identity(p.page_row(name)).unwrap();
    p.tree().node(&format!("{row}/.body/name")).name.clone()
}

#[test]
fn a_page_list_name_is_short_and_renames_its_file_without_renaming_the_screen() {
    let mut p = Direct::start();
    p.press(p.page_row("playground"));
    assert_eq!(label(&p, "playground"), "playground");
    assert_eq!(label(&p, "tool-button"), "tool-button");
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.sidebar/pages-panel/page-name")).is_none());
    begin(&mut p, "playground");
    type_name(&mut p, "workbench");
    enter(&mut p);
    assert_eq!(open_page(&p), "pages/workbench.dsn");
    assert_eq!(label(&p, "workbench"), "workbench");
    assert_eq!(layer_names(&p).first().map(String::as_str), Some("playground"));
    let entry = format!("{EDITOR_ROOT}/.sidebar/project-panel/entry/.field/text");
    assert_eq!(p.tree().node(&entry).value.as_deref(), Some("login"));
    let (x, y) = p.on_canvas(10.0, 10.0);
    p.click(x, y);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    p.tick();
    assert_eq!(open_page(&p), "pages/login.dsn", "the restored document falls back to its entry");
    assert_eq!(label(&p, "playground"), "playground");
    p.press(p.page_row("playground"));
    assert_eq!(layer_names(&p).first().map(String::as_str), Some("playground"));
    assert_eq!(p.tree().node(&entry).value.as_deref(), Some("login"));
}

#[test]
fn a_template_list_name_renames_the_definition_and_its_instance_references() {
    let mut p = Direct::start();
    begin(&mut p, "tool-button");
    type_name(&mut p, "action-button");
    enter(&mut p);
    assert_eq!(open_page(&p), "templates/action-button.dsn");
    assert_eq!(label(&p, "action-button"), "action-button");
    assert_eq!(layer_names(&p), ["action-button", "label"]);
    for tool in ["add", "select", "delete"] {
        p.select(&toolbar_thing(tool));
        assert_eq!(p.field_value("structure.instance").as_deref(), Some("action-button"));
    }
}

#[test]
fn a_workspace_name_can_cancel_commit_on_leave_and_show_a_refused_duplicate() {
    let mut p = Direct::start_with(archive_with(&[PROBE, SKETCH]));
    begin(&mut p, "probe");
    let before = p.engine.state(ROOT, "document").unwrap();
    type_name(&mut p, "discarded");
    p.key_with("Escape", Modifiers::default());
    p.tick();
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    assert_eq!(label(&p, "probe"), "probe");

    begin(&mut p, "probe");
    type_name(&mut p, "dashboard");
    p.press(p.page_row("sketch"));
    assert_eq!(label(&p, "dashboard"), "dashboard", "leave commits the previous workspace");
    assert_eq!(open_page(&p), "pages/sketch.dsn");

    begin(&mut p, "dashboard");
    let before = p.engine.state(ROOT, "document").unwrap();
    type_name(&mut p, "sketch");
    enter(&mut p);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "a duplicate changes nothing");
    assert_eq!(label(&p, "dashboard"), "dashboard");
    assert_eq!(open_page(&p), "pages/dashboard.dsn");
    let row = p.engine.identity(p.page_row("dashboard")).unwrap();
    assert!(
        !p.tree().node(&format!("{row}/.error")).name.is_empty(),
        "the refused name has a visible reason"
    );
}
