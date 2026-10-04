//! Playground version 2 stage A2 (app/docs/version-2.md): the binding adapter against the Tasks
//! trial's answer key and its two `bindings.json` files. Both files pass
//! the deploy check, build the same requests, and turn their backends'
//! different answers into the same values: only `bindings.json` changes
//! when the backend does. The answers are the local API's
//! (`trials/tasks/api/server.py`), written out here, so no network is used.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::rc::Rc;

use desen_core::binding::{Adapter, Failure, HttpRequest, Method, SHAPE, Unbound, deploy_check};
use desen_core::syntax::document::Package;
use desen_core::syntax::parse_package;
use desen_core::value::{Record, Value};

fn tasks_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks")
}

fn answer_key() -> Package {
    let root = tasks_dir().join("tasks.desen");
    let mut files = Vec::new();
    for path in ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"] {
        files.push((path.to_string(), std::fs::read(root.join(path)).unwrap()));
    }
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

fn bindings(name: &str) -> Vec<u8> {
    std::fs::read(tasks_dir().join(name)).unwrap()
}

/// The main backend's file and the swap test's.
const FILES: [&str; 2] = ["bindings.json", "bindings-alt.json"];

fn adapter(name: &str) -> Adapter {
    Adapter::new(&answer_key(), Some(&bindings(name)))
}

fn task(id: &str, title: &str) -> Value {
    let mut record = Record::new();
    record.insert("id".into(), Value::text(id));
    record.insert("title".into(), Value::text(title));
    Value::record(record)
}

fn create(adapter: &Adapter, title: &str) -> HttpRequest {
    adapter.request("createTask", &[(Rc::from("title"), Value::text(title))]).unwrap()
}

#[test]
fn both_files_pass_the_deploy_check_and_bind_every_member() {
    for name in FILES {
        let diagnostics = deploy_check(&bindings(name), &answer_key());
        assert!(diagnostics.is_empty(), "{name}: {diagnostics:#?}");
        let adapter = adapter(name);
        for member in ["tasks", "createTask"] {
            assert_eq!(adapter.unbound(member), None, "{name}: {member}");
        }
        assert_eq!(adapter.refreshes("createTask"), [Rc::from("tasks")], "{name}");
        assert!(adapter.refreshes("tasks").is_empty());
    }
}

/// The design names no URL, method or status: the requests come from
/// `bindings.json` only, and both backends take the same ones.
#[test]
fn both_files_build_the_same_requests() {
    for name in FILES {
        let adapter = adapter(name);
        let list = adapter.request("tasks", &[]).unwrap();
        assert_eq!(
            (list.method, list.url.as_str()),
            (Method::Get, "http://127.0.0.1:8787/api/tasks"),
            "{name}"
        );
        assert_eq!(list.headers, [("Accept".to_string(), "application/json".to_string())]);
        assert_eq!(list.body, None);
        assert_eq!((list.timeout, list.cookies, list.credentials.is_empty()), (30_000, false, true));

        let add = create(&adapter, "Buy milk");
        assert_eq!((add.method, add.url.as_str()), (Method::Post, "http://127.0.0.1:8787/api/tasks"));
        assert_eq!(add.body.as_deref(), Some(&br#"{"title":"Buy milk"}"#[..]));
        let names: Vec<&str> = add.headers.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Accept", "Content-Type"]);
        assert_eq!(add.headers[1].1, "application/json");
        // A title is text in the body, never part of the URL.
        assert_eq!(create(&adapter, "../x?y=1").url, "http://127.0.0.1:8787/api/tasks");
        assert_eq!(
            create(&adapter, "\"quoted\" é").body.as_deref(),
            Some("{\"title\":\"\\\"quoted\\\" é\"}".as_bytes())
        );
    }
}

/// The main backend wraps the list in `{data: …}`, the other does not;
/// `"result": "/data"` makes the values the same. Extra fields such as
/// `created_at` are ignored.
#[test]
fn both_backends_give_the_same_list() {
    let main = adapter("bindings.json");
    let alt = adapter("bindings-alt.json");
    let tasks = br#"[{"id": "1", "title": "Buy milk", "created_at": "2026-09-27T10:00:00.000Z"}, {"id": "2", "title": "Call Ada", "created_at": "2026-09-27T10:01:00.000Z"}]"#;
    let wrapped = [&br#"{"data": "#[..], tasks, b"}"].concat();
    let expected = Value::list(vec![task("1", "Buy milk"), task("2", "Call Ada")]);
    assert_eq!(main.respond("tasks", 200, &wrapped).unwrap(), expected);
    assert_eq!(alt.respond("tasks", 200, tasks).unwrap(), expected);
    let empty = Value::list(Vec::new());
    assert_eq!(main.respond("tasks", 200, br#"{"data": []}"#).unwrap(), empty);
    assert_eq!(alt.respond("tasks", 200, b"[]").unwrap(), empty);
    // Each file read against the other backend's answer is a `shape` error.
    for failure in
        [main.respond("tasks", 200, tasks).unwrap_err(), alt.respond("tasks", 200, &wrapped).unwrap_err()]
    {
        assert_eq!(&*failure.kind, SHAPE);
        assert_eq!(failure.diagnostic.map(|d| d.code), Some("R7301"));
    }
}

fn kind_and_code(failure: &Failure) -> (&str, Option<u16>) {
    (&failure.kind, failure.code)
}

/// A duplicate title is 409 on one backend and 400 on the other; each
/// file maps its own status to `duplicate`, with the server's message.
#[test]
fn both_backends_map_a_duplicate_to_its_kind() {
    let message = br#"{"message": "A task with this title already exists."}"#;
    let main = adapter("bindings.json");
    let alt = adapter("bindings-alt.json");
    for (adapter, status) in [(&main, 409), (&alt, 400)] {
        let failure = adapter.respond("createTask", status, message).unwrap_err();
        assert_eq!(kind_and_code(&failure), ("duplicate", Some(status)));
        assert_eq!(failure.message, "A task with this title already exists.");
        assert_eq!(failure.diagnostic, None);
    }
    assert_eq!(kind_and_code(&main.respond("createTask", 400, message).unwrap_err()), ("unknown", Some(400)));
    assert_eq!(kind_and_code(&alt.respond("createTask", 409, message).unwrap_err()), ("unknown", Some(409)));
    let empty = main.respond("createTask", 422, br#"{"message": "The title is empty."}"#).unwrap_err();
    assert_eq!(
        (kind_and_code(&empty), empty.message.as_str()),
        (("unknown", Some(422)), "The title is empty.")
    );
    let down = main.respond("tasks", 500, br#"{"message": "The list is unavailable."}"#).unwrap_err();
    assert_eq!(kind_and_code(&down), ("unknown", Some(500)));
    // `createTask`'s result is `none`: a 201 body is not read.
    assert_eq!(main.respond("createTask", 201, br#"{"data": {"id": "3"}}"#).unwrap(), Value::None);
    assert_eq!(alt.respond("createTask", 201, br#"{"id": "3"}"#).unwrap(), Value::None);
}

/// A file for another package binds nothing (D4502; 09 §7.3 item 6): a
/// trial file can never drive the playground's package, nor the other way.
#[test]
fn a_file_for_another_package_binds_nothing() {
    let text = String::from_utf8(bindings("bindings.json"))
        .unwrap()
        .replace("desen/tasks-trial", "desen/playground");
    let codes: Vec<&str> = deploy_check(text.as_bytes(), &answer_key()).iter().map(|d| d.code).collect();
    assert_eq!(codes, ["D4502"]);
    let adapter = Adapter::new(&answer_key(), Some(text.as_bytes()));
    assert_eq!(adapter.unbound("tasks"), Some(Unbound::InvalidFile));
    let failure = adapter.request("tasks", &[]).unwrap_err();
    assert_eq!(failure.diagnostic.map(|d| d.code), Some("R7302"));
    assert_eq!(Adapter::new(&answer_key(), None).unbound("createTask"), Some(Unbound::NoFile));
}
