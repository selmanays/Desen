//! `desen serve [--port N] [--package DIR] [dir]`: a static file server for
//! running the web shell locally. It listens on the loopback interface only,
//! answers GET and HEAD over HTTP/1.1, never lists directories and never
//! serves a path outside `dir`. With `--package`, `/app.dsnpkg` is the
//! package archive of DIR (09 §7.1), built afresh for every request so an
//! edited package loads on the next page reload.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use desen_core::base::archive::archive_folder;

pub const DEFAULT_PORT: u16 = 8000;
const WORKERS: usize = 4;
const MAX_HEAD: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub port: u16,
    pub root: PathBuf,
    pub package: Option<PathBuf>,
}

pub const USAGE: &str = "desen serve [--port N] [--package DIR] [dir]";

/// Where the page loads the package from by default (the web shell's desen.js).
pub const PACKAGE_TARGET: &str = "/app.dsnpkg";

/// Parses the arguments after `serve`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut port = DEFAULT_PORT;
    let mut root = None;
    let mut package = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let value = if arg == "--port" {
            Some(rest.next().ok_or("--port needs a number")?.as_str())
        } else {
            arg.strip_prefix("--port=")
        };
        let package_value = if arg == "--package" {
            Some(rest.next().ok_or("--package needs a directory")?.as_str())
        } else {
            arg.strip_prefix("--package=")
        };
        if let Some(value) = value {
            port = value.parse().map_err(|_| format!("invalid port `{value}`"))?;
        } else if let Some(dir) = package_value {
            if package.replace(PathBuf::from(dir)).is_some() {
                return Err("more than one package".into());
            }
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if root.replace(PathBuf::from(arg)).is_some() {
            return Err("more than one directory".into());
        }
    }
    Ok(Options { port, root: root.unwrap_or_else(|| PathBuf::from(".")), package })
}

pub fn run(options: &Options) -> Result<(), String> {
    let address = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, options.port));
    let mut server = Server::bind(address, &options.root)
        .map_err(|e| format!("cannot serve {} on {address}: {e}", options.root.display()))?;
    if let Some(package) = &options.package {
        server = server.with_package(package).map_err(|e| format!("package {}: {e}", package.display()))?;
    }
    let local = server.local_addr().map_err(|e| e.to_string())?;
    println!("serving {} at http://{local}/", server.root.display());
    if let Some(package) = &server.package {
        println!("serving the package {} at http://{local}{PACKAGE_TARGET}", package.display());
    }
    server.serve(WORKERS).map_err(|e| e.to_string())
}

pub struct Server {
    listener: TcpListener,
    root: PathBuf,
    package: Option<PathBuf>,
}

impl Server {
    pub fn bind(address: SocketAddr, root: &Path) -> io::Result<Server> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a directory"));
        }
        Ok(Server { listener: TcpListener::bind(address)?, root, package: None })
    }

    /// Serves the archive of the package folder `dir` at `PACKAGE_TARGET`.
    pub fn with_package(mut self, dir: &Path) -> io::Result<Server> {
        let dir = dir.canonicalize()?;
        if !dir.join("package.dsn").is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no package.dsn"));
        }
        self.package = Some(dir);
        Ok(self)
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Accepts connections forever, handing them to `workers` threads.
    pub fn serve(self, workers: usize) -> io::Result<()> {
        let (sender, receiver) = mpsc::channel::<TcpStream>();
        let receiver = Arc::new(Mutex::new(receiver));
        let root = Arc::new(self.root);
        let package = Arc::new(self.package);
        for _ in 0..workers.max(1) {
            let receiver = Arc::clone(&receiver);
            let root = Arc::clone(&root);
            let package = Arc::clone(&package);
            thread::spawn(move || {
                loop {
                    let next = match receiver.lock() {
                        Ok(guard) => guard.recv(),
                        Err(_) => return,
                    };
                    match next {
                        Ok(stream) => {
                            // A failed connection only affects its client.
                            let _ = handle_connection(stream, &root, package.as_deref());
                        }
                        Err(_) => return,
                    }
                }
            });
        }
        for stream in self.listener.incoming() {
            match stream {
                Ok(stream) => {
                    if sender.send(stream).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => eprintln!("desen serve: {e}"),
            }
        }
        Ok(())
    }
}

/// Answers one request and closes the connection.
pub fn handle_connection(mut stream: TcpStream, root: &Path, package: Option<&Path>) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let response = match read_head(&mut stream) {
        Ok(head) => respond(&head, root, package),
        Err(status) => Response::error(status),
    };
    let mut writer = BufWriter::new(&mut stream);
    response.write_to(&mut writer)?;
    writer.flush()?;
    drop(writer);
    // Closing with unread request bytes would reset the connection before
    // the client reads the response; drain a bounded amount first.
    stream.shutdown(Shutdown::Write)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    let _ = io::copy(&mut (&mut stream).take(1 << 20), &mut io::sink());
    Ok(())
}

fn read_head(stream: &mut impl Read) -> Result<String, u16> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            if end > MAX_HEAD {
                return Err(431);
            }
            head.truncate(end + 4);
            return String::from_utf8(head).map_err(|_| 400);
        }
        if head.len() > MAX_HEAD {
            return Err(431);
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => head.extend_from_slice(chunk.get(..n).unwrap_or_default()),
        }
    }
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Body,
    pub head_only: bool,
}

#[derive(Debug)]
pub enum Body {
    Text(&'static str),
    File { file: File, len: u64 },
    Bytes(Vec<u8>),
}

impl Response {
    fn error(status: u16) -> Response {
        Response {
            status,
            content_type: "text/plain; charset=utf-8",
            body: Body::Text(reason(status)),
            head_only: false,
        }
    }

    fn len(&self) -> u64 {
        match &self.body {
            Body::Text(text) => text.len() as u64 + 1,
            Body::File { len, .. } => *len,
            Body::Bytes(bytes) => bytes.len() as u64,
        }
    }

    pub fn write_to(self, out: &mut impl Write) -> io::Result<()> {
        write!(
            out,
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n\
             X-Content-Type-Options: nosniff\r\nConnection: close\r\n",
            self.status,
            reason(self.status),
            self.content_type,
            self.len()
        )?;
        if self.status == 405 {
            write!(out, "Allow: GET, HEAD\r\n")?;
        }
        write!(out, "\r\n")?;
        if self.head_only {
            return Ok(());
        }
        match self.body {
            Body::Text(text) => writeln!(out, "{text}"),
            Body::File { mut file, .. } => io::copy(&mut file, out).map(|_| ()),
            Body::Bytes(bytes) => out.write_all(&bytes),
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        431 => "Request Header Fields Too Large",
        505 => "HTTP Version Not Supported",
        _ => "Internal Server Error",
    }
}

/// The response to a request head (request line and headers).
pub fn respond(head: &str, root: &Path, package: Option<&Path>) -> Response {
    let line = head.split("\r\n").next().unwrap_or_default();
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Response::error(400);
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Response::error(505);
    }
    let head_only = match method {
        "GET" => false,
        "HEAD" => true,
        _ => return Response::error(405),
    };
    let path = target.split(['?', '#']).next().unwrap_or_default();
    if let Some(dir) = package
        && path == PACKAGE_TARGET
    {
        let mut response = match archive_folder(dir) {
            Ok(archive) => Response {
                status: 200,
                content_type: "application/octet-stream",
                body: Body::Bytes(archive.to_bytes()),
                head_only,
            },
            Err(_) => Response::error(500),
        };
        response.head_only = head_only;
        return response;
    }
    let mut response = match resolve(target, root) {
        Ok(path) => match open(&path) {
            Some((file, len)) => Response {
                status: 200,
                content_type: content_type(&path),
                body: Body::File { file, len },
                head_only,
            },
            None => Response::error(404),
        },
        Err(status) => Response::error(status),
    };
    response.head_only = head_only;
    response
}

fn open(path: &Path) -> Option<(File, u64)> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    metadata.is_file().then_some((file, metadata.len()))
}

/// Maps a request target to a file under `root`. Dot segments, hidden
/// names, backslashes and anything resolving outside `root` (through `..`
/// or a symbolic link) are refused with 404; a directory maps to its
/// `index.html`.
pub fn resolve(target: &str, root: &Path) -> Result<PathBuf, u16> {
    let path = target.split(['?', '#']).next().unwrap_or_default();
    if !path.starts_with('/') {
        return Err(400);
    }
    let decoded = percent_decode(path).ok_or(400u16)?;
    let mut file = root.to_path_buf();
    for segment in decoded.split('/').filter(|s| !s.is_empty()) {
        if segment.starts_with('.') || segment.contains(['\\', ':', '\0']) {
            return Err(404);
        }
        file.push(segment);
    }
    if file.is_dir() {
        file.push("index.html");
    }
    let canonical = file.canonicalize().map_err(|_| 404u16)?;
    let root = root.canonicalize().map_err(|_| 404u16)?;
    if canonical.starts_with(&root) { Ok(canonical) } else { Err(404) }
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let digits = bytes.get(i + 1..i + 3)?;
            let text = std::str::from_utf8(digits).ok()?;
            out.push(u8::from_str_radix(text, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn content_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("txt" | "dsn") => "text/plain; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::io::BufRead;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A fresh directory with an index, a wasm file, a nested directory
    /// without an index, a hidden file and a secret next to the root.
    fn site() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("desen-serve-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("site");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("index.html"), "<p>hi</p>").unwrap();
        std::fs::write(root.join("app.wasm"), [0, 97, 115, 109]).unwrap();
        std::fs::write(root.join("docs/index.html"), "docs").unwrap();
        std::fs::write(root.join("sub/a b.js"), "export {};").unwrap();
        std::fs::write(root.join(".env"), "SECRET").unwrap();
        std::fs::write(base.join("secret.txt"), "SECRET").unwrap();
        root
    }

    fn get(target: &str, root: &Path) -> Response {
        respond(&format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n"), root, None)
    }

    #[test]
    fn serves_a_fresh_package_archive() {
        let root = site();
        let package = root.parent().unwrap().join("pkg");
        std::fs::create_dir_all(package.join("pages")).unwrap();
        std::fs::write(package.join("package.dsn"), "desen 1\n").unwrap();
        std::fs::write(package.join("pages/home.dsn"), "page home\n\nthing home\n  structure.screen: true\n")
            .unwrap();
        let response = respond("GET /app.dsnpkg HTTP/1.1\r\n\r\n", &root, Some(&package));
        assert_eq!(response.status, 200);
        let Body::Bytes(first) = response.body else { panic!("expected bytes") };
        assert!(first.starts_with(b"DSNPKG1\n"));
        std::fs::write(
            package.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  layout.flow: vertical\n",
        )
        .unwrap();
        let Body::Bytes(second) = respond("GET /app.dsnpkg HTTP/1.1\r\n\r\n", &root, Some(&package)).body
        else {
            panic!("expected bytes")
        };
        assert_ne!(first, second, "every request archives the folder again");
        assert_eq!(get("/app.dsnpkg", &root).status, 404, "without a package the path is an ordinary file");
    }

    #[test]
    fn parses_arguments() {
        let args = |a: &[&str]| parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(args(&[]), Ok(Options { port: DEFAULT_PORT, root: ".".into(), package: None }));
        assert_eq!(
            args(&["--port", "9000", "web"]),
            Ok(Options { port: 9000, root: "web".into(), package: None })
        );
        assert_eq!(args(&["web", "--port=0"]), Ok(Options { port: 0, root: "web".into(), package: None }));
        assert!(args(&["--port"]).is_err());
        assert!(args(&["--port", "70000"]).is_err());
        assert!(args(&["--verbose"]).is_err());
        assert!(args(&["a", "b"]).is_err());
        assert_eq!(
            args(&["--package", "app/project/desen.package", "web"]),
            Ok(Options {
                port: DEFAULT_PORT,
                root: "web".into(),
                package: Some("app/project/desen.package".into())
            })
        );
        assert!(args(&["--package"]).is_err());
    }

    #[test]
    fn serves_files_with_their_content_types() {
        let root = site();
        let r = get("/app.wasm", &root);
        assert_eq!((r.status, r.content_type, r.len()), (200, "application/wasm", 4));
        let r = get("/", &root);
        assert_eq!((r.status, r.content_type), (200, "text/html; charset=utf-8"));
        let r = get("/docs?x=1#top", &root);
        assert_eq!(r.status, 200);
        let r = get("/sub/a%20b.js", &root);
        assert_eq!((r.status, r.content_type), (200, "text/javascript; charset=utf-8"));
    }

    #[test]
    fn refuses_traversal_hidden_files_and_listings() {
        let root = site();
        for target in [
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/sub/..%2f..%2fsecret.txt",
            "/sub/../../secret.txt",
            "/.env",
            "/sub/%2eenv",
            "/sub",
            "/missing",
            "/sub\\..\\..\\secret.txt",
            "/C:/secret.txt",
            "/a%00b",
        ] {
            assert_eq!(get(target, &root).status, 404, "{target}");
        }
        assert_eq!(get("/%zz", &root).status, 400);
        assert_eq!(get("/%ff", &root).status, 400);
        assert_eq!(get("http://x/index.html", &root).status, 400);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symbolic_links_out_of_the_root() {
        let root = site();
        std::os::unix::fs::symlink(root.join("../secret.txt"), root.join("link.txt")).unwrap();
        assert_eq!(get("/link.txt", &root).status, 404);
    }

    #[test]
    fn rejects_other_methods_and_versions() {
        let root = site();
        assert_eq!(respond("POST / HTTP/1.1\r\n\r\n", &root, None).status, 405);
        assert_eq!(respond("GET / HTTP/2\r\n\r\n", &root, None).status, 505);
        assert_eq!(respond("GET /\r\n\r\n", &root, None).status, 400);
        assert_eq!(respond("", &root, None).status, 400);
    }

    /// Sends `request` to a server on a loopback port; returns the status
    /// line, the headers and the body.
    fn exchange(root: &Path, request: &[u8]) -> (String, Vec<String>, Vec<u8>) {
        let server = Server::bind("127.0.0.1:0".parse().unwrap(), root).unwrap();
        let address = server.local_addr().unwrap();
        let listener = server.listener;
        let root = server.root;
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_connection(stream, &root, None).unwrap();
        });
        let mut client = TcpStream::connect(address).unwrap();
        client.write_all(request).unwrap();
        let mut reader = io::BufReader::new(client);
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            headers.push(line.trim_end().to_string());
        }
        let mut body = Vec::new();
        reader.read_to_end(&mut body).unwrap();
        drop(reader);
        handle.join().unwrap();
        (status.trim_end().to_string(), headers, body)
    }

    #[test]
    fn answers_over_a_loopback_socket() {
        let root = site();
        let (status, headers, body) = exchange(&root, b"GET /app.wasm HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 200 OK");
        assert!(headers.contains(&"Content-Type: application/wasm".to_string()));
        assert!(headers.contains(&"Content-Length: 4".to_string()));
        assert_eq!(body, [0, 97, 115, 109]);

        let (status, headers, body) = exchange(&root, b"HEAD /index.html HTTP/1.1\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 200 OK");
        assert!(headers.contains(&"Content-Length: 9".to_string()));
        assert!(body.is_empty());

        let (status, _, body) = exchange(&root, b"GET /../secret.txt HTTP/1.1\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 404 Not Found");
        assert_eq!(body, b"Not Found\n");

        let (status, headers, _) = exchange(&root, b"DELETE / HTTP/1.1\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 405 Method Not Allowed");
        assert!(headers.contains(&"Allow: GET, HEAD".to_string()));

        let (status, _, _) = exchange(&root, b"garbage\r\n\r\n");
        assert_eq!(status, "HTTP/1.1 400 Bad Request");
    }

    #[test]
    fn oversized_heads_are_refused() {
        let root = site();
        let mut request = b"GET / HTTP/1.1\r\nX: ".to_vec();
        request.extend(vec![b'a'; MAX_HEAD + 10]);
        request.extend(b"\r\n\r\n");
        let (status, _, _) = exchange(&root, &request);
        assert_eq!(status, "HTTP/1.1 431 Request Header Fields Too Large");
    }
}
