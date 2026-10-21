//! Publish targets and outputs through the App's own Publish modal, with
//! the actual private backend through shell HTTP.

use super::*;
use desen_core::base::json::{self, Json};
use desen_core::value::Value;

const PROJECTS_ROOT: &str = "screens/projects.dsn#projects";

fn cloud_field(p: &mut Direct, field: &str) -> String {
    let Some(Value::Record(project)) = p.engine.state(ROOT, "cloud") else {
        panic!("an opened account project")
    };
    let Some(Value::Text(value)) = project.get(field) else { panic!("project field {field}") };
    value.to_string()
}

/// The targets the open Publish holds, by field.
fn chosen(p: &mut Direct) -> Vec<(&'static str, bool)> {
    let Some(Value::Record(targets)) = p.engine.state(ROOT, "publishTargets") else {
        panic!("Publish read its targets")
    };
    ["web", "macos_app", "macos_package", "ios"]
        .into_iter()
        .map(|field| (field, targets.get(field) == Some(&Value::Boolean(true))))
        .collect()
}

fn output(p: &Direct, target: &str) -> Option<u64> {
    p.engine.find(&control_identity(&format!("project-publish/.outputs/output{}", key(target))))
}

/// Whether the page state `name` holds nothing.
fn absent(p: &mut Direct, name: &str) -> bool {
    matches!(p.engine.state(ROOT, name), None | Some(Value::None))
}

/// Delivers held answers late, as a slow network does.
fn deliver(p: &mut Direct, bodies: Vec<MessageBody>) {
    assert!(!bodies.is_empty(), "something was held");
    for body in bodies {
        p.t += 1.0;
        p.engine.send(Message { t: p.t, body });
    }
    p.tick();
}

/// Opens the project's row and saves what opened, so the editor holds no
/// unsaved draft and Your projects stays enabled.
fn open_row(p: &mut Direct, id: &str) {
    let row = p
        .engine
        .find(&format!("{PROJECTS_ROOT}/list/project{}", key(id)))
        .expect("the visible owned project row");
    p.reveal_sidebar_control(row);
    p.press(row);
    assert_eq!(cloud_field(p, "id"), id);
    p.press(part(p, "sidebar/project-panel/storage-actions/save"));
    assert!(!absent(p, "cloud") && p.engine.state(ROOT, "dirty") == Some(Value::Boolean(false)));
}

#[test]
fn publish_targets_are_kept_with_the_project_and_outputs_are_the_publications_own() {
    let mut p = Direct::start();
    let id = cloud_field(&mut p, "id");
    p.press(part(&p, "sidebar/project-panel/publish"));
    assert_eq!(
        chosen(&mut p),
        [("web", true), ("macos_app", false), ("macos_package", false), ("ios", false)],
        "a project publishes for the web until its designer chooses"
    );
    p.press(part(&p, "project-publish/.targets/macos-package"));
    assert_eq!(chosen(&mut p)[2], ("macos_package", true));
    let kept = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}/targets"), Json::Null);
    assert_eq!(
        json::parse_bytes(&kept.body).unwrap(),
        json::parse(r#"{"web":true,"macos_app":false,"macos_package":true,"ios":false}"#).unwrap(),
        "the choice is the project's, kept by the service"
    );
    p.press(part(&p, "project-publish/.publish"));
    let Some(Value::Record(published)) = p.engine.state(ROOT, "published") else { panic!("a publication") };
    let Some(Value::Text(version)) = published.get("version") else { panic!("its version") };
    let version = version.to_string();
    assert!(output(&p, "macOS package").is_some(), "the package output of what was published");
    assert!(output(&p, "macOS app").is_none() && output(&p, "iOS app").is_none());
    // A target chosen after publishing is for the next publish: the shown outputs stay this publication's.
    p.press(part(&p, "project-publish/.targets/ios"));
    assert_eq!(chosen(&mut p)[3], ("ios", true));
    assert!(output(&p, "iOS app").is_none(), "the outputs are the publication's own");

    // The archive the native outputs are built from, saved with a second gesture.
    let download = part(&p, "project-publish/.outputs/download");
    p.press(download);
    assert!(p.cloud.as_ref().unwrap().downloads.is_empty(), "fetching it takes no save gesture");
    p.press(part(&p, "project-publish/.outputs/download"));
    let cloud = p.cloud.as_mut().unwrap();
    assert_eq!(cloud.downloads.len(), 1);
    let (name, bytes) = cloud.downloads[0].clone();
    assert_eq!(name, format!("desen-playground-{version}.dsnpkg"));
    let served = cloud.api(
        "GET",
        &format!("/app/v1/publications/desen/playground/{version}/archive-file"),
        Json::Null,
    );
    let served = json::parse_bytes(&served.body).unwrap();
    let Some(Json::String(data)) = served.get("content").and_then(|content| content.get("data")) else {
        panic!("the served archive")
    };
    assert_eq!(bytes, desen_core::base::base64::decode(data).unwrap(), "the real published archive");

    // A fresh session reads the kept choice.
    let source = archive();
    let bindings = support::cloud::bindings(&source);
    let mut fresh =
        Direct::launch_blank_with_cloud(source, Vec::new(), environment(), bindings, p.cloud.take());
    fresh.press(fresh.named_control("button", "Refresh"));
    open_row(&mut fresh, &id);
    fresh.press(part(&fresh, "sidebar/project-panel/publish"));
    assert_eq!(
        chosen(&mut fresh),
        [("web", true), ("macos_app", false), ("macos_package", true), ("ios", true)]
    );
}

#[test]
fn a_late_publish_answer_never_reaches_the_project_started_or_opened_since() {
    use desen_core::base::archive::{Archive, Entry};
    // A's targets answer after New project started another project in the same editor.
    let mut p = Direct::start();
    let a = cloud_field(&mut p, "id");
    p.cloud.as_mut().unwrap().hold = vec!["/targets".into(), "/app/v1/projects".into()];
    p.press(part(&p, "sidebar/project-panel/publish"));
    assert!(absent(&mut p, "publishTargets"), "the answer is held");
    p.new_project("test/started-since");
    assert!(absent(&mut p, "cloud"), "the editor holds the new project, not yet created");
    let late = p.cloud.as_mut().unwrap().release_ending("/targets");
    deliver(&mut p, late);
    assert!(absent(&mut p, "publishTargets"), "A's targets never become the new project's");
    let created = p.cloud.as_mut().unwrap().release();
    deliver(&mut p, created);
    let b = cloud_field(&mut p, "id");
    assert_ne!(a, b);
    assert!(absent(&mut p, "publishTargets"));

    // B's archive answers after Open project read another folder into the same editor.
    p.cloud.as_mut().unwrap().hold.clear();
    p.press(part(&p, "sidebar/project-panel/publish"));
    p.press(part(&p, "project-publish/.publish"));
    assert!(matches!(p.engine.state(ROOT, "published"), Some(Value::Record(_))));
    p.cloud.as_mut().unwrap().hold = vec!["/archive-file".into(), "/app/v1/projects".into()];
    p.press(part(&p, "project-publish/.outputs/download"));
    assert!(absent(&mut p, "archiveFile"), "the answer is held");
    let open = part(&p, "sidebar/project-panel/open");
    p.reveal_sidebar_control(open);
    let (x, y) = p.center(open);
    let mut out = p.click(x, y);
    out.requests.extend(p.tick().requests);
    let request = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { id, operation: desen_frame::StoreOperation::Open, .. } => Some(*id),
            _ => None,
        })
        .expect("the normal folder picker request");
    let imported = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/opened-since\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"
                .to_vec(),
        },
        Entry { path: "pages/page-1.dsn".into(), bytes: b"page page-1\n".to_vec() },
    ])
    .unwrap()
    .to_bytes();
    p.t += 1.0;
    p.engine
        .send(Message { t: p.t, body: MessageBody::Data(support::project::open_reply(request, &imported)) });
    p.tick();
    assert!(absent(&mut p, "published"), "the opened folder replaced B in the editor");
    let late = p.cloud.as_mut().unwrap().release_ending("/archive-file");
    deliver(&mut p, late);
    assert!(absent(&mut p, "archiveFile"), "B's archive never becomes the opened project's to save");
    let imported = p.cloud.as_mut().unwrap().release();
    deliver(&mut p, imported);
    assert_eq!(cloud_field(&mut p, "name"), "test/opened-since");
    assert!(absent(&mut p, "archiveFile") && absent(&mut p, "published"));
    assert!(p.cloud.as_ref().unwrap().downloads.is_empty());
}
