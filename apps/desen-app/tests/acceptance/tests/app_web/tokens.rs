//! The token manager is an ordinary authored modal and uses editor commands.
use super::*;
use desen_core::base::archive::{Archive, Entry};
use desen_core::value::Value;

fn launch(variables: Option<&str>) -> Direct {
    let app = archive();
    let mut p = Direct::launch_blank_in(app, Vec::new(), environment());
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/tokens\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec() },
        Entry { path: "pages/home.dsn".into(), bytes: b"page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n".to_vec() },
    ];
    if let Some(text) = variables {
        entries.push(Entry { path: "variables/color.dsn".into(), bytes: text.as_bytes().to_vec() });
    }
    p.open_project(&Archive::from_entries(entries).unwrap().to_bytes());
    let button = p.named_control("button", "Tokens");
    p.press(button);
    p.named_control("dialog", "Tokens");
    p
}

fn document(p: &mut Direct) -> Value {
    p.engine.state(ROOT, "document").unwrap()
}

fn source(p: &mut Direct, file: &str) -> String {
    let value = desen_core::eval::package_map::written_value(&document(p)).unwrap();
    desen_core::syntax::lines::print_package(&value.package)
        .unwrap()
        .files
        .into_iter()
        .find(|(path, _)| path == file)
        .unwrap()
        .1
}

fn reveal(p: &mut Direct, id: u64) {
    let identity = p.engine.identity(id).unwrap();
    let Some(at) = identity.find("/.body/details/") else { return };
    let parent = &identity[..at + "/.body/details".len()];
    let scroll = p.engine.find(parent).unwrap();
    for _ in 0..20 {
        let b = p.engine.bounds(id).unwrap();
        let area = p.engine.bounds(scroll).unwrap();
        if b.y >= area.y + 2.0 && b.y + b.height <= area.y + area.height - 2.0 {
            return;
        }
        p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        p.scroll(
            (area.x + area.width / 2.0) as f32,
            (area.y + area.height / 2.0) as f32,
            (b.y + b.height / 2.0 - area.y - area.height / 2.0) as f32,
        );
    }
    panic!("the token control did not scroll into view: {identity}");
}

fn press(p: &mut Direct, label: &str) {
    let id = p.named_control("button", label);
    reveal(p, id);
    p.press(id);
}

fn fill(p: &mut Direct, label: &str, text: &str) {
    let id = p.named_control("textbox", label);
    reveal(p, id);
    p.commit(id, text);
}

#[test]
fn token_modal_creates_an_empty_collection_and_commits_real_values_without_event_recursion() {
    let mut p = launch(None);
    fill(&mut p, "Collection name", "color");
    fill(&mut p, "Collection type", "color");
    press(&mut p, "Create collection");
    assert_eq!(source(&mut p, "variables/color.dsn").trim(), "variables color: color");
    fill(&mut p, "Entry name", "primary");
    fill(&mut p, "Entry value", "#123456");
    press(&mut p, "Add entry");
    assert!(source(&mut p, "variables/color.dsn").contains("primary: #123456"));
    fill(&mut p, "primary value", "#ABCDEF");
    assert!(source(&mut p, "variables/color.dsn").contains("primary: #ABCDEF"));
    assert!(!p.reported.iter().any(|code| code == "R7203"));
    p.save("token-modal-edited");
    let before = document(&mut p);
    fill(&mut p, "primary value", "invalid(");
    assert_eq!(document(&mut p), before, "a rejected value keeps the last valid document");
    assert!(p.tree().nodes.values().any(|node| node.role == "alert"));
}

#[test]
fn token_modal_edits_modes_keeps_aliases_and_refuses_duplicate_entry_replacement() {
    let mut p = launch(Some(
        "variables color: color\n  mode scheme: light | dark\n\n  primary\n    // Keep the light note.\n    light: #FFFFFF\n    dark: #000000\n  alias: var(color.primary)\n",
    ));
    fill(&mut p, "primary · dark", "#112233");
    let text = source(&mut p, "variables/color.dsn");
    assert!(text.contains("dark: #112233") && text.contains("alias: var(color.primary)"), "{text}");
    let before = document(&mut p);
    fill(&mut p, "Entry name", "primary");
    fill(&mut p, "Entry value", "#999999");
    press(&mut p, "Add entry");
    assert_eq!(document(&mut p), before, "Add cannot replace an existing mode table");
    assert!(p.tree().nodes.values().any(|node| node.name.contains("already exists")));
    fill(&mut p, "Axis name", "scheme");
    fill(&mut p, "New mode name", "contrast");
    press(&mut p, "Add mode");
    let text = source(&mut p, "variables/color.dsn");
    assert!(text.contains("contrast: #FFFFFF") && text.contains("// Keep the light note."), "{text}");
    assert!(text.contains("alias: var(color.primary)"), "{text}");
}

#[test]
fn token_modal_focus_and_draft_undo_do_not_change_the_background_document() {
    let mut p = launch(None);
    let before = document(&mut p);
    fill(&mut p, "Collection name", "draft");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(document(&mut p), before);
    for _ in 0..8 {
        p.key_with("Tab", Modifiers::default());
        p.tick();
        let focus = p.engine.focused().and_then(|id| p.engine.identity(id));
        assert!(
            focus.as_ref().is_some_and(|id| id.as_ref() == format!("{EDITOR_ROOT}/.tokens").as_str()
                || id.starts_with(&format!("{EDITOR_ROOT}/.tokens/"))),
            "focus stays in Tokens: {focus:?}"
        );
    }
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert!(!p.tree().nodes.values().any(|node| node.role == "dialog" && node.name == "Tokens"));
    assert_eq!(document(&mut p), before);
}

#[test]
fn app_styles_edit_through_tokens_undo_save_and_relaunch_as_real_ui_values() {
    use desen_core::base::json::{self, Json};
    let app = archive();
    let original = Archive::read(&app).unwrap();
    assert!(original.get("variables/ui-color.dsn").is_some(), "the App must own its actual color tokens");
    assert!(original.get("variables/ui-space.dsn").is_some(), "the App must own its actual spacing tokens");
    let mut p = Direct::start_with(app.clone());
    let before = document(&mut p);
    let select = p.named_control("button", "Select");
    let before_width = p.engine.bounds(select).unwrap().width;
    let painted = |p: &Direct, id: u64, color: [u8; 4]| {
        let b = p.engine.bounds(id).unwrap();
        (b.y.max(0.0) as usize..(b.y + b.height).min(f64::from(H)) as usize)
            .flat_map(|y| {
                (b.x.max(0.0) as usize..(b.x + b.width).min(f64::from(W)) as usize)
                    .map(move |x| (y * W as usize + x) * 4)
            })
            .filter(|&at| p.pixels[at..at + 4] == color)
            .count()
    };
    assert!(
        painted(&p, select, [13, 153, 255, 255]) > 20,
        "the original active control uses the actual accent"
    );
    press(&mut p, "Tokens");
    press(&mut p, "ui-color");
    fill(&mut p, "accent value", "#FF00CC");
    let color_only = document(&mut p);
    press(&mut p, "ui-space");
    fill(&mut p, "control value", "16");
    let after = document(&mut p);
    assert!(!after.same(&before) && !after.same(&color_only));
    press(&mut p, "Close");
    press(&mut p, "Select");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(
        document(&mut p).same(&color_only),
        "Undo restores the exact previous spacing while retaining the color edit"
    );
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&before), "the second Undo restores the original App source");
    for _ in 0..2 {
        p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
        p.tick();
    }
    assert!(document(&mut p).same(&after), "Redo restores both actual token changes");
    press(&mut p, "Save now");
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(after.clone()));
    let Some(Value::Record(cloud)) = p.engine.state(ROOT, "cloud") else { panic!("owned source project") };
    let Some(Value::Text(id)) = cloud.get("id") else { panic!("owned project id") };
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let saved = json::parse_bytes(&reply.body).unwrap();
    let files = desen_app_server::decode_files(saved.get("files").unwrap()).unwrap();
    assert!(
        std::str::from_utf8(files.get("variables/ui-color.dsn").unwrap())
            .unwrap()
            .contains("accent: #FF00CC")
    );
    assert!(
        std::str::from_utf8(files.get("variables/ui-space.dsn").unwrap()).unwrap().contains("control: 16")
    );
    for entry in original.entries() {
        if !matches!(entry.path.as_str(), "variables/ui-color.dsn" | "variables/ui-space.dsn") {
            assert_eq!(
                files.get(&entry.path).unwrap().as_slice(),
                entry.bytes.as_slice(),
                "unrelated source {} remains exact",
                entry.path
            );
        }
    }
    let changed =
        Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
            .unwrap()
            .to_bytes();
    let mut reopened = Direct::start_with(changed);
    let select = reopened.named_control("button", "Select");
    assert!(
        painted(&reopened, select, [255, 0, 204, 255]) > 20,
        "the newly loaded App actually renders the saved accent token"
    );
    assert_eq!(painted(&reopened, select, [13, 153, 255, 255]), 0);
    assert!(
        (reopened.engine.bounds(select).unwrap().width - before_width - 8.0).abs() < 0.01,
        "the shared control spacing changes real layout without changing text"
    );
    assert!(document(&mut reopened).same(&after), "a fresh editor opens the actual saved App source");
    assert!(reopened.reported.is_empty(), "{:?}", reopened.reported);
}

#[test]
fn app_owned_ai_controls_use_english_labels() {
    let mut p = Direct::start();
    press(&mut p, "Add");
    let labels: Vec<_> =
        p.tree().nodes.values().filter(|node| node.role == "button").map(|node| node.name.as_str()).collect();
    assert!(labels.contains(&"Accounts"), "the authored account control is English: {labels:?}");
    assert!(labels.contains(&"Chat"), "the authored chat control is English: {labels:?}");
    assert!(!labels.iter().any(|label| matches!(*label, "Ayarla" | "Sohbet" | "Durdur" | "Yeni istem")));
}

#[test]
fn token_modal_initial_metadata_preserves_the_first_collection_without_reselection() {
    let mut p = launch(Some(
        "variables color: color\n  mode scheme: light | dark\n  description \"Keep the actual palette.\"\n  scope strict appearance.fill\n  primary\n    light: #FFFFFF\n    dark: #000000\n",
    ));
    let root = format!("{EDITOR_ROOT}/.tokens");
    let expected = vec![
        Some(Value::text("Keep the actual palette.")),
        Some(Value::text("appearance.fill")),
        Some(Value::Boolean(true)),
        Some(Value::text("scheme")),
    ];
    let fields = ["description", "scopePaths", "strict", "axisName"];
    assert_eq!(
        fields.map(|name| p.engine.state(&root, name)).to_vec(),
        expected,
        "opening the first selected collection hydrates its real metadata"
    );
    let before = source(&mut p, "variables/color.dsn");
    press(&mut p, "Save description");
    press(&mut p, "Set scope");
    assert_eq!(source(&mut p, "variables/color.dsn"), before, "saving unchanged fields preserves metadata");
    press(&mut p, "Close");
    press(&mut p, "Tokens");
    assert_eq!(fields.map(|name| p.engine.state(&root, name)).to_vec(), expected);
    assert_eq!(source(&mut p, "variables/color.dsn"), before);
    assert!(p.reported.is_empty(), "{:?}", p.reported);
}
