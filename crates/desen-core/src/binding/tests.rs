//! Binding adapter tests: table tests from the examples of spec 04
//! §10–§13, and the rules the adapter adds where the spec is silent.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use super::codec::{Codec, Renames, Unwritable};
use super::tree;
use super::*;
use crate::base::json::MAX_DEPTH;
use crate::check::PackageTypes;
use crate::diag::Diagnostic;
use crate::syntax::document::Package;
use crate::types::lower::{NameContext, lower_text};
use crate::value::{Color, Record, Value};

const MANIFEST: &str =
    "desen 1\n\npackage acme/mail\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: inbox\n";

/// The contract of 04 §8.1.
const MAIL_CONTRACT: &str = "type Attachment key id
  id: text
  name: text
  size: number

type Chunk
  text: text

type Thread key id
  id: text
  subject: text
  unread: boolean
  updatedAt: time

type User key id
  id: text
  name: text

data threads(folder: text): list<Thread>
  paginated: true

action archive(id: text): none

action login(email: text, password: text): User
  errors: [invalid-credentials]

action logout(): none

action summarize(threadId: text): stream<Chunk>
  errors: [rate-limited]

action upload(content: file): Attachment
  progress: true
";

/// A screen that uses every member of the mail contract.
const MAIL_SCREEN: &str = "thing inbox
  data.binding: { $threads = threads(folder: \"inbox\") }
  interaction.pointer.click: [
    invoke archive(id: \"t1\"),
    invoke login(email: \"a@b.c\", password: \"p\"),
    invoke logout(),
    invoke summarize(threadId: \"t1\"),
    invoke upload(content: event.file),
  ]
";

/// The `bindings.json` of 04 §11.
const MAIL_BINDINGS: &str = r#"{
  "desen": 1,
  "package": "acme/mail",
  "api": "https://api.acme.com/v1",
  "credentials": { "token": { "header": "Authorization", "format": "Bearer {value}", "persist": true } },
  "fields": { "Thread.updatedAt": "updated_at" },
  "data": {
    "threads": {
      "get": "/folders/{folder}/threads",
      "page": { "kind": "cursor", "param": "cursor", "items": "/items", "next": "/next" }
    }
  },
  "actions": {
    "archive": { "post": "/threads/{id}/archive", "refreshes": ["threads"] },
    "login": { "post": "/login", "result": "/user", "store": { "token": "/token" }, "errors": { "invalid-credentials": [401] } },
    "logout": { "post": "/logout", "clear": ["token"] },
    "summarize": { "post": "/threads/{threadId}/summary", "stream": "sse", "errors": { "rate-limited": [429] } },
    "upload": { "post": "/files", "body": "multipart" }
  }
}"#;

fn package_of(manifest: &str, contract: &str, screen: &str) -> Package {
    let files: Vec<(String, Vec<u8>)> =
        [("package.dsn", manifest), ("contract.dsn", contract), ("screens/inbox.dsn", screen)]
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect();
    let (package, diagnostics) = crate::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    package.unwrap()
}

fn mail() -> Package {
    package_of(MANIFEST, MAIL_CONTRACT, MAIL_SCREEN)
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    diagnostics.iter().map(|d| d.code).collect()
}

fn show(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|d| {
            let place = d.location.map_or(String::new(), |l| format!("{}:{}", l.line, l.column));
            format!("{} {place} {} {}", d.code, d.message, d.identity.clone().unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ---- The deploy check (04 §11, §13) -------------------------------------------------------

#[test]
fn the_spec_example_passes_the_deploy_check() {
    let diagnostics = deploy_check(MAIL_BINDINGS.as_bytes(), &mail());
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
    let media =
        "\"media\": [\"https://cdn.acme.com\", \"https://img.acme.com:8443/\", \"http://localhost:3000\"],";
    let with_media = MAIL_BINDINGS.replacen("\"desen\": 1,", &format!("\"desen\": 1, {media}"), 1);
    let diagnostics = deploy_check(with_media.as_bytes(), &mail());
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
}

/// Each change to the example breaks one rule, and the check names it.
#[test]
fn every_deploy_code_is_caught() {
    let cases: &[(&str, &str, &str)] = &[
        ("\"desen\": 1", "\"desen\": 2", "D4501"),
        ("\"desen\": 1,", "", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"desen\": 1", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"extra\": true", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"cookies\": \"yes\"", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"timeout\": 0", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"media\": [\"cdn.acme.com\"]", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"media\": [\"https://cdn.acme.com/images\"]", "D4501"),
        ("\"desen\": 1", "\"desen\": 1, \"headers\": { \"X Bad\": \"1\" }", "D4501"),
        ("https://api.acme.com/v1\"", "https://api.acme.com/v1?key=1\"", "D4501"),
        ("https://api.acme.com/v1\"", "https://user@api.acme.com/v1\"", "D4501"),
        ("\"Thread.updatedAt\"", "\"updatedAt\"", "D4501"),
        ("\"archive\": { \"post\"", "\"archive\": { \"get\": \"/x\", \"post\"", "D4501"),
        ("\"archive\": { \"post\"", "\"archive\": { \"verb\": \"x\", \"post\"", "D4501"),
        ("\"post\": \"/login\"", "\"post\": \"login\"", "D4501"),
        ("/threads/{id}/archive", "/threads#x/{id}/archive", "D4501"),
        ("\"post\": \"/login\"", "\"post\": \"/log in\"", "D4501"),
        ("https://api.acme.com/v1\"", "https://api.acme.com/v 1\"", "D4501"),
        ("\"post\": \"/login\"", "\"post\": \"/login/{\"", "D4501"),
        ("\"body\": \"multipart\"", "\"body\": \"xml\"", "D4501"),
        ("\"errors\": { \"rate-limited\": [429] }", "\"errors\": { \"rate-limited\": [\"429\"] }", "D4501"),
        ("{ \"post\": \"/logout\"", "{ \"post\": \"/logout\", \"refreshes\": 1", "D4501"),
        ("\"get\": \"/folders", "\"refreshes\": [], \"get\": \"/folders", "D4501"),
        ("\"multipart\" }\n  }\n}", "\"multipart\" }\n  }\n", "D4501"),
        ("acme/mail", "acme/chat", "D4502"),
        ("\"post\": \"/logout\"", "\"post\": \"\"", "D4503"),
        ("\"invalid-credentials\": [401]", "\"invalid-credentials\": []", "D4503"),
        ("\"param\": \"cursor\"", "\"param\": \"\"", "D4503"),
        ("\"archive\": { \"post\": \"/threads/{id}/archive\", \"refreshes\": [\"threads\"] },", "", "D4503"),
        (
            "\"threads\": {",
            "\"archive\": { \"post\": \"/threads/{id}/archive\" },\n    \"threads\": {",
            "D4504",
        ),
        ("/threads/{id}/archive", "/threads/{ident}/archive", "D4505"),
        ("\"post\": \"/login\"", "\"post\": \"/login\", \"params\": { \"email\": \"path\" }", "D4505"),
        ("\"post\": \"/login\"", "\"post\": \"/login\", \"params\": { \"mail\": \"query\" }", "D4505"),
        ("\"post\": \"/login\"", "\"post\": \"/login\", \"params\": { \"email\": \"cookie\" }", "D4505"),
        (
            "\"post\": \"/login\"",
            "\"post\": \"/login\", \"params\": { \"email\": \"header:Accept\" }",
            "D4505",
        ),
        ("\"post\": \"/login\"", "\"post\": \"/login\", \"params\": { \"email\": \"root\" }", "D4505"),
        (
            "\"get\": \"/folders/{folder}/threads\"",
            "\"get\": \"/folders/{folder}/threads\", \"params\": { \"folder\": \"query\" }",
            "D4505",
        ),
        ("\"post\": \"/login\"", "\"post\": \"https://{email}.acme.com/login\"", "D4505"),
        ("\"desen\": 1", "\"desen\": 1, \"headers\": { \"content-type\": \"text/plain\" }", "D4505"),
        (", \"stream\": \"sse\"", "", "D4506"),
        ("{ \"post\": \"/logout\"", "{ \"stream\": \"sse\", \"post\": \"/logout\"", "D4506"),
        (
            "\"post\": \"/threads/{threadId}/summary\", \"stream\": \"sse\"",
            "\"post\": \"/threads/{threadId}/summary\", \"stream\": \"websocket\"",
            "D4506",
        ),
        (
            ",\n      \"page\": { \"kind\": \"cursor\", \"param\": \"cursor\", \"items\": \"/items\", \"next\": \"/next\" }",
            "",
            "D4507",
        ),
        (
            "\"get\": \"/folders/{folder}/threads\"",
            "\"get\": \"/folders/{folder}/threads\", \"result\": \"/items\"",
            "D4507",
        ),
        ("\"kind\": \"cursor\"", "\"kind\": \"offset\"", "D4507"),
        (
            "{ \"post\": \"/logout\"",
            "{ \"page\": { \"kind\": \"page\", \"param\": \"p\", \"size\": 10 }, \"post\": \"/logout\"",
            "D4507",
        ),
        ("\"post\": \"/files\"", "\"delete\": \"/files\"", "D4508"),
        ("\"invalid-credentials\": [401]", "\"invalid-credentials\": [401], \"other\": [402]", "D4509"),
        ("\"invalid-credentials\": [401]", "\"invalid-credentials\": [401, 401]", "D4509"),
        ("\"invalid-credentials\": [401]", "\"invalid-credentials\": [99]", "D4509"),
        ("\"invalid-credentials\": [401]", "\"invalid-credentials\": [401.5]", "D4509"),
        (", \"errors\": { \"invalid-credentials\": [401] }", "", "D4509"),
        ("\"refreshes\": [\"threads\"]", "\"refreshes\": [\"logout\"]", "D4510"),
        ("\"store\": { \"token\"", "\"store\": { \"tokn\"", "D4511"),
        ("\"clear\": [\"token\"]", "\"clear\": [\"tokn\"]", "D4511"),
        ("\"Bearer {value}\"", "\"Bearer\"", "D4511"),
        ("\"post\": \"/logout\"", "\"post\": \"http://acme.com/logout\"", "D4512"),
        ("https://api.acme.com/v1\"", "http://api.acme.com/v1\"", "D4512"),
        ("\"desen\": 1", "\"desen\": 1, \"media\": [\"http://cdn.acme.com\"]", "D4512"),
        ("\"result\": \"/user\"", "\"result\": \"user\"", "D4513"),
        ("\"items\": \"/items\"", "\"items\": \"items\"", "D4513"),
        ("\"store\": { \"token\": \"/token\" }", "\"store\": { \"token\": \"/a~2\" }", "D4513"),
    ];
    let package = mail();
    for (from, to, code) in cases {
        assert!(MAIL_BINDINGS.contains(from), "{from}");
        let broken = MAIL_BINDINGS.replacen(from, to, 1);
        let diagnostics = deploy_check(broken.as_bytes(), &package);
        assert!(codes(&diagnostics).contains(code), "{to}: expected {code}, got:\n{}", show(&diagnostics));
        assert!(diagnostics.iter().all(|d| d.file == "bindings.json"));
    }
}

/// A broken credential slot is reported at the slot, not again at each
/// `store` and `clear` that names it (10 §2.5 item 4).
#[test]
fn a_broken_slot_is_reported_once() {
    let text = MAIL_BINDINGS.replacen("\"Bearer {value}\"", "\"Bearer\"", 1);
    let diagnostics = deploy_check(text.as_bytes(), &mail());
    assert_eq!(codes(&diagnostics), ["D4511"], "{}", show(&diagnostics));
    let moved =
        MAIL_BINDINGS.replacen("\"threads\": {", "\"login\": { \"post\": \"/x\" },\n    \"threads\": {", 1);
    let diagnostics = deploy_check(moved.as_bytes(), &mail());
    assert_eq!(codes(&diagnostics), ["D4504"], "{}", show(&diagnostics));
    assert_eq!(
        diagnostics[0].message,
        "`login` is an `action` member, so its entry is in `actions`, not `data`."
    );
}

/// An empty pointer is no gap: `""` shows the whole body (04 §11.2, §12.4
/// item 5), so `result`, `page.items`, `page.next` and a `store` pointer may
/// be empty (04 §13 item 3).
#[test]
fn empty_pointers_are_not_gaps() {
    let text = MAIL_BINDINGS
        .replacen("\"result\": \"/user\"", "\"result\": \"\"", 1)
        .replacen("\"items\": \"/items\"", "\"items\": \"\"", 1)
        .replacen("\"next\": \"/next\"", "\"next\": \"\"", 1)
        .replacen("\"token\": \"/token\"", "\"token\": \"\"", 1);
    for pointer in ["\"result\": \"\"", "\"items\": \"\"", "\"next\": \"\"", "\"token\": \"\""] {
        assert!(text.contains(pointer), "{pointer}");
    }
    let diagnostics = deploy_check(text.as_bytes(), &mail());
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
}

/// A WebSocket handshake carries no custom header (04 §12.3 item 3).
#[test]
fn a_websocket_handshake_has_no_headers() {
    let from = "\"post\": \"/threads/{threadId}/summary\", \"stream\": \"sse\"";
    let to =
        "\"get\": \"/summary\", \"stream\": \"websocket\", \"params\": { \"threadId\": \"header:X-Thread\" }";
    let diagnostics = deploy_check(MAIL_BINDINGS.replacen(from, to, 1).as_bytes(), &mail());
    let found: Vec<(&str, &str)> = diagnostics.iter().map(|d| (d.code, d.message.as_str())).collect();
    assert_eq!(found, [("D4505", "A `websocket` handshake carries no `header:` parameter.")]);
    let query = to.replace("header:X-Thread", "query");
    assert!(deploy_check(MAIL_BINDINGS.replacen(from, &query, 1).as_bytes(), &mail()).is_empty());
}

/// Placements see through names (05 §3.3 item 4): a name for an optional
/// list of texts goes in the query, and a name for an optional record goes
/// neither in the query nor in a header (04 §12.1 items 3 and 7). The
/// query takes a scalar or a list of scalars, so no list of lists either.
#[test]
fn placements_see_through_names_to_optional_types() {
    let contract = "type Tags = list<text>?\n\ntype Filter = { field: text }?\n\n\
                    data search(tags: Tags, filters: list<Filter>, filter: Filter, groups: list<list<text>>): list<text>\n";
    let screen = "thing inbox\n  data.binding: { $found = search() }\n";
    let package = package_of(TASKS_MANIFEST, contract, screen);
    let text = r#"{ "desen": 1, "package": "acme/tasks", "api": "https://a.com",
        "data": { "search": { "get": "/search", "params": { "filter": "header:X-Filter" } } } }"#;
    let diagnostics = deploy_check(text.as_bytes(), &package);
    let found: Vec<(&str, &str)> = diagnostics.iter().map(|d| (d.code, d.message.as_str())).collect();
    assert_eq!(
        found,
        [
            ("D4505", "`filters` is a `list<Filter>`; the query takes a scalar or a list of scalars."),
            ("D4505", "`groups` is a `list<list<text>>`; the query takes a scalar or a list of scalars."),
            ("D4505", "`filter` is a `Filter`; a header takes no list, record or map."),
        ],
        "{}",
        show(&diagnostics)
    );
}

/// 04 §13 item 4: unused entries and names outside the contract are not
/// checked, but the file's format is.
#[test]
fn only_used_entries_are_checked() {
    let screen = "thing inbox\n  interaction.pointer.click: invoke logout()\n";
    let package = package_of(MANIFEST, MAIL_CONTRACT, screen);
    let text = r#"{ "desen": 1, "package": "acme/mail", "api": "https://api.acme.com",
        "data": { "threads": { "get": "" }, "drafts": { "get": "http://example.com" } },
        "actions": { "logout": { "post": "/logout" } } }"#;
    assert_eq!(codes(&deploy_check(text.as_bytes(), &package)), Vec::<&str>::new());
    let format = text.replace("\"drafts\": { \"get\"", "\"drafts\": { \"verb\"");
    assert_eq!(codes(&deploy_check(format.as_bytes(), &package)), ["D4501", "D4501"]);
}

#[test]
fn a_missing_entry_names_its_member() {
    let text =
        MAIL_BINDINGS.replacen("\"logout\": { \"post\": \"/logout\", \"clear\": [\"token\"] },", "", 1);
    let diagnostics = deploy_check(text.as_bytes(), &mail());
    assert_eq!(codes(&diagnostics), ["D4503"], "{}", show(&diagnostics));
    let d = &diagnostics[0];
    assert_eq!(d.identity.as_deref(), Some("contract.dsn#action:logout"));
    assert_eq!(d.location, None);
    assert_eq!(d.message, "`logout` has no entry in `actions`.");
}

/// Deploy check diagnostics are located in the file's text (10 §2.2).
#[test]
fn deploy_diagnostics_are_located_in_the_file() {
    let text = MAIL_BINDINGS.replacen("acme/mail", "acme/chat", 1);
    let diagnostics = deploy_check(text.as_bytes(), &mail());
    let d = diagnostics.iter().find(|d| d.code == "D4502").unwrap();
    let location = d.location.unwrap();
    assert_eq!((location.line, location.column, location.end_line, location.end_column), (3, 14, 3, 25));
    assert_eq!(d.identity, None);
    let not_json = deploy_check(b"{\n  \"desen\": 1,\n}", &mail());
    assert_eq!(codes(&not_json), ["D4501"]);
    assert_eq!(not_json[0].location.map(|l| (l.line, l.column)), Some((3, 1)));
    let not_utf8 = deploy_check(b"{\"desen\": \xff}", &mail());
    assert_eq!(codes(&not_utf8), ["D4501"]);
    assert_eq!(not_utf8[0].location.map(|l| (l.line, l.column)), Some((1, 11)));
}

/// A file that is not an object has no entries: a missing entry would only
/// repeat its D4501 (10 §2.5 item 4).
#[test]
fn a_broken_file_reports_only_its_format() {
    for text in ["[]", "{", "", "null"] {
        let diagnostics = deploy_check(text.as_bytes(), &mail());
        assert_eq!(codes(&diagnostics), ["D4501"], "{text}: {}", show(&diagnostics));
    }
}

// ---- Binding and requests (04 §12.1) ---------------------------------------------------------

const TASKS_MANIFEST: &str =
    "desen 1\n\npackage acme/tasks\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: inbox\n";

const TASKS_CONTRACT: &str = "type Draft
  title: text
  due: time?
  tags: list<text>

type Task key id
  id: text
  title: text
  done: boolean

data task(id: text): Task?

data tasks(folder: text, done: boolean?, tags: list<text>, limit: number?): list<Task>

action createTask(title: text, note: text?, draft: Draft, meta: { source: text }, token: text?): Task
  errors: [duplicate]

action replace(id: text, task: Task): none
";

const TASKS_BINDINGS: &str = r#"{
  "desen": 1,
  "package": "acme/tasks",
  "api": "https://api.acme.com/v1/",
  "headers": { "X-App": "tasks" },
  "credentials": { "token": { "header": "Authorization", "format": "Bearer {value}" } },
  "cookies": true,
  "timeout": 5000,
  "fields": { "Task.done": "is_done", "Draft.due": "due_at" },
  "data": {
    "task": { "get": "/tasks/{id}", "result": "/data" },
    "tasks": { "get": "/folders/{folder}/tasks", "params": { "limit": "query" } }
  },
  "actions": {
    "createTask": {
      "post": "/tasks",
      "params": { "token": "header:X-Token" },
      "fields": { "meta.source": "src", "Task.done": "finished" },
      "errors": { "duplicate": [409] },
      "refreshes": ["tasks"]
    },
    "replace": { "put": "https://api.acme.com/v1/tasks/{id}", "params": { "task": "root" } }
  }
}"#;

fn tasks_adapter() -> Adapter {
    let package = package_of(TASKS_MANIFEST, TASKS_CONTRACT, "thing inbox\n");
    Adapter::new(&package, Some(TASKS_BINDINGS.as_bytes()))
}

fn args(pairs: &[(&str, Value)]) -> Vec<(Rc<str>, Value)> {
    pairs.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect()
}

fn text(s: &str) -> Value {
    Value::text(s)
}

fn record(pairs: &[(&str, Value)]) -> Value {
    Value::record(pairs.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect::<Record>())
}

fn body_text(request: &HttpRequest) -> String {
    String::from_utf8(request.body.clone().unwrap()).unwrap()
}

fn header_names(request: &HttpRequest) -> Vec<&str> {
    request.headers.iter().map(|(name, _)| name.as_str()).collect()
}

#[test]
fn every_member_of_the_tasks_file_is_bound() {
    let adapter = tasks_adapter();
    for member in ["task", "tasks", "createTask", "replace"] {
        assert_eq!(adapter.unbound(member), None, "{member}");
    }
    assert_eq!(adapter.refreshes("createTask"), [Rc::from("tasks")]);
    assert!(adapter.refreshes("replace").is_empty());
    assert_eq!(adapter.unbound("nothing"), Some(Unbound::NoEntry));
    // A member named twice in `refreshes` reloads once.
    let package = package_of(TASKS_MANIFEST, TASKS_CONTRACT, "thing inbox\n");
    let twice = TASKS_BINDINGS.replacen(
        "\"refreshes\": [\"tasks\"]",
        "\"refreshes\": [\"tasks\", \"task\", \"tasks\"]",
        1,
    );
    let adapter = Adapter::new(&package, Some(twice.as_bytes()));
    assert_eq!(adapter.refreshes("createTask"), [Rc::from("tasks"), Rc::from("task")]);
}

/// GET parameters go to the query, a list repeats its key, `none` is not
/// written (04 §12.1 items 2–3).
#[test]
fn a_get_places_parameters_in_the_path_and_the_query() {
    let adapter = tasks_adapter();
    let request = adapter
        .request(
            "tasks",
            &args(&[
                ("folder", text("inbox")),
                ("done", Value::Boolean(true)),
                ("tags", Value::list(vec![text("a"), text("b c")])),
                ("limit", Value::None),
            ]),
        )
        .unwrap();
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.url, "https://api.acme.com/v1/folders/inbox/tasks?done=true&tags=a&tags=b%20c");
    assert_eq!(request.body, None);
    assert_eq!(header_names(&request), ["X-App", "Accept"]);
    assert_eq!(request.headers[1].1, "application/json");
    assert!(request.cookies);
    assert_eq!(request.timeout, 5000);
    assert_eq!(
        request.credentials,
        [CredentialHeader {
            slot: "token".into(),
            header: "Authorization".into(),
            format: "Bearer {value}".into()
        }]
    );
    let limited = adapter
        .request(
            "tasks",
            &args(&[("folder", text("a")), ("tags", Value::list(vec![])), ("limit", Value::Number(20.0))]),
        )
        .unwrap();
    assert_eq!(limited.url, "https://api.acme.com/v1/folders/a/tasks?limit=20");
}

/// An argument is percent-encoded, so `../` or `?` in it can never change
/// the path or the query; a segment that would come out empty, `.` or
/// `..` fails with `shape` (R7301).
#[test]
fn arguments_never_change_the_path_or_the_query() {
    let adapter = tasks_adapter();
    let url = |id: &str| adapter.request("task", &args(&[("id", text(id))])).map(|r| r.url);
    assert_eq!(
        url("../../admin?all=1#x").unwrap(),
        "https://api.acme.com/v1/tasks/..%2F..%2Fadmin%3Fall%3D1%23x"
    );
    assert_eq!(url("a/b").unwrap(), "https://api.acme.com/v1/tasks/a%2Fb");
    assert_eq!(url("é 1").unwrap(), "https://api.acme.com/v1/tasks/%C3%A9%201");
    for id in ["..", ".", ""] {
        let failure = adapter.request("task", &args(&[("id", text(id))])).unwrap_err();
        assert_eq!(&*failure.kind, SHAPE, "{id:?}");
        assert_eq!(failure.diagnostic.as_ref().map(|d| d.code), Some("R7301"));
    }
    let query = adapter
        .request("tasks", &args(&[("folder", text("f")), ("tags", Value::list(vec![text("x&tags=y")]))]))
        .unwrap();
    assert_eq!(query.url, "https://api.acme.com/v1/folders/f/tasks?tags=x%26tags%3Dy");
}

/// A POST sends its body parameters as a JSON object in parameter order,
/// renamed by `fields`; a `header:` parameter becomes a header after the
/// static ones (04 §10, §11.3, §12.1).
#[test]
fn a_post_sends_a_json_body_and_headers() {
    let adapter = tasks_adapter();
    let draft = record(&[
        ("title", text("Draft")),
        ("due", Value::Time(1_767_225_600_000.0)),
        ("tags", Value::list(vec![text("home")])),
    ]);
    let request = adapter
        .request(
            "createTask",
            &args(&[
                ("title", text("Buy milk")),
                ("note", Value::None),
                ("draft", draft),
                ("meta", record(&[("source", text("web"))])),
                ("token", text("abc")),
            ]),
        )
        .unwrap();
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.url, "https://api.acme.com/v1/tasks");
    assert_eq!(
        body_text(&request),
        r#"{"title":"Buy milk","draft":{"title":"Draft","due_at":"2026-01-01T00:00:00.000Z","tags":["home"]},"meta":{"src":"web"}}"#
    );
    assert_eq!(header_names(&request), ["X-App", "X-Token", "Accept", "Content-Type"]);
    assert_eq!(request.headers[1].1, "abc");
    assert_eq!(request.headers[3].1, "application/json");
    let without_token = adapter
        .request(
            "createTask",
            &args(&[
                ("title", text("t")),
                ("draft", record(&[("title", text("d")), ("tags", Value::list(vec![]))])),
                ("meta", record(&[("source", text("s"))])),
            ]),
        )
        .unwrap();
    assert_eq!(header_names(&without_token), ["X-App", "Accept", "Content-Type"]);
    assert_eq!(
        body_text(&without_token),
        r#"{"title":"t","draft":{"title":"d","tags":[]},"meta":{"src":"s"}}"#
    );
}

/// A `root` parameter is the whole body; an entry's `fields` wins over the
/// global ones (04 §11.3 item 3).
#[test]
fn a_root_parameter_is_the_whole_body() {
    let adapter = tasks_adapter();
    let task = record(&[("id", text("1")), ("title", text("t")), ("done", Value::Boolean(false))]);
    let request = adapter.request("replace", &args(&[("id", text("1")), ("task", task)])).unwrap();
    assert_eq!(request.method, Method::Put);
    assert_eq!(request.url, "https://api.acme.com/v1/tasks/1");
    assert_eq!(body_text(&request), r#"{"id":"1","title":"t","is_done":false}"#);
}

/// A request with a body parameter sends a body, `{}` when every body
/// argument is `none`; a `none` root argument sends none (04 §12.1 items
/// 4 and 5).
#[test]
fn body_parameters_always_send_a_body() {
    let package = package_of(TASKS_MANIFEST, "action ping(note: text?): none\n", "thing inbox\n");
    let adapter = |entry: &str| {
        let text = format!(
            r#"{{ "desen": 1, "package": "acme/tasks", "api": "https://a.com", "actions": {{ "ping": {entry} }} }}"#
        );
        Adapter::new(&package, Some(text.as_bytes()))
    };
    let body = adapter(r#"{ "post": "/ping" }"#);
    let empty = body.request("ping", &[]).unwrap();
    assert_eq!(body_text(&empty), "{}");
    assert_eq!(header_names(&empty), ["Accept", "Content-Type"]);
    let note = body.request("ping", &args(&[("note", text("hi"))])).unwrap();
    assert_eq!(body_text(&note), r#"{"note":"hi"}"#);
    let root = adapter(r#"{ "post": "/ping", "params": { "note": "root" } }"#);
    let request = root.request("ping", &[]).unwrap();
    assert_eq!(request.body, None);
    assert_eq!(header_names(&request), ["Accept"]);
}

#[test]
fn arguments_that_do_not_match_fail_with_shape() {
    let adapter = tasks_adapter();
    for arguments in
        [args(&[("id", Value::Number(1.0))]), args(&[]), args(&[("id", Value::list(vec![text("a")]))])]
    {
        let failure = adapter.request("task", &arguments).unwrap_err();
        assert_eq!((&*failure.kind, failure.code), (SHAPE, None), "{arguments:?}");
        assert_eq!(failure.message, "The data does not match the contract.");
        assert_eq!(failure.diagnostic.unwrap().code, "R7301");
    }
    let missing_field = adapter
        .request("replace", &args(&[("id", text("1")), ("task", record(&[("id", text("1"))]))]))
        .unwrap_err();
    assert_eq!(&*missing_field.kind, SHAPE);
    let header = adapter
        .request(
            "createTask",
            &args(&[
                ("title", text("t")),
                ("draft", record(&[("title", text("d")), ("tags", Value::list(vec![]))])),
                ("meta", record(&[("source", text("s"))])),
                ("token", text("a\r\nX-Evil: 1")),
            ]),
        )
        .unwrap_err();
    assert_eq!(&*header.kind, SHAPE);
}

// ---- Responses (04 §12.2) --------------------------------------------------------------------

fn task_value(id: &str, title: &str, done: bool) -> Value {
    record(&[("id", text(id)), ("title", text(title)), ("done", Value::Boolean(done))])
}

#[test]
fn a_2xx_body_is_read_through_the_result_pointer() {
    let adapter = tasks_adapter();
    let body = br#"{"data": {"id": "1", "title": "t", "is_done": true, "extra": [1]}, "meta": 2}"#;
    assert_eq!(adapter.respond("task", 200, body).unwrap(), task_value("1", "t", true));
    assert_eq!(adapter.respond("task", 200, br#"{"data": null}"#).unwrap(), Value::None);
    let list =
        br#"[{"id": "1", "title": "a", "is_done": false}, {"id": "2", "title": "b", "is_done": true}]"#;
    assert_eq!(
        adapter.respond("tasks", 203, list).unwrap(),
        Value::list(vec![task_value("1", "a", false), task_value("2", "b", true)])
    );
    // A `none` result reads no body.
    assert_eq!(adapter.respond("replace", 204, b"").unwrap(), Value::None);
    assert_eq!(adapter.respond("replace", 200, b"not json").unwrap(), Value::None);
}

#[test]
fn a_2xx_body_that_does_not_match_is_shape() {
    let adapter = tasks_adapter();
    for (body, message) in [
        (
            &br#"{"meta": 1}"#[..],
            "The result of `task` does not match `Task?`: the body has no value at `/data`.",
        ),
        (
            br#"{"data": {"id": "1", "title": 2, "is_done": true}}"#,
            "The result of `task` does not match `Task?`: `/data/title` is not a `text`.",
        ),
        (
            br#"{"data": {"id": "1", "title": "t"}}"#,
            "The result of `task` does not match `Task?`: `/data` is not an object with the member `is_done`.",
        ),
        (
            b"<html>",
            "The result of `task` does not match `Task?`: the body is not JSON (unexpected character).",
        ),
    ] {
        let failure = adapter.respond("task", 200, body).unwrap_err();
        assert_eq!((&*failure.kind, failure.code), (SHAPE, None));
        let diagnostic = failure.diagnostic.unwrap();
        assert_eq!((diagnostic.code, diagnostic.message.as_str()), ("R7301", message));
    }
}

/// `errors` first, then 2xx, then `unknown` with the status as `code` and
/// the body's `message` or `error` as `message` (04 §8.4 items 4–5).
#[test]
fn error_statuses_map_to_error_kinds() {
    let adapter = tasks_adapter();
    let failure = adapter.respond("createTask", 409, br#"{"message": "Already on the list."}"#).unwrap_err();
    assert_eq!(
        (&*failure.kind, failure.message.as_str(), failure.code, failure.diagnostic),
        ("duplicate", "Already on the list.", Some(409), None)
    );
    let unknown = adapter.respond("createTask", 500, br#"{"error": "Boom"}"#).unwrap_err();
    assert_eq!((&*unknown.kind, unknown.message.as_str(), unknown.code), (UNKNOWN, "Boom", Some(500)));
    let plain = adapter.respond("createTask", 422, b"Unprocessable").unwrap_err();
    assert_eq!((&*plain.kind, plain.message.as_str(), plain.code), (UNKNOWN, "", Some(422)));
    let redirect = adapter.respond("task", 304, b"").unwrap_err();
    assert_eq!((&*redirect.kind, redirect.code), (UNKNOWN, Some(304)));
    let value = failure_value(&adapter.respond("createTask", 409, b"{}").unwrap_err());
    assert_eq!(
        value,
        record(&[
            ("kind", Value::symbol("duplicate")),
            ("message", text("")),
            ("code", Value::Number(409.0))
        ])
    );
}

fn failure_value(failure: &Failure) -> Value {
    failure.error_value()
}

/// A status in the `errors` map is an error even when it is 2xx (04 §12.2
/// item 1).
#[test]
fn the_errors_map_comes_before_2xx() {
    let package = package_of(TASKS_MANIFEST, TASKS_CONTRACT, "thing inbox\n");
    let text = TASKS_BINDINGS.replacen("\"duplicate\": [409]", "\"duplicate\": [200]", 1);
    let adapter = Adapter::new(&package, Some(text.as_bytes()));
    let failure =
        adapter.respond("createTask", 200, br#"{"id": "1", "title": "t", "finished": true}"#).unwrap_err();
    assert_eq!((&*failure.kind, failure.code), ("duplicate", Some(200)));
}

/// RESPONSE_SIZE: a larger response is `network` with R7303 (07 §16); a
/// response with no `head` is `network` too.
#[test]
fn responses_are_limited_to_sixteen_mebibytes() {
    let adapter = tasks_adapter();
    let mut response = ResponseBody::new();
    response.head(200);
    response.chunk(br#"{"data": null"#);
    response.chunk(b"}");
    assert_eq!(adapter.finish("task", &response).unwrap(), Value::None);
    let mut large = ResponseBody::new();
    large.head(200);
    let block = vec![b' '; 1 << 20];
    for _ in 0..16 {
        large.chunk(&block);
    }
    assert!(!large.too_large());
    large.chunk(b" ");
    assert!(large.too_large());
    assert!(large.bytes().is_empty());
    let failure = adapter.finish("task", &large).unwrap_err();
    assert_eq!(&*failure.kind, NETWORK);
    assert_eq!(failure.diagnostic.unwrap().code, "R7303");
    let headless = adapter.finish("task", &ResponseBody::new()).unwrap_err();
    assert_eq!((&*headless.kind, headless.diagnostic), (NETWORK, None));
    assert_eq!(
        Failure::network().message,
        "The request did not reach the server, or its answer did not arrive."
    );
}

/// VALUE_NESTING: a body nested deeper than 256 is `shape` (07 §16).
#[test]
fn deep_bodies_are_shape() {
    let package = package_of(TASKS_MANIFEST, "data deep(): any\n", "thing inbox\n");
    let text = r#"{ "desen": 1, "package": "acme/tasks", "api": "https://a.com", "data": { "deep": { "get": "/d" } } }"#;
    let adapter = Adapter::new(&package, Some(text.as_bytes()));
    let nested = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    assert!(adapter.respond("deep", 200, nested(256).as_bytes()).is_ok());
    let failure = adapter.respond("deep", 200, nested(257).as_bytes()).unwrap_err();
    assert_eq!(&*failure.kind, SHAPE);
    assert_eq!(failure.diagnostic.unwrap().code, "R7301");
}

// ---- Unbound members (R7302) -----------------------------------------------------------------

#[test]
fn members_without_a_usable_entry_are_unbound() {
    let package = mail();
    let failure = |adapter: &Adapter, member: &str| {
        let failure = adapter.request(member, &[]).unwrap_err();
        assert_eq!((&*failure.kind, failure.code), (UNBOUND, None));
        assert_eq!(failure.message, "The app has no binding for this member.");
        let diagnostic = failure.diagnostic.unwrap();
        assert_eq!(diagnostic.code, "R7302");
        diagnostic.message
    };
    let none = Adapter::new(&package, None);
    assert_eq!(none.unbound("logout"), Some(Unbound::NoFile));
    assert_eq!(failure(&none, "logout"), "`logout` has no binding: the app has no `bindings.json`.");

    // The native adapter now admits the full example, including page,
    // credential store/clear, stream and multipart bindings.
    let example = Adapter::new(&package, Some(MAIL_BINDINGS.as_bytes()));
    assert_eq!(example.unbound("archive"), None);
    assert_eq!(example.unbound("threads"), None);
    assert_eq!(example.unbound("login"), None);
    assert_eq!(example.unbound("logout"), None);
    assert_eq!(example.unbound("summarize"), None);
    assert_eq!(example.unbound("upload"), None);
    let absent =
        Adapter::new(&package, Some(br#"{"desen":1,"package":"acme/mail","api":"https://api.acme.com/v1"}"#));
    assert_eq!(absent.unbound("threads"), Some(Unbound::NoEntry));
    assert_eq!(failure(&absent, "threads"), "`threads` has no binding: `bindings.json` has no entry for it.");
    let archive = example.request("archive", &args(&[("id", text("t 1"))])).unwrap();
    assert_eq!(
        (archive.method, archive.url.as_str()),
        (Method::Post, "https://api.acme.com/v1/threads/t%201/archive")
    );
    assert_eq!(archive.body, None, "a request with no body parameter sends no body");
    assert_eq!(header_names(&archive), ["Accept"]);
    assert_eq!(example.refreshes("archive"), [Rc::from("threads")]);

    // An invalid file binds nothing (09 §7.3 item 6).
    let invalid = MAIL_BINDINGS.replacen("\"desen\": 1", "\"desen\": 1, \"extra\": 1", 1);
    let adapter = Adapter::new(&package, Some(invalid.as_bytes()));
    for member in ["archive", "logout"] {
        assert_eq!(adapter.unbound(member), Some(Unbound::InvalidFile));
    }
    assert_eq!(
        failure(&adapter, "archive"),
        "`archive` has no binding: `bindings.json` breaks its rules; the deploy check names them."
    );
    let wrong_package = MAIL_BINDINGS.replacen("acme/mail", "acme/other", 1);
    assert_eq!(
        Adapter::new(&package, Some(wrong_package.as_bytes())).unbound("archive"),
        Some(Unbound::InvalidFile)
    );

    // A missing or invalid entry unbinds its member only.
    let entry = MAIL_BINDINGS.replacen("/threads/{id}/archive", "/threads/{ident}/archive", 1);
    let adapter = Adapter::new(&package, Some(entry.as_bytes()));
    assert_eq!(adapter.unbound("archive"), Some(Unbound::InvalidEntry));
    assert_eq!(
        failure(&adapter, "archive"),
        "`archive` has no binding: its entry in `bindings.json` breaks its rules; the deploy check names them."
    );
    let missing = MAIL_BINDINGS.replacen(
        "\"archive\": { \"post\": \"/threads/{id}/archive\", \"refreshes\": [\"threads\"] },",
        "",
        1,
    );
    assert_eq!(Adapter::new(&package, Some(missing.as_bytes())).unbound("archive"), Some(Unbound::NoEntry));
    let file_type = MAIL_BINDINGS.replacen("\"body\": \"multipart\"", "\"body\": \"json\"", 1);
    assert_eq!(Adapter::new(&package, Some(file_type.as_bytes())).unbound("upload"), None);
}

// ---- Typed JSON (04 §10) ---------------------------------------------------------------------

fn ty(text: &str) -> crate::types::Type {
    lower_text(text, NameContext::Package).unwrap()
}

fn decode_with(types: &PackageTypes, json: &str, t: &str) -> Result<Value, String> {
    let codec = Codec { types, renames: Renames { entry: &[], global: &[] } };
    let node = tree::parse(json, MAX_DEPTH).unwrap();
    codec.decode(json, &node, &ty(t), Some("result")).map_err(|m| format!("{} {}", m.pointer(), m.expected))
}

fn decode(json: &str, t: &str) -> Result<Value, String> {
    decode_with(&PackageTypes::new(), json, t)
}

fn encode_with(types: &PackageTypes, value: &Value, t: &str) -> Result<String, Unwritable> {
    let codec = Codec { types, renames: Renames { entry: &[], global: &[] } };
    codec.encode(value, &ty(t), Some("p")).map(|json| json.to_text())
}

fn encode(value: &Value, t: &str) -> Result<String, Unwritable> {
    encode_with(&PackageTypes::new(), value, t)
}

/// The decoding column of 04 §10's table, row by row.
#[test]
fn decodes_each_type() {
    assert_eq!(decode("true", "boolean"), Ok(Value::Boolean(true)));
    assert_eq!(decode("-0", "number"), Ok(Value::Number(0.0)));
    assert_eq!(decode("1.5e3", "number"), Ok(Value::Number(1500.0)));
    assert_eq!(decode("9007199254740992", "number"), Ok(Value::Number(9_007_199_254_740_992.0)));
    assert!(decode("9007199254740993", "number").is_err());
    assert!(decode("-9007199254740993", "number").is_err());
    assert_eq!(decode("9007199254740993.0", "number"), Ok(Value::Number(9_007_199_254_740_992.0)));
    assert_eq!(decode("\"e\u{301}\"", "text"), Ok(text("é")));
    assert_eq!(decode("\"low\"", "low | high"), Ok(Value::symbol("low")));
    assert!(decode("\"mid\"", "low | high").is_err());
    assert_eq!(decode("\"any-name\"", "symbol"), Ok(Value::symbol("any-name")));
    assert!(decode("\"Upper\"", "symbol").is_err());
    assert!(decode("\"none\"", "symbol").is_err());
    assert_eq!(decode("\"a.b.c\"", "path"), Ok(Value::path("a.b.c")));
    assert!(decode("\"a\"", "path").is_err());
    assert_eq!(
        decode("[\"items\", 0]", "datapath"),
        Ok(Value::list(vec![text("items"), Value::Number(0.0)]))
    );
    assert_eq!(decode("[2.0, \"\"]", "datapath"), Ok(Value::list(vec![Value::Number(2.0), text("")])));
    assert_eq!(decode("[\"a\", -1.5]", "datapath"), Err("/1 a text or a non-negative integer".to_string()));
    for bad in ["[-1]", "[0.5]", "[true]", "[null]", "[[0]]", "{}"] {
        assert!(decode(bad, "datapath").is_err(), "{bad}");
    }
    assert_eq!(decode("[null]", "list<(text | number)?>"), Ok(Value::list(vec![Value::None])));
    assert_eq!(decode("null", "text?"), Ok(Value::None));
    assert_eq!(
        decode("[1, 2]", "list<number>"),
        Ok(Value::list(vec![Value::Number(1.0), Value::Number(2.0)]))
    );
    assert_eq!(
        decode("{\"b\": 1, \"a\": 2}", "map<number>").map(|v| map_keys(&v)),
        Ok(vec!["b".into(), "a".into()])
    );
    assert!(decode("{\"a\": 1, \"a\": 2}", "map<number>").is_err());
    assert_eq!(decode("\"2026-09-27T10:20:30.123456+03:00\"", "time"), Ok(Value::Time(1_790_493_630_123.0)));
    assert_eq!(decode("\"2026-09-27T07:20:30Z\"", "time"), Ok(Value::Time(1_790_493_630_000.0)));
    assert!(decode("\"2026-09-27\"", "time").is_err());
    assert!(decode("\"2026-09-27T07:20:30\"", "time").is_err());
    assert_eq!(decode("250", "duration"), Ok(Value::Duration(250.0)));
    assert_eq!(decode("90", "angle"), Ok(Value::Angle(90.0)));
    assert_eq!(decode("12", "length"), Ok(Value::Number(12.0)));
    let red = |a| Value::Color(Color { r: 255, g: 0, b: 0, a });
    assert_eq!(decode("\"#f00\"", "color"), Ok(red(255)));
    assert_eq!(decode("\"#F008\"", "color"), Ok(red(0x88)));
    assert_eq!(decode("\"#ff0000\"", "color"), Ok(red(255)));
    assert_eq!(decode("\"#FF000080\"", "color"), Ok(red(0x80)));
    assert!(decode("\"ff0000\"", "color").is_err());
    assert!(decode("\"#ff00\"", "color").is_ok());
    assert!(decode("\"#ff000\"", "color").is_err());
}

fn map_keys(value: &Value) -> Vec<String> {
    match value {
        Value::Record(r) => r.iter().map(|(k, _)| k.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// Records: a missing required field or `null` for it is `shape`, extra
/// fields are ignored, a missing optional field is `none` (04 §10).
#[test]
fn decodes_records() {
    let t = "{ id: text, note: text?, extra: any }";
    let full = decode("{\"id\": \"1\", \"note\": \"n\", \"extra\": [1], \"more\": true}", t).unwrap();
    assert_eq!(
        full,
        record(&[("id", text("1")), ("note", text("n")), ("extra", Value::list(vec![Value::Number(1.0)]))])
    );
    let sparse = decode("{\"id\": \"1\", \"note\": null}", t).unwrap();
    assert_eq!(sparse, record(&[("id", text("1")), ("note", Value::None), ("extra", Value::None)]));
    assert_eq!(decode("{\"note\": \"n\"}", t), Err(" an object with the member `id`".to_string()));
    assert!(decode("{\"id\": null}", t).is_err());
    assert!(decode("{\"id\": \"1\", \"id\": \"2\"}", t).is_err());
    assert_eq!(decode("[{\"id\": 1}]", "list<{ id: text }>"), Err("/0/id a `text`".to_string()));
}

/// A field whose type names an optional type is optional (05 §3.3 item 4):
/// its absence decodes as `none`, and `none` is left out (04 §10, the `T?`
/// row).
#[test]
fn a_field_of_an_optional_alias_is_optional() {
    let mut types = PackageTypes::new();
    types.insert_local("Maybe", None, ty("text?"));
    types.insert_local("Note", None, ty("{ title: text, body: Maybe }"));
    let sparse = record(&[("title", text("t")), ("body", Value::None)]);
    assert_eq!(decode_with(&types, "{\"title\": \"t\"}", "Note"), Ok(sparse.clone()));
    assert_eq!(decode_with(&types, "{\"title\": \"t\", \"body\": null}", "Note"), Ok(sparse.clone()));
    assert_eq!(encode_with(&types, &sparse, "Note").unwrap(), "{\"title\":\"t\"}");
    assert_eq!(encode_with(&types, &record(&[("title", text("t"))]), "Note").unwrap(), "{\"title\":\"t\"}");
}

/// A name for `datapath` has its row too (05 §3.3 item 4).
#[test]
fn a_named_datapath_takes_its_row() {
    let mut types = PackageTypes::new();
    types.insert_local("Where", None, ty("datapath"));
    assert_eq!(
        decode_with(&types, "[\"a\", 0]", "Where"),
        Ok(Value::list(vec![text("a"), Value::Number(0.0)]))
    );
    assert!(decode_with(&types, "[\"a\", -1]", "Where").is_err());
    assert!(encode_with(&types, &Value::list(vec![Value::Number(1.5)]), "Where").is_err());
}

/// `any` is untagged: objects are maps (04 §10).
#[test]
fn decodes_any() {
    let value = decode("{\"a\": [null, true, 1, \"x\"], \"b\": {}}", "any").unwrap();
    let expected = record(&[
        ("a", Value::list(vec![Value::None, Value::Boolean(true), Value::Number(1.0), text("x")])),
        ("b", Value::record(Record::new())),
    ]);
    assert_eq!(value, expected);
    assert!(decode("[{\"a\": 1, \"a\": 2}]", "any").is_err());
    assert!(decode("[12345678901234567890]", "any").is_err());
}

/// A union with symbol members reads a string as one of them; any other
/// value is its other member (04 §10, the union row).
#[test]
fn decodes_unions() {
    let t = "(auto | none | { size: number })";
    assert_eq!(decode("\"auto\"", t), Ok(Value::symbol("auto")));
    assert_eq!(decode("null", t), Ok(Value::None));
    assert_eq!(decode("{\"size\": 2}", t), Ok(record(&[("size", Value::Number(2.0))])));
    assert!(decode("\"fixed\"", t).is_err());
    assert!(decode("3", t).is_err());
}

/// Renames apply in both directions: `Type.field` for named types, a path
/// from `result` or a parameter for inline records; an entry's own
/// `fields` wins (04 §11.3).
#[test]
fn renames_fields_both_ways() {
    let mut types = PackageTypes::new();
    types.insert_local("Task", None, ty("{ title: text, meta: { nextCursor: text? } }"));
    let entry = [("Task.title".to_string(), "name".to_string())];
    let global = [
        ("Task.title".to_string(), "heading".to_string()),
        ("Task.meta.nextCursor".to_string(), "next".to_string()),
        ("result.count".to_string(), "total".to_string()),
    ];
    let codec = Codec { types: &types, renames: Renames { entry: &entry, global: &global } };
    let t = ty("{ count: number, tasks: list<Task> }");
    let json = r#"{"total": 1, "tasks": [{"name": "a", "meta": {"next": "c"}}]}"#;
    let node = tree::parse(json, MAX_DEPTH).unwrap();
    let value = codec.decode(json, &node, &t, Some("result")).unwrap();
    let task = record(&[("title", text("a")), ("meta", record(&[("nextCursor", text("c"))]))]);
    assert_eq!(value, record(&[("count", Value::Number(1.0)), ("tasks", Value::list(vec![task.clone()]))]));
    let written = codec.encode(&task, &ty("Task"), Some("draft")).unwrap();
    assert_eq!(written.to_text(), r#"{"name":"a","meta":{"next":"c"}}"#);
    let inline =
        codec.encode(&record(&[("count", Value::Number(2.0))]), &ty("{ count: number }"), Some("result"));
    assert_eq!(inline.unwrap().to_text(), r#"{"total":2}"#);
}

/// The encoding column of 04 §10's table.
#[test]
fn encodes_each_type() {
    assert_eq!(encode(&Value::Number(0.1), "number").unwrap(), "0.1");
    assert_eq!(encode(&Value::Number(1e21), "number").unwrap(), "1e+21");
    assert_eq!(encode(&text("a\"b"), "text").unwrap(), "\"a\\\"b\"");
    assert_eq!(encode(&Value::symbol("low"), "low | high").unwrap(), "\"low\"");
    assert!(encode(&Value::symbol("mid"), "low | high").is_err());
    assert_eq!(encode(&Value::path("a.b"), "path").unwrap(), "\"a.b\"");
    assert_eq!(encode(&Value::list(vec![text("a"), Value::Number(1.0)]), "datapath").unwrap(), "[\"a\",1]");
    for bad in [Value::Number(-1.0), Value::Number(0.5)] {
        assert!(
            matches!(encode(&Value::list(vec![bad.clone()]), "datapath"), Err(Unwritable::Shape(_))),
            "{bad:?}"
        );
    }
    assert_eq!(encode(&Value::list(vec![Value::None, text("a")]), "list<text?>").unwrap(), "[null,\"a\"]");
    let map = record(&[("z", Value::Number(1.0)), ("a", Value::None)]);
    assert_eq!(encode(&map, "map<number?>").unwrap(), "{\"z\":1,\"a\":null}");
    let fields = record(&[("b", Value::None), ("a", Value::Number(1.0))]);
    assert_eq!(encode(&fields, "{ a: number, b: text? }").unwrap(), "{\"a\":1}");
    assert_eq!(encode(&Value::Time(-1.0), "time").unwrap(), "\"1969-12-31T23:59:59.999Z\"");
    assert_eq!(encode(&Value::Time(-62_167_219_200_000.0), "time").unwrap(), "\"0000-01-01T00:00:00.000Z\"");
    assert!(encode(&Value::Time(-62_167_219_200_001.0), "time").is_err(), "year -1 has no RFC 3339 form");
    assert_eq!(encode(&Value::Duration(1500.0), "duration").unwrap(), "1500");
    assert_eq!(encode(&Value::Angle(45.0), "angle").unwrap(), "45");
    assert_eq!(encode(&Value::Number(12.0), "length").unwrap(), "12");
    assert!(matches!(encode(&Value::length(10.0, 50.0).unwrap(), "length"), Err(Unwritable::Shape(_))));
    assert_eq!(
        encode(&Value::Color(Color { r: 13, g: 153, b: 255, a: 255 }), "color").unwrap(),
        "\"#0D99FF\""
    );
    assert_eq!(
        encode(&Value::Color(Color { r: 13, g: 153, b: 255, a: 128 }), "color").unwrap(),
        "\"#0D99FF80\""
    );
    assert!(matches!(encode(&text("x"), "file"), Err(Unwritable::Shape(_))));
    assert!(matches!(encode(&text("x"), "number"), Err(Unwritable::Shape(_))));
}

/// `any` encodes by the value's runtime kind; symbols and paths are
/// strings, and references, `expr`, `%` lengths and `desen::Flex` cannot
/// be encoded (04 §10).
#[test]
fn encodes_any_by_runtime_kind() {
    let value = record(&[
        ("s", Value::symbol("low")),
        ("p", Value::path("a.b")),
        ("d", Value::Duration(10.0)),
        ("c", Value::Color(Color { r: 0, g: 0, b: 0, a: 255 })),
        ("n", Value::None),
    ]);
    assert_eq!(encode(&value, "any").unwrap(), r##"{"s":"low","p":"a.b","d":10,"c":"#000000","n":null}"##);
    for bad in [
        Value::flex(1.0).unwrap(),
        Value::length(1.0, 2.0).unwrap(),
        Value::expr(crate::syntax::node::Node::Hole),
    ] {
        assert!(matches!(encode(&bad, "any"), Err(Unwritable::Shape(_))), "{bad:?}");
    }
}

#[test]
fn json_values_round_trip_through_their_types() {
    let types = PackageTypes::new();
    for (json, t) in [
        ("[1,2.5,-3]", "list<number>"),
        ("{\"a\":{\"b\":[true,null]}}", "map<map<list<boolean?>>>"),
        ("\"2026-01-01T00:00:00.000Z\"", "time"),
        ("{\"x\":\"#12345678\"}", "{ x: color }"),
    ] {
        let value = decode_with(&types, json, t).unwrap();
        let codec = Codec { types: &types, renames: Renames { entry: &[], global: &[] } };
        assert_eq!(
            codec.encode(&value, &ty(t), None).unwrap(),
            crate::base::json::parse(json).unwrap(),
            "{json}"
        );
    }
}

#[test]
fn file_json_round_trips_immutable_bytes_and_rejects_noncanonical_base64() {
    let bytes = vec![0, 255, 1, 128];
    let value =
        Value::File(crate::value::FileRef::new("café.bin", "application/octet-stream", bytes.clone()));
    let encoded = encode(&value, "file").unwrap();
    assert_eq!(
        encoded,
        "{\"name\":\"café.bin\",\"type\":\"application/octet-stream\",\"data\":\"AP8BgA==\"}"
    );
    let decoded = decode(&encoded, "file").unwrap();
    let Value::File(file) = decoded else { panic!() };
    assert_eq!(file.bytes(), Some(bytes.as_slice()));
    assert_eq!(file.name(), "café.bin");
    for data in ["AP8BgA", "AP8BgB==", "AP8BgA==AAAA", "____"] {
        let json = format!("{{\"name\":\"a\",\"type\":\"\",\"data\":\"{data}\"}}");
        assert!(decode(&json, "file").is_err(), "{data}");
    }
    assert!(decode("{\"name\":\"a\",\"type\":\"\",\"data\":\"\",\"data\":\"\"}", "file").is_err());
}

#[test]
fn multipart_call_preserves_binary_files_json_renames_and_argument_order() {
    let contract = "action upload(id: text, content: file, copies: list<file>, meta: { title: text }, absent: text?): { ok: boolean }\n";
    let package = package_of(TASKS_MANIFEST, contract, "thing inbox\n");
    let bindings = br#"{ "desen": 1, "package": "acme/tasks", "api": "https://api.example.test", "actions": { "upload": { "post": "/files/{id}", "body": "multipart", "fields": { "meta.title": "label" } } } }"#;
    let adapter = Adapter::new(&package, Some(bindings));
    let file = Value::File(crate::value::FileRef::new("a.bin", "application/octet-stream", vec![0, 255, 7]));
    let request = adapter
        .request(
            "upload",
            &args(&[
                ("id", text("x y")),
                ("content", file.clone()),
                ("copies", Value::list(vec![file.clone(), file])),
                ("meta", record(&[("title", text("hello"))])),
                ("absent", Value::None),
            ]),
        )
        .expect("a valid multipart action must emit an HTTP request");
    assert_eq!(request.url, "https://api.example.test/files/x%20y");
    assert!(request.body.is_none());
    assert_eq!(header_names(&request), ["Accept"]);
    // Keep the assertions on BASE's existing public API: a test-only
    // adapter call cannot prove the runtime-to-host multipart conversion.
    assert_eq!(
        adapter.respond("upload", 200, br#"{"ok":true}"#).unwrap(),
        record(&[("ok", Value::Boolean(true))])
    );
}

#[test]
fn multipart_invalid_arguments_fail_as_shape_instead_of_unbound() {
    let package = package_of(TASKS_MANIFEST, "action upload(content: file): none\n", "thing inbox\n");
    let bindings = br#"{ "desen": 1, "package": "acme/tasks", "api": "https://api.example.test", "actions": { "upload": { "post": "/files", "body": "multipart" } } }"#;
    let adapter = Adapter::new(&package, Some(bindings));
    let failure = adapter.request("upload", &args(&[("content", text("not a file"))])).unwrap_err();
    assert_eq!(&*failure.kind, "shape");
    assert_eq!(failure.diagnostic.unwrap().code, "R7301");
}

#[test]
fn stream_binding_constructs_http_without_exposing_websocket_credentials() {
    let adapter = Adapter::new(&mail(), Some(MAIL_BINDINGS.as_bytes()));
    let request = adapter
        .request("summarize", &args(&[("threadId", text("a b"))]))
        .expect("a valid stream action must emit HTTP");
    assert_eq!(request.url, "https://api.acme.com/v1/threads/a%20b/summary");
    assert_eq!(request.body, None);
    let websocket = MAIL_BINDINGS.replace(
        "\"post\": \"/threads/{threadId}/summary\", \"stream\": \"sse\"",
        "\"get\": \"/threads/{threadId}/summary\", \"stream\": \"websocket\"",
    );
    let adapter = Adapter::new(&mail(), Some(websocket.as_bytes()));
    let request = adapter.request("summarize", &args(&[("threadId", text("a"))])).unwrap();
    assert!(request.headers.is_empty());
    assert!(request.credentials.is_empty());
}

#[test]
fn paginated_adapter_places_initial_position_and_extracts_items_without_envelope() {
    let adapter = Adapter::new(&mail(), Some(MAIL_BINDINGS.as_bytes()));
    let request = adapter
        .request("threads", &args(&[("folder", text("inbox"))]))
        .expect("valid cursor page data must bind");
    assert_eq!(request.url, "https://api.acme.com/v1/folders/inbox/threads");
    let value = adapter
        .respond("threads", 200, br#"{"items":[],"next":"second"}"#)
        .expect("items pointer is the typed result");
    assert_eq!(value, Value::list(Vec::new()));
}
#[test]
fn paginated_offset_initial_request_carries_zero_and_declared_page_size() {
    let contract = "data numbers(): list<number>\n  paginated: true\n";
    let package = package_of(TASKS_MANIFEST, contract, "thing inbox\n");
    let bindings=br#"{"desen":1,"package":"acme/tasks","api":"https://api.example.test","data":{"numbers":{"get":"/numbers","page":{"kind":"offset","param":"offset","size":2,"sizeParam":"limit","items":"/items"}}}}"#;
    let adapter = Adapter::new(&package, Some(bindings));
    let request = adapter.request("numbers", &[]).expect("offset page must bind");
    assert_eq!(request.url, "https://api.example.test/numbers?offset=0&limit=2");
    assert_eq!(
        adapter.respond("numbers", 200, br#"{"items":[1,2]}"#).unwrap(),
        Value::list(vec![Value::Number(1.0), Value::Number(2.0)])
    );
}
