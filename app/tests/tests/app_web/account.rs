//! Account and project acts use the actual private backend through shell HTTP.

use super::*;
use desen_core::base::json::{self, Json};
use desen_core::value::Value;

fn type_value(p: &mut Direct, path: &str, text: &str) {
    p.press(part(p, path));
    p.input(InputKind::SelectAll);
    p.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
    p.tick();
}

fn cloud_field(p: &mut Direct, field: &str) -> String {
    let Some(Value::Record(project)) = p.engine.state(ROOT, "cloud") else {
        panic!("an opened account project")
    };
    let Some(Value::Text(value)) = project.get(field) else { panic!("project field {field}") };
    value.to_string()
}

#[test]
fn account_login_creates_a_private_project_and_logout_clears_the_editor() {
    let source = archive();
    let bindings = support::cloud::bindings(&source).expect("the App declares account contracts");
    let mut p = Direct::launch_blank_with_cloud(
        source,
        Vec::new(),
        environment(),
        Some(bindings),
        Some(support::cloud::Cloud::anonymous()),
    );
    assert_eq!(p.engine.state(ROOT, "account"), Some(Value::None));
    assert!(p.engine.find(&format!("{ROOT}/login-surface/login")).is_some());
    assert!(p.engine.find(&format!("{ROOT}/stage")).is_none());

    type_value(&mut p, "login-surface/login/.email/text", support::cloud::EMAIL);
    type_value(&mut p, "login-surface/login/.password/text", "wrong password");
    p.press(part(&p, "login-surface/login/.submit"));
    assert_eq!(p.engine.state(ROOT, "account"), Some(Value::None));
    assert!(p.engine.find(&format!("{ROOT}/login-surface/login/.error")).is_some());

    type_value(&mut p, "login-surface/login/.password/text", support::cloud::PASSWORD);
    p.press(part(&p, "login-surface/login/.submit"));
    assert!(matches!(p.engine.state(ROOT, "account"), Some(Value::Record(_))));
    assert!(p.engine.find(&format!("{ROOT}/projects-surface")).is_some());
    assert!(p.engine.find(&format!("{ROOT}/login-surface")).is_none());
    p.press(part(&p, "projects-surface/.actions/new"));
    type_value(&mut p, "new-project/.package/text", "test/private-design");
    p.press(part(&p, "new-project/.actions/create"));
    let id = cloud_field(&mut p, "id");
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let stored = json::parse_bytes(&reply.body).unwrap();
    assert_eq!(stored.get("name"), Some(&Json::String("test/private-design".into())));

    p.press(part(&p, "sidebar/project-panel/projects"));
    p.press(part(&p, "projects-surface/.header/sign-out"));
    assert_eq!(p.engine.state(ROOT, "account"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "cloud"), Some(Value::None));
    assert!(p.engine.find(&format!("{ROOT}/login-surface/login")).is_some());
    assert!(p.engine.find(&format!("{ROOT}/stage")).is_none());
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 401, "the session cookie was revoked by the backend");
}

#[test]
fn account_project_save_history_and_export_use_the_real_backend() {
    let mut p = Direct::start();
    let id = cloud_field(&mut p, "id");
    let before = cloud_field(&mut p, "revision");
    p.add_root("cloud-proof");
    p.press(part(&p, "sidebar/project-panel/storage-actions/save"));
    let saved = cloud_field(&mut p, "revision");
    assert_ne!(saved, before);
    assert_eq!(p.engine.state(ROOT, "dirty"), Some(Value::Boolean(false)));

    p.press(part(&p, "sidebar/project-panel/storage-actions/history"));
    let Some(Value::List(revisions)) = p.engine.state(ROOT, "historyRows") else {
        panic!("history returned by the account backend")
    };
    assert!(revisions.len() >= 2);
    p.press(part(&p, "project-history/.header/close"));

    p.press(part(&p, "sidebar/project-panel/storage-actions/export"));
    assert!(
        p.cloud.as_ref().unwrap().downloads.is_empty(),
        "preparing the ZIP does not consume a second gesture"
    );
    p.press(part(&p, "sidebar/project-panel/storage-actions/export"));
    let cloud = p.cloud.as_mut().unwrap();
    assert_eq!(cloud.downloads.len(), 1);
    assert!(cloud.downloads[0].0.ends_with(".zip"));
    assert!(cloud.downloads[0].1.starts_with(b"PK\x03\x04"));
    let reply = cloud.api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    assert_eq!(json::parse_bytes(&reply.body).unwrap().get("revision"), Some(&Json::String(saved)));
}

#[test]
fn account_autosave_waits_for_the_last_document_edit() {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.press(part(&p, "projects-surface/.actions/new"));
    p.new_project("test/autosave-delay");
    let id = cloud_field(&mut p, "id");
    let before = cloud_field(&mut p, "revision");
    let saves = |p: &Direct| {
        p.cloud
            .as_ref()
            .unwrap()
            .requests
            .iter()
            .filter(|r| {
                r.method == desen_frame::HttpMethod::Put && r.url.ends_with(&format!("/projects/{id}"))
            })
            .count()
    };

    p.add_root("first");
    assert_eq!(saves(&p), 0, "the first dirty transition starts the 500 ms wait");
    p.t += 250.0;
    p.tick();
    p.rename("second");
    let last_edit = p.t;
    assert_eq!(saves(&p), 0, "another edit restarts the wait");
    p.t = last_edit + 450.0;
    p.tick();
    assert_eq!(saves(&p), 0, "the newest edit has not been quiet for 500 ms");
    p.t = last_edit + 550.0;
    p.tick();
    assert_eq!(saves(&p), 1, "the settled draft is saved once through the real backend");
    assert_eq!(layer_names(&p), ["second"]);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
    let saved = cloud_field(&mut p, "revision");
    assert_ne!(saved, before);
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    assert_eq!(json::parse_bytes(&reply.body).unwrap().get("revision"), Some(&Json::String(saved)));
}
