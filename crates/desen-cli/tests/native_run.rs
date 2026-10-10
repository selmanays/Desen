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
use std::time::Duration;

use desen_core::base::archive::Archive;

const MANIFEST: &str =
    "desen 1\n\npackage example/preview\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  appearance.fill.color: #FFFFFF\n  structure.screen: true\n";
const BINDINGS: &str =
    r#"{"desen":1,"package":"example/preview","api":"https://api.example/","data":{},"actions":{}}"#;
const SCRIPTS: &[&str] =
    &["desen.js", "engine.js", "wire.js", "worker.js", "worker-engine.js", "http.js", "keys.js", "store.js"];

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
        fs::write(web.join("index.html"), "<canvas id=desen></canvas>").unwrap();
        fs::write(web.join("desen_shell_web.wasm"), [0, 97, 115, 109, 1, 0, 0, 0]).unwrap();
        for name in SCRIPTS {
            fs::write(web.join(name), format!("// installed {name}\n")).unwrap();
        }
        Fixture { root, repository, source, web }
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_desen"));
        command.arg("run").args(args).current_dir(cwd).env("DESEN_WEB_ROOT", &self.web);
        command
    }

    fn start(&self) -> Running {
        Running::start(self.command(&self.repository, &["--port", "0"]))
    }

    fn failure(&self, args: &[&str], code: i32, message: &str) {
        let output = self.command(&self.repository, args).output().unwrap();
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
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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
            advertised.and_then(|url| url.strip_prefix("http://")?.parse().ok())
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
    let redirect = running.get("/");
    assert_eq!(redirect.status, 302);
    let target = &redirect.headers["location"];
    assert!(target.contains("package=%2Fapp.dsnpkg"));
    assert!(target.contains("wasm=%2Fdesen_shell_web.wasm"));
    assert!(target.contains("fallback=0"));
    assert!(target.contains("bindings=%2Fbindings.json"));
    let host = running.get(target);
    assert_eq!(host.status, 200);
    assert_eq!(host.bytes, fs::read(f.web.join("index.html")).unwrap());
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
    assert!(!running.get("/").headers["location"].contains("bindings="));
    assert_eq!(running.get("/bindings.json").status, 404);
    fs::write(f.repository.join("bindings.json"), BINDINGS).unwrap();
    let configured = running.get("/?view=preview&package=wrong&package=other&bindings=wrong");
    let target = &configured.headers["location"];
    assert!(target.starts_with("/?view=preview&package=%2Fapp.dsnpkg"));
    assert_eq!(target.matches("package=").count(), 1);
    assert!(target.contains("bindings=%2Fbindings.json"));
    assert_eq!(running.get(target).status, 200);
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
    assert!(!running.get(target).headers["location"].contains("bindings="));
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
    assert_eq!(valid.headers["cache-control"], "no-store");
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
    assert_eq!(landing.status, 302);
    assert_eq!(running.exchange("GET", &landing.headers["location"], &navigation).status, 200);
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
    let response = running.get("/app.dsnpkg");
    assert_eq!(response.status, 500);
    assert!(!response.bytes.starts_with(b"DSNPKG1"));
    fs::remove_file(&home).unwrap();
    fs::write(&home, HOME).unwrap();
    let moved = f.repository.join("other.package");
    fs::rename(&f.source, &moved).unwrap();
    symlink(&moved, &f.source).unwrap();
    assert_eq!(running.get("/app.dsnpkg").status, 500);
}
