//! The native runner uses its own installed browser runtime and serves a
//! selected design without exposing the developer repository (09 §11).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use desen_core::base::archive::Archive;
use desen_core::base::json::{Json, parse as parse_json};
use desen_core::base::sha256::sha256;

const MANIFEST: &str =
    "desen 1\n\npackage example/preview\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  appearance.fill.color: #FFFFFF\n  structure.screen: true\n";
const BINDINGS: &str =
    r#"{"desen":1,"package":"example/preview","api":"https://api.example/","data":{},"actions":{}}"#;
const SCRIPTS: &[&str] =
    &["desen.js", "engine.js", "wire.js", "worker.js", "worker-engine.js", "http.js", "keys.js", "store.js"];
const INDEX: &str = include_str!("../../desen-shell-web/web/index.html");

struct Fixture {
    root: PathBuf,
    repository: PathBuf,
    source: PathBuf,
    web: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("desen-native-run-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let repository = root.join("repository");
        let source = repository.join("desen.package");
        let web = root.join("web");
        fs::create_dir_all(source.join("pages")).unwrap();
        fs::create_dir_all(&web).unwrap();
        fs::write(source.join("package.dsn"), MANIFEST).unwrap();
        fs::write(source.join("pages/home.dsn"), HOME).unwrap();
        fs::write(web.join("index.html"), INDEX).unwrap();
        fs::write(
            web.join("THIRD-PARTY-NOTICES.txt"),
            include_bytes!("../../desen-core/fonts/THIRD-PARTY-NOTICES.txt"),
        )
        .unwrap();
        fs::write(web.join("desen_shell_web.wasm"), [0, 97, 115, 109, 1, 0, 0, 0]).unwrap();
        for name in SCRIPTS {
            fs::write(web.join(name), format!("// installed {name}\n")).unwrap();
        }
        Fixture { root, repository, source, web }
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let binary = std::env::var_os("DESEN_TEST_RUN_CLI")
            .map(PathBuf::from)
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_desen").into());
        let mut command = Command::new(binary);
        command.arg("run").args(args).current_dir(cwd).env("DESEN_WEB_ROOT", &self.web);
        command
    }

    fn start(&self) -> Running {
        Running::start(self.command(&self.repository, &["--port", "0"]))
    }

    fn failure(&self, args: &[&str], code: i32, message: &str) {
        let mut child = self
            .command(&self.repository, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                child.kill().unwrap();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct Running {
    child: Child,
    address: SocketAddr,
    advertised: String,
    diagnostics: Receiver<String>,
    stdout_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl Running {
    fn start(mut command: Command) -> Self {
        let public_origin = command
            .get_args()
            .any(|arg| arg.to_str().is_some_and(|arg| arg == "--origin" || arg.starts_with("--origin=")));
        let proof = std::env::var_os("DESEN_PROOF_CLI_CHILD").map(|_| {
            let path = PathBuf::from(command.get_program()).canonicalize().unwrap();
            let digest = sha256(&fs::read(&path).unwrap())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            (path, digest)
        });
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        if let Some((path, digest)) = proof {
            let witness = Json::Object(
                [
                    ("program".into(), Json::String(path.to_str().unwrap().into())),
                    ("sha256".into(), Json::String(digest)),
                    ("pid".into(), Json::Number(f64::from(child.id()))),
                    ("parent_pid".into(), Json::Number(f64::from(std::process::id()))),
                ]
                .into(),
            );
            std::io::stderr()
                .write_all(format!("DESEN_CLI_CHILD {}\n", witness.to_text()).as_bytes())
                .unwrap();
        }
        let (sender, receiver) = mpsc::channel();
        let stdout = child.stdout.take().unwrap();
        let stdout_thread = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let _ = sender.send(line.unwrap());
            }
        });
        let (sender, diagnostics) = mpsc::channel();
        let stderr = child.stderr.take().unwrap();
        let stderr_thread = thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let _ = sender.send(line.unwrap());
            }
        });
        let line = receiver.recv_timeout(Duration::from_secs(10));
        let advertised = line
            .as_deref()
            .ok()
            .and_then(|line| line.strip_prefix("Running ")?.rsplit_once(" at ")?.1.strip_suffix('/'));
        let address = if public_origin {
            receiver
                .recv_timeout(Duration::from_secs(10))
                .ok()
                .and_then(|line| line.strip_prefix("Listening on http://")?.strip_suffix('/')?.parse().ok())
        } else {
            advertised.and_then(|url| url.strip_prefix("http://")?.split('/').next()?.parse().ok())
        };
        if address.is_none() || advertised.is_none() {
            let _ = child.kill();
            let _ = child.wait();
            stdout_thread.join().unwrap();
            stderr_thread.join().unwrap();
            panic!(
                "run did not print its HTTP address: {:?}; {}",
                line,
                diagnostics.try_iter().collect::<Vec<_>>().join("\n")
            );
        }
        let address = address.unwrap();
        Running {
            child,
            address,
            advertised: advertised.unwrap().into(),
            diagnostics,
            stdout_thread: Some(stdout_thread),
            stderr_thread: Some(stderr_thread),
        }
    }

    fn exchange(&self, method: &str, target: &str, headers: &[(&str, &str)]) -> Response {
        let host = self.address.to_string();
        let host = headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("host"))
            .map_or(host.as_str(), |(_, value)| *value);
        let mut head = format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\n");
        for (key, value) in headers.iter().filter(|(key, _)| !key.eq_ignore_ascii_case("host")) {
            head.push_str(&format!("{key}: {value}\r\n"));
        }
        head.push_str("\r\n");
        self.raw(head.as_bytes())
    }

    fn get(&self, target: &str) -> Response {
        self.exchange("GET", target, &[])
    }

    fn raw(&self, head: &[u8]) -> Response {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        stream.write_all(head).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').unwrap();
                (name.to_ascii_lowercase(), value.trim().to_string())
            })
            .collect();
        Response { status, headers, bytes: bytes[end + 4..].to_vec() }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(thread) = self.stdout_thread.take() {
            let _ = thread.join();
        }
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
    }
}

struct Response {
    status: u16,
    headers: BTreeMap<String, String>,
    bytes: Vec<u8>,
}

fn source_bytes(response: &Response, path: &str) -> Vec<u8> {
    assert_eq!(response.status, 200);
    Archive::read(&response.bytes).unwrap().get(path).unwrap().to_vec()
}

fn start_options(response: &Response) -> Json {
    assert_eq!(response.status, 200);
    assert!(!response.headers.contains_key("location"));
    let html = std::str::from_utf8(&response.bytes).unwrap();
    let json = html
        .split_once("<script type=\"application/json\" id=\"desen-start-options\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    parse_json(json).unwrap()
}

fn runtime_path(options: &Json) -> &str {
    match options.get("runtimePath") {
        Some(Json::String(path)) => path,
        value => panic!("the installed runtime needs its own content-versioned URL: {value:?}"),
    }
}

#[test]
fn native_run_serves_exact_font_notices_in_its_immutable_runtime_namespace() {
    let f = Fixture::new();
    let expected = fs::read(f.web.join("THIRD-PARTY-NOTICES.txt")).unwrap();
    let running = f.start();
    let page = running.get("/");
    let options = start_options(&page);
    let prefix = runtime_path(&options);
    let url = format!("{prefix}THIRD-PARTY-NOTICES.txt");
    let reply = running.get(&url);
    assert_eq!(reply.status, 200, "a compiled runtime must deliver its font licenses");
    assert_eq!(reply.bytes, expected);
    assert_eq!(reply.headers["content-type"], "text/plain; charset=utf-8");
    assert_eq!(reply.headers["cache-control"], "public, max-age=31536000, immutable");
    let unchanged = running.exchange("GET", &url, &[("If-None-Match", &reply.headers["etag"])]);
    assert_eq!(unchanged.status, 304);
    assert!(unchanged.bytes.is_empty());
    fs::write(f.web.join("THIRD-PARTY-NOTICES.txt"), b"changed notice").unwrap();
    assert_eq!(running.get(&url).bytes, expected, "a running namespace keeps its immutable source cut");
    let reopened = f.start();
    let new_page = reopened.get("/");
    let new_options = start_options(&new_page);
    assert_ne!(runtime_path(&new_options), prefix, "font notice bytes participate in runtime identity");
}

#[test]
fn native_run_versions_and_preloads_one_immutable_runtime_without_caching_project_data() {
    let f = Fixture::new();
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let running = f.start();
    let page = running.get("/");
    let options = start_options(&page);
    let prefix = runtime_path(&options);
    let hash = prefix.strip_prefix("/_desen/runtime/").unwrap().strip_suffix('/').unwrap();
    assert_eq!(hash.len(), 64);
    assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let html = std::str::from_utf8(&page.bytes).unwrap();
    for name in SCRIPTS.iter().copied().chain(["desen_shell_web.wasm"]) {
        let url = format!("{prefix}{name}");
        let reply = running.get(&url);
        assert_eq!(reply.status, 200, "{url}");
        assert_eq!(reply.bytes, fs::read(f.web.join(name)).unwrap());
        assert_eq!(reply.headers["cache-control"], "public, max-age=31536000, immutable");
        assert_eq!(running.exchange("GET", &url, &[("Origin", "https://foreign.example")]).status, 403);
        let unchanged = running.exchange("GET", &url, &[("If-None-Match", &reply.headers["etag"])]);
        assert_eq!(unchanged.status, 304);
        assert_eq!(unchanged.headers["cache-control"], reply.headers["cache-control"]);
        assert!(unchanged.bytes.is_empty());
        let head = running.exchange("HEAD", &url, &[]);
        assert_eq!(head.status, 200);
        assert!(head.bytes.is_empty());
        assert_eq!(head.headers["content-length"], reply.bytes.len().to_string());
        let preload = if name.ends_with(".js") {
            format!("<link rel=\"modulepreload\" href=\"{url}\">")
        } else {
            format!(
                "<link rel=\"preload\" href=\"{url}\" as=\"fetch\" type=\"application/wasm\" crossorigin=\"anonymous\">"
            )
        };
        assert!(html.split_once("</head>").unwrap().0.contains(&preload), "{preload}");
    }
    assert_eq!(options.get("wasm"), Some(&Json::String(format!("{prefix}desen_shell_web.wasm"))));
    assert_eq!(page.headers["cache-control"], "no-cache");
    assert_eq!(running.get("/app.dsnpkg").headers["cache-control"], "no-cache");
    assert_eq!(running.get("/bindings.json").headers["cache-control"], "no-store");
    for leaf in ["index.html", "app.dsnpkg", "bindings.json", "../desen.js", "missing.js"] {
        assert_eq!(running.get(&format!("{prefix}{leaf}")).status, 404);
    }
}

#[test]
fn native_run_never_serves_new_runtime_bytes_at_a_previous_content_version() {
    let f = Fixture::new();
    let running = f.start();
    let first = start_options(&running.get("/"));
    let first_prefix = runtime_path(&first).to_string();
    drop(running);
    let unchanged = f.start();
    assert_eq!(runtime_path(&start_options(&unchanged.get("/"))), first_prefix);
    drop(unchanged);
    fs::write(f.web.join("wire.js"), "// upgraded wire module\n").unwrap();
    let upgraded = f.start();
    let next = start_options(&upgraded.get("/"));
    let next_prefix = runtime_path(&next);
    assert_ne!(next_prefix, first_prefix);
    for name in SCRIPTS.iter().copied().chain(["desen_shell_web.wasm"]) {
        assert_eq!(upgraded.get(&format!("{first_prefix}{name}")).status, 404);
        assert_eq!(upgraded.get(&format!("{next_prefix}{name}")).status, 200);
    }
    assert_eq!(upgraded.get(&format!("{next_prefix}wire.js")).bytes, b"// upgraded wire module\n");
    let legacy = upgraded.get("/wire.js");
    assert_eq!(legacy.headers["cache-control"], "no-cache");
    assert_eq!(legacy.bytes, b"// upgraded wire module\n");
}

#[test]
fn native_run_runtime_versions_survive_base_path_mounting_and_do_not_fall_back_to_routes() {
    let f = Fixture::new();
    let generic = "\nthing catchall\n  navigation.route: \"*\"\n  navigation.transition: instant\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n";
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}{generic}")).unwrap();
    let running = Running::start(f.command(&f.repository, &["--port", "0", "--base-path", "/docs/"]));
    let options = start_options(&running.get("/docs/"));
    let prefix = runtime_path(&options);
    assert!(prefix.starts_with("/docs/_desen/runtime/"));
    assert_eq!(running.get(&format!("{prefix}wire.js")).status, 200);
    for target in [
        "/_desen/runtime/wrong/wire.js",
        "/docs/_desen/runtime/wrong/wire.js",
        "/docs/_desen/runtime/",
        "/docs/_desen/runtime",
    ] {
        let reply = running.get(target);
        assert_eq!(reply.status, 404, "{target}");
        assert_eq!(reply.headers["cache-control"], "no-store");
    }
}

#[test]
fn native_run_rejects_authored_routes_overlapping_its_reserved_runtime_namespace() {
    let f = Fixture::new();
    for route in [
        "/_desen/runtime",
        "/_desen/runtime/:version/:file",
        "/:area/runtime/:version/:file",
        "/_desen/:kind/:version/:file",
        "/:area/:kind",
    ] {
        let source = format!(
            "{HOME}\nthing blocked\n  navigation.route: \"{route}\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: {{ $area: text, $kind: text, $version: text, $file: text }}\n  geometry.size.width: 320\n  geometry.size.height: 240\n"
        );
        fs::write(f.source.join("pages/home.dsn"), source).unwrap();
        f.failure(
            &["--port", "0"],
            1,
            &format!("authored route {route} overlaps the reserved web runtime path /_desen/runtime/"),
        );
    }
}

#[test]
fn native_run_warns_about_reserved_runtime_paths_without_removing_the_catchall_route() {
    let f = Fixture::new();
    let fallback = "\nthing fallback\n  navigation.route: \"*\"\n  navigation.transition: instant\n  structure.screen: true\n  geometry.size.width: 320\n  geometry.size.height: 240\n";
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}{fallback}")).unwrap();
    let running = f.start();
    let warning = running.diagnostics.recv_timeout(Duration::from_secs(2));
    assert!(
        warning.is_ok_and(|message| message.contains(
            "warning: the reserved web runtime path /_desen/runtime/ bypasses the authored * fallback route"
        )),
        "run must explain the reserved namespace before accepting the catchall route"
    );
    assert_eq!(running.get("/missing").status, 200);
    for target in ["/_desen/runtime", "/_desen/runtime/missing/wire.js"] {
        assert_eq!(running.get(target).status, 404);
    }
}

#[test]
fn native_run_preserves_typed_routes_that_cannot_match_the_reserved_runtime_namespace() {
    let f = Fixture::new();
    fs::write(f.source.join("types.dsn"), "type RuntimeId = number?\n").unwrap();
    let source = format!(
        "{HOME}\nthing numeric\n  navigation.route: \"/:id/runtime\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: {{ $id: RuntimeId }}\n  geometry.size.width: 320\n  geometry.size.height: 240\n\nthing flagroute\n  navigation.route: \"/_desen/:enabled\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: {{ $enabled: boolean }}\n  geometry.size.width: 320\n  geometry.size.height: 240\n\nthing symbolic\n  navigation.route: \"/:kind/runtime/:id\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: {{ $kind: cards | panels, $id: number }}\n  geometry.size.width: 320\n  geometry.size.height: 240\n"
    );
    fs::write(f.source.join("pages/home.dsn"), source).unwrap();
    let running = f.start();
    let options = start_options(&running.get("/"));
    let prefix = runtime_path(&options);
    assert_eq!(running.get(&format!("{prefix}wire.js")).status, 200);
    for target in ["/123/runtime", "/_desen/true", "/cards/runtime/42"] {
        assert_eq!(running.get(target).status, 200, "{target}");
    }
    for target in ["/_desen/runtime", "/_desen/runtime/"] {
        assert_eq!(running.get(target).status, 404, "{target}");
    }
    assert!(running.diagnostics.try_iter().next().is_none());
}

#[test]
fn native_run_bootstraps_the_selected_package_without_using_url_parameters() {
    let f = Fixture::new();
    let running = f.start();
    let root = running.get("/");
    let options = start_options(&root);
    assert_eq!(options.get("basePath"), Some(&Json::String("/".into())));
    assert_eq!(options.get("package"), Some(&Json::String("/app.dsnpkg".into())));
    assert_eq!(
        options.get("wasm"),
        Some(&Json::String(format!("{}desen_shell_web.wasm", runtime_path(&options))))
    );
    assert_eq!(options.get("fallback"), Some(&Json::Bool(false)));
    assert_eq!(options.get("bindings"), Some(&Json::Null));
    for query in [
        "?package=https://foreign.example/&bindings=data:text/plain,secret&fallback=1",
        "?bindings=%3C/script%3E%3Cscript%3Eattack()%3C/script%3E&wasm=wrong",
    ] {
        let reply = running.get(&format!("/{query}"));
        assert_eq!(reply.bytes, root.bytes);
        assert_eq!(start_options(&reply), options);
        assert!(!std::str::from_utf8(&reply.bytes).unwrap().contains("attack()"));
    }
}

#[test]
fn native_run_bootstrap_refuses_missing_or_repeated_options_slots() {
    let f = Fixture::new();
    assert_eq!(f.start().get("/").status, 200);
    fs::write(f.web.join("index.html"), "<canvas></canvas>").unwrap();
    f.failure(&["--port", "0"], 1, "exactly one Desen start options placeholder");
    fs::write(f.web.join("index.html"), format!("{INDEX}{INDEX}")).unwrap();
    f.failure(&["--port", "0"], 1, "exactly one Desen start options placeholder");
}

#[test]
fn native_run_revalidates_exact_runtime_bytes_across_runner_restarts() {
    let f = Fixture::new();
    let running = f.start();
    for name in ["desen.js", "desen_shell_web.wasm"] {
        let target = format!("/{name}");
        let first = running.get(&target);
        assert_eq!(first.status, 200);
        assert_eq!(first.headers["cache-control"], "no-cache");
        let digest = sha256(&first.bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        let tag = format!("\"{digest}\"");
        assert_eq!(first.headers["etag"], tag);
        for condition in [tag.clone(), format!("\"older\", W/{tag}"), "*".into()] {
            let unchanged = running.exchange("GET", &target, &[("If-None-Match", &condition)]);
            assert_eq!(unchanged.status, 304);
            assert!(unchanged.bytes.is_empty());
            assert_eq!(unchanged.headers["etag"], tag);
            assert!(!unchanged.headers.contains_key("content-length"));
        }
        let head = running.exchange("HEAD", &target, &[]);
        assert_eq!(head.status, 200);
        assert!(head.bytes.is_empty());
        assert_eq!(head.headers["content-length"], first.bytes.len().to_string());
    }
    let first = running.get("/desen.js");
    drop(running);
    fs::write(f.web.join("desen.js"), "// upgraded installed runtime\n").unwrap();
    let upgraded = f.start();
    let changed = upgraded.exchange("GET", "/desen.js", &[("If-None-Match", &first.headers["etag"])]);
    assert_eq!(changed.status, 200);
    assert_ne!(changed.headers["etag"], first.headers["etag"]);
    assert_eq!(changed.bytes, b"// upgraded installed runtime\n");
}

#[test]
fn native_run_revalidates_current_source_without_caching_bindings() {
    let f = Fixture::new();
    let running = f.start();
    let root = running.get("/");
    let archive = running.get("/app.dsnpkg");
    for (target, first) in [("/", &root), ("/app.dsnpkg", &archive)] {
        assert_eq!(first.headers["cache-control"], "no-cache");
        let unchanged = running.exchange("GET", target, &[("If-None-Match", &first.headers["etag"])]);
        assert_eq!(unchanged.status, 304);
        assert!(unchanged.bytes.is_empty());
    }
    let home = f.source.join("pages/home.dsn");
    let original_modified = fs::metadata(&home).unwrap().modified().unwrap();
    let changed_home = HOME.replace("320", "480");
    fs::write(&home, &changed_home).unwrap();
    // Same-length content with a restored timestamp must still invalidate.
    fs::OpenOptions::new()
        .write(true)
        .open(&home)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(original_modified))
        .unwrap();
    let changed = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &archive.headers["etag"])]);
    assert_eq!(changed.status, 200);
    assert_ne!(changed.headers["etag"], archive.headers["etag"]);
    assert_eq!(source_bytes(&changed, "pages/home.dsn"), changed_home.as_bytes());
    let extra_path = f.source.join("pages/extra.dsn");
    let extra = "page extra\n\nthing extra\n  geometry.size.width: 100\n  geometry.size.height: 100\n  structure.screen: true\n  navigation.route: \"/extra\"\n  navigation.transition: instant\n";
    fs::write(&extra_path, extra).unwrap();
    let added = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &changed.headers["etag"])]);
    assert_eq!(added.status, 200);
    assert_eq!(source_bytes(&added, "pages/extra.dsn"), extra.as_bytes());
    assert_eq!(running.get("/extra").status, 200);
    fs::write(&extra_path, extra.replace("/extra", "/other")).unwrap();
    assert_eq!(running.get("/extra").status, 404);
    assert_eq!(running.get("/other").status, 200);
    fs::remove_file(&extra_path).unwrap();
    assert_eq!(running.get("/other").status, 404);
    let removed = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &added.headers["etag"])]);
    assert_eq!(removed.status, 200);
    assert_eq!(removed.bytes, changed.bytes);
    fs::remove_file(&home).unwrap();
    let missing = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &changed.headers["etag"])]);
    assert_eq!(missing.status, 500);
    assert_eq!(missing.headers["cache-control"], "no-store");
    fs::write(&home, &changed_home).unwrap();
    assert_eq!(
        running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &changed.headers["etag"])]).status,
        304
    );
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let changed_html = running.exchange("GET", "/", &[("If-None-Match", &root.headers["etag"])]);
    assert_eq!(changed_html.status, 200);
    assert_ne!(changed_html.headers["etag"], root.headers["etag"]);
    assert_eq!(start_options(&changed_html).get("bindings"), Some(&Json::String("/bindings.json".into())));
    let private = running.exchange("GET", "/bindings.json", &[("If-None-Match", "*")]);
    assert_eq!(private.status, 200);
    assert_eq!(private.headers["cache-control"], "no-store");
    assert!(!private.headers.contains_key("etag"));
    assert_eq!(private.bytes, BINDINGS.as_bytes());
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}  bad.property: true\n")).unwrap();
    let invalid = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &changed.headers["etag"])]);
    assert_eq!(invalid.status, 500);
    assert_eq!(invalid.headers["cache-control"], "no-store");
    assert!(!invalid.bytes.starts_with(b"DSNPKG1"));
}

#[test]
fn native_run_serves_authored_routes_at_a_configured_base_path() {
    let f = Fixture::new();
    let details = "\nthing details\n  navigation.route: \"/cards/:slug\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: { $slug: text }\n  geometry.size.width: 320\n  geometry.size.height: 240\n";
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}{details}")).unwrap();
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let running = Running::start(f.command(
        &f.repository,
        &["--port", "0", "--origin", "https://preview.example", "--base-path", "/docs/"],
    ));
    assert_eq!(running.advertised, "https://preview.example/docs");
    let headers = [("Host", "preview.example")];
    for target in ["/docs/", "/docs/cards/a.b", "/docs/cards/%C3%B6?view=full"] {
        let reply = running.exchange("GET", target, &headers);
        let options = start_options(&reply);
        assert_eq!(options.get("basePath"), Some(&Json::String("/docs/".into())));
        assert_eq!(options.get("package"), Some(&Json::String("/docs/app.dsnpkg".into())));
        assert_eq!(
            options.get("wasm"),
            Some(&Json::String(format!("{}desen_shell_web.wasm", runtime_path(&options))))
        );
        assert_eq!(options.get("bindings"), Some(&Json::String("/docs/bindings.json".into())));
    }
    for target in ["/docs/desen.js", "/docs/app.dsnpkg", "/docs/bindings.json"] {
        assert_eq!(running.exchange("GET", target, &headers).status, 200);
    }
    for target in [
        "/",
        "/desen.js",
        "/docsevil/cards/test",
        "/docs/cards",
        "/docs/cards/a/other",
        "/docs/secret.dsn",
        "/docs/desen.package/package.dsn",
        "/docs/cards/%2e%2e",
    ] {
        assert_eq!(running.exchange("GET", target, &headers).status, 404, "{target}");
    }
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}{}", details.replace("/cards/", "/entries/")))
        .unwrap();
    assert_eq!(running.exchange("GET", "/docs/cards/test", &headers).status, 404);
    assert_eq!(running.exchange("GET", "/docs/entries/test", &headers).status, 200);
}

#[test]
fn native_run_reloads_authored_routes_with_decoded_segments_and_trailing_slashes() {
    let f = Fixture::new();
    let details = "\nthing details\n  navigation.route: \"/cards/:slug\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: { $slug: text }\n  geometry.size.width: 320\n  geometry.size.height: 240\n\nthing typed\n  navigation.route: \"/typed/:title/:count/:enabled/:mode\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: { $title: text, $count: number, $enabled: boolean, $mode: small | large, $query: text? }\n  geometry.size.width: 320\n  geometry.size.height: 240\n\nthing empty\n  navigation.route: \"/empty/:title/end\"\n  navigation.transition: instant\n  structure.screen: true\n  structure.parameters: { $title: text }\n  geometry.size.width: 320\n  geometry.size.height: 240\n";
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}{details}")).unwrap();
    let running = f.start();
    for target in [
        "/cards/title/",
        "/cards/%C3%A7%2Fa",
        "/cards/%5C",
        "/cards/%00",
        "/typed/a%2Fb/-12.5/true/large/?query=first&query=second&unknown=ignored",
        "/empty//end/",
    ] {
        let reply = running.get(target);
        assert_eq!(reply.status, 200, "{target}");
        assert_eq!(start_options(&reply).get("package"), Some(&Json::String("/app.dsnpkg".into())));
    }
    for target in ["/cards/%zz", "/cards/%C3", "/cards/%2e%2e", "/desen.package/package.dsn"] {
        assert_eq!(running.get(target).status, 404, "{target}");
    }
}

#[test]
fn native_run_redirects_the_mount_root_without_changing_query_or_origin() {
    let f = Fixture::new();
    let running = Running::start(f.command(
        &f.repository,
        &["--port", "0", "--origin", "https://preview.example", "--base-path", "/docs/"],
    ));
    let headers = [("Host", "preview.example")];
    let target = "/docs?view=full&query=%C3%B6%2F&query=next";
    let reply = running.exchange("GET", target, &headers);
    assert_eq!(reply.status, 308);
    assert_eq!(reply.headers["location"], "/docs/?view=full&query=%C3%B6%2F&query=next");
    assert_eq!(reply.headers["cache-control"], "no-store");
    assert!(!reply.headers.contains_key("etag"));
    let canonical = running.exchange("GET", &reply.headers["location"], &headers);
    assert_eq!(start_options(&canonical).get("basePath"), Some(&Json::String("/docs/".into())));
    let absolute = running.exchange("GET", &format!("https://preview.example{target}"), &headers);
    assert_eq!(absolute.headers["location"], reply.headers["location"]);
    let head = running.exchange("HEAD", target, &headers);
    assert_eq!(head.status, 308);
    assert_eq!(head.headers["location"], reply.headers["location"]);
    assert!(head.bytes.is_empty());
    assert_eq!(running.exchange("GET", target, &[("Host", "foreign.example")]).status, 403);
    assert_eq!(
        running
            .exchange("GET", target, &[("Host", "preview.example"), ("Origin", "https://foreign.example")])
            .status,
        403
    );
    assert_eq!(running.exchange("GET", "/docsevil", &headers).status, 404);
}

#[test]
fn native_run_validates_the_mount_path_without_relaxing_origin_checks() {
    let f = Fixture::new();
    let running = Running::start(f.command(
        &f.repository,
        &["--port", "0", "--origin", "https://preview.example", "--base-path", "/docs"],
    ));
    let reply = running.exchange("GET", "/docs/", &[("Host", "preview.example")]);
    assert_eq!(start_options(&reply).get("basePath"), Some(&Json::String("/docs/".into())));
    assert_eq!(running.exchange("GET", "/docs/desen.js", &[("Host", "foreign.example")]).status, 403);
    assert_eq!(
        running
            .exchange(
                "GET",
                "/docs/desen.js",
                &[("Host", "preview.example"), ("Origin", "https://foreign.example")]
            )
            .status,
        403
    );
    drop(running);
    for path in [
        "relative",
        "//",
        "/docs//",
        "/docs//other",
        "/./",
        "/docs/../",
        "/docs/%2e%2e/",
        "/docs/%2f/",
        "/docs/%5c/",
        "/docs/%00/",
        "/docs/%zz/",
        "/docs?query=1",
        "/docs#fragment",
        "/</script>/",
    ] {
        f.failure(&["--base-path", path, "--port", "0"], 2, "--base-path must be");
    }
    f.failure(&["--base-path", "/one", "--base-path", "/two", "--port", "0"], 2, "more than one base path");
}

#[test]
fn native_run_serves_the_installed_runtime_package_and_sibling_bindings() {
    let f = Fixture::new();
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let bin = f.root.join("bin");
    fs::create_dir(&bin).unwrap();
    let binary = bin.join("desen");
    fs::copy(env!("CARGO_BIN_EXE_desen"), &binary).unwrap();
    let mut command = Command::new(&binary);
    command
        .args(["run", "--port", "0"])
        .current_dir(&f.repository)
        .env_remove("DESEN_WEB_ROOT")
        .env("PATH", "");
    let running = Running::start(command);
    assert!(running.address.ip().is_loopback());
    let host = running.get("/");
    let options = start_options(&host);
    assert_eq!(options.get("package"), Some(&Json::String("/app.dsnpkg".into())));
    assert_eq!(
        options.get("wasm"),
        Some(&Json::String(format!("{}desen_shell_web.wasm", runtime_path(&options))))
    );
    assert_eq!(options.get("fallback"), Some(&Json::Bool(false)));
    assert_eq!(options.get("bindings"), Some(&Json::String("/bindings.json".into())));
    assert_eq!(host.headers["content-type"], "text/html; charset=utf-8");
    for name in SCRIPTS.iter().copied().chain(["desen_shell_web.wasm"]) {
        let asset = running.get(&format!("/{name}"));
        assert_eq!(asset.status, 200, "{name}");
        assert_eq!(asset.bytes, fs::read(f.web.join(name)).unwrap());
        assert_eq!(
            asset.headers["content-type"],
            if name.ends_with(".wasm") { "application/wasm" } else { "text/javascript; charset=utf-8" }
        );
    }
    assert_eq!(source_bytes(&running.get("/app.dsnpkg"), "package.dsn"), MANIFEST.as_bytes());
    assert_eq!(source_bytes(&running.get("/app.dsnpkg"), "pages/home.dsn"), HOME.as_bytes());
    assert_eq!(running.get("/bindings.json").bytes, BINDINGS.as_bytes());
    assert!(!f.repository.join("history").exists());
    #[cfg(unix)]
    {
        let shortcuts = f.repository.join("tools/bin");
        fs::create_dir_all(&shortcuts).unwrap();
        let shortcut = shortcuts.join("desen");
        std::os::unix::fs::symlink(&binary, &shortcut).unwrap();
        let mut command = Command::new(shortcut);
        command
            .args(["run", "--port", "0"])
            .current_dir(&f.repository)
            .env_remove("DESEN_WEB_ROOT")
            .env("PATH", "");
        let linked = Running::start(command);
        assert_eq!(linked.get("/desen.js").bytes, fs::read(f.web.join("desen.js")).unwrap());
    }
}

#[test]
fn native_run_reloads_authored_source_and_binding_changes() {
    let f = Fixture::new();
    let running = f.start();
    assert_eq!(start_options(&running.get("/")).get("bindings"), Some(&Json::Null));
    assert_eq!(running.get("/bindings.json").status, 404);
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let configured = running.get("/?view=preview&package=wrong&package=other&bindings=wrong");
    let options = start_options(&configured);
    assert_eq!(options.get("package"), Some(&Json::String("/app.dsnpkg".into())));
    assert_eq!(options.get("bindings"), Some(&Json::String("/bindings.json".into())));
    let first = running.get("/app.dsnpkg");
    let changed = HOME.replace("320", "480");
    fs::write(f.source.join("pages/home.dsn"), &changed).unwrap();
    let second = running.get("/app.dsnpkg");
    assert_ne!(first.bytes, second.bytes);
    assert_eq!(source_bytes(&second, "pages/home.dsn"), changed.as_bytes());
    let bindings = BINDINGS.replace("api.example", "other.example");
    fs::write(f.repository.join("bindings.json"), &bindings).unwrap();
    assert_eq!(running.get("/bindings.json").bytes, bindings.as_bytes());
    assert_eq!(fs::read_to_string(f.source.join("pages/home.dsn")).unwrap(), changed);
    assert_eq!(fs::read_to_string(f.source.join("package.dsn")).unwrap(), MANIFEST);
    fs::remove_file(f.repository.join("bindings.json")).unwrap();
    assert_eq!(start_options(&running.get("/")).get("bindings"), Some(&Json::Null));
    assert_eq!(running.get("/bindings.json").status, 404);
    fs::write(f.source.join("pages/home.dsn"), format!("{HOME}  bad.property: true\n")).unwrap();
    let invalid = running.get("/app.dsnpkg");
    assert_eq!(invalid.status, 500);
    assert!(!invalid.bytes.starts_with(b"DSNPKG1"));
    assert!(running.diagnostics.recv_timeout(Duration::from_secs(2)).unwrap().contains("D2102"));
}

#[test]
fn native_run_selects_current_explicit_and_legacy_source_folders() {
    let f = Fixture::new();
    let current = Running::start(f.command(&f.source, &["--port", "0"]));
    assert_eq!(source_bytes(&current.get("/app.dsnpkg"), "package.dsn"), MANIFEST.as_bytes());
    drop(current);
    let nested = f.repository.join("desen/example/preview/desen.package");
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    fs::rename(&f.source, &nested).unwrap();
    fs::write(nested.parent().unwrap().join("bindings.json"), BINDINGS).unwrap();
    let discovered = f.start();
    assert_eq!(discovered.get("/bindings.json").bytes, BINDINGS.as_bytes());
    drop(discovered);
    fs::create_dir_all(f.repository.join("desen/example/another/desen.package")).unwrap();
    f.failure(&["--port", "0"], 2, "more than one package");
    fs::write(f.repository.join("selected.json"), "selected bindings").unwrap();
    let selected = Running::start(f.command(
        &f.repository,
        &["--bindings", "selected.json", "--port", "0", "--package", "desen/example/preview/desen.package"],
    ));
    assert_eq!(selected.get("/bindings.json").bytes, b"selected bindings");
    drop(selected);
    fs::remove_dir_all(f.repository.join("desen")).unwrap();
    let legacy = f.repository.join("desen/preview.desen");
    fs::create_dir_all(legacy.join("pages")).unwrap();
    fs::write(legacy.join("package.dsn"), MANIFEST).unwrap();
    fs::write(legacy.join("pages/home.dsn"), HOME).unwrap();
    fs::write(f.repository.join("desen/bindings.json"), BINDINGS).unwrap();
    let previous = f.start();
    assert_eq!(previous.get("/bindings.json").bytes, BINDINGS.as_bytes());
}

#[test]
fn native_run_limits_routes_origins_methods_and_headers() {
    let f = Fixture::new();
    fs::write(f.repository.join(".env"), "repository-secret").unwrap();
    fs::write(f.web.join("secret.txt"), "runtime-secret").unwrap();
    let running = f.start();
    for path in [
        "/.env",
        "/../.env",
        "/%2e%2e/.env",
        "/%2e%2e%2f.env",
        "/desen.package/package.dsn",
        "/package.dsn",
        "/src/cli.mjs",
        "/node_modules/desen/package.json",
        "/secret.txt",
        "/desen%2ejs",
    ] {
        let response = running.get(path);
        assert_eq!(response.status, 404, "{path}");
        assert!(!response.bytes.windows(b"secret".len()).any(|bytes| bytes == b"secret"));
    }
    assert_eq!(running.get("/desen.js?file=../.env").status, 200);
    for headers in [
        [("Host", "attacker.example")],
        [("Host", "localhost:8000")],
        [("Origin", "https://attacker.example")],
        [("Sec-Fetch-Site", "cross-site")],
    ] {
        assert_eq!(running.exchange("GET", "/app.dsnpkg", &headers).status, 403);
    }
    for target in [
        "https://attacker.example/app.dsnpkg",
        "//attacker.example/app.dsnpkg",
        "http://127.0.0.1:1/app.dsnpkg",
    ] {
        assert_eq!(running.get(target).status, 403);
    }
    let origin = format!("http://{}", running.address);
    let valid =
        running.exchange("GET", "/app.dsnpkg", &[("Origin", &origin), ("Sec-Fetch-Site", "same-origin")]);
    assert_eq!(valid.status, 200);
    assert_eq!(valid.headers["cache-control"], "no-cache");
    assert_eq!(valid.headers["x-content-type-options"], "nosniff");
    assert_eq!(running.get(&format!("{origin}/app.dsnpkg")).status, 200);
    let head = running.exchange("HEAD", "/app.dsnpkg", &[]);
    assert_eq!(head.status, 200);
    assert!(head.bytes.is_empty());
    assert_eq!(head.headers["content-length"], valid.bytes.len().to_string());
    for method in ["POST", "PUT", "DELETE", "OPTIONS"] {
        let response = running.exchange(method, "/", &[]);
        assert_eq!(response.status, 405);
        assert_eq!(response.headers["allow"], "GET, HEAD");
    }
    let large =
        format!("GET / HTTP/1.1\r\nHost: {}\r\nX: {}\r\n\r\n", running.address, "x".repeat(16 * 1024));
    assert_eq!(running.raw(large.as_bytes()).status, 431);
    assert_eq!(running.raw(b"garbage\r\n\r\n").status, 400);
    let duplicate = format!("GET / HTTP/1.1\r\nHost: {}\r\nHost: attacker.example\r\n\r\n", running.address);
    assert_eq!(running.raw(duplicate.as_bytes()).status, 400);
}

#[test]
fn native_run_accepts_only_the_configured_reverse_proxy_origin() {
    let f = Fixture::new();
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    fs::write(f.repository.join(".env"), "operator-secret").unwrap();
    let running =
        Running::start(f.command(&f.repository, &["--port", "0", "--origin", "HTTPS://Preview.Example:443"]));
    assert_eq!(running.advertised, "https://preview.example");
    let headers = [
        ("Host", "preview.example"),
        ("Origin", "https://preview.example"),
        ("Sec-Fetch-Site", "same-origin"),
    ];
    for path in ["/desen.js", "/engine.js", "/desen_shell_web.wasm", "/app.dsnpkg", "/bindings.json"] {
        assert_eq!(running.exchange("GET", path, &headers).status, 200, "{path}");
    }
    assert_eq!(running.exchange("GET", "/bindings.json", &headers).bytes, BINDINGS.as_bytes());
    assert_eq!(running.exchange("GET", "/.env", &headers).status, 404);
    assert_eq!(running.exchange("GET", "/desen.js", &[("Host", "preview.example")]).status, 200);
    let navigation = [
        ("Host", "preview.example"),
        ("Sec-Fetch-Site", "cross-site"),
        ("Sec-Fetch-Mode", "navigate"),
        ("Sec-Fetch-Dest", "document"),
    ];
    let landing = running.exchange("GET", "/", &navigation);
    assert_eq!(landing.status, 200);
    assert!(!landing.headers.contains_key("location"));
    for (mode, destination, origin) in [
        ("cors", "script", None),
        ("navigate", "iframe", None),
        ("navigate", "document", Some("https://attacker.example")),
    ] {
        let mut rejected = vec![
            ("Host", "preview.example"),
            ("Sec-Fetch-Site", "cross-site"),
            ("Sec-Fetch-Mode", mode),
            ("Sec-Fetch-Dest", destination),
        ];
        if let Some(origin) = origin {
            rejected.push(("Origin", origin));
        }
        assert_eq!(running.exchange("GET", "/desen.js", &rejected).status, 403);
    }
    assert_eq!(
        running
            .exchange(
                "GET",
                "/desen.js",
                &[("Host", "PREVIEW.EXAMPLE:443"), ("Origin", "HTTPS://PREVIEW.EXAMPLE:443")]
            )
            .status,
        200
    );
    for rejected in [
        [("Host", "attacker.example"), ("Origin", "https://preview.example")],
        [("Host", "preview.example"), ("Origin", "https://attacker.example")],
        [("Host", "preview.example"), ("Origin", "http://preview.example")],
        [("Host", "preview.example:8443"), ("Origin", "https://preview.example")],
        [("Host", "preview.example"), ("Sec-Fetch-Site", "cross-site")],
    ] {
        assert_eq!(running.exchange("GET", "/app.dsnpkg", &rejected).status, 403);
    }
    assert_eq!(running.get("/desen.js").status, 403, "the backend Host is not the selected public Host");
    assert_eq!(
        running.exchange("GET", "/desen.js", &[("X-Forwarded-Host", "preview.example")]).status,
        403,
        "forwarding headers cannot choose an origin"
    );
    assert_eq!(running.exchange("GET", "https://preview.example/app.dsnpkg", &headers).status, 200);
    for target in [
        "https://attacker.example/app.dsnpkg",
        "https://preview.example.attacker/app.dsnpkg",
        "//preview.example/app.dsnpkg",
    ] {
        assert_eq!(running.exchange("GET", target, &headers).status, 403);
    }
    assert_eq!(running.exchange("POST", "/app.dsnpkg", &headers).status, 405);
}

#[test]
fn native_run_canonicalizes_loopback_ipv6_and_nondefault_public_origins() {
    let f = Fixture::new();
    let local = f.start();
    assert_eq!(
        local
            .exchange(
                "GET",
                "/",
                &[
                    ("Sec-Fetch-Site", "cross-site"),
                    ("Sec-Fetch-Mode", "navigate"),
                    ("Sec-Fetch-Dest", "document")
                ]
            )
            .status,
        403,
        "public navigation requires an explicit origin"
    );
    drop(local);
    for (input, expected) in [
        ("HTTP://LOCALHOST:80", "http://localhost"),
        ("https://[0:0:0:0:0:0:0:1]:443", "https://[::1]"),
        ("https://Preview.Example:08443", "https://preview.example:8443"),
    ] {
        let running = Running::start(f.command(&f.repository, &["--origin", input, "--port", "0"]));
        assert_eq!(running.advertised, expected);
        let host = expected.split_once("://").unwrap().1;
        assert_eq!(running.exchange("GET", "/desen.js", &[("Host", host), ("Origin", expected)]).status, 200);
    }
}

#[test]
fn native_run_reports_public_origin_usage_and_rejects_invalid_origins() {
    let f = Fixture::new();
    let help = f.command(&f.repository, &["--help"]).output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("[--origin URL]"));
    for origin in [
        "http://public.example",
        "ftp://public.example",
        "https://",
        "https://user:password@public.example",
        "https://public.example/",
        "https://public.example/path",
        "https://public.example?query=value",
        "https://public.example#fragment",
        "https://public.example\\path",
        "https://public%2eexample",
        "https://public.example:",
        "https://public.example:65536",
        "https://public.example:word",
        "https://[::1",
        "https://[invalid]",
        "https://public..example",
        "https://-public.example",
        "https://public.example\n",
        "https://127.1",
        "https://0x7f000001",
        "https://0x",
    ] {
        f.failure(&["--origin", origin, "--port", "0"], 2, "--origin must be");
    }
    f.failure(&["--origin"], 2, "--origin needs a value");
    f.failure(&["--origin=https://one.example", "--origin=https://two.example"], 2, "more than one origin");
}

#[test]
fn native_run_refuses_excess_connections_while_incomplete_requests_are_pending() {
    let f = Fixture::new();
    let running = f.start();
    let pending: Vec<_> = (0..64).map(|_| TcpStream::connect(running.address).unwrap()).collect();
    let mut excess = TcpStream::connect(running.address).unwrap();
    excess.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut busy = String::new();
    excess.read_to_string(&mut busy).unwrap();
    assert!(busy.starts_with("HTTP/1.1 503 Service Unavailable\r\n"));
    drop(pending);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(running.get("/desen.js").status, 200);
}

#[test]
fn native_run_usage_help_and_missing_selections_have_the_expected_exits() {
    let f = Fixture::new();
    let output = f.command(&f.repository, &["--help"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("desen run [--package"));
    assert!(output.stderr.is_empty());
    for args in [
        &["home"][..],
        &["--package"],
        &["--bindings", "--port", "0"],
        &["--host", "0.0.0.0"],
        &["--package", "desen.package", "--package", "desen.package"],
        &["--bindings", "a", "--bindings", "b"],
        &["--port", "0", "--port", "0"],
        &["--port", "65536"],
        &["--port", "1.5"],
        &["--port", "-1"],
        &["--port", "abc"],
    ] {
        f.failure(args, 2, "usage: desen run");
    }
    f.failure(&["--package", "missing", "--port", "0"], 2, "selected package directory does not exist");
    f.failure(&["--bindings", "missing.json", "--port", "0"], 2, "selected bindings file does not exist");
}

#[test]
fn native_run_rejects_invalid_source_and_incomplete_runtime_before_listening() {
    let f = Fixture::new();
    fs::write(f.source.join("pages/home.dsn"), "page home\n\nthing home\n  bad.property: true\n").unwrap();
    f.failure(&["--port", "0"], 1, "D2102");
    fs::write(f.source.join("pages/home.dsn"), HOME).unwrap();
    fs::remove_file(f.web.join("desen_shell_web.wasm")).unwrap();
    f.failure(&["--port", "0"], 1, "installed web runtime is incomplete");
    fs::write(f.web.join("desen_shell_web.wasm"), [0, 97, 115, 109, 1, 0, 0, 0]).unwrap();
    let large = fs::File::create(f.repository.join("bindings.json")).unwrap();
    large.set_len(64 * 1024 * 1024 + 1).unwrap();
    f.failure(&["--port", "0"], 1, "file size limit");
    fs::remove_file(f.repository.join("bindings.json")).unwrap();
    let large = fs::File::create(f.source.join("oversize.bin")).unwrap();
    large.set_len(64 * 1024 * 1024 + 1).unwrap();
    f.failure(&["--port", "0"], 1, "file size limit");
}

#[cfg(unix)]
#[test]
fn native_run_rejects_symbolic_links_in_source_bindings_and_runtime() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    symlink(&f.source, f.repository.join("linked.package")).unwrap();
    f.failure(&["--package", "linked.package", "--port", "0"], 1, "symbolic link");
    symlink(f.source.join("pages/home.dsn"), f.source.join("linked.dsn")).unwrap();
    f.failure(&["--port", "0"], 1, "D6001");
    fs::remove_file(f.source.join("linked.dsn")).unwrap();
    symlink(f.source.join("pages"), f.source.join("linked-pages")).unwrap();
    f.failure(&["--port", "0"], 1, "D6001");
    fs::remove_file(f.source.join("linked-pages")).unwrap();
    fs::write(f.repository.join("binding-source.json"), BINDINGS).unwrap();
    symlink(f.repository.join("binding-source.json"), f.repository.join("bindings.json")).unwrap();
    f.failure(&["--port", "0"], 1, "symbolic link");
    fs::remove_file(f.repository.join("bindings.json")).unwrap();
    fs::create_dir(f.repository.join("configuration")).unwrap();
    fs::write(f.repository.join("configuration/bindings.json"), BINDINGS).unwrap();
    symlink(f.repository.join("configuration"), f.repository.join("linked-configuration")).unwrap();
    f.failure(&["--bindings", "linked-configuration/bindings.json", "--port", "0"], 1, "symbolic link");
    fs::remove_file(f.web.join("engine.js")).unwrap();
    symlink(f.repository.join("binding-source.json"), f.web.join("engine.js")).unwrap();
    f.failure(&["--port", "0"], 1, "symbolic link");
}

#[cfg(unix)]
#[test]
fn native_run_refuses_symbolic_links_introduced_after_startup() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let binding = f.repository.join("bindings.json");
    fs::write(&binding, BINDINGS).unwrap();
    let running = f.start();
    let archive = running.get("/app.dsnpkg");
    let secret = f.repository.join("secret.txt");
    fs::write(&secret, "repository-secret").unwrap();
    fs::remove_file(&binding).unwrap();
    symlink(&secret, &binding).unwrap();
    let response = running.get("/bindings.json");
    assert_eq!(response.status, 500);
    assert!(!response.bytes.windows(b"repository-secret".len()).any(|bytes| bytes == b"repository-secret"));
    let home = f.source.join("pages/home.dsn");
    fs::remove_file(&home).unwrap();
    symlink(&secret, &home).unwrap();
    let response = running.exchange("GET", "/app.dsnpkg", &[("If-None-Match", &archive.headers["etag"])]);
    assert_eq!(response.status, 500);
    assert!(!response.bytes.starts_with(b"DSNPKG1"));
    fs::remove_file(&home).unwrap();
    fs::write(&home, HOME).unwrap();
    let pages = f.source.join("pages");
    let moved_pages = f.repository.join("relocated-pages");
    fs::rename(&pages, &moved_pages).unwrap();
    symlink(&moved_pages, &pages).unwrap();
    assert_eq!(running.get("/app.dsnpkg").status, 500);
    fs::remove_file(&pages).unwrap();
    fs::rename(&moved_pages, &pages).unwrap();
    assert_eq!(running.get("/app.dsnpkg").status, 200);
    let moved = f.repository.join("other.package");
    fs::rename(&f.source, &moved).unwrap();
    symlink(&moved, &f.source).unwrap();
    assert_eq!(running.get("/app.dsnpkg").status, 500);
}
