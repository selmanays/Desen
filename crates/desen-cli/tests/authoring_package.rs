//! The IDE host of `desen api` and `desen mcp` (shared agent pipeline,
//! item 3): with `--package`, the process opens that folder with the work
//! scope before its first request, offers no `open`, and saves the change
//! set back into that folder only while the folder holds what the host
//! last read or wrote. Each test works in a project folder of its own
//! under the temporary directory and removes only that folder.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use desen_core::authoring::{MAX_REQUEST_BYTES, METHODS};
use desen_core::base::json::{Json, parse};
use desen_core::base::sha256::{sha256, to_hex};

const MANIFEST: &str =
    "desen 1\n\npackage acme/ide\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  content.text.value: \"Original\"\n  structure.screen: true\n\nthing aside\n  geometry.size.width: 100\n  geometry.size.height: 100\n  content.text.value: \"Side\"\n";
/// A page whose bytes are not canonical: a save that does not change it
/// keeps them.
const OTHER: &str = "page other\n\n\n\nthing note\n  content.text.value:   \"Raw\"\n";
const BINDINGS: &str = "{\"desen\":1,\"package\":\"acme/ide\"}\n";
const NOTES: &str = "Notes beside the package.\n";
const SELECTION: [&str; 6] =
    ["--package", "desen.package", "--mode", "selection", "--root", "pages/home.dsn#home"];
const EXISTING: [&str; 4] = ["--package", "desen.package", "--mode", "existing"];

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A project folder of its own under the temporary directory: the package
/// `desen.package/` with `bindings.json` and `notes.txt` beside it.
/// Dropping it removes that folder only.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Project {
        let root = std::env::temp_dir().join(format!(
            "desen-authoring-package-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let project = Project(root);
        fs::create_dir_all(project.package().join("pages")).unwrap();
        for (path, text) in [
            ("desen.package/package.dsn", MANIFEST),
            ("desen.package/pages/home.dsn", HOME),
            ("desen.package/pages/other.dsn", OTHER),
            ("bindings.json", BINDINGS),
            ("notes.txt", NOTES),
        ] {
            project.write(path, text);
        }
        project
    }

    fn package(&self) -> PathBuf {
        self.0.join("desen.package")
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    /// Every entry below the project folder by its relative path: a
    /// directory, a file with its bytes, a symbolic link with its target.
    fn tree(&self) -> Vec<(String, Vec<u8>)> {
        let mut entries = Vec::new();
        let mut pending = vec![self.0.clone()];
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(&directory).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(&self.0).unwrap().to_string_lossy().replace('\\', "/");
                let kind = fs::symlink_metadata(&path).unwrap().file_type();
                if kind.is_symlink() {
                    let target = fs::read_link(&path).unwrap();
                    entries.push((format!("{name} ->"), target.to_string_lossy().into_owned().into_bytes()));
                } else if kind.is_dir() {
                    entries.push((format!("{name}/"), Vec::new()));
                    pending.push(path);
                } else {
                    entries.push((name, fs::read(&path).unwrap()));
                }
            }
        }
        entries.sort();
        entries
    }

    fn names(&self) -> Vec<String> {
        self.tree().into_iter().map(|(name, _)| name).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

fn texts(items: &[&str]) -> Json {
    Json::Array(items.iter().map(|item| text(item)).collect())
}

fn rpc(id: &str, method: &str, params: Json) -> Json {
    object(vec![("jsonrpc", text("2.0")), ("id", text(id)), ("method", text(method)), ("params", params)])
}

fn initialize() -> Json {
    rpc(
        "initialize",
        "initialize",
        object(vec![
            ("protocolVersion", text("2025-11-25")),
            ("capabilities", object(Vec::new())),
            ("clientInfo", object(vec![("name", text("desen-test")), ("version", text("1"))])),
        ]),
    )
}

fn initialized() -> Json {
    object(vec![("jsonrpc", text("2.0")), ("method", text("notifications/initialized"))])
}

fn authoring(method: &str, mut fields: Vec<(&str, Json)>) -> Json {
    let mut request = vec![("api", Json::Number(1.0)), ("id", text(method)), ("method", text(method))];
    request.append(&mut fields);
    object(request)
}

fn apply(revision: &str, commands: Vec<Json>) -> Json {
    authoring("apply", vec![("expected_revision", text(revision)), ("commands", Json::Array(commands))])
}

fn set(target: &str, value: &str) -> Json {
    object(vec![("op", text("set")), ("target", text(target)), ("value", text(value))])
}

/// The files a model would give `open`.
fn files() -> Json {
    object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(HOME))])
}

fn tool(id: &str, request: Json) -> Json {
    rpc(
        id,
        "tools/call",
        object(vec![("name", text("desen_authoring")), ("arguments", object(vec![("request", request)]))]),
    )
}

fn save_tool(id: &str, arguments: Json) -> Json {
    rpc(id, "tools/call", object(vec![("name", text("desen_save")), ("arguments", arguments)]))
}

/// The line API's host request to save the change set at `sequence`.
fn host_save(id: &str, sequence: f64) -> Json {
    object(vec![
        ("host", Json::Number(1.0)),
        ("id", text(id)),
        ("method", text("save")),
        ("expected_sequence", Json::Number(sequence)),
    ])
}

/// A file's stamp in a change: its SHA-256 and byte length.
fn stamp(bytes: &[u8]) -> Json {
    object(vec![("sha256", text(&to_hex(&sha256(bytes)))), ("bytes", Json::Number(bytes.len() as f64))])
}

fn lines(messages: &[Json]) -> Vec<u8> {
    messages.iter().flat_map(|message| format!("{}\n", message.to_text()).into_bytes()).collect()
}

/// Runs `desen args` in `directory` with `input` on stdin. A host may
/// refuse before it reads stdin, so a closed pipe is not a failure here.
fn run_in(directory: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_desen"))
        .args(args)
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().unwrap()
}

/// The replies of a host that served every message and exited cleanly.
fn served(output: &Output) -> Vec<Json> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(output.stderr.is_empty(), "{stderr}");
    String::from_utf8(output.stdout.clone()).unwrap().lines().map(|line| parse(line).unwrap()).collect()
}

fn result(response: &Json) -> &Json {
    response.get("result").unwrap_or_else(|| panic!("{}", response.to_text()))
}

/// The authoring response a tool call carries.
fn content(response: &Json) -> &Json {
    result(response).get("structuredContent").unwrap_or_else(|| panic!("{}", response.to_text()))
}

fn code(response: &Json) -> Option<&Json> {
    response.get("error").and_then(|error| error.get("code"))
}

fn is_error(response: &Json) -> Option<&Json> {
    result(response).get("isError")
}

/// The method enum of the `desen_authoring` descriptor.
fn method_enum(descriptor: &Json) -> &Json {
    ["inputSchema", "properties", "request", "properties", "method", "enum"]
        .iter()
        .fold(descriptor, |value, key| value.get(key).unwrap_or_else(|| panic!("{}", descriptor.to_text())))
}

fn tools(response: &Json) -> &[Json] {
    match result(response).get("tools") {
        Some(Json::Array(tools)) => tools,
        _ => panic!("no tools: {}", response.to_text()),
    }
}

fn offered_without_open() -> Json {
    texts(&METHODS.iter().copied().filter(|method| *method != "open").collect::<Vec<_>>())
}

fn source<'a>(snapshot: &'a Json, path: &str) -> &'a str {
    match snapshot.get("result").and_then(|result| result.get("files")).and_then(|files| files.get(path)) {
        Some(Json::String(source)) => source,
        _ => panic!("no source of {path}: {}", snapshot.to_text()),
    }
}

/// A running host driven one line at a time, so that a test can change
/// the folder between two requests.
struct Host {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Host {
    fn start(project: &Project, args: &[&str]) -> Host {
        let mut child = Command::new(env!("CARGO_BIN_EXE_desen"))
            .args(args)
            .current_dir(&project.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Host { child, input, output }
    }

    fn send(&mut self, message: &Json) -> Json {
        let _ = writeln!(self.input, "{}", message.to_text());
        let _ = self.input.flush();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut stderr = String::new();
        if line.is_empty()
            && let Some(mut error) = self.child.stderr.take()
        {
            let _ = error.read_to_string(&mut stderr);
        }
        assert!(!line.is_empty(), "the host answered nothing: {stderr}");
        parse(&line).unwrap()
    }

    /// Closes stdin and checks that the host then ended cleanly.
    fn finish(self) {
        let Host { mut child, input, mut output } = self;
        drop(input);
        let mut rest = String::new();
        output.read_to_string(&mut rest).unwrap();
        let mut stderr = String::new();
        child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
        assert!(child.wait().unwrap().success(), "{stderr}");
        assert!(rest.is_empty() && stderr.is_empty(), "{rest}{stderr}");
    }
}

#[test]
fn mcp_package_host_opens_the_scope_before_the_model_and_offers_no_open() {
    let project = Project::new("plan-f");
    let before = project.tree();
    let mut args = vec!["mcp"];
    args.extend(SELECTION);
    let output = run_in(
        &project.0,
        &args,
        &lines(&[
            initialize(),
            initialized(),
            rpc("list", "tools/list", object(Vec::new())),
            tool("capabilities", authoring("capabilities", Vec::new())),
            tool("open", authoring("open", vec![("files", files())])),
            tool(
                "reopen",
                authoring(
                    "open",
                    vec![("files", files()), ("scope", object(vec![("mode", text("existing"))]))],
                ),
            ),
            tool("inspect", authoring("inspect", Vec::new())),
            tool("inside", apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")])),
            tool("outside", apply("2", vec![set("pages/home.dsn#aside@content.text.value", "Moved")])),
            tool("after", authoring("inspect", Vec::new())),
        ]),
    );
    let responses = served(&output);
    assert_eq!(responses.len(), 9, "{responses:?}");

    // The model is offered no `open`: not in the schema, not in capabilities.
    let listed = tools(&responses[1]);
    let names: Vec<&Json> = listed.iter().map(|tool| tool.get("name").unwrap()).collect();
    assert_eq!(names, [&text("desen_authoring"), &text("desen_save")]);
    assert_eq!(method_enum(&listed[0]), &offered_without_open());
    let Some(Json::String(description)) = listed[0].get("description") else { panic!("no description") };
    assert!(description.contains("desen_save"), "{description}");
    assert!(!description.contains("never reads paths"), "{description}");
    let capabilities = content(&responses[2]);
    assert_eq!(capabilities.get("result").unwrap().get("methods"), Some(&offered_without_open()));

    // The model's `open`, with or without a scope, reaches the session and
    // is refused there; the document the host opened stays.
    for response in &responses[3..5] {
        assert_eq!(is_error(response), Some(&Json::Bool(true)), "{}", response.to_text());
        assert_eq!(code(content(response)), Some(&text("method-not-offered")), "{}", response.to_text());
        assert_eq!(content(response).get("revision"), Some(&text("1")));
    }

    // The host bound the scope before any model call.
    let inspected = content(&responses[5]);
    assert_eq!(inspected.get("revision"), Some(&text("1")), "{}", inspected.to_text());
    let scope = object(vec![
        ("mode", text("selection")),
        ("roots", texts(&["pages/home.dsn#home"])),
        ("additions", texts(&["template", "type", "collection", "token"])),
    ]);
    assert_eq!(inspected.get("result").unwrap().get("scope"), Some(&scope));
    assert_eq!(source(inspected, "pages/home.dsn"), HOME);

    assert_eq!(is_error(&responses[6]), Some(&Json::Bool(false)), "{}", responses[6].to_text());
    assert_eq!(content(&responses[6]).get("revision"), Some(&text("2")));
    assert_eq!(code(content(&responses[7])), Some(&text("out-of-scope")), "{}", responses[7].to_text());
    assert_eq!(content(&responses[7]).get("revision"), Some(&text("2")));
    let after = source(content(&responses[8]), "pages/home.dsn");
    assert!(after.contains("\"Model\"") && after.contains("\"Side\"") && !after.contains("Moved"), "{after}");

    // Nothing was saved.
    assert_eq!(project.tree(), before);
}

#[test]
fn api_package_host_refuses_open_and_accepts_an_in_scope_apply() {
    let project = Project::new("api");
    let before = project.tree();
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let output = run_in(
        &project.0,
        &args,
        &lines(&[
            authoring("inspect", Vec::new()),
            authoring("capabilities", Vec::new()),
            authoring("open", vec![("files", files())]),
            apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")]),
            authoring("format", Vec::new()),
        ]),
    );
    let responses = served(&output);
    assert_eq!(responses.len(), 5, "{responses:?}");
    let inspected = &responses[0];
    assert_eq!(inspected.get("revision"), Some(&text("1")), "{}", inspected.to_text());
    let scope = object(vec![("mode", text("existing")), ("roots", Json::Null), ("additions", Json::Null)]);
    assert_eq!(result(inspected).get("scope"), Some(&scope));
    assert_eq!(source(inspected, "pages/home.dsn"), HOME);
    assert_eq!(result(&responses[1]).get("methods"), Some(&offered_without_open()));
    assert_eq!(responses[2].get("ok"), Some(&Json::Bool(false)), "{}", responses[2].to_text());
    assert_eq!(code(&responses[2]), Some(&text("method-not-offered")));
    assert_eq!(responses[2].get("revision"), Some(&text("1")));
    assert_eq!(responses[3].get("ok"), Some(&Json::Bool(true)), "{}", responses[3].to_text());
    assert_eq!(responses[3].get("revision"), Some(&text("2")));
    assert!(source(&responses[4], "pages/home.dsn").contains("\"Model\""));
    assert_eq!(project.tree(), before);
}

#[test]
fn mcp_package_save_writes_the_end_document_into_the_folder_only() {
    let project = Project::new("save");
    let mut args = vec!["mcp"];
    args.extend(EXISTING);
    let sequence = |value: f64| object(vec![("expected_sequence", Json::Number(value))]);
    let output = run_in(
        &project.0,
        &args,
        &lines(&[
            initialize(),
            initialized(),
            rpc("list", "tools/list", object(Vec::new())),
            tool("inside", apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")])),
            tool("change-set", authoring("change-set", Vec::new())),
            save_tool("save", sequence(1.0)),
            tool("inspect", authoring("inspect", Vec::new())),
            save_tool("again", sequence(1.0)),
        ]),
    );
    let responses = served(&output);
    assert_eq!(responses.len(), 7, "{responses:?}");

    let listed = tools(&responses[1]);
    let save = &listed[1];
    assert_eq!(save.get("name"), Some(&text("desen_save")));
    let schema = object(vec![
        ("type", text("object")),
        (
            "properties",
            object(vec![(
                "expected_sequence",
                object(vec![("type", text("integer")), ("minimum", Json::Number(0.0))]),
            )]),
        ),
        ("required", texts(&["expected_sequence"])),
        ("additionalProperties", Json::Bool(false)),
    ]);
    assert_eq!(save.get("inputSchema"), Some(&schema));
    let annotations = object(vec![
        ("readOnlyHint", Json::Bool(false)),
        ("destructiveHint", Json::Bool(true)),
        ("idempotentHint", Json::Bool(true)),
        ("openWorldHint", Json::Bool(false)),
    ]);
    assert_eq!(save.get("annotations"), Some(&annotations));

    assert_eq!(is_error(&responses[2]), Some(&Json::Bool(false)), "{}", responses[2].to_text());
    let change_set = content(&responses[3]).get("result").unwrap();
    let Some(Json::Array(changed)) = change_set.get("files") else { panic!("{}", change_set.to_text()) };
    assert_eq!(changed.len(), 1, "{}", change_set.to_text());
    let end = changed[0].get("after").unwrap();

    // The save writes exactly the end document: the file the change set
    // changed, in its canonical text, and nothing else.
    let saved = &responses[4];
    assert_eq!(is_error(saved), Some(&Json::Bool(false)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert_eq!(home, source(content(&responses[5]), "pages/home.dsn"));
    assert!(home.contains("\"Model\""), "{home}");
    assert_eq!(&stamp(home.as_bytes()), end);
    let written = content(saved).get("result").unwrap();
    assert_eq!(written.get("sequence"), Some(&Json::Number(1.0)), "{}", written.to_text());
    assert_eq!(written.get("transactions"), Some(&Json::Number(1.0)));
    assert_eq!(written.get("pending"), Some(&Json::Number(0.0)));
    assert_eq!(written.get("written"), Some(&Json::Bool(true)));
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/home.dsn")),
        ("before", stamp(HOME.as_bytes())),
        ("after", stamp(home.as_bytes())),
    ])]);
    assert_eq!(written.get("files"), Some(&files));

    // Unchanged files keep their bytes, even a non-canonical one; nothing
    // beside the package changes, and no staging folder remains.
    assert_eq!(project.read("desen.package/package.dsn"), MANIFEST);
    assert_eq!(project.read("desen.package/pages/other.dsn"), OTHER);
    assert_eq!(project.read("bindings.json"), BINDINGS);
    assert_eq!(project.read("notes.txt"), NOTES);
    assert_eq!(
        project.names(),
        [
            "bindings.json",
            "desen.package/",
            "desen.package/package.dsn",
            "desen.package/pages/",
            "desen.package/pages/home.dsn",
            "desen.package/pages/other.dsn",
            "notes.txt",
        ]
    );

    // Saving the same change set again writes nothing.
    let again = content(&responses[6]);
    assert_eq!(again.get("ok"), Some(&Json::Bool(true)), "{}", again.to_text());
    let again = again.get("result").unwrap();
    assert_eq!(again.get("written"), Some(&Json::Bool(false)), "{}", again.to_text());
    assert_eq!(again.get("files"), Some(&Json::Array(Vec::new())));
    assert_eq!(again.get("sequence"), Some(&Json::Number(1.0)));
}

#[test]
fn api_package_save_refuses_stale_disk_stale_sequence_and_nothing_to_save() {
    let project = Project::new("stale");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let refused = |response: &Json, expected: &str| {
        assert_eq!(response.get("host"), Some(&Json::Number(1.0)), "{}", response.to_text());
        assert_eq!(response.get("ok"), Some(&Json::Bool(false)), "{}", response.to_text());
        assert_eq!(code(response), Some(&text(expected)), "{}", response.to_text());
    };

    // Nothing to save before a checkpoint closes.
    let early = host.send(&host_save("early", 0.0));
    refused(&early, "nothing-to-save");
    assert_eq!(early.get("id"), Some(&text("early")));
    assert_eq!(early.get("revision"), Some(&text("1")));
    let accepted = host.send(&apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    refused(&host.send(&host_save("ahead", 2.0)), "stale-sequence");

    // A file changed and a file added after the host read the folder.
    let external = "page other\n\nthing note\n  content.text.value: \"Disk\"\n";
    project.write("desen.package/pages/other.dsn", external);
    project.write("desen.package/pages/extra.dsn", "page extra\n");
    let stale = host.send(&host_save("stale", 1.0));
    refused(&stale, "stale-disk");
    let diagnostics = Json::Array(vec![
        object(vec![("path", text("pages/extra.dsn")), ("change", text("added"))]),
        object(vec![("path", text("pages/other.dsn")), ("change", text("changed"))]),
    ]);
    assert_eq!(stale.get("error").unwrap().get("diagnostics"), Some(&diagnostics), "{}", stale.to_text());
    assert_eq!(project.read("desen.package/pages/home.dsn"), HOME);
    assert_eq!(project.read("desen.package/pages/other.dsn"), external);

    // The guard compares the content: once the folder is as the host read
    // it, the same save writes.
    project.write("desen.package/pages/other.dsn", OTHER);
    fs::remove_file(project.package().join("pages/extra.dsn")).unwrap();
    let saved = host.send(&host_save("saved", 1.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)));
    let checkpoint = project.read("desen.package/pages/home.dsn");
    assert!(checkpoint.contains("\"Model\""), "{checkpoint}");

    // An accepted edit no checkpoint holds yet is never written.
    let unnamed = object(vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))])),
    ]);
    let pending = host.send(&apply("2", vec![unnamed]));
    assert_eq!(pending.get("ok"), Some(&Json::Bool(true)), "{}", pending.to_text());
    let unverified = host.send(&host_save("unverified", 1.0));
    assert_eq!(unverified.get("ok"), Some(&Json::Bool(true)), "{}", unverified.to_text());
    let unverified = result(&unverified);
    assert_eq!(unverified.get("written"), Some(&Json::Bool(false)), "{}", unverified.to_text());
    assert_eq!(unverified.get("pending"), Some(&Json::Number(1.0)));
    assert_eq!(project.read("desen.package/pages/home.dsn"), checkpoint);
    assert_eq!(project.read("desen.package/pages/other.dsn"), OTHER);
    host.finish();
    assert_eq!(project.read("bindings.json"), BINDINGS);
}

#[test]
fn package_host_refuses_bad_flags_and_unsafe_folders_before_serving() {
    let start = |project: &Project, directory: &Path, args: &[&str], exit: i32, message: &str| {
        let before = project.tree();
        let output = run_in(directory, args, &lines(&[authoring("capabilities", Vec::new())]));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(exit), "desen {}: {stderr}", args.join(" "));
        assert!(stderr.contains(message), "desen {}: {message:?} is missing: {stderr}", args.join(" "));
        assert!(output.stdout.is_empty(), "desen {}", args.join(" "));
        assert_eq!(project.tree(), before, "desen {}", args.join(" "));
    };
    let project = Project::new("flags");
    let at = project.0.clone();
    for (args, exit, message) in [
        (&["api", "--package", "desen.package"][..], 2, "--package needs --mode"),
        (&["mcp", "--package", "desen.package", "--mode", "everything"][..], 2, "unknown mode `everything`"),
        (
            &["api", "--package", "desen.package", "--mode", "selection"][..],
            2,
            "A `selection` scope needs at least one root.",
        ),
        (&["mcp", "--mode", "existing"][..], 2, "--mode and --root need --package"),
        (
            &["api", "--package", "desen.package", "--mode", "existing", "--root", "pages/home.dsn"][..],
            2,
            "An `existing` scope is the whole package",
        ),
        (
            &["mcp", "--package", "desen.package", "--mode", "selection", "--root", "pages/home.dsn#nothing"]
                [..],
            2,
            "The scope root `pages/home.dsn#nothing` names no node of the opened document.",
        ),
        (&["api", "--package", "missing", "--mode", "existing"][..], 2, "cannot read"),
    ] {
        start(&project, &at, args, exit, message);
    }
    let mut api = vec!["api"];
    api.extend(EXISTING);
    let mut mcp = vec!["mcp"];
    mcp.extend(EXISTING);

    // The folder given through a symbolic link.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("desen.package", project.0.join("alias")).unwrap();
        start(&project, &at, &["api", "--package", "alias", "--mode", "existing"], 2, "ordinary directory");
    }

    // A designer project's source: the general store's history beside it.
    let designer = Project::new("designer");
    fs::create_dir(designer.0.join("history")).unwrap();
    designer.write("history/index.json", "{}\n");
    start(&designer, &designer.0, &api, 2, "designer project");

    // A symbolic link inside the package is never followed.
    #[cfg(unix)]
    {
        let linked = Project::new("link");
        linked.write("outside.dsn", "page outside\n");
        std::os::unix::fs::symlink("../../outside.dsn", linked.package().join("pages/outside.dsn")).unwrap();
        start(&linked, &linked.0, &mcp, 1, "nonregular file");
        assert_eq!(linked.read("outside.dsn"), "page outside\n");
    }

    // A package the session cannot open without losing a file.
    let broken = Project::new("broken");
    broken.write("desen.package/pages/home.dsn", "page home\n\nthing home\n  geometry.size: (\n");
    for message in ["desen.package/pages/home.dsn:", " E D", "could not be opened"] {
        start(&broken, &broken.0, &mcp, 1, message);
    }

    for command in ["api", "mcp"] {
        let help = run_in(&at, &[command, "--help"], b"");
        assert!(help.status.success());
        let help = String::from_utf8(help.stdout).unwrap();
        assert!(
            help.contains("--package <dir> --mode new|existing|selection [--root <identity>]..."),
            "{help}"
        );
    }
}

#[test]
fn mcp_package_work_prompt_shows_the_bound_scope_and_takes_only_the_request() {
    let project = Project::new("prompt");
    let mut args = vec!["mcp"];
    args.extend(SELECTION);
    let get = |id: &str, arguments: Vec<(&str, Json)>| {
        rpc(id, "prompts/get", object(vec![("name", text("desen-work")), ("arguments", object(arguments))]))
    };
    const REQUEST: &str = "Make the home a \"login\" form.";
    let output = run_in(
        &project.0,
        &args,
        &lines(&[
            initialize(),
            initialized(),
            rpc("prompts", "prompts/list", object(Vec::new())),
            get("work", vec![("request", text(REQUEST))]),
            get("mode", vec![("mode", text("existing")), ("request", text(REQUEST))]),
            get("roots", vec![("request", text(REQUEST)), ("roots", text("pages/home.dsn"))]),
        ]),
    );
    let responses = served(&output);
    assert_eq!(responses.len(), 5, "{responses:?}");
    let Some(Json::Array(prompts)) = result(&responses[1]).get("prompts") else { panic!("no prompts") };
    let Some(Json::Array(arguments)) = prompts[0].get("arguments") else { panic!("no arguments") };
    let arguments: Vec<_> =
        arguments.iter().map(|argument| (argument.get("name"), argument.get("required"))).collect();
    assert_eq!(arguments, [(Some(&text("request")), Some(&Json::Bool(true)))]);
    let Some(Json::Array(messages)) = result(&responses[2]).get("messages") else {
        panic!("no messages: {}", responses[2].to_text())
    };
    let Some(Json::String(message)) = messages[0].get("content").and_then(|content| content.get("text"))
    else {
        panic!("no text")
    };
    let scope = object(vec![
        ("mode", text("selection")),
        ("roots", texts(&["pages/home.dsn#home"])),
        ("additions", texts(&["template", "type", "collection", "token"])),
    ]);
    for part in [scope.to_text(), "the host opened the document".to_string(), text(REQUEST).to_text()] {
        assert!(message.contains(&part), "{part:?} is missing: {message}");
    }
    for response in &responses[3..] {
        assert_eq!(code(response), Some(&Json::Number(-32602.0)), "{}", response.to_text());
    }
}

/// One entry below a folder as a save may change it: whether it is a
/// directory, its permission bits, inode and modification time, and a
/// file's bytes. Hidden entries are included; no link is followed.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: String,
    directory: bool,
    mode: u32,
    inode: u64,
    modified: (i64, i64),
    bytes: Vec<u8>,
}

/// Every entry below `root`, by its relative path.
#[cfg(unix)]
fn entries(root: &Path) -> Vec<Entry> {
    use std::os::unix::fs::MetadataExt;
    let mut entries = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.is_dir() {
                pending.push(path.clone());
            }
            entries.push(Entry {
                path: path.strip_prefix(root).unwrap().to_string_lossy().into_owned(),
                directory: metadata.is_dir(),
                mode: metadata.mode() & 0o7777,
                inode: metadata.ino(),
                modified: (metadata.mtime(), metadata.mtime_nsec()),
                bytes: if metadata.is_file() { fs::read(&path).unwrap() } else { Vec::new() },
            });
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

/// `before` as a save leaves it that replaced the files `replaced`, added
/// the entries `added` and removed `removed`, each as `now` has it: a
/// replaced file has its new bytes, inode and time but keeps its mode, and
/// a directory's time follows its listing. Every other entry is exactly as
/// it was.
#[cfg(unix)]
fn saved(before: &[Entry], now: &[Entry], replaced: &[&str], added: &[&str], removed: &[&str]) -> Vec<Entry> {
    let current = |path: &str| now.iter().find(|entry| entry.path == path);
    let mut expected: Vec<Entry> = before
        .iter()
        .filter(|entry| !removed.contains(&entry.path.as_str()))
        .map(|entry| {
            let mut entry = entry.clone();
            match current(&entry.path) {
                Some(now) if replaced.contains(&entry.path.as_str()) => {
                    entry.inode = now.inode;
                    entry.modified = now.modified;
                    entry.bytes = now.bytes.clone();
                }
                Some(now) if entry.directory => entry.modified = now.modified,
                _ => {}
            }
            entry
        })
        .collect();
    expected.extend(added.iter().filter_map(|path| current(path).cloned()));
    expected.sort_by(|a, b| a.path.cmp(&b.path));
    expected
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Makes a directory a test locked writable again when the test ends, so
/// that its project folder can be removed.
#[cfg(unix)]
struct Unlock(PathBuf);

#[cfg(unix)]
impl Drop for Unlock {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// The text of a refusal's message.
fn message(response: &Json) -> &str {
    match response.get("error").and_then(|error| error.get("message")) {
        Some(Json::String(message)) => message,
        _ => panic!("no error message: {}", response.to_text()),
    }
}

/// 08 §8.10 items 8-9: a save writes only the files the change set
/// changes. Every other entry keeps its bytes, inode, mode and time: an
/// unchanged page, a read-only manifest, a vendored dependency's file, an
/// empty directory and the folders; the replaced file keeps its mode.
/// Saving the same change set again touches nothing at all.
#[cfg(unix)]
#[test]
fn api_package_save_writes_only_the_changed_file_and_keeps_every_other_entry() {
    let project = Project::new("only-changed");
    fs::create_dir_all(project.package().join("packages/ui")).unwrap();
    project.write(
        "desen.package/packages/ui/package.dsn",
        "desen 1\n\npackage acme/ui\n  version: \"1.0.0\"\n  engine: \"1.0\"\n",
    );
    fs::create_dir_all(project.package().join("assets/images")).unwrap();
    for (path, mode) in [
        ("desen.package/package.dsn", 0o444),
        ("desen.package/pages/home.dsn", 0o640),
        ("desen.package/pages/other.dsn", 0o600),
        ("desen.package/packages/ui/package.dsn", 0o444),
        ("desen.package/pages", 0o750),
        ("desen.package", 0o700),
    ] {
        set_mode(&project.0.join(path), mode);
    }
    let before = entries(&project.0);
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let accepted = host.send(&apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    let written = host.send(&host_save("save", 1.0));
    assert_eq!(written.get("ok"), Some(&Json::Bool(true)), "{}", written.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert!(home.contains("\"Model\""), "{home}");
    let after = entries(&project.0);
    assert_eq!(after, saved(&before, &after, &["desen.package/pages/home.dsn"], &[], &[]));
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/home.dsn")),
        ("before", stamp(HOME.as_bytes())),
        ("after", stamp(home.as_bytes())),
    ])]);
    assert_eq!(result(&written).get("files"), Some(&files), "{}", written.to_text());

    // Saving the same change set again touches nothing.
    let again = host.send(&host_save("again", 1.0));
    assert_eq!(result(&again).get("written"), Some(&Json::Bool(false)), "{}", again.to_text());
    assert_eq!(entries(&project.0), after);
    host.finish();
}

/// 02 §2.1: every reader ignores hidden entries. A hidden entry in the
/// package neither stops the host nor makes a save stale, and a save
/// leaves each hidden entry as it was, also one made after the host read
/// the folder.
#[cfg(unix)]
#[test]
fn package_host_ignores_hidden_entries_and_a_save_leaves_them_untouched() {
    let project = Project::new("hidden");
    project.write("desen.package/.DS_Store", "finder\n");
    project.write("desen.package/pages/.home.dsn.swp", "editor\n");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let before = entries(&project.0);
    let output = run_in(
        &project.0,
        &args,
        &lines(&[
            apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")]),
            host_save("save", 1.0),
        ]),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "a hidden entry does not stop the host: {stderr}");
    let replies = served(&output);
    assert_eq!(result(&replies[1]).get("written"), Some(&Json::Bool(true)), "{}", replies[1].to_text());
    let after = entries(&project.0);
    assert_eq!(after, saved(&before, &after, &["desen.package/pages/home.dsn"], &[], &[]));

    // A hidden entry made after the host read the folder is no change.
    let mut host = Host::start(&project, &args);
    let accepted = host.send(&apply("1", vec![set("pages/home.dsn#home@content.text.value", "Later")]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    fs::create_dir(project.package().join(".cache")).unwrap();
    project.write("desen.package/.cache/state", "cache\n");
    project.write("desen.package/pages/.draft", "draft\n");
    let before = entries(&project.0);
    let later = host.send(&host_save("later", 1.0));
    assert_eq!(later.get("ok"), Some(&Json::Bool(true)), "{}", later.to_text());
    assert!(project.read("desen.package/pages/home.dsn").contains("\"Later\""));
    let after = entries(&project.0);
    assert_eq!(after, saved(&before, &after, &["desen.package/pages/home.dsn"], &[], &[]));
    host.finish();
}

/// A save writes exactly its change set: a page created in `new` mode,
/// with the directory it needs, and a renamed page's new file with its
/// old one removed. The result stamps what was on disk, also the bytes of
/// a file that was not canonical.
#[cfg(unix)]
#[test]
fn api_package_save_writes_an_added_page_and_a_removed_file_exactly() {
    // A new page in a package that has no `pages/` yet.
    let fresh = Project::new("added");
    fs::remove_dir_all(fresh.package().join("pages")).unwrap();
    fresh.write(
        "desen.package/package.dsn",
        "desen 1\n\npackage acme/fresh\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
    );
    let before = entries(&fresh.0);
    let mut host = Host::start(&fresh, &["api", "--package", "desen.package", "--mode", "new"]);
    let create = object(vec![("op", text("create")), ("kind", text("page")), ("name", text("fresh"))]);
    let accepted = host.send(&apply("1", vec![create]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    let written = host.send(&host_save("save", 1.0));
    assert_eq!(written.get("ok"), Some(&Json::Bool(true)), "{}", written.to_text());
    host.finish();
    let after = entries(&fresh.0);
    let added = ["desen.package/pages", "desen.package/pages/fresh.dsn"];
    assert_eq!(after, saved(&before, &after, &[], &added, &[]));
    assert_eq!(fresh.read("desen.package/pages/fresh.dsn"), "page fresh\n");
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/fresh.dsn")),
        ("before", Json::Null),
        ("after", stamp(b"page fresh\n")),
    ])]);
    assert_eq!(result(&written).get("files"), Some(&files), "{}", written.to_text());

    // A renamed page: its old, non-canonical file goes, its new one comes.
    let renamed = Project::new("removed");
    let before = entries(&renamed.0);
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&renamed, &args);
    let rename =
        object(vec![("op", text("rename")), ("target", text("pages/other.dsn")), ("name", text("renamed"))]);
    let accepted = host.send(&apply("1", vec![rename]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    let written = host.send(&host_save("save", 1.0));
    assert_eq!(written.get("ok"), Some(&Json::Bool(true)), "{}", written.to_text());
    host.finish();
    let after = entries(&renamed.0);
    let (added, removed) = (["desen.package/pages/renamed.dsn"], ["desen.package/pages/other.dsn"]);
    assert_eq!(after, saved(&before, &after, &[], &added, &removed));
    let page = renamed.read("desen.package/pages/renamed.dsn");
    assert!(page.starts_with("page renamed\n") && page.contains("\"Raw\""), "{page}");
    let files = Json::Array(vec![
        object(vec![
            ("path", text("pages/other.dsn")),
            ("before", stamp(OTHER.as_bytes())),
            ("after", Json::Null),
        ]),
        object(vec![
            ("path", text("pages/renamed.dsn")),
            ("before", Json::Null),
            ("after", stamp(page.as_bytes())),
        ]),
    ]);
    assert_eq!(result(&written).get("files"), Some(&files), "{}", written.to_text());
}

/// `expected_sequence` must be the last checkpoint: a change set the model
/// reviewed before a later checkpoint closed is not saved, nor one ahead
/// of it, and neither writes. Before any checkpoint there is nothing to
/// save, whatever sequence is given.
#[test]
fn api_package_save_refuses_a_sequence_behind_or_ahead_of_the_last_checkpoint() {
    let project = Project::new("sequence");
    let before = project.tree();
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let refused = |response: &Json, expected: &str| {
        assert_eq!(response.get("ok"), Some(&Json::Bool(false)), "{}", response.to_text());
        assert_eq!(code(response), Some(&text(expected)), "{}", response.to_text());
    };
    refused(&host.send(&host_save("early", 3.0)), "nothing-to-save");
    for (revision, value) in [("1", "First"), ("2", "Second")] {
        let accepted =
            host.send(&apply(revision, vec![set("pages/home.dsn#home@content.text.value", value)]));
        assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    }
    refused(&host.send(&host_save("behind", 1.0)), "stale-sequence");
    refused(&host.send(&host_save("ahead", 3.0)), "stale-sequence");
    assert_eq!(project.tree(), before);
    let written = host.send(&host_save("last", 2.0));
    assert_eq!(result(&written).get("sequence"), Some(&Json::Number(2.0)), "{}", written.to_text());
    assert!(project.read("desen.package/pages/home.dsn").contains("\"Second\""));
    host.finish();
}

/// A line whose top-level object has a `host` member is the host's, even
/// when the shared reader refuses it: each refusal comes in the host's
/// envelope, a refused id as `null`. The MCP save tool refuses arguments
/// it does not take as a tool error.
#[test]
fn package_host_answers_refused_host_requests_in_the_host_envelope() {
    let project = Project::new("envelope");
    let before = project.tree();
    let refusals: [(&str, Option<&str>, &str); 11] = [
        (
            r#"{"host":1,"id":"fraction","method":"save","expected_sequence":1.5}"#,
            Some("fraction"),
            "invalid-request",
        ),
        (
            r#"{"host":1,"id":"negative","method":"save","expected_sequence":-1}"#,
            Some("negative"),
            "invalid-request",
        ),
        (
            r#"{"host":1,"id":"text","method":"save","expected_sequence":"1"}"#,
            Some("text"),
            "invalid-request",
        ),
        (r#"{"host":1,"id":"missing","method":"save"}"#, Some("missing"), "invalid-request"),
        (
            r#"{"host":1,"id":"extra","method":"save","expected_sequence":1,"force":true}"#,
            Some("extra"),
            "invalid-request",
        ),
        (
            r#"{"host":2,"id":"version","method":"save","expected_sequence":1}"#,
            Some("version"),
            "unsupported-host",
        ),
        (
            r#"{"host":"1","id":"spelling","method":"save","expected_sequence":1}"#,
            Some("spelling"),
            "unsupported-host",
        ),
        (r#"{"host":1,"id":"load","method":"load"}"#, Some("load"), "unsupported-method"),
        (r#"{"host":1,"id":"method"}"#, Some("method"), "invalid-request"),
        (r#"{"host":1,"id":1.5,"method":"save","expected_sequence":1}"#, None, "invalid-request"),
        (
            r#"{"host":1,"id":9007199254740993,"method":"save","expected_sequence":1}"#,
            None,
            "invalid-request",
        ),
    ];
    let input: Vec<u8> = refusals.iter().flat_map(|(line, _, _)| format!("{line}\n").into_bytes()).collect();
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let replies = served(&run_in(&project.0, &args, &input));
    assert_eq!(replies.len(), refusals.len(), "{replies:?}");
    for ((line, id, expected), reply) in refusals.iter().zip(&replies) {
        assert_eq!(reply.get("host"), Some(&Json::Number(1.0)), "{line}: {}", reply.to_text());
        assert_eq!(reply.get("id"), Some(&id.map_or(Json::Null, text)), "{line}: {}", reply.to_text());
        assert_eq!(reply.get("revision"), Some(&text("1")), "{line}: {}", reply.to_text());
        assert_eq!(reply.get("ok"), Some(&Json::Bool(false)), "{line}: {}", reply.to_text());
        assert_eq!(code(reply), Some(&text(expected)), "{line}: {}", reply.to_text());
    }

    let mut args = vec!["mcp"];
    args.extend(EXISTING);
    let replies = served(&run_in(
        &project.0,
        &args,
        &lines(&[
            initialize(),
            initialized(),
            save_tool("empty", object(Vec::new())),
            save_tool("text", object(vec![("expected_sequence", text("1"))])),
            save_tool(
                "extra",
                object(vec![("expected_sequence", Json::Number(1.0)), ("force", Json::Bool(true))]),
            ),
        ]),
    ));
    assert_eq!(replies.len(), 4, "{replies:?}");
    for reply in &replies[1..] {
        assert_eq!(is_error(reply), Some(&Json::Bool(true)), "{}", reply.to_text());
        assert_eq!(content(reply).get("host"), Some(&Json::Number(1.0)), "{}", reply.to_text());
        assert_eq!(code(content(reply)), Some(&text("invalid-request")), "{}", reply.to_text());
    }
    assert_eq!(project.tree(), before);
}

/// 09 §11 item 9: a package folder the host cannot read is a usage error
/// (`2`), like one it cannot find; stdout stays empty.
#[cfg(unix)]
#[test]
fn package_host_exits_2_for_a_package_folder_it_cannot_read() {
    let project = Project::new("unreadable");
    set_mode(&project.package(), 0o000);
    let _unlock = Unlock(project.package());
    // A process that may read every folder cannot show this refusal.
    if fs::read_dir(project.package()).is_ok() {
        return;
    }
    for command in ["api", "mcp"] {
        let mut args = vec![command];
        args.extend(EXISTING);
        let output = run_in(&project.0, &args, &lines(&[authoring("capabilities", Vec::new())]));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "desen {command}: {stderr}");
        assert!(stderr.contains("cannot read desen.package"), "desen {command}: {stderr}");
        assert!(output.stdout.is_empty(), "desen {command}");
    }
}

/// A package whose files are not where its opened document prints them,
/// such as a legacy `screens/` page that core reads into `pages/`, is
/// refused at start with both paths named: a save would write the printed
/// file beside the one the folder has.
#[test]
fn package_host_refuses_a_package_whose_files_are_not_where_its_document_prints_them() {
    let project = Project::new("legacy");
    fs::remove_dir_all(project.package().join("pages")).unwrap();
    fs::create_dir(project.package().join("screens")).unwrap();
    project.write(
        "desen.package/screens/home.dsn",
        "thing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  content.text.value: \"Original\"\n",
    );
    let before = project.tree();
    for command in ["api", "mcp"] {
        let mut args = vec![command];
        args.extend(EXISTING);
        let output = run_in(&project.0, &args, &lines(&[authoring("capabilities", Vec::new())]));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "desen {command}: {stderr}");
        for path in ["screens/home.dsn", "pages/home.dsn"] {
            assert!(stderr.contains(path), "desen {command}: {path} is missing: {stderr}");
        }
        assert!(output.stdout.is_empty(), "desen {command}");
    }
    assert_eq!(project.tree(), before);
}

/// A save that cannot complete puts back every file it had written, from
/// the bytes the host read, keeping their modes, and names them; the
/// folder is then as it was, and a later save still writes.
#[cfg(unix)]
#[test]
fn api_package_save_that_cannot_complete_restores_what_it_wrote() {
    let project = Project::new("restore");
    let templates = project.package().join("templates");
    fs::create_dir(&templates).unwrap();
    set_mode(&project.package().join("pages/home.dsn"), 0o640);
    set_mode(&templates, 0o555);
    let _unlock = Unlock(templates.clone());
    // A process that may write every folder cannot show this failure.
    if fs::write(templates.join("probe.dsn"), "").is_ok() {
        return;
    }
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let create = object(vec![("op", text("create")), ("kind", text("template")), ("name", text("card"))]);
    let accepted =
        host.send(&apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model"), create]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    let before = entries(&project.0);
    let failed = host.send(&host_save("save", 1.0));
    assert_eq!(code(&failed), Some(&text("write-failed")), "{}", failed.to_text());
    let message = message(&failed);
    assert!(
        message.contains("templates/card.dsn") && message.contains("restored pages/home.dsn"),
        "{message}"
    );
    let after = entries(&project.0);
    assert_eq!(after, saved(&before, &after, &["desen.package/pages/home.dsn"], &[], &[]));
    assert_eq!(project.read("desen.package/pages/home.dsn"), HOME);

    set_mode(&templates, 0o755);
    let written = host.send(&host_save("retry", 1.0));
    assert_eq!(result(&written).get("written"), Some(&Json::Bool(true)), "{}", written.to_text());
    assert!(project.read("desen.package/templates/card.dsn").starts_with("thing card\n"));
    assert!(project.read("desen.package/pages/home.dsn").contains("\"Model\""));
    host.finish();
}

/// The `changes` result of the host's session.
fn journal(host: &mut Host) -> Json {
    let response = host.send(&authoring("changes", Vec::new()));
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    result(&response).clone()
}

/// A `set` of a value written as Desen source or a JSON number.
fn set_value(target: &str, value: Json) -> Json {
    object(vec![("op", text("set")), ("target", text(target)), ("value", value)])
}

/// `desen check --package desen.package` in the project folder: exit 0,
/// a fresh open and check of the saved folder.
fn checked(project: &Project) {
    let output = run_in(&project.0, &["check", "--package", "desen.package"], b"");
    let report =
        format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{report}");
}

/// The change journal holds the changes since the last save: each save
/// the host makes after a checkpoint acknowledges it. Edits whose journal
/// would together pass the budget, one request's bytes, are each saved,
/// and the folder ends with the accepted document. Every page they write
/// stays within a `.dsn` file's 1 MiB (02 §2 item 6): `desen check` opens
/// and checks the saved folder.
#[test]
fn api_package_saves_keep_the_change_journal_to_the_changes_since_the_last_save() {
    let project = Project::new("budget");
    // Five edits of this many characters pass the journal's budget
    // together; each fits alone. Each spreads them over sixteen pages, so
    // that every page's file stays within its limit.
    let (size, pages) = (MAX_REQUEST_BYTES * 2 / 9, 16);
    for page in 0..pages {
        let source = format!(
            "page part{page}\n\nthing part{page}\n  geometry.size.width: 100\n  geometry.size.height: 100\n  content.text.value: \"Original\"\n"
        );
        project.write(&format!("desen.package/pages/part{page}.dsn"), &source);
    }
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    for (index, letter) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
        let value = letter.repeat(size / pages);
        let commands = (0..pages)
            .map(|page| set(&format!("pages/part{page}.dsn#part{page}@content.text.value"), &value))
            .collect();
        let revision = (index + 1).to_string();
        let accepted = host.send(&apply(&revision, commands));
        assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{letter}: {:?}", code(&accepted));
        let sequence = (index + 1) as f64;
        let saved = host.send(&host_save(letter, sequence));
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{letter}: {:?}", code(&saved));
        assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{letter}");
        assert_eq!(result(&saved).get("sequence"), Some(&Json::Number(sequence)), "{letter}");
    }
    let inspected = host.send(&authoring("inspect", Vec::new()));
    for page in 0..pages {
        let path = format!("pages/part{page}.dsn");
        let saved = project.read(&format!("desen.package/{path}"));
        assert!(saved == source(&inspected, &path), "the folder does not hold the accepted {path}");
        assert!(saved.contains(&"e".repeat(size / pages)), "{path}: {} bytes", saved.len());
    }
    let journal = journal(&mut host);
    assert_eq!(journal.get("acknowledged"), Some(&Json::Number(5.0)));
    assert_eq!(journal.get("checkpoints"), Some(&Json::Array(Vec::new())));
    host.finish();
    checked(&project);
}

/// A save writes the closed checkpoints and acknowledges them; the
/// accepted transactions after them stay pending across it, with why they
/// wait, and once repaired they close and are saved in turn.
#[test]
fn api_package_save_keeps_a_pending_tail_across_the_acknowledgement_until_it_is_repaired() {
    let project = Project::new("tail");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let line = "pages/home.dsn#home@content.text.value";
    let first = host.send(&apply("1", vec![set(line, "First")]));
    assert_eq!(first.get("ok"), Some(&Json::Bool(true)), "{}", first.to_text());
    // A hole is an unfinished value: its document does not run, so it waits.
    let hole = set_value(line, object(vec![("$desen", text("?"))]));
    let waiting = host.send(&apply("2", vec![hole]));
    assert_eq!(waiting.get("ok"), Some(&Json::Bool(true)), "{}", waiting.to_text());
    let saved = host.send(&host_save("first", 1.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    let saved = result(&saved);
    assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(saved.get("transactions"), Some(&Json::Number(1.0)));
    assert_eq!(saved.get("pending"), Some(&Json::Number(1.0)));
    assert!(project.read("desen.package/pages/home.dsn").contains("\"First\""));

    let after = journal(&mut host);
    assert_eq!(after.get("acknowledged"), Some(&Json::Number(1.0)), "{}", after.to_text());
    assert_eq!(after.get("sequence"), Some(&Json::Number(1.0)));
    assert_eq!(after.get("checkpoints"), Some(&Json::Array(Vec::new())));
    let pending = after.get("pending").unwrap();
    assert_eq!(pending.get("transactions"), Some(&Json::Number(1.0)), "{}", after.to_text());
    let refusal = pending.get("refusal").and_then(|refusal| refusal.get("code"));
    assert_eq!(refusal, Some(&text("not-runnable")), "{}", after.to_text());

    // The repair closes the next checkpoint over the tail and itself.
    let repaired = host.send(&apply("3", vec![set(line, "Repaired")]));
    assert_eq!(repaired.get("ok"), Some(&Json::Bool(true)), "{}", repaired.to_text());
    let saved = host.send(&host_save("repaired", 2.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    let saved = result(&saved);
    assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(saved.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(saved.get("transactions"), Some(&Json::Number(2.0)));
    assert_eq!(saved.get("pending"), Some(&Json::Number(0.0)));
    let home = project.read("desen.package/pages/home.dsn");
    assert!(home.contains("\"Repaired\""), "{home}");
    assert_eq!(home, source(&host.send(&authoring("inspect", Vec::new())), "pages/home.dsn"));
    host.finish();
}

/// In new work the page the session made stays its own after it is saved
/// and acknowledged: a later edit of it is accepted and saved, and a page
/// the folder had before is still outside the work.
#[test]
fn api_package_new_work_still_owns_a_saved_page_after_the_acknowledgement() {
    let project = Project::new("owned");
    let mut host = Host::start(&project, &["api", "--package", "desen.package", "--mode", "new"]);
    let create = object(vec![("op", text("create")), ("kind", text("page")), ("name", text("landing"))]);
    let created = host.send(&apply("1", vec![create]));
    assert_eq!(created.get("ok"), Some(&Json::Bool(true)), "{}", created.to_text());
    let saved = host.send(&host_save("page", 1.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(project.read("desen.package/pages/landing.dsn"), "page landing\n");
    let after = journal(&mut host);
    assert_eq!(after.get("acknowledged"), Some(&Json::Number(1.0)), "{}", after.to_text());

    let hero = object(vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("area")), ("target", text("pages/landing.dsn"))])),
        ("name", text("hero")),
    ]);
    let width = set_value("pages/landing.dsn#hero@geometry.size.width", Json::Number(390.0));
    let owned = host.send(&apply("2", vec![hero, width]));
    assert_eq!(owned.get("ok"), Some(&Json::Bool(true)), "{}", owned.to_text());
    let outside = host.send(&apply("3", vec![set("pages/home.dsn#home@content.text.value", "Outside")]));
    assert_eq!(code(&outside), Some(&text("out-of-scope")), "{}", outside.to_text());
    let saved = host.send(&host_save("hero", 2.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(1.0)), "{}", saved.to_text());
    let landing = project.read("desen.package/pages/landing.dsn");
    assert!(landing.contains("thing hero") && landing.contains("geometry.size.width: 390"), "{landing}");
    assert_eq!(project.read("desen.package/pages/home.dsn"), HOME);
    host.finish();
}

/// A selection follows its root through a rename that was saved and
/// acknowledged: an edit inside the renamed root is accepted and saved,
/// and one outside it is still refused.
#[test]
fn api_package_selection_follows_a_root_renamed_and_saved_before() {
    let project = Project::new("renamed-root");
    let args = ["api", "--package", "desen.package", "--mode", "selection", "--root", "pages/home.dsn#aside"];
    let mut host = Host::start(&project, &args);
    let rename = object(vec![
        ("op", text("rename")),
        ("target", text("pages/home.dsn#aside")),
        ("name", text("side")),
    ]);
    let renamed = host.send(&apply("1", vec![rename]));
    assert_eq!(renamed.get("ok"), Some(&Json::Bool(true)), "{}", renamed.to_text());
    let saved = host.send(&host_save("rename", 1.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert!(home.contains("thing side") && !home.contains("thing aside"), "{home}");
    let after = journal(&mut host);
    assert_eq!(after.get("acknowledged"), Some(&Json::Number(1.0)), "{}", after.to_text());

    let inside = host.send(&apply("2", vec![set("pages/home.dsn#side@content.text.value", "Inside")]));
    assert_eq!(inside.get("ok"), Some(&Json::Bool(true)), "{}", inside.to_text());
    let outside = host.send(&apply("3", vec![set("pages/home.dsn#home@content.text.value", "Outside")]));
    assert_eq!(code(&outside), Some(&text("out-of-scope")), "{}", outside.to_text());
    let saved = host.send(&host_save("inside", 2.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(1.0)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert!(
        home.contains("\"Inside\"") && home.contains("\"Original\"") && !home.contains("Outside"),
        "{home}"
    );
    host.finish();
}

/// The host acknowledges only what it stored: after a refused save
/// (stale sequence, stale disk, a failed write) the journal keeps its base,
/// and the next save writes the whole change since the last successful one.
#[test]
fn api_package_save_acknowledges_nothing_it_did_not_store() {
    let project = Project::new("unacknowledged");
    let templates = project.package().join("templates");
    fs::create_dir(&templates).unwrap();
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let refused = |response: &Json, expected: &str| {
        assert_eq!(response.get("ok"), Some(&Json::Bool(false)), "{}", response.to_text());
        assert_eq!(code(response), Some(&text(expected)), "{}", response.to_text());
    };
    let first = host.send(&apply("1", vec![set("pages/home.dsn#home@content.text.value", "First")]));
    assert_eq!(first.get("ok"), Some(&Json::Bool(true)), "{}", first.to_text());
    let saved = host.send(&host_save("first", 1.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    let stored = project.read("desen.package/pages/home.dsn");
    let second = host.send(&apply("2", vec![set("pages/home.dsn#aside@content.text.value", "Second")]));
    assert_eq!(second.get("ok"), Some(&Json::Bool(true)), "{}", second.to_text());
    refused(&host.send(&host_save("behind", 1.0)), "stale-sequence");
    project.write("desen.package/pages/other.dsn", "page other\n");
    refused(&host.send(&host_save("stale", 2.0)), "stale-disk");
    let kept = journal(&mut host);
    assert_eq!(kept.get("acknowledged"), Some(&Json::Number(1.0)), "{}", kept.to_text());
    let Some(Json::Array(held)) = kept.get("checkpoints") else { panic!("{}", kept.to_text()) };
    assert_eq!(held.len(), 1, "{}", kept.to_text());
    assert_eq!(held[0].get("sequence"), Some(&Json::Number(2.0)));

    // Once the disk is as the host stored it, the save writes everything
    // since the last successful save.
    project.write("desen.package/pages/other.dsn", OTHER);
    let saved = host.send(&host_save("restored", 2.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/home.dsn")),
        ("before", stamp(stored.as_bytes())),
        ("after", stamp(home.as_bytes())),
    ])]);
    assert_eq!(result(&saved).get("files"), Some(&files), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(1.0)), "{}", saved.to_text());
    assert!(home.contains("\"First\"") && home.contains("\"Second\""), "{home}");
    assert_eq!(journal(&mut host).get("acknowledged"), Some(&Json::Number(2.0)));

    // A write that fails is not acknowledged either.
    #[cfg(unix)]
    {
        set_mode(&templates, 0o555);
        let _unlock = Unlock(templates.clone());
        // A process that may write every folder cannot show this failure.
        if fs::write(templates.join("probe.dsn"), "").is_err() {
            let create =
                object(vec![("op", text("create")), ("kind", text("template")), ("name", text("card"))]);
            let accepted = host.send(&apply("3", vec![create]));
            assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
            refused(&host.send(&host_save("failed", 3.0)), "write-failed");
            assert_eq!(journal(&mut host).get("acknowledged"), Some(&Json::Number(2.0)));
            set_mode(&templates, 0o755);
            let saved = host.send(&host_save("retry", 3.0));
            assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
            assert_eq!(journal(&mut host).get("acknowledged"), Some(&Json::Number(3.0)));
        }
    }
    host.finish();
}

/// A change whose page a fresh open refuses, past a `.dsn` file's 1 MiB
/// (02 §2 item 6), closes no checkpoint: the save has nothing to write,
/// the folder stays as it was and the pending refusal carries the
/// reader's D6008. Once the page fits again the save writes it, and
/// `desen check` opens and checks the folder.
#[test]
fn api_package_save_never_writes_a_page_a_fresh_open_refuses() {
    let project = Project::new("oversized");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let before = project.tree();
    let line = "pages/home.dsn#home@content.text.value";
    let accepted = host.send(&apply("1", vec![set(line, &"x".repeat(1 << 20))]));
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{:?}", code(&accepted));
    let refused = host.send(&host_save("oversized", 1.0));
    assert_eq!(code(&refused), Some(&text("nothing-to-save")), "{}", refused.to_text());
    assert!(project.tree() == before, "the folder changed");
    let waiting = journal(&mut host);
    let pending = waiting.get("pending").unwrap();
    let refusal = pending.get("refusal").unwrap();
    assert_eq!(refusal.get("code"), Some(&text("not-openable")), "{}", pending.to_text());
    let Some(Json::Array(diagnostics)) = refusal.get("diagnostics") else { panic!("{}", pending.to_text()) };
    let found: Vec<(Option<&Json>, Option<&Json>)> =
        diagnostics.iter().map(|diagnostic| (diagnostic.get("code"), diagnostic.get("file"))).collect();
    assert_eq!(found, [(Some(&text("D6008")), Some(&text("pages/home.dsn")))]);

    let fits = host.send(&apply("2", vec![set(line, "Fits")]));
    assert_eq!(fits.get("ok"), Some(&Json::Bool(true)), "{}", fits.to_text());
    let saved = host.send(&host_save("fits", 1.0));
    assert_eq!(saved.get("ok"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(2.0)), "{}", saved.to_text());
    assert!(project.read("desen.package/pages/home.dsn").contains("\"Fits\""));
    host.finish();
    checked(&project);
}

/// A save stopped part way, by a signal or a power loss, leaves its hidden
/// staging folder beside the package, with the originals it moved out. The
/// host does not start beside one: both commands exit 1 naming each
/// leftover folder, write nothing to stdout and delete nothing. Another
/// package's staging folder is not this package's.
#[test]
fn package_host_refuses_to_start_beside_a_leftover_save_staging_folder() {
    let project = Project::new("leftover");
    let leftovers = [project.0.join(".desen.package.save-41-0"), project.0.join(".desen.package.save-41-1")];
    for leftover in &leftovers {
        fs::create_dir(leftover).unwrap();
    }
    fs::write(leftovers[0].join("moved-0"), HOME).unwrap();
    fs::create_dir(project.0.join(".other.save-41-0")).unwrap();
    let before = project.tree();
    for command in ["api", "mcp"] {
        let mut args = vec![command];
        args.extend(EXISTING);
        let output = run_in(&project.0, &args, &lines(&[authoring("capabilities", Vec::new())]));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "desen {command}: {stderr}");
        for leftover in &leftovers {
            let named = fs::canonicalize(leftover).unwrap().display().to_string();
            assert!(stderr.contains(&named), "desen {command}: {named} is missing: {stderr}");
        }
        assert!(!stderr.contains(".other.save"), "desen {command}: {stderr}");
        assert!(output.stdout.is_empty(), "desen {command}");
    }
    assert_eq!(project.tree(), before);
}

/// The save writes file by file and never replaces the package folder, so
/// a package that is the working directory opens and saves like any other.
#[test]
fn package_host_opens_and_saves_the_package_that_is_its_working_directory() {
    let project = Project::new("working-directory");
    let output = run_in(
        &project.package(),
        &["api", "--package", ".", "--mode", "existing"],
        &lines(&[
            apply("1", vec![set("pages/home.dsn#home@content.text.value", "Model")]),
            host_save("save", 1.0),
        ]),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    let replies = served(&output);
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(result(&replies[1]).get("written"), Some(&Json::Bool(true)), "{}", replies[1].to_text());
    assert!(project.read("desen.package/pages/home.dsn").contains("\"Model\""));
    assert_eq!(project.read("bindings.json"), BINDINGS);
}

/// Over the general protocol a client may add a thing without a name; the
/// review blocks it until a `rename` with a name targets that node, the one
/// the add selected. The pending tail then closes into a checkpoint and the
/// save writes it.
#[test]
fn api_package_saves_an_unnamed_add_once_a_named_rename_names_its_node() {
    let project = Project::new("named");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let unnamed = object(vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))])),
    ]);
    let added = host.send(&apply("1", vec![unnamed]));
    assert_eq!(added.get("ok"), Some(&Json::Bool(true)), "{}", added.to_text());
    let Some(Json::String(made)) = result(&added).get("selection").cloned() else {
        panic!("the add selected nothing: {}", added.to_text())
    };
    let blocked = journal(&mut host);
    let Some(Json::Array(blocking)) = blocked.get("pending").and_then(|pending| pending.get("blocking"))
    else {
        panic!("{}", blocked.to_text())
    };
    let codes: Vec<Option<&Json>> = blocking.iter().map(|finding| finding.get("code")).collect();
    assert_eq!(codes, [Some(&text("unnamed-add"))], "{}", blocked.to_text());

    let rename = object(vec![("op", text("rename")), ("target", text(&made)), ("name", text("subtitle"))]);
    let renamed = host.send(&apply("2", vec![rename]));
    assert_eq!(renamed.get("ok"), Some(&Json::Bool(true)), "{}", renamed.to_text());
    let closed = journal(&mut host);
    assert_eq!(closed.get("sequence"), Some(&Json::Number(1.0)), "{}", closed.to_text());
    let saved = host.send(&host_save("save", 1.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(2.0)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert!(home.contains("thing subtitle"), "{home}");
    host.finish();
}

/// An atomic transaction whose contract type is an error alone (D4001)
/// until its member uses it, with an `add` without a name: the host's
/// session accepts it, as `run-commands` checks only the final candidate,
/// and the add blocks across an unrelated named rename. The node the add
/// selected is then named, and later another such add's node deleted:
/// each time the finding is gone, the pending tail closes and the save
/// writes it, and the saved folder opens and checks.
#[test]
fn api_package_saves_an_unnamed_add_of_a_batch_whose_step_is_invalid_alone_once_its_node_is_repaired() {
    let project = Project::new("batch-trace");
    let mut args = vec!["api"];
    args.extend(EXISTING);
    let mut host = Host::start(&project, &args);
    let blocking = |journal: &Json| -> Vec<Json> {
        match journal.get("pending").and_then(|pending| pending.get("blocking")) {
            Some(Json::Array(findings)) => {
                findings.iter().filter_map(|finding| finding.get("code")).cloned().collect()
            }
            _ => panic!("{}", journal.to_text()),
        }
    };
    let unnamed = object(vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))])),
    ]);
    let batch = |kind: &str, member: &str| {
        vec![
            object(vec![("op", text("create")), ("kind", text("contract-type")), ("name", text(kind))]),
            object(vec![
                ("op", text("create")),
                ("kind", text("action-member")),
                ("name", text(member)),
                ("type", object(vec![("$type", text(kind))])),
            ]),
            unnamed.clone(),
        ]
    };
    let alone = host.send(&apply("1", batch("Receipt", "send")[..1].to_vec()));
    assert_eq!(code(&alone), Some(&text("command-refused")), "{}", alone.to_text());
    assert!(alone.to_text().contains("D4001"), "{}", alone.to_text());

    let mut revision = 1;
    let mut next = |host: &mut Host, commands: Vec<Json>| {
        let response = host.send(&apply(&revision.to_string(), commands));
        assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
        revision += 1;
        response
    };
    let added = next(&mut host, batch("Receipt", "send"));
    let Some(Json::String(made)) = result(&added).get("selection").cloned() else {
        panic!("the add selected nothing: {}", added.to_text())
    };
    let aside = object(vec![
        ("op", text("rename")),
        ("target", text("pages/home.dsn#aside")),
        ("name", text("margin")),
    ]);
    next(&mut host, vec![aside]);
    let blocked = journal(&mut host);
    assert_eq!(blocked.get("sequence"), Some(&Json::Number(0.0)), "{}", blocked.to_text());
    assert_eq!(blocking(&blocked), [text("unnamed-add")], "{}", blocked.to_text());

    let rename = object(vec![("op", text("rename")), ("target", text(&made)), ("name", text("subtitle"))]);
    next(&mut host, vec![rename]);
    let closed = journal(&mut host);
    assert_eq!(closed.get("sequence"), Some(&Json::Number(1.0)), "{}", closed.to_text());
    let saved = host.send(&host_save("renamed", 1.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(3.0)), "{}", saved.to_text());
    let home = project.read("desen.package/pages/home.dsn");
    assert!(home.contains("thing subtitle") && home.contains("thing margin"), "{home}");
    assert!(project.read("desen.package/contract.dsn").contains("action send(): Receipt"));

    let added = next(&mut host, batch("Invoice", "bill"));
    let Some(Json::String(made)) = result(&added).get("selection").cloned() else {
        panic!("the add selected nothing: {}", added.to_text())
    };
    assert_eq!(blocking(&journal(&mut host)), [text("unnamed-add")]);
    let delete = object(vec![("op", text("delete")), ("target", text(&made))]);
    next(&mut host, vec![delete]);
    let closed = journal(&mut host);
    assert_eq!(closed.get("sequence"), Some(&Json::Number(2.0)), "{}", closed.to_text());
    let saved = host.send(&host_save("deleted", 2.0));
    assert_eq!(result(&saved).get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
    assert_eq!(result(&saved).get("transactions"), Some(&Json::Number(2.0)), "{}", saved.to_text());
    assert!(project.read("desen.package/contract.dsn").contains("action bill(): Invoice"));
    let inspected = host.send(&authoring("inspect", Vec::new()));
    assert_eq!(project.read("desen.package/pages/home.dsn"), source(&inspected, "pages/home.dsn"));
    host.finish();
    checked(&project);
}
