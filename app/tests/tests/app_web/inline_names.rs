//! Names are edited through the App's authored text inputs and ordinary
//! document commands, with real pointer and keyboard input.
use super::*;

fn layer_field(p: &mut Direct, source: &str) -> u64 {
    let row = p.layer_row(source);
    let identity = format!("{}/.name", p.engine.identity(row).unwrap());
    p.engine.find(&identity).expect("the Layers name text")
}

fn caption_field(p: &Direct, root: &str) -> u64 {
    let identity = format!("{EDITOR_ROOT}/.stage/workspace/overlay/name{}/.label", key(root));
    p.engine.find(&identity).expect("the root caption text")
}

fn begin(p: &mut Direct, field: u64) {
    p.double_press(field);
    assert_eq!(p.engine.focused(), Some(field), "double-click focuses the name input");
}

fn replace(p: &mut Direct, text: &str) {
    p.key_with("a", Modifiers { ctrl: true, ..Modifiers::default() });
    p.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
    p.tick();
}

fn enter(p: &mut Direct) {
    p.key_with("Enter", Modifiers::default());
    p.tick();
    p.tick();
}

fn selected(p: &mut Direct) -> Option<String> {
    let desen_core::value::Value::Record(value) = p.engine.state(EDITOR_ROOT, "selection")? else {
        return None;
    };
    let desen_core::value::Value::Text(id) = value.get("id")? else { return None };
    Some(id.to_string())
}

fn probe_names<'a>(root: &'a str, child: &'a str) -> [&'a str; 14] {
    [
        root, child, "first", "body", "name", "label", "remove", "error", "second", "body", "name", "label",
        "remove", "error",
    ]
}

fn double_click_keeps_draft(p: &mut Direct, field: u64, draft: &str) {
    p.double_press(field);
    let identity = p.engine.identity(field).unwrap().to_string();
    assert_eq!(
        p.engine.state(&identity, "text"),
        Some(desen_core::value::Value::text(draft)),
        "a double-click during editing selects text without replacing the draft"
    );
}

#[test]
fn layers_names_commit_on_enter_and_leave_and_cancel_on_escape() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let size = format!("{PROBE_ROOT}/size");
    let field = layer_field(&mut p, &size);
    begin(&mut p, field);
    p.input(InputKind::Text(TextEvent::Insert { text: "dimensions".into() }));
    p.tick();
    double_click_keeps_draft(&mut p, field, "dimensions");
    enter(&mut p);
    let dimensions = format!("{PROBE_ROOT}/dimensions");
    assert_eq!(layer_names(&p), probe_names("probe", "dimensions"));
    assert_eq!(p.highlighted(&dimensions).as_deref(), Some("true"));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("dimensions"));

    let field = layer_field(&mut p, &dimensions);
    begin(&mut p, field);
    replace(&mut p, "viewport");
    let second = p.layer_row(&format!("{PROBE_ROOT}/second"));
    p.press(second);
    assert_eq!(layer_names(&p), probe_names("probe", "viewport"));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("second"), "leave commits the old target");

    let viewport = format!("{PROBE_ROOT}/viewport");
    let field = layer_field(&mut p, &viewport);
    begin(&mut p, field);
    let before = p.engine.state(ROOT, "document").unwrap();
    replace(&mut p, "discarded");
    p.key_with("Escape", Modifiers::default());
    p.tick();
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    assert_eq!(layer_names(&p), probe_names("probe", "viewport"));

    let field = layer_field(&mut p, &viewport);
    begin(&mut p, field);
    let before = p.engine.state(ROOT, "document").unwrap();
    replace(&mut p, "first");
    enter(&mut p);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "a duplicate name changes nothing");
    assert_eq!(layer_names(&p), probe_names("probe", "viewport"));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("viewport"));
    let error = format!("{EDITOR_ROOT}/.properties-panel/.name/.error");
    assert_eq!(p.tree().node(&error).name, "There is already a sibling named `first`.");
}

#[test]
fn a_root_caption_double_click_renames_its_authored_thing() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    p.press(p.page_row("probe"));
    let field = caption_field(&p, PROBE_ROOT);
    begin(&mut p, field);
    p.input(InputKind::Text(TextEvent::Insert { text: "dashboard".into() }));
    p.tick();
    double_click_keeps_draft(&mut p, field, "dashboard");
    enter(&mut p);
    let root = "pages/probe.dsn#dashboard";
    assert_eq!(open_page(&p), "pages/probe.dsn");
    assert_eq!(example_name(&p, root).0, "dashboard");
    assert_eq!(layer_names(&p), probe_names("dashboard", "size"));
    assert_eq!(selected(&mut p).as_deref(), Some(root));
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(root, root)));
    let (x, y) = p.on_canvas(500.0, 400.0);
    p.click(x, y);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    p.tick();
    assert_eq!(example_name(&p, PROBE_ROOT).0, "probe", "session undo restores the caption");
    assert_eq!(layer_names(&p), probe_names("probe", "size"));
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    p.tick();
    assert_eq!(example_name(&p, root).0, "dashboard", "session redo restores the renamed caption");
}

#[test]
fn variant_captions_and_layers_names_edit_the_example_not_the_shared_template() {
    let mut p = Direct::start_with(archive_with(&[CHIP]));
    p.press(p.page_row("chip"));
    let on = format!("{CHIP_ROOT}[on]");
    let field = caption_field(&p, &on);
    begin(&mut p, field);
    replace(&mut p, "enabled");
    enter(&mut p);
    let enabled = format!("{CHIP_ROOT}[enabled]");
    assert_eq!(open_page(&p), "templates/chip.dsn");
    assert_eq!(example_name(&p, &enabled).0, "enabled");
    assert_eq!(example_name(&p, &format!("{CHIP_ROOT}[off]")).0, "off");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("chip"));
    assert_eq!(selected(&mut p).as_deref(), Some(enabled.as_str()));
    assert_eq!(layer_names(&p), ["chip", "label"], "the shared Thing names stay the same");

    let field = layer_field(&mut p, &format!("{CHIP_ROOT}@example:1"));
    begin(&mut p, field);
    replace(&mut p, "pressed");
    enter(&mut p);
    let pressed = format!("{CHIP_ROOT}[pressed]");
    assert_eq!(example_name(&p, &pressed).0, "pressed");
    assert_eq!(selected(&mut p).as_deref(), Some(pressed.as_str()));
    assert_eq!(open_page(&p), "templates/chip.dsn");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("chip"));
}

#[test]
fn an_instance_child_layer_name_renames_its_source_and_keeps_the_selected_copy() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    p.press(p.page_row("probe"));
    let child = format!("{PROBE_ROOT}/second/.body/name/label");
    let field = layer_field(&mut p, &child);
    begin(&mut p, field);
    replace(&mut p, "caption");
    enter(&mut p);
    let second = format!("{PROBE_ROOT}/second/.body/name/caption");
    let first = format!("{PROBE_ROOT}/first/.body/name/caption");
    assert_eq!(selected(&mut p).as_deref(), Some(second.as_str()));
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("caption"));
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(PROBE_ROOT, &second)));
    assert!(
        p.engine.find(&drawn_identity(PROBE_ROOT, &first)).is_some(),
        "both instances follow the source rename"
    );
    assert!(p.engine.find(&drawn_identity(PROBE_ROOT, &child)).is_none());
    assert_eq!(open_page(&p), "pages/probe.dsn");
}

#[test]
fn double_clicking_a_layer_name_with_add_active_edits_without_inserting_a_thing() {
    let mut p = Direct::start_with(archive_with(&[PROBE]));
    let field = layer_field(&mut p, &format!("{PROBE_ROOT}/size"));
    p.press(p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).unwrap());
    let before = p.engine.state(ROOT, "document").unwrap();
    begin(&mut p, field);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "name clicks never insert a Thing");
    replace(&mut p, "dimensions");
    enter(&mut p);
    assert_eq!(layer_names(&p), probe_names("probe", "dimensions"));
}

#[test]
fn an_example_caption_rename_keeps_its_root_in_a_multi_root_page() {
    let page = (
        "pages/two-roots.dsn",
        "page two-roots\n  placements: { alpha: { x: 40, y: 40 }, beta: { x: 260, y: 40 } }\n\nthing alpha\n  structure.screen: true\n  structure.example: [{ name: main }]\n  geometry.size.width: 100\n  geometry.size.height: 60\n  appearance.fill.color: #CCCCCC\n\nthing beta\n  structure.screen: true\n  structure.example: [{ name: main }]\n  geometry.size.width: 100\n  geometry.size.height: 60\n  appearance.fill.color: #FFFFFF\n",
    );
    let mut p = Direct::start_with(archive_with(&[page]));
    p.press(p.page_row("two-roots"));
    let alpha = "pages/two-roots.dsn#alpha[main]";
    let beta = "pages/two-roots.dsn#beta[main]";
    let field = caption_field(&p, beta);
    begin(&mut p, field);
    replace(&mut p, "compact");
    enter(&mut p);
    let compact = "pages/two-roots.dsn#beta[compact]";
    assert_eq!(example_name(&p, alpha).0, "main", "the other root's example stays unchanged");
    assert_eq!(example_name(&p, compact).0, "compact");
    assert_eq!(selected(&mut p).as_deref(), Some(compact), "selection stays on the renamed example's root");
    assert_selection_box(p.mark(), p.engine.bounds(p.drawn(compact, compact)));
    assert_eq!(layer_names(&p), ["alpha", "beta"]);
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("beta"));
    assert_eq!(open_page(&p), "pages/two-roots.dsn");

    let field = caption_field(&p, compact);
    begin(&mut p, field);
    let before = p.engine.state(ROOT, "document").unwrap();
    replace(&mut p, "Not a name");
    enter(&mut p);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before), "an invalid example name changes nothing");
    assert_eq!(example_name(&p, compact).0, "compact");
    assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("beta"));
    let error = format!("{EDITOR_ROOT}/.properties-panel/.name/.error");
    assert!(
        !p.tree().node(&error).name.is_empty(),
        "the Screen example's name refusal is visible in Properties"
    );
}
