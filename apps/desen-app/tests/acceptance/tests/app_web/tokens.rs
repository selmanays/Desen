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

fn collection(p: &mut Direct) -> desen_core::syntax::document::Collection {
    desen_core::eval::package_map::written_value(&document(p)).unwrap().package.variables["color"].clone()
}

#[test]
fn token_metadata_collection_description_deprecation_and_extensions_use_real_commands() {
    let mut p = launch(Some("variables color: color\n  primary: #123456\n"));
    let before = document(&mut p);
    fill(&mut p, "Description", "Shared palette");
    assert_eq!(document(&mut p), before, "typing metadata is only a draft");
    press(&mut p, "Save description");
    fill(&mut p, "color deprecation reason", "Use brand instead");
    press(&mut p, "color: Mark deprecated");
    fill(&mut p, "color extension key", "org.example/design");
    fill(&mut p, "color extension value", "{ owner: \"Design\", revision: 2 }");
    press(&mut p, "color: Save extension");
    let got = collection(&mut p);
    assert_eq!(got.meta.description.unwrap().value, Value::text("Shared palette"));
    assert_eq!(got.meta.deprecated.unwrap().value, Value::text("Use brand instead"));
    assert_eq!(got.meta.extensions.len(), 1);
    assert_eq!(got.meta.extensions[0].0, "org.example/design");
    assert_eq!(got.entries[0].name, "primary");
    press(&mut p, "color: Mark active");
    assert_eq!(collection(&mut p).meta.deprecated.unwrap().value, Value::Boolean(false));
    press(&mut p, "color: Clear deprecation");
    press(&mut p, "color: Remove org.example/design");
    let got = collection(&mut p);
    assert!(got.meta.deprecated.is_none() && got.meta.extensions.is_empty());
    assert_eq!(got.meta.description.unwrap().value, Value::text("Shared palette"));
    press(&mut p, "color: Clear description");
    assert!(collection(&mut p).meta.description.is_none());
}

#[test]
fn token_group_metadata_create_duplicate_refusal_and_remove_preserve_the_entries() {
    let mut p =
        launch(Some("variables color: color\n  brand.primary: #123456\n  alias: var(color.brand.primary)\n"));
    let entries = collection(&mut p).entries;
    fill(&mut p, "Group path", "brand");
    press(&mut p, "Create group");
    fill(&mut p, "Group brand description", "Brand colors");
    press(&mut p, "Group brand: Save description");
    fill(&mut p, "Group brand extension key", "org.example");
    fill(&mut p, "Group brand extension value", "[1, true, \"kept\"]");
    press(&mut p, "Group brand: Save extension");
    let before_duplicate = document(&mut p);
    press(&mut p, "Create group");
    assert_eq!(document(&mut p), before_duplicate, "Create must not replace existing group metadata");
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name.contains("already exists")));
    let got = collection(&mut p);
    assert_eq!(got.groups.len(), 1);
    assert_eq!(got.groups[0].meta.description.as_ref().unwrap().value, Value::text("Brand colors"));
    assert_eq!(got.groups[0].meta.extensions.len(), 1);
    assert_eq!(got.entries, entries, "a group is metadata, not an entry container");
    press(&mut p, "Delete group brand");
    let got = collection(&mut p);
    assert!(got.groups.is_empty());
    assert_eq!(got.entries, entries, "removing group metadata cannot remove tokens or aliases");
}

#[test]
fn token_entry_metadata_keeps_modes_aliases_and_notes_and_rejects_nonconstant_extensions() {
    let mut p = launch(Some(
        "variables color: color\n  mode scheme: light | dark\n\n  primary\n    // Keep the light note.\n    light: #FFFFFF\n    dark: #000000\n  alias: var(color.primary)\n",
    ));
    let original = collection(&mut p);
    fill(&mut p, "primary description", "Surface");
    press(&mut p, "primary: Save description");
    press(&mut p, "primary: Mark deprecated");
    let got = collection(&mut p);
    assert_eq!(got.entries[0].meta.description.as_ref().unwrap().value, Value::text("Surface"));
    assert_eq!(got.entries[0].meta.deprecated.as_ref().unwrap().value, Value::Boolean(true));
    assert_eq!(got.entries[0].modes, original.entries[0].modes);
    assert_eq!(got.entries[1], original.entries[1]);
    assert_eq!(got.axis, original.axis);
    let before = document(&mut p);
    fill(&mut p, "primary extension key", "org.example");
    fill(&mut p, "primary extension value", "var(color.alias)");
    press(&mut p, "primary: Save extension");
    assert_eq!(document(&mut p), before, "the native metadata command rejects an expression extension");
    assert!(p.tree().nodes.values().any(|node| node.role == "alert"));
    assert!(source(&mut p, "variables/color.dsn").contains("// Keep the light note."));
    assert!(!p.reported.iter().any(|code| code == "R7203"));
}

#[test]
fn token_entry_order_is_authored_and_undo_restores_metadata_and_values_together() {
    let mut p = launch(Some(
        "variables color: color\n  first: #111111\n  second: var(color.first)\n  third: #333333\n",
    ));
    let before = document(&mut p);
    let original = collection(&mut p);
    press(&mut p, "Move second earlier");
    let moved = collection(&mut p);
    assert_eq!(
        moved.entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
        ["second", "first", "third"]
    );
    assert_eq!(moved.entries[0], original.entries[1]);
    assert_eq!(moved.entries[1], original.entries[0]);
    let after = document(&mut p);
    press(&mut p, "Close");
    press(&mut p, "Select");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(document(&mut p), before);
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(document(&mut p), after);
    press(&mut p, "Tokens");
    press(&mut p, "Move second later");
    assert_eq!(document(&mut p), before);
}

fn dtcg_open(p: &mut Direct) {
    let button = p.named_control("button", "DTCG files");
    p.press(button);
    assert!(p.tree().nodes.values().any(|node| node.role == "group" && node.name == "DTCG token files"));
}

fn dtcg_click(p: &mut Direct, label: &str) -> desen_frame::TickOutput {
    let id = p.named_control("button", label);
    let scroller = p.engine.find(&format!("{EDITOR_ROOT}/.tokens/.transfer")).unwrap();
    for _ in 0..30 {
        let b = p.engine.bounds(id).unwrap();
        let area = p.engine.bounds(scroller).unwrap();
        if b.y >= area.y + 2.0 && b.y + b.height <= area.y + area.height - 2.0 {
            break;
        }
        p.t += desen_core::interaction::constants::WHEEL_SEQUENCE_GAP_MS + 1.0;
        p.scroll(
            (area.x + area.width / 2.0) as f32,
            (area.y + area.height / 2.0) as f32,
            (b.y + b.height / 2.0 - area.y - area.height / 2.0) as f32,
        );
    }
    let b = p.engine.bounds(id).unwrap();
    let area = p.engine.bounds(scroller).unwrap();
    assert!(b.y >= area.y && b.y + b.height <= area.y + area.height, "the transfer action is visible");
    p.begin_click_sequence();
    let (x, y) = p.center(id);
    p.click(x, y)
}

fn dtcg_pick(p: &mut Direct) -> u64 {
    let out = dtcg_click(p, "Choose token files");
    out.requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::FileOpen { id, multiple, accept } => {
                assert!(*multiple);
                assert_eq!(accept, &[".json"]);
                Some(*id)
            }
            _ => None,
        })
        .expect("the ordinary shell file picker request")
}

fn dtcg_reply(p: &mut Direct, request: u64, files: &[(&str, &[u8])]) {
    use desen_frame::{DataPart, DataReply, File, ReplyValue};
    static NEXT_FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1000);
    p.project_reply(DataReply {
        request,
        part: DataPart::End {
            value: ReplyValue::List(
                files
                    .iter()
                    .map(|(name, bytes)| {
                        ReplyValue::File(File {
                            reference: NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                            name: (*name).into(),
                            mime_type: "application/json".into(),
                            size: bytes.len() as u64,
                            bytes: Some(bytes.to_vec()),
                        })
                    })
                    .collect(),
            ),
        },
    });
}

#[test]
fn dtcg_file_picker_review_apply_export_and_undo_use_real_native_boundaries() {
    use desen_core::base::json::{self, Json};
    let mut p = launch(None);
    let before = document(&mut p);
    dtcg_open(&mut p);
    let request = dtcg_pick(&mut p);
    dtcg_reply(
        &mut p,
        request,
        &[(
            "scale.tokens.json",
            br#"{"space":{"$type":"number","small":{"$value":4},"large":{"$value":"{space.small}"}}}"#,
        )],
    );
    dtcg_click(&mut p, "Import from scale.tokens.json");
    dtcg_click(&mut p, "Review token import");
    assert_eq!(document(&mut p), before, "review never applies the imported commands");
    dtcg_click(&mut p, "Apply token import");
    let after = document(&mut p);
    assert_ne!(after, before);
    let written = source(&mut p, "variables/space.dsn");
    assert!(written.contains("small: 4") && written.contains("large: var(space.small)"), "{written}");
    dtcg_click(&mut p, "Prepare token export");
    let out = dtcg_click(&mut p, "Save token file");
    let bytes = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::FileSave { name, content: Some(content), url: None, .. } => {
                assert_eq!(name, "tokens.tokens.json");
                Some(content)
            }
            _ => None,
        })
        .expect("the shell saves actual native DTCG UTF-8 bytes");
    let json = json::parse_bytes(bytes).unwrap();
    assert_eq!(json.get("space").unwrap().get("small").unwrap().get("$value"), Some(&Json::Number(4.0)));
    assert_eq!(document(&mut p), after, "export is read-only");
    dtcg_click(&mut p, "Back to tokens");
    press(&mut p, "Close");
    press(&mut p, "Select");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(document(&mut p), before, "one Undo removes the whole accepted import");
}

#[test]
fn dtcg_cancel_and_invalid_file_leave_the_document_unchanged() {
    use desen_frame::{DataPart, DataReply};
    let mut p = launch(None);
    let before = document(&mut p);
    dtcg_open(&mut p);
    let request = dtcg_pick(&mut p);
    p.project_reply(DataReply { request, part: DataPart::Cancelled });
    assert_eq!(document(&mut p), before);
    let request = dtcg_pick(&mut p);
    dtcg_reply(&mut p, request, &[("broken.tokens.json", b"{\"x\":1,\"x\":2}")]);
    dtcg_click(&mut p, "Import from broken.tokens.json");
    dtcg_click(&mut p, "Review token import");
    assert_eq!(document(&mut p), before);
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name.contains("D4601")));
    let apply = p.named_control("button", "Apply token import");
    let identity = p.engine.identity(apply).unwrap();
    assert_eq!(state(p.tree().node(&identity), "disabled"), Some("true"));
}

#[test]
fn dtcg_duplicate_file_names_refuse_before_any_native_import() {
    let mut p = launch(None);
    let before = document(&mut p);
    dtcg_open(&mut p);
    let request = dtcg_pick(&mut p);
    dtcg_reply(&mut p, request, &[("same.json", b"{}"), ("same.json", b"{}")]);
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name.contains("same name")));
    assert_eq!(document(&mut p), before);
    let review = p.named_control("button", "Review token import");
    let identity = p.engine.identity(review).unwrap();
    assert_eq!(state(p.tree().node(&identity), "disabled"), Some("true"));
}

#[test]
fn dtcg_resolver_export_folder_import_retains_native_modes_and_alias_source() {
    let mut original = launch(Some(
        "variables color: color\n  mode scheme: light | dark\n\n  primary\n    light: #FFFFFF\n    dark: #000000\n  alias: var(color.primary)\n",
    ));
    dtcg_open(&mut original);
    dtcg_click(&mut original, "Prepare token export");
    let out = dtcg_click(&mut original, "Save resolver file");
    let bytes = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::FileSave { name, content: Some(content), url: None, .. } => {
                assert_eq!(name, "tokens.resolver.json");
                Some(content.clone())
            }
            _ => None,
        })
        .expect("native resolver save bytes");
    let folder = Archive::from_entries(vec![Entry { path: "themes/palette.resolver.json".into(), bytes }])
        .unwrap()
        .to_bytes();
    let mut imported = launch(None);
    let before = document(&mut imported);
    dtcg_open(&mut imported);
    let out = dtcg_click(&mut imported, "Choose token folder");
    let request = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::DirectoryOpen { id } => Some(*id),
            _ => None,
        })
        .expect("actual directory grant");
    imported.project_reply(support::project::directory_reply(request, &folder));
    dtcg_click(&mut imported, "Import from themes/palette.resolver.json");
    dtcg_click(&mut imported, "Resolver file");
    dtcg_click(&mut imported, "Review token import");
    assert_eq!(document(&mut imported), before);
    dtcg_click(&mut imported, "Apply token import");
    let text = source(&mut imported, "variables/color.dsn");
    assert!(
        text.contains("mode scheme: light | dark")
            && text.contains("light: #FFFFFF")
            && text.contains("dark: #000000")
            && text.contains("alias: var(color.primary)"),
        "{text}"
    );
}

#[test]
fn dtcg_late_picker_response_cannot_replace_the_latest_file_grant_or_import() {
    let mut p = launch(None);
    let before = document(&mut p);
    dtcg_open(&mut p);
    let first = dtcg_pick(&mut p);
    let latest = dtcg_pick(&mut p);
    assert_ne!(first, latest);
    dtcg_reply(
        &mut p,
        first,
        &[("old.tokens.json", br#"{"space":{"$type":"number","small":{"$value":1}}}"#)],
    );
    assert!(!p.tree().nodes.values().any(|node| node.name == "Import from old.tokens.json"));
    assert_eq!(document(&mut p), before);
    dtcg_reply(
        &mut p,
        latest,
        &[("latest.tokens.json", br#"{"space":{"$type":"number","small":{"$value":9}}}"#)],
    );
    dtcg_click(&mut p, "Import from latest.tokens.json");
    dtcg_click(&mut p, "Review token import");
    assert_eq!(document(&mut p), before);
    dtcg_click(&mut p, "Apply token import");
    assert!(source(&mut p, "variables/space.dsn").contains("small: 9"));
}

#[test]
fn dtcg_new_file_request_invalidates_the_previously_reviewed_import() {
    let mut p = launch(None);
    let before = document(&mut p);
    dtcg_open(&mut p);
    let request = dtcg_pick(&mut p);
    dtcg_reply(
        &mut p,
        request,
        &[("one.tokens.json", br#"{"space":{"$type":"number","small":{"$value":1}}}"#)],
    );
    dtcg_click(&mut p, "Import from one.tokens.json");
    dtcg_click(&mut p, "Review token import");
    let apply = p.named_control("button", "Apply token import");
    let identity = p.engine.identity(apply).unwrap();
    assert_eq!(state(p.tree().node(&identity), "disabled"), Some("false"));
    let next = dtcg_pick(&mut p);
    let apply = p.named_control("button", "Apply token import");
    let identity = p.engine.identity(apply).unwrap();
    assert_eq!(state(p.tree().node(&identity), "disabled"), Some("true"));
    p.project_reply(desen_frame::DataReply { request: next, part: desen_frame::DataPart::Cancelled });
    assert_eq!(document(&mut p), before);
}

#[test]
fn token_shared_axis_rename_uses_one_native_operation_and_preserves_all_mode_cells() {
    let mut p = launch(Some(
        "variables color: color\n  mode scheme: light | dark\n\n  primary\n    // Preserve the first mode.\n    light: #FFFFFF\n    dark: #000000\n  alias: var(color.primary)\n",
    ));
    let before = document(&mut p);
    fill(&mut p, "Axis name", "theme");
    press(&mut p, "Rename shared axis");
    let text = source(&mut p, "variables/color.dsn");
    assert!(
        text.contains("mode theme: light | dark")
            && text.contains("// Preserve the first mode.")
            && text.contains("alias: var(color.primary)"),
        "{text}"
    );
    let renamed = document(&mut p);
    assert_ne!(renamed, before);
    fill(&mut p, "Replacement mode name", "night");
    press(&mut p, "Rename mode dark");
    let text = source(&mut p, "variables/color.dsn");
    assert!(
        text.contains("mode theme: light | night")
            && text.contains("night: #000000")
            && text.contains("light: #FFFFFF"),
        "{text}"
    );
    fill(&mut p, "Replacement mode name", "light");
    let before_collision = document(&mut p);
    press(&mut p, "Rename mode night");
    assert_eq!(document(&mut p), before_collision);
    assert!(p.tree().nodes.values().any(|node| node.role == "alert"));
}
