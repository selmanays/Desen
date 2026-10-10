//! Runs a selected package in the installed browser shell (09 §11).
//! Only the runtime assets, package archive and selected bindings are served.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use desen_core::base::archive::{Archive, Entry};
use desen_core::check::check_folder;
use desen_core::compile::Program;
use desen_core::diag::sort_and_dedup;

use crate::package;

pub const USAGE: &str = "desen run [--package DIR] [--bindings FILE] [--port N] [--origin URL]";
const DEFAULT_PORT: u16 = 8000;
const WORKERS: usize = 4;
const MAX_PENDING: usize = 16;
const MAX_HEAD: usize = 16 * 1024;
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub package: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    pub port: u16,
    pub origin: Option<String>,
}

#[derive(Debug)]
pub struct Error {
    pub exit_code: u8,
    message: String,
}

impl Error {
    fn usage(message: impl Into<String>) -> Self {
        Self { exit_code: 2, message: message.into() }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self { exit_code: 1, message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options { package: None, bindings: None, port: DEFAULT_PORT, origin: None };
    let mut port_seen = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (option, inline) = arg.split_once('=').map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
        if !matches!(option, "--package" | "--bindings" | "--port" | "--origin") {
            return Err(format!("unknown option `{arg}`"));
        }
        let value = inline
            .or_else(|| rest.next().map(String::as_str))
            .ok_or_else(|| format!("{option} needs a value"))?;
        if value.is_empty() || value.starts_with('-') {
            return Err(format!("{option} needs a value"));
        }
        match option {
            "--package" => {
                if options.package.replace(value.into()).is_some() {
                    return Err("more than one package folder".into());
                }
            }
            "--bindings" => {
                if options.bindings.replace(value.into()).is_some() {
                    return Err("more than one bindings file".into());
                }
            }
            "--origin" => {
                if options.origin.is_some() {
                    return Err("more than one origin".into());
                }
                options.origin = Some(canonical_origin(value)?);
            }
            _ => {
                if port_seen {
                    return Err("more than one port".into());
                }
                if !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(format!("invalid port `{value}`"));
                }
                options.port = value.parse().map_err(|_| format!("invalid port `{value}`"))?;
                port_seen = true;
            }
        }
    }
    Ok(options)
}

fn canonical_origin(text: &str) -> Result<String, String> {
    let invalid = || {
        "--origin must be an HTTPS or loopback HTTP origin without credentials, a path, query or fragment"
            .to_string()
    };
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid());
    }
    let (scheme, authority) = text.split_once("://").ok_or_else(invalid)?;
    let scheme = if scheme.eq_ignore_ascii_case("https") {
        "https"
    } else if scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        return Err(invalid());
    };
    if authority.is_empty() || authority.contains(['/', '\\', '@', '%', '?', '#']) {
        return Err(invalid());
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (address, suffix) = bracketed.split_once(']').ok_or_else(invalid)?;
        let address = address.parse::<std::net::Ipv6Addr>().map_err(|_| invalid())?;
        (format!("[{address}]"), suffix)
    } else {
        let (host, port) =
            authority.split_once(':').map_or((authority, ""), |(host, _)| (host, &authority[host.len()..]));
        let domain = host.strip_suffix('.').unwrap_or(host);
        if host.len() > 253
            || domain.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(invalid());
        }
        let numeric = domain.rsplit('.').next().is_some_and(|label| {
            label.bytes().all(|b| b.is_ascii_digit())
                || label
                    .to_ascii_lowercase()
                    .strip_prefix("0x")
                    .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
        });
        let host = if numeric {
            domain.parse::<Ipv4Addr>().map_err(|_| invalid())?.to_string()
        } else {
            host.to_ascii_lowercase()
        };
        (host, port)
    };
    let port = if port.is_empty() {
        None
    } else {
        let digits = port.strip_prefix(':').ok_or_else(invalid)?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        Some(digits.parse::<u16>().map_err(|_| invalid())?)
    };
    if scheme == "http" && !matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        return Err(invalid());
    }
    let port = match (scheme, port) {
        ("http", Some(80)) | ("https", Some(443)) | (_, None) => String::new(),
        (_, Some(port)) => format!(":{port}"),
    };
    Ok(format!("{scheme}://{host}{port}"))
}

pub fn run(options: &Options) -> Result<(), Error> {
    let cwd = std::env::current_dir()
        .and_then(|path| path.canonicalize())
        .map_err(|e| Error::usage(e.to_string()))?;
    let selected = package::package_folder(options.package.as_deref(), &cwd).map_err(Error::usage)?;
    let directory = selected_path(&absolute(&selected, &cwd)).map_err(|e| {
        if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) {
            Error::usage("the selected package directory does not exist")
        } else {
            Error::failed(e.to_string())
        }
    })?;
    if !directory.is_dir() {
        return Err(Error::usage("the selected package must be a directory"));
    }
    package_archive(&directory).map_err(Error::failed)?;
    let bindings = match &options.bindings {
        Some(path) => absolute(path, &cwd),
        None => directory.parent().unwrap_or(&directory).join("bindings.json"),
    };
    let mut runtime = Runtime {
        directory,
        bindings,
        explicit_bindings: options.bindings.is_some(),
        assets: BTreeMap::new(),
    };
    if let Some(path) = runtime.binding_path()? {
        read_regular(&path).map_err(|e| Error::failed(format!("bindings: {e}")))?;
    }
    runtime.assets = runtime_assets(&web_root()?).map_err(Error::failed)?;
    let address = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, options.port));
    let listener =
        TcpListener::bind(address).map_err(|e| Error::failed(format!("cannot listen on {address}: {e}")))?;
    let local = listener.local_addr().map_err(|e| Error::failed(e.to_string()))?;
    let relative = runtime.directory.strip_prefix(&cwd).unwrap_or(&runtime.directory);
    let display = if relative.as_os_str().is_empty() { Path::new(".") } else { relative };
    let local_origin = format!("http://{local}");
    let origin =
        canonical_origin(options.origin.as_deref().unwrap_or(&local_origin)).map_err(Error::usage)?;
    let host = origin.split_once("://").map_or("", |(_, host)| host).to_string();
    let public_navigation = options.origin.is_some();
    println!("Running {} at {origin}/", display.display());
    if options.origin.is_some() {
        println!("Listening on http://{local}/");
    }
    let runtime = Arc::new(runtime);
    let (sender, receiver) = mpsc::sync_channel::<TcpStream>(MAX_PENDING);
    let receiver = Arc::new(Mutex::new(receiver));
    for _ in 0..WORKERS {
        let receiver = Arc::clone(&receiver);
        let runtime = Arc::clone(&runtime);
        let host = host.clone();
        let origin = origin.clone();
        thread::spawn(move || {
            loop {
                let next = match receiver.lock() {
                    Ok(guard) => guard.recv(),
                    Err(_) => return,
                };
                match next {
                    Ok(stream) => {
                        let _ = handle_connection(stream, &runtime, &host, &origin, public_navigation);
                    }
                    Err(_) => return,
                }
            }
        });
    }
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => match sender.try_send(stream) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(mut stream)) => {
                    let _ = stream.set_write_timeout(Some(TIMEOUT));
                    let mut writer = BufWriter::new(&mut stream);
                    let _ = Response::error(503).write_to(&mut writer);
                    let _ = writer.flush();
                    drop(writer);
                    let _ = stream.shutdown(Shutdown::Write);
                    let _ = stream.set_nonblocking(true);
                    let _ = io::copy(&mut stream.take(MAX_HEAD as u64), &mut io::sink());
                }
                Err(mpsc::TrySendError::Disconnected(_)) => break,
            },
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => eprintln!("desen run: {e}"),
        }
    }
    Ok(())
}

fn absolute(path: &Path, cwd: &Path) -> PathBuf {
    let path = if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) };
    let mut normalized = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(part),
        }
    }
    normalized
}

/// The browser runtime is part of the installation. Development builds
/// can select their separately built assets with an explicit override.
fn web_root() -> Result<PathBuf, Error> {
    if let Some(path) = std::env::var_os("DESEN_WEB_ROOT") {
        return Ok(PathBuf::from(path));
    }
    std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .ok()
        .and_then(|exe| exe.parent()?.parent().map(|root| root.join("web")))
        .ok_or_else(|| Error::failed("cannot find the installed web runtime"))
}

/// Resolves a selected path while rejecting symbolic links, including
/// links in its parent directories. The canonical path remains the route's
/// selection and is checked again before each read.
fn selected_path(path: &Path) -> io::Result<PathBuf> {
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if fs::symlink_metadata(&current)?.file_type().is_symlink() {
            return Err(io::Error::other("selected path contains a symbolic link"));
        }
    }
    path.canonicalize()
}

fn unchanged_path(path: &Path) -> io::Result<()> {
    if selected_path(path)? != path {
        return Err(io::Error::other("selected path changed or contains a symbolic link"));
    }
    Ok(())
}

fn read_regular(path: &Path) -> io::Result<Vec<u8>> {
    unchanged_path(path)?;
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("must be a regular file"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    // NOFOLLOW refuses a link introduced after the path check; NONBLOCK
    // keeps a replaced FIFO from blocking before its file type is checked.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x0100 | 0x0004);
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x20000 | 0x0800);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    let file: File = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE {
        return Err(io::Error::other("must be a regular file within the file size limit"));
    }
    unchanged_path(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(io::Error::other("file size limit exceeded"));
    }
    Ok(bytes)
}

fn package_archive(directory: &Path) -> Result<Vec<u8>, String> {
    unchanged_path(directory).map_err(|e| e.to_string())?;
    let mut pending = vec![(directory.to_path_buf(), String::new())];
    let mut entries = Vec::new();
    let mut not_regular = Vec::new();
    let mut total = 0u64;
    while let Some((directory, prefix)) = pending.pop() {
        unchanged_path(&directory).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(&directory).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            if name.as_encoded_bytes().first() == Some(&b'.') {
                continue;
            }
            let name = name.to_str().ok_or("package name is not UTF-8")?;
            if name.contains(['\\', ':']) || name.chars().any(|c| c.is_control()) {
                return Err("invalid package path".into());
            }
            let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                pending.push((entry.path(), path));
            } else if kind.is_file() {
                let bytes = read_regular(&entry.path()).map_err(|e| format!("{path}: {e}"))?;
                total += bytes.len() as u64;
                if total > MAX_PACKAGE {
                    return Err("package size limit exceeded".into());
                }
                entries.push(Entry { path, bytes });
            } else {
                not_regular.push(path);
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    not_regular.sort();
    let files: Vec<_> = entries.into_iter().map(|entry| (entry.path, entry.bytes)).collect();
    let (checked, mut diagnostics) = check_folder(&files, &not_regular);
    if let Some(checked) = checked {
        diagnostics.extend(Program::unimplemented(&checked));
    }
    sort_and_dedup(&mut diagnostics);
    let errors: Vec<_> =
        diagnostics.iter().filter(|d| d.is_error()).map(|d| package::text_line(d, "")).collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if !not_regular.is_empty() {
        return Err("package must contain regular files".into());
    }
    let entries = files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect();
    Archive::from_entries(entries).map(|archive| archive.to_bytes()).map_err(|e| e.to_string())
}

fn runtime_assets(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let root = selected_path(&absolute(root, &std::env::current_dir().map_err(|e| e.to_string())?))
        .map_err(|e| format!("installed web runtime: {e}"))?;
    let mut assets = BTreeMap::new();
    for entry in fs::read_dir(&root).map_err(|e| format!("installed web runtime: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with('.')
            && (name == "index.html" || name.ends_with(".js") || name == "desen_shell_web.wasm")
        {
            let bytes = read_regular(&entry.path()).map_err(|e| format!("installed web runtime: {e}"))?;
            assets.insert(format!("/{name}"), bytes);
        }
    }
    if ["/index.html", "/desen.js", "/desen_shell_web.wasm"].iter().any(|name| !assets.contains_key(*name)) {
        return Err("installed web runtime is incomplete".into());
    }
    Ok(assets)
}

struct Runtime {
    directory: PathBuf,
    bindings: PathBuf,
    explicit_bindings: bool,
    assets: BTreeMap<String, Vec<u8>>,
}

impl Runtime {
    fn binding_path(&self) -> Result<Option<PathBuf>, Error> {
        match selected_path(&self.bindings) {
            Ok(path) if path == self.bindings => Ok(Some(path)),
            Ok(_) => Err(Error::failed("bindings path changed or contains a symbolic link")),
            Err(e) if e.kind() == io::ErrorKind::NotFound && !self.explicit_bindings => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                Err(Error::usage("the selected bindings file does not exist"))
            }
            Err(e) => Err(Error::failed(e.to_string())),
        }
    }

    fn response(&self, request: &Request<'_>, origin: &str) -> Result<Response, String> {
        let target = if request.target.starts_with('/') {
            if request.target.starts_with("//") {
                return Ok(Response::error(403));
            }
            request.target
        } else if let Some(target) = request.target.strip_prefix(origin) {
            if !target.starts_with('/') {
                return Ok(Response::error(403));
            }
            target
        } else {
            return Ok(Response::error(403));
        };
        let target = target.split('#').next().unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        match path {
            "/" | "/index.html" => {
                let has_bindings = self.binding_path().map_err(|e| e.to_string())?.is_some();
                let configured = configured_query(query, has_bindings);
                if configured != query {
                    return Ok(Response {
                        status: 302,
                        content_type: "text/plain; charset=utf-8",
                        bytes: Vec::new(),
                        head_only: false,
                        location: Some(format!("{path}?{configured}")),
                    });
                }
                Ok(Response::bytes(
                    "text/html; charset=utf-8",
                    self.assets.get("/index.html").cloned().unwrap_or_default(),
                ))
            }
            "/app.dsnpkg" => package_archive(&self.directory)
                .map(|bytes| Response::bytes("application/octet-stream", bytes)),
            "/bindings.json" => {
                if let Some(path) = self.binding_path().map_err(|e| e.to_string())? {
                    read_regular(&path)
                        .map(|bytes| Response::bytes("application/json", bytes))
                        .map_err(|e| e.to_string())
                } else {
                    Ok(Response::error(404))
                }
            }
            _ => Ok(match self.assets.get(path) {
                Some(bytes) => Response::bytes(
                    if path.ends_with(".wasm") {
                        "application/wasm"
                    } else {
                        "text/javascript; charset=utf-8"
                    },
                    bytes.clone(),
                ),
                None => Response::error(404),
            }),
        }
    }
}

struct Request<'a> {
    method: &'a str,
    target: &'a str,
    host: Option<&'a str>,
    origin: Option<&'a str>,
    fetch_site: Option<&'a str>,
    fetch_mode: Option<&'a str>,
    fetch_dest: Option<&'a str>,
}

fn request(head: &str) -> Result<Request<'_>, u16> {
    let mut lines = head.split("\r\n");
    let mut parts = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(400);
    };
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err(505);
    }
    if target.is_empty() || target.chars().any(|c| c.is_control()) {
        return Err(400);
    }
    let mut request = Request {
        method,
        target,
        host: None,
        origin: None,
        fetch_site: None,
        fetch_mode: None,
        fetch_dest: None,
    };
    for line in lines.take_while(|line| !line.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(400u16)?;
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        {
            return Err(400);
        }
        let value = value.trim_matches([' ', '\t']);
        if value.chars().any(|c| c.is_control() && c != '\t') {
            return Err(400);
        }
        let field = if name.eq_ignore_ascii_case("host") {
            Some(&mut request.host)
        } else if name.eq_ignore_ascii_case("origin") {
            Some(&mut request.origin)
        } else if name.eq_ignore_ascii_case("sec-fetch-site") {
            Some(&mut request.fetch_site)
        } else if name.eq_ignore_ascii_case("sec-fetch-mode") {
            Some(&mut request.fetch_mode)
        } else if name.eq_ignore_ascii_case("sec-fetch-dest") {
            Some(&mut request.fetch_dest)
        } else {
            None
        };
        if let Some(field) = field
            && field.replace(value).is_some()
        {
            return Err(400);
        }
    }
    Ok(request)
}

fn handle_connection(
    mut stream: TcpStream,
    runtime: &Runtime,
    host: &str,
    origin: &str,
    public_navigation: bool,
) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let response = match read_head(&mut stream) {
        Ok(head) => match request(&head) {
            Ok(request) => {
                let navigation = public_navigation
                    && request.method == "GET"
                    && request.origin.is_none()
                    && request.fetch_mode == Some("navigate")
                    && request.fetch_dest == Some("document");
                let mut response = if request.host.is_none_or(|value| !same_host(value, host, origin))
                    || request.origin.is_some_and(|value| !same_origin(value, origin))
                    || request.fetch_site == Some("cross-site") && !navigation
                {
                    Response::error(403)
                } else if !matches!(request.method, "GET" | "HEAD") {
                    Response::error(405)
                } else {
                    runtime.response(&request, origin).unwrap_or_else(|error| {
                        eprintln!("desen run: {error}");
                        Response::bytes(
                            "text/plain; charset=utf-8",
                            b"The selected design could not be loaded; see the terminal diagnostic.".to_vec(),
                        )
                        .with_status(500)
                    })
                };
                response.head_only = request.method == "HEAD";
                response
            }
            Err(status) => Response::error(status),
        },
        Err(status) => Response::error(status),
    };
    let mut writer = BufWriter::new(&mut stream);
    response.write_to(&mut writer)?;
    writer.flush()?;
    drop(writer);
    stream.shutdown(Shutdown::Write)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    let _ = io::copy(&mut (&mut stream).take(1 << 20), &mut io::sink());
    Ok(())
}

fn same_host(value: &str, host: &str, origin: &str) -> bool {
    value.eq_ignore_ascii_case(host)
        || origin
            .split_once("://")
            .is_some_and(|(scheme, _)| same_origin(&format!("{scheme}://{value}"), origin))
}

fn same_origin(value: &str, origin: &str) -> bool {
    value == origin || canonical_origin(value).is_ok_and(|canonical| canonical == origin)
}

fn read_head(stream: &mut impl Read) -> Result<String, u16> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            if end > MAX_HEAD {
                return Err(431);
            }
            bytes.truncate(end + 4);
            return String::from_utf8(bytes).map_err(|_| 400);
        }
        if bytes.len() > MAX_HEAD {
            return Err(431);
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(400),
            Ok(length) => bytes.extend_from_slice(chunk.get(..length).unwrap_or_default()),
        }
    }
}

struct Response {
    status: u16,
    content_type: &'static str,
    bytes: Vec<u8>,
    head_only: bool,
    location: Option<String>,
}

impl Response {
    fn bytes(content_type: &'static str, bytes: Vec<u8>) -> Self {
        Self { status: 200, content_type, bytes, head_only: false, location: None }
    }

    fn error(status: u16) -> Self {
        Self::bytes("text/plain; charset=utf-8", reason(status).as_bytes().to_vec()).with_status(status)
    }

    fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    fn write_to(self, out: &mut impl Write) -> io::Result<()> {
        write!(
            out,
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
            self.status,
            reason(self.status),
            self.content_type,
            self.bytes.len()
        )?;
        if self.status == 405 {
            write!(out, "Allow: GET, HEAD\r\n")?;
        }
        if let Some(location) = self.location {
            write!(out, "Location: {location}\r\n")?;
        }
        write!(out, "\r\n")?;
        if !self.head_only {
            out.write_all(&self.bytes)?;
        }
        Ok(())
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        431 => "Request Header Fields Too Large",
        505 => "HTTP Version Not Supported",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

fn configured_query(query: &str, bindings: bool) -> String {
    let mut pairs: Vec<(String, String)> = query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (form_decode(name), form_decode(value))
        })
        .collect();
    for (name, value) in [
        ("package", "/app.dsnpkg"),
        ("wasm", "/desen_shell_web.wasm"),
        ("fallback", "0"),
        ("bindings", "/bindings.json"),
    ] {
        let mut found = false;
        pairs.retain_mut(|(key, current)| {
            if key != name {
                return true;
            }
            if (name == "bindings" && !bindings) || found {
                return false;
            }
            *current = value.into();
            found = true;
            true
        });
        if !found && (name != "bindings" || bindings) {
            pairs.push((name.into(), value.into()));
        }
    }
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn form_decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut input = text.as_bytes().iter().copied().peekable();
    while let Some(byte) = input.next() {
        if byte == b'+' {
            bytes.push(b' ');
        } else if byte == b'%' {
            let mut following = input.clone();
            let value = following.next().and_then(|a| {
                following.next().and_then(|b| (a as char).to_digit(16).zip((b as char).to_digit(16)))
            });
            if let Some((a, b)) = value {
                input = following;
                bytes.push((a * 16 + b) as u8);
            } else {
                bytes.push(byte);
            }
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn form_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"*-._".contains(&byte) {
            encoded.push(byte as char);
        } else if byte == b' ' {
            encoded.push('+');
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
