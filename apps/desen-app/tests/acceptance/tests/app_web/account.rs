//! Account and project acts use the actual private backend through shell HTTP.

use super::*;
use desen_core::base::json::{self, Json};
use desen_core::value::Value;

const LOGIN_ROOT: &str = "screens/login.dsn#login";
const PROJECTS_ROOT: &str = "screens/projects.dsn#projects";

fn type_value(p: &mut Direct, path: &str, text: &str) {
    p.press(p.engine.find(path).expect("the visible account input"));
    p.input(InputKind::SelectAll { token: None });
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

fn press_output(p: &mut Direct, thing: u64) -> desen_frame::TickOutput {
    p.reveal_sidebar_control(thing);
    let (x, y) = p.center(thing);
    let mut out = p.click(x, y);
    out.requests.extend(p.tick().requests);
    out
}

fn navigation(out: &desen_frame::TickOutput) -> Vec<(desen_frame::NavigationOperation, Option<String>)> {
    out.requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::Navigation { operation, url, .. } => Some((*operation, url.clone())),
            _ => None,
        })
        .collect()
}

fn project_row(p: &Direct, id: &str) -> u64 {
    p.engine.find(&format!("{PROJECTS_ROOT}/list/project{}", key(id))).expect("the visible owned project row")
}

fn browser_back_to_projects(p: &mut Direct) {
    p.input(InputKind::HistoryBack { url: "/projects".into() });
    let out = p.tick();
    assert_eq!(navigation(&out), [(desen_frame::NavigationOperation::Back, Some("/projects".into()))]);
    assert!(p.engine.find(PROJECTS_ROOT).is_some());
    assert!(p.engine.find(ROOT).is_none(), "Back restores the project list without the private editor");
}

#[test]
fn account_list_open_pushes_editor_and_back_restores_the_previous_session() {
    let source = archive();
    let mut p = Direct::launch_blank_in(source.clone(), Vec::new(), environment());
    let first = p.cloud.as_mut().unwrap().seed(&source, "First navigation project");
    let second = p.cloud.as_mut().unwrap().seed(&source, "Second navigation project");
    let Some(Json::String(first_id)) = first.get("id") else { panic!("the first owned project ID") };
    let Some(Json::String(second_id)) = second.get("id") else { panic!("the second owned project ID") };
    p.press(p.named_control("button", "Refresh"));
    let row = project_row(&p, first_id);
    let out = press_output(&mut p, row);
    assert_eq!(
        navigation(&out),
        [(desen_frame::NavigationOperation::Push, Some(format!("/projects/{first_id}")))],
        "opening a listed project keeps Projects in browser history"
    );
    p.press(p.page_row("playground"));
    let editor = p.engine.find(ROOT).unwrap();
    let baseline = p.engine.state(ROOT, "document").unwrap();
    p.press(part(&p, "sidebar/layers-panel/add-root"));
    let edited = p.engine.state(ROOT, "document").unwrap();
    p.press(part(&p, "sidebar/project-panel/storage-actions/save"));
    let projects = part(&p, "sidebar/project-panel/projects");
    let out = press_output(&mut p, projects);
    assert_eq!(navigation(&out), [(desen_frame::NavigationOperation::Push, Some("/projects".into()))]);
    let row = project_row(&p, second_id);
    let out = press_output(&mut p, row);
    assert_eq!(
        navigation(&out),
        [(desen_frame::NavigationOperation::Push, Some(format!("/projects/{second_id}")))],
        "switching projects preserves the list and the covered editing session"
    );
    assert_eq!(cloud_field(&mut p, "id"), *second_id);
    browser_back_to_projects(&mut p);
    let back = p.named_control("button", "Back to project");
    let out = press_output(&mut p, back);
    assert_eq!(
        navigation(&out),
        [(desen_frame::NavigationOperation::Back, Some(format!("/projects/{first_id}")))]
    );
    assert_eq!(p.engine.find(ROOT), Some(editor), "Back uncovers the same Editor mount");
    assert_eq!(cloud_field(&mut p, "id"), *first_id);
    assert_eq!(p.engine.state(ROOT, "document"), Some(edited));
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(baseline), "the covered document keeps its Undo");
}

#[test]
fn account_project_creation_pushes_editor_and_back_closes_the_create_modal() {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.press(p.named_control("button", "New project"));
    type_value(&mut p, &format!("{PROJECTS_ROOT}/new-project/.package/text"), "test/navigation-created");
    let create = p.named_control("button", "Create project");
    let out = press_output(&mut p, create);
    let id = cloud_field(&mut p, "id");
    assert_eq!(navigation(&out), [(desen_frame::NavigationOperation::Push, Some(format!("/projects/{id}")))]);
    browser_back_to_projects(&mut p);
    assert!(
        p.engine.find(&format!("{PROJECTS_ROOT}/new-project")).is_none(),
        "successful Create closes its modal"
    );
    assert!(p.engine.find(&format!("{PROJECTS_ROOT}/new-project-backdrop")).is_none());
    project_row(&p, &id);
}

#[test]
fn account_folder_import_pushes_editor_and_back_restores_the_project_list() {
    use desen_core::base::archive::{Archive, Entry};
    let imported = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/navigation-imported\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"
                .to_vec(),
        },
        Entry { path: "pages/page-1.dsn".into(), bytes: b"page page-1\n".to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    let open = p.named_control("button", "Open project");
    let out = press_output(&mut p, open);
    let request = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { id, operation: desen_frame::StoreOperation::Open, .. } => Some(*id),
            _ => None,
        })
        .expect("the normal folder picker request");
    p.t += 1.0;
    p.engine
        .send(Message { t: p.t, body: MessageBody::Data(support::project::open_reply(request, &imported)) });
    let out = p.tick();
    let id = cloud_field(&mut p, "id");
    assert_eq!(navigation(&out), [(desen_frame::NavigationOperation::Push, Some(format!("/projects/{id}")))]);
    assert_eq!(cloud_field(&mut p, "name"), "test/navigation-imported");
    browser_back_to_projects(&mut p);
    project_row(&p, &id);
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
    assert!(p.engine.find(ROOT).is_none(), "the private editor is not mounted");
    assert!(p.engine.find(&format!("{LOGIN_ROOT}/form")).is_some());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage")).is_none());

    type_value(&mut p, &format!("{LOGIN_ROOT}/form/email/text"), support::cloud::EMAIL);
    type_value(&mut p, &format!("{LOGIN_ROOT}/form/password/text"), "wrong password");
    p.press(p.named_control("button", "Sign in"));
    assert!(p.engine.find(ROOT).is_none(), "the private editor is not mounted");
    assert!(p.engine.find(&format!("{LOGIN_ROOT}/form/error")).is_some());

    type_value(&mut p, &format!("{LOGIN_ROOT}/form/password/text"), support::cloud::PASSWORD);
    p.press(p.named_control("button", "Sign in"));
    assert!(matches!(p.engine.state(PROJECTS_ROOT, "account"), Some(Value::Record(_))));
    assert!(p.engine.find(PROJECTS_ROOT).is_some());
    assert!(p.engine.find(LOGIN_ROOT).is_none());
    p.press(p.named_control("button", "New project"));
    type_value(&mut p, &format!("{PROJECTS_ROOT}/new-project/.package/text"), "test/private-design");
    p.press(p.named_control("button", "Create project"));
    let id = cloud_field(&mut p, "id");
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let stored = json::parse_bytes(&reply.body).unwrap();
    assert_eq!(stored.get("name"), Some(&Json::String("test/private-design".into())));

    p.press(part(&p, "sidebar/project-panel/projects"));
    p.press(p.named_control("button", "Sign out"));
    assert!(p.engine.find(ROOT).is_none(), "the private editor is not mounted");
    assert_eq!(p.engine.state(ROOT, "cloud"), None, "the editor and its private state were unmounted");
    assert!(p.engine.find(&format!("{LOGIN_ROOT}/form")).is_some());
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage")).is_none());
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 401, "the session cookie was revoked by the backend");
}

#[test]
fn account_direct_project_route_loads_owned_project_without_covered_login_redirect() {
    let source = archive();
    let bindings = support::cloud::bindings(&source).expect("the ordinary account bindings");
    let mut cloud = support::cloud::Cloud::new();
    let project = cloud.seed(&source, "Routed project");
    let Some(Json::String(id)) = project.get("id") else { panic!("the durable owned project ID") };
    let mut p = Direct::launch_blank_at(
        source,
        Vec::new(),
        environment(),
        Some(bindings),
        Some(cloud),
        Some(format!("/projects/{id}")),
    );
    p.settle();
    assert_eq!(cloud_field(&mut p, "id"), *id);
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage")).is_some());
    assert!(p.engine.find(LOGIN_ROOT).is_none(), "covered entry Login is absent from visible UI");
    assert!(p.engine.find(PROJECTS_ROOT).is_none(), "Login did not redirect the active editor");
    let requests = &p.cloud.as_ref().unwrap().requests;
    assert_eq!(
        requests.iter().filter(|request| request.url.ends_with("/current-user")).count(),
        1,
        "only the visible Editor checks its session"
    );
    assert!(requests.iter().any(|request| request.method == desen_frame::HttpMethod::Get
        && request.url.ends_with(&format!("/projects/{id}"))));
}

#[test]
fn account_project_page_back_preserves_the_document_and_undo_session() {
    let mut p = Direct::start();
    let baseline = p.engine.state(ROOT, "document").unwrap();
    let project = cloud_field(&mut p, "id");
    p.press(part(&p, "sidebar/layers-panel/add-root"));
    let edited = p.engine.state(ROOT, "document").unwrap();
    p.press(part(&p, "sidebar/project-panel/storage-actions/save"));
    p.press(part(&p, "sidebar/project-panel/projects"));
    assert!(p.engine.find(ROOT).is_none(), "the covered editor is absent from visible UI");
    assert!(p.engine.find(PROJECTS_ROOT).is_some());
    p.press(p.named_control("button", "Back to project"));
    assert_eq!(cloud_field(&mut p, "id"), project);
    assert!(p.engine.state(ROOT, "document") == Some(edited), "Back preserves the edited document");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(p.engine.state(ROOT, "document") == Some(baseline), "one Undo reverses the retained Add act");
}

#[test]
fn account_project_page_back_rechecks_a_revoked_session_and_unmounts_private_state() {
    let mut p = Direct::start();
    let project = cloud_field(&mut p, "id");
    p.press(part(&p, "sidebar/project-panel/projects"));
    assert!(p.engine.find(ROOT).is_none());
    assert!(p.engine.find(PROJECTS_ROOT).is_some());
    let reply = p.cloud.as_mut().unwrap().api("POST", "/app/v1/logout", Json::Null);
    assert_eq!(reply.status, 204);
    p.press(p.named_control("button", "Back to project"));
    assert!(p.engine.find(ROOT).is_none(), "the revoked session cannot keep the private editor");
    assert_eq!(p.engine.state(ROOT, "cloud"), None, "the covered project state was unmounted");
    assert!(p.engine.find(&format!("{LOGIN_ROOT}/form")).is_some());
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{project}"), Json::Null);
    assert_eq!(reply.status, 401);
}

#[test]
fn account_project_page_back_unmounts_private_state_after_the_session_changes_account() {
    let mut p = Direct::start();
    let project = cloud_field(&mut p, "id");
    p.press(part(&p, "sidebar/project-panel/projects"));
    let cloud = p.cloud.as_mut().unwrap();
    let account = cloud.create_account("other@example.test", "Other", support::cloud::PASSWORD);
    let reply = cloud.api(
        "POST",
        "/app/v1/login",
        Json::Object(vec![
            ("email".into(), Json::String("other@example.test".into())),
            ("password".into(), Json::String(support::cloud::PASSWORD.into())),
        ]),
    );
    assert_eq!(reply.status, 200);
    p.press(p.named_control("button", "Back to project"));
    assert!(p.engine.find(ROOT).is_none(), "another account cannot keep the previous private editor");
    assert_eq!(p.engine.state(ROOT, "cloud"), None);
    assert_eq!(p.engine.state(ROOT, "document"), None);
    let Some(Value::Record(current)) = p.engine.state(PROJECTS_ROOT, "account") else {
        panic!("the new account opens its own Projects page")
    };
    let Some(Json::String(id)) = account.get("id") else { panic!("the new durable account ID") };
    assert_eq!(current.get("id"), Some(&Value::text(id)));
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{project}"), Json::Null);
    assert_eq!(reply.status, 404, "the backend checks the new session owner");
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
    let first_download = cloud.downloads[0].clone();
    let reply = cloud.api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    assert_eq!(json::parse_bytes(&reply.body).unwrap().get("revision"), Some(&Json::String(saved)));

    // A consumed or expired grant must not leave Download ZIP stuck on an
    // old URL. Each later download starts with a fresh Export gesture.
    assert_eq!(p.engine.state(ROOT, "exportFile"), Some(Value::None));
    let grant_requests = |p: &Direct| {
        p.cloud
            .as_ref()
            .unwrap()
            .requests
            .iter()
            .filter(|request| request.url.ends_with("/export-link"))
            .count()
    };
    let prepared = grant_requests(&p);
    p.press(part(&p, "sidebar/project-panel/storage-actions/export"));
    assert_eq!(grant_requests(&p), prepared + 1, "another Export fetches a new grant");
    assert_eq!(p.cloud.as_ref().unwrap().downloads.len(), 1, "Export keeps the separate save gesture");
    p.press(part(&p, "sidebar/project-panel/storage-actions/export"));
    let downloads = &p.cloud.as_ref().unwrap().downloads;
    assert_eq!(downloads.len(), 2);
    assert_eq!(downloads[1].0, first_download.0);
    assert!(downloads[1].1 == first_download.1, "a fresh grant downloads the same durable ZIP bytes");
    assert_eq!(p.engine.state(ROOT, "exportFile"), Some(Value::None));
}

#[test]
fn account_autosave_waits_for_the_last_document_edit() {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.press(p.named_control("button", "New project"));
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

// The scratch account calls the actual backend; no live account is accessed.
#[test]
fn account_conflict_choice_adopts_one_live_document_undo_and_real_remote_revision() {
    use desen_core::base::archive::{Archive, Entry};
    use desen_frame::{HttpBody, HttpMethod};

    fn source(label: &str, color: &str) -> Vec<u8> {
        Archive::from_entries(vec![
            Entry {
                path: "package.dsn".into(),
                bytes: b"desen 1\n\npackage test/account-merge\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
            },
            Entry {
                path: "pages/home.dsn".into(),
                bytes: format!(
                    "page home\n\nthing card\n  geometry.size.width: 200\n  geometry.size.height: 100\n  appearance.fill.color: {color}\n  content.text.value: \"{label}\"\n"
                ).into_bytes(),
            },
        ]).unwrap().to_bytes()
    }

    fn press(p: &mut Direct, label: &str) {
        let control = p.named_control("button", label);
        let identity = p.engine.identity(control).unwrap().to_string();
        let control = p.field(&identity);
        p.press(control);
    }

    let base_archive = source("Base", "#FFFFFF");
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    let project = p.cloud.as_mut().unwrap().seed(&base_archive, "Concurrent source");
    let Json::String(id) = project.get("id").unwrap() else { panic!("project ID") };
    let Json::String(base_revision) = project.get("revision").unwrap() else { panic!("base revision") };
    let id = id.clone();
    p.open_cloud_project(&id);
    p.select("pages/home.dsn#card");
    let editor_mount = p.engine.find(EDITOR_ROOT).unwrap();
    let base = p.engine.state(ROOT, "document").unwrap();

    // A genuine second writer changes both the conflicting text and an
    // independent color through Store's normal expected-revision write.
    let remote_files = Archive::read(&source("Remote", "#00FF00"))
        .unwrap()
        .into_entries()
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect::<desen_store::Files>();
    let reply = p.cloud.as_mut().unwrap().api(
        "PUT",
        &format!("/app/v1/projects/{id}"),
        Json::Object(vec![
            ("revision".into(), Json::String(base_revision.clone())),
            ("files".into(), desen_app_server::encode_files(&remote_files)),
            ("label".into(), Json::String("Remote author".into())),
        ]),
    );
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    let remote = json::parse_bytes(&reply.body).unwrap();
    let Json::String(remote_revision) = remote.get("revision").unwrap() else { panic!("remote revision") };
    let remote_revision = remote_revision.clone();

    let field = p.row_field("content.text.value");
    p.commit(field, "\"Mine\"");
    let ours = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(ours, base);
    p.press(part(&p, "sidebar/project-panel/storage-actions/save"));
    assert!(matches!(p.engine.state(ROOT, "saveError"), Some(Value::Text(_))));
    assert_eq!(p.engine.state(ROOT, "document"), Some(ours.clone()), "a rejected save keeps the draft");
    let requests_before_merge = p.cloud.as_ref().unwrap().requests.len();

    press(&mut p, "Review remote changes");
    assert!(
        p.tree().nodes.values().any(|node| node.role == "dialog" && node.name == "Review remote changes")
    );
    assert_eq!(p.engine.find(EDITOR_ROOT), Some(editor_mount), "review never remounts the editor");
    assert_eq!(
        p.engine.state(ROOT, "document"),
        Some(ours.clone()),
        "remote read and native preview are read-only"
    );
    press(&mut p, "Keep mine: pages/home.dsn#card@content.text.value");
    assert_eq!(
        p.engine.state(ROOT, "document"),
        Some(ours.clone()),
        "a conflict choice is not an accepted document"
    );
    press(&mut p, "Apply merge");
    let merged = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(merged, ours, "the nonconflicting remote color is included");
    assert_eq!(p.engine.find(EDITOR_ROOT), Some(editor_mount), "acceptance preserves the live editor owner");
    assert_eq!(
        cloud_field(&mut p, "revision"),
        remote_revision,
        "the merge adopts the actual read remote revision"
    );
    let written = desen_core::eval::package_map::written_value(&merged).unwrap();
    let card = written.package.pages["home"].trees[0].root().unwrap();
    assert_eq!(card.property("content.text.value").unwrap().value, Value::text("Mine"));
    assert_eq!(
        card.property("appearance.fill.color").unwrap().value,
        desen_core::syntax::parse_value("appearance.fill.color", "#00FF00").unwrap(),
        "the independent remote color survives alongside the chosen local text"
    );

    // Exactly one ordinary history step belongs to the merge. The preceding
    // actual local edit must remain as the next Undo, not be cleared/reopened.
    press(&mut p, "Select");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(ours.clone()), "one Undo removes the entire merge");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(base), "the prior local history entry survives");
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(ours));
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(merged));

    p.t += 501.0;
    p.tick();
    p.settle();
    let save = p.cloud.as_ref().unwrap().requests[requests_before_merge..]
        .iter()
        .find(|request| {
            request.method == HttpMethod::Put && request.url.ends_with(&format!("/projects/{id}"))
        })
        .expect("normal merge autosave through the real HTTP binding");
    let Some(HttpBody::Bytes(bytes)) = &save.body else { panic!("normal Save JSON bytes") };
    let request = json::parse_bytes(bytes).unwrap();
    assert_eq!(
        request.get("revision"),
        Some(&Json::String(remote_revision.clone())),
        "the first merge Save is guarded by the real remote revision"
    );
    assert_eq!(p.engine.state(ROOT, "saveError"), Some(Value::None));
    assert_eq!(
        p.engine.state(ROOT, "savedDocument"),
        p.engine.state(ROOT, "document"),
        "real Store Save acknowledges the current draft"
    );

    let saved_revision = cloud_field(&mut p, "revision");
    assert_ne!(saved_revision, remote_revision, "the accepted merge has its own durable revision");
    let saved_document = p.engine.state(ROOT, "savedDocument").unwrap();
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let snapshot = json::parse_bytes(&reply.body).unwrap();
    assert_eq!(snapshot.get("revision"), Some(&Json::String(saved_revision.clone())));
    let saved_files = desen_app_server::decode_files(snapshot.get("files").unwrap()).unwrap();

    // Recreate the editor from the real account route, not the old in-memory
    // document. The scratch backend and its authenticated account stay the same.
    let source = archive();
    let bindings = support::cloud::bindings(&source).unwrap();
    let cloud = p.cloud.take();
    drop(p);
    let mut reopened = Direct::launch_blank_at(
        source,
        Vec::new(),
        environment(),
        Some(bindings),
        cloud,
        Some(format!("/projects/{id}")),
    );
    reopened.settle();
    assert_eq!(cloud_field(&mut reopened, "revision"), saved_revision);
    assert!(
        reopened.engine.state(ROOT, "document").unwrap().same(&saved_document),
        "a fresh editor opens the entire durable merged document"
    );
    assert_eq!(reopened.engine.state(ROOT, "dirty"), Some(Value::Boolean(false)));
    let reply = reopened.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let snapshot = json::parse_bytes(&reply.body).unwrap();
    assert_eq!(
        desen_app_server::decode_files(snapshot.get("files").unwrap()).unwrap(),
        saved_files,
        "reopening the merged revision preserves every saved source byte"
    );
}
