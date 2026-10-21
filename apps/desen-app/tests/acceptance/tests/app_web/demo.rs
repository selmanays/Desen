//! The demo is an authored Page using the same editor template as account projects.

use super::*;
use desen_core::value::Value;

const DEMO_ROOT: &str = "screens/demo.dsn#demo";
const DEMO_EDITOR: &str = "screens/demo.dsn#demo/editor";

fn anonymous(archive: Vec<u8>, deep_link: Option<String>) -> Direct {
    let bindings = support::cloud::bindings(&archive);
    Direct::launch_blank_at(
        archive,
        Vec::new(),
        environment(),
        bindings,
        Some(support::cloud::Cloud::anonymous()),
        deep_link,
    )
}

fn document(p: &mut Direct) -> Value {
    p.engine.state(DEMO_EDITOR, "document").expect("the ordinary editor owns its draft")
}

fn source(p: &mut Direct) -> std::collections::BTreeMap<String, Vec<u8>> {
    let document = desen_core::eval::package_map::written_value(&document(p)).unwrap();
    desen_core::syntax::lines::print_package(&document.package)
        .unwrap()
        .files
        .into_iter()
        .map(|(path, content)| (path, content.into_bytes()))
        .collect()
}

fn assert_no_demo_requests(out: &desen_frame::TickOutput) {
    assert!(out.requests.is_empty(), "editing the memory draft needs no host request: {:?}", out.requests);
}

#[test]
fn login_try_demo_opens_an_independent_empty_editor_without_account_requests() {
    let mut p = anonymous(archive(), None);
    let requests = p.cloud.as_ref().unwrap().requests.len();
    let demo = p.named_control("button", "Try demo");
    p.press(demo);
    assert!(p.engine.find(DEMO_ROOT).is_some(), "Try demo navigates to its authored screen");
    assert!(p.engine.find(ROOT).is_none(), "the account project editor remains a separate screen");
    assert_eq!(p.cloud.as_ref().unwrap().requests.len(), requests);
    let files = source(&mut p);
    assert_eq!(files.get("pages/page-1.dsn"), Some(&b"page page-1\n".to_vec()));
    assert_eq!(files.len(), 2);
    for name in ["+ Page", "+ Template", "+ Thing", "Select", "Add"] {
        assert!(p.named_control("button", name) > 0, "the common editor exposes {name}");
    }
    for name in ["New project", "Open project", "Save now", "History", "Export", "Publish"] {
        assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == name));
    }
    assert_no_demo_requests(&p.tick());
    assert!(p.stored.is_empty());
}

#[test]
fn demo_edits_selection_properties_and_templates_stay_in_memory_and_reload_starts_empty() {
    let bytes = archive();
    let mut p = anonymous(bytes.clone(), Some("/demo".into()));
    let requests = p.cloud.as_ref().unwrap().requests.len();
    let baseline = document(&mut p);
    p.press(p.named_control("button", "+ Thing"));
    let name = p
        .engine
        .find(&format!("{DEMO_EDITOR}/.properties-panel/.name/.field/text"))
        .expect("the shared Properties panel exposes its Name field");
    p.commit(name, "card");
    assert!(source(&mut p)["pages/page-1.dsn"].starts_with(b"page page-1\n\nthing card\n"));
    assert!(matches!(p.engine.state(DEMO_EDITOR, "selection"), Some(Value::Record(_))));
    p.press(p.named_control("button", "Select"));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(document(&mut p), baseline, "the common editor retains ordinary Undo");
    p.press(p.named_control("button", "+ Template"));
    assert!(source(&mut p).contains_key("templates/template-1.dsn"));
    p.press(p.named_control("button", "+ Page"));
    assert!(source(&mut p).contains_key("pages/page-2.dsn"));
    assert_no_demo_requests(&p.tick());
    assert_eq!(p.cloud.as_ref().unwrap().requests.len(), requests);
    assert!(p.stored.is_empty());
    let mut reload = anonymous(bytes, Some("/demo".into()));
    assert_eq!(document(&mut reload), baseline, "a new browser run mounts a fresh blank draft");
    assert_eq!(source(&mut reload).len(), 2);
    reload.press(reload.named_control("button", "Back to sign in"));
    assert!(reload.engine.find("screens/login.dsn#login").is_some());
    assert!(reload.engine.find(DEMO_ROOT).is_none());
}

#[test]
fn the_authored_demo_page_draws_its_controls_and_blank_workspace_at_its_own_size() {
    let mut p = Direct::start();
    p.press(p.page_row("demo"));
    let root = "pages/demo.dsn#demo[default]";
    let bounds = p.engine.bounds(p.drawn(root, root)).unwrap();
    assert_eq!((bounds.width, bounds.height), (1440.0, 900.0));
    assert_ne!((bounds.width, bounds.height), (f64::from(W), f64::from(H)));
    let named = |path: &str| {
        let drawn = p.drawn(root, &format!("{root}/{path}"));
        p.tree().node(&p.engine.identity(drawn).unwrap())
    };
    assert_eq!(named("editor/demo-controls/title").name, "Desen demo");
    assert_eq!(named("editor/demo-controls/leave").name, "Back to sign in");
    assert_eq!(
        named(&format!("editor/.sidebar/pages-panel/page{}/.body/name", key("page-1"))).name,
        "page-1"
    );
    for path in ["editor/.sidebar", "editor/.stage"] {
        assert!(p.drawn(root, &format!("{root}/{path}")) > 0);
    }
    assert!(!p.reported.iter().any(|code| code.starts_with("R7")));
}
