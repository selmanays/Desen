//! Runs a selected package in the installed browser shell (09 §11).
//! Only the runtime assets, package archive and selected bindings are served.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::Duration;

use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::Json;
use desen_core::base::sha256::sha256;
use desen_core::check::check_runtime_folder;
use desen_core::compile::ProgramTypes;
use desen_core::diag::sort_and_dedup;
use desen_core::syntax::document::Thing;
use desen_core::syntax::node::Node;
use desen_core::types::Type;
use desen_core::types::lower::{NameContext, lower_param};
use desen_core::value::Value;

use crate::package;

pub const USAGE: &str =
    "desen run [--package DIR] [--bindings FILE] [--port N] [--origin URL] [--base-path PATH]";
const DEFAULT_PORT: u16 = 8000;
const WORKERS: usize = 4;
const MAX_PENDING: usize = 16;
const MAX_HEAD: usize = 16 * 1024;
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
const START_OPTIONS: &str = "<script type=\"application/json\" id=\"desen-start-options\">{}</script>";
const RUNTIME_PREFIX: &str = "/_desen/runtime/";
const IMMUTABLE_CACHE: &str = "public, max-age=31536000, immutable";

#[cfg(test)]
thread_local! {
    static PACKAGE_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub package: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    pub port: u16,
    pub origin: Option<String>,
    pub base_path: String,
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
    let mut options =
        Options { package: None, bindings: None, port: DEFAULT_PORT, origin: None, base_path: "/".into() };
    let mut port_seen = false;
    let mut base_path_seen = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (option, inline) = arg.split_once('=').map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
        if !matches!(option, "--package" | "--bindings" | "--port" | "--origin" | "--base-path") {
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
            "--base-path" => {
                if base_path_seen {
                    return Err("more than one base path".into());
                }
                options.base_path = canonical_base_path(value)?;
                base_path_seen = true;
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

fn canonical_base_path(path: &str) -> Result<String, String> {
    let invalid = || {
        "--base-path must be an absolute URL path with no empty, dot or encoded separator segments"
            .to_string()
    };
    if path == "/" {
        return Ok(path.into());
    }
    let path = path.strip_prefix('/').ok_or_else(invalid)?;
    let path = path.strip_suffix('/').unwrap_or(path);
    if path.is_empty() || path.ends_with('/') {
        return Err(invalid());
    }
    for segment in path.split('/') {
        if segment.is_empty()
            || !segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@%".contains(&byte))
        {
            return Err(invalid());
        }
        let decoded = decode_segment(segment).ok_or_else(invalid)?;
        if matches!(decoded.as_str(), "." | "..")
            || decoded.bytes().any(|byte| byte == b'/' || byte == b'\\' || byte.is_ascii_control())
        {
            return Err(invalid());
        }
    }
    Ok(format!("/{path}/"))
}

fn decode_segment(segment: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(segment.len());
    let mut input = segment.bytes();
    while let Some(byte) = input.next() {
        let byte = if byte == b'%' {
            let a = (input.next()? as char).to_digit(16)?;
            let b = (input.next()? as char).to_digit(16)?;
            (a * 16 + b) as u8
        } else {
            byte
        };
        bytes.push(byte);
    }
    String::from_utf8(bytes).ok()
}

fn mounted_path<'a>(path: &'a str, base_path: &str) -> Option<&'a str> {
    if base_path == "/" {
        return Some(path);
    }
    let prefix = base_path.strip_suffix('/')?;
    if path == prefix {
        return Some("/");
    }
    path.strip_prefix(prefix).filter(|path| path.starts_with('/'))
}

// HTTP serves a possible authored path; the core owns argument conversion,
// defaults and query matching (schema/04 N1). No source path is opened here.
fn route_matches(route: &str, path: &str) -> bool {
    let Some(parts) = path.strip_prefix('/').map(|path| path.trim_end_matches('/')).and_then(|path| {
        if path.is_empty() {
            Some(Vec::new())
        } else {
            path.split('/').map(decode_segment).collect::<Option<Vec<_>>>()
        }
    }) else {
        return false;
    };
    if parts.iter().any(|part| matches!(part.as_str(), "." | "..")) {
        return false;
    }
    if route == "*" {
        return true;
    }
    let Some(route) = route.strip_prefix('/') else {
        return false;
    };
    let route = route.trim_end_matches('/');
    let segments = if route.is_empty() { Vec::new() } else { route.split('/').collect::<Vec<_>>() };
    parts.len() == segments.len()
        && segments.iter().zip(&parts).all(|(pattern, part)| pattern.starts_with(':') || *pattern == part)
}

fn runtime_route_conflict(route: &str, root: &Thing, types: &ProgramTypes) -> bool {
    let Some(path) = route.strip_prefix('/') else {
        return false;
    };
    let mut segments = path.trim_end_matches('/').split('/');
    ["_desen", "runtime"].iter().all(|reserved| {
        segments.next().is_some_and(|segment| match segment.strip_prefix(':') {
            Some(name) => route_parameter_accepts(root, name, reserved, types),
            None => segment == *reserved,
        })
    })
}

fn route_parameter_accepts(root: &Thing, name: &str, segment: &str, types: &ProgramTypes) -> bool {
    let Some(Node::Declarations { entries }) =
        root.property("structure.parameters").and_then(|property| property.value.as_node())
    else {
        return false;
    };
    let Some(ty) =
        entries.iter().find(|entry| entry.name.as_ref() == name).and_then(|entry| entry.ty.as_ref())
    else {
        return false;
    };
    let Ok(parameter) = lower_param(ty, NameContext::Package) else {
        return false;
    };
    let mut ty = parameter.ty;
    for _ in 0..16 {
        ty = types.unfold(&ty);
        match ty {
            Type::Optional(inner) => ty = *inner,
            Type::Text => return true,
            Type::Symbols(members) => return members.iter().any(|member| member.as_ref() == segment),
            _ => return false,
        }
    }
    false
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
    let selected = selected_package(&directory).map_err(Error::failed)?;
    if selected.routes.iter().any(|route| route == "*") {
        eprintln!(
            "desen run: warning: the reserved web runtime path /_desen/runtime/ bypasses the authored * fallback route"
        );
    }
    let bindings = match &options.bindings {
        Some(path) => absolute(path, &cwd),
        None => directory.parent().unwrap_or(&directory).join("bindings.json"),
    };
    let mut runtime = Runtime {
        directory,
        bindings,
        explicit_bindings: options.bindings.is_some(),
        base_path: options.base_path.clone(),
        assets: BTreeMap::new(),
        asset_version: String::new(),
        package: Mutex::new(selected),
    };
    if let Some(path) = runtime.binding_path()? {
        read_regular(&path).map_err(|e| Error::failed(format!("bindings: {e}")))?;
    }
    runtime.assets = runtime_assets(&web_root()?).map_err(Error::failed)?;
    runtime.asset_version = runtime_version(&runtime.assets);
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
    println!("Running {} at {origin}{}", display.display(), options.base_path);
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

struct SelectedPackage {
    source: PackageSource,
    archive: Asset,
    routes: Vec<String>,
}

#[derive(PartialEq, Eq)]
struct PackageSource {
    files: Vec<(String, Vec<u8>)>,
    not_regular: Vec<String>,
}

fn selected_package(directory: &Path) -> Result<SelectedPackage, String> {
    checked_package(package_source(directory)?)
}

fn package_source(directory: &Path) -> Result<PackageSource, String> {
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
    Ok(PackageSource { files, not_regular })
}

fn checked_package(source: PackageSource) -> Result<SelectedPackage, String> {
    #[cfg(test)]
    PACKAGE_CHECKS.with(|checks| checks.set(checks.get() + 1));
    let (checked, mut diagnostics) = check_runtime_folder(&source.files, &source.not_regular);
    sort_and_dedup(&mut diagnostics);
    let errors: Vec<_> =
        diagnostics.iter().filter(|d| d.is_error()).map(|d| package::text_line(d, "")).collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if !source.not_regular.is_empty() {
        return Err("package must contain regular files".into());
    }
    let mut routes = Vec::new();
    if let Some(package) = &checked {
        let types = ProgramTypes::new(package);
        for (_, tree) in package.screens() {
            let Some(root) = tree.root() else { continue };
            let Some(Value::Text(route)) = root.property("navigation.route").map(|property| &property.value)
            else {
                continue;
            };
            if runtime_route_conflict(route, root, &types) {
                return Err(format!(
                    "authored route {route} overlaps the reserved web runtime path /_desen/runtime/"
                ));
            }
            routes.push(route.to_string());
        }
    }
    let entries =
        source.files.iter().map(|(path, bytes)| Entry { path: path.clone(), bytes: bytes.clone() }).collect();
    let archive = Archive::from_entries(entries).map_err(|e| e.to_string())?.to_bytes();
    Ok(SelectedPackage { source, archive: Asset::new(archive), routes })
}

fn runtime_assets(root: &Path) -> Result<BTreeMap<String, Asset>, String> {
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
            && (name == "index.html"
                || name.ends_with(".js")
                || name == "desen_shell_web.wasm"
                || name == "THIRD-PARTY-NOTICES.txt")
        {
            let bytes = read_regular(&entry.path()).map_err(|e| format!("installed web runtime: {e}"))?;
            assets.insert(format!("/{name}"), Asset::new(bytes));
        }
    }
    if ["/index.html", "/desen.js", "/desen_shell_web.wasm"].iter().any(|name| !assets.contains_key(*name)) {
        return Err("installed web runtime is incomplete".into());
    }
    let html = assets.get("/index.html").ok_or("installed web runtime is incomplete")?;
    configured_html(&html.bytes, false, "/", "/", &assets)?;
    Ok(assets)
}

// Every relative module import and worker uses one immutable runtime
// directory. A change to any asset changes that directory's address.
fn runtime_version(assets: &BTreeMap<String, Asset>) -> String {
    let mut identity = Vec::new();
    for (path, asset) in assets {
        identity.extend_from_slice(&(path.len() as u64).to_le_bytes());
        identity.extend_from_slice(path.as_bytes());
        identity.extend_from_slice(asset.etag.as_bytes());
    }
    entity_tag(&identity).trim_matches('"').into()
}

struct Asset {
    bytes: Arc<[u8]>,
    etag: String,
}

impl Asset {
    fn new(bytes: Vec<u8>) -> Self {
        Self { etag: entity_tag(&bytes), bytes: bytes.into() }
    }
}

struct Runtime {
    directory: PathBuf,
    bindings: PathBuf,
    explicit_bindings: bool,
    base_path: String,
    assets: BTreeMap<String, Asset>,
    asset_version: String,
    package: Mutex<SelectedPackage>,
}

impl Runtime {
    fn current_package(&self) -> Result<MutexGuard<'_, SelectedPackage>, String> {
        let mut package = self.package.lock().map_err(|_| "package snapshot is unavailable")?;
        // Read the real tree on every request: metadata alone cannot prove
        // unchanged bytes or detect a newly introduced symbolic link.
        let source = package_source(&self.directory)?;
        if source != package.source {
            // Failed validation returns an error, never the previous archive.
            *package = checked_package(source)?;
        }
        Ok(package)
    }

    fn html(&self, bindings: bool) -> Result<Vec<u8>, String> {
        let template = self.assets.get("/index.html").ok_or("installed web runtime is incomplete")?;
        let runtime_path = format!("{}_desen/runtime/{}/", self.base_path, self.asset_version);
        configured_html(&template.bytes, bindings, &self.base_path, &runtime_path, &self.assets)
    }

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
        let path = target.split('?').next().unwrap_or_default();
        if self.base_path != "/" && self.base_path.strip_suffix('/') == Some(path) {
            let query = &target[path.len()..];
            return Ok(Response::redirect(format!("{}{query}", self.base_path)));
        }
        let Some(path) = mounted_path(path, &self.base_path) else {
            return Ok(Response::error(404));
        };
        if path == RUNTIME_PREFIX.trim_end_matches('/') || path.starts_with(RUNTIME_PREFIX) {
            let Some((version, name)) =
                path.strip_prefix(RUNTIME_PREFIX).and_then(|rest| rest.split_once('/'))
            else {
                return Ok(Response::error(404));
            };
            if version != self.asset_version
                || !(name.ends_with(".js")
                    || name == "desen_shell_web.wasm"
                    || name == "THIRD-PARTY-NOTICES.txt")
            {
                return Ok(Response::error(404));
            }
            return Ok(match self.assets.get(&format!("/{name}")) {
                Some(asset) => Response::immutable_asset(
                    if name.ends_with(".wasm") {
                        "application/wasm"
                    } else if name == "THIRD-PARTY-NOTICES.txt" {
                        "text/plain; charset=utf-8"
                    } else {
                        "text/javascript; charset=utf-8"
                    },
                    asset,
                    request.if_none_match,
                ),
                None => Response::error(404),
            });
        }
        match path {
            "/" | "/index.html" => {
                let has_bindings = self.binding_path().map_err(|e| e.to_string())?.is_some();
                Ok(Response::revalidate(
                    "text/html; charset=utf-8",
                    self.html(has_bindings)?,
                    request.if_none_match,
                ))
            }
            "/app.dsnpkg" => {
                let package = self.current_package()?;
                Ok(Response::asset("application/octet-stream", &package.archive, request.if_none_match))
            }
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
                Some(asset) => Response::asset(
                    if path.ends_with(".wasm") {
                        "application/wasm"
                    } else if path == "/THIRD-PARTY-NOTICES.txt" {
                        "text/plain; charset=utf-8"
                    } else {
                        "text/javascript; charset=utf-8"
                    },
                    asset,
                    request.if_none_match,
                ),
                None => {
                    let selected = self.current_package()?;
                    if selected.routes.iter().any(|route| route_matches(route, path)) {
                        let has_bindings = self.binding_path().map_err(|e| e.to_string())?.is_some();
                        Response::revalidate(
                            "text/html; charset=utf-8",
                            self.html(has_bindings)?,
                            request.if_none_match,
                        )
                    } else {
                        Response::error(404)
                    }
                }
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
    if_none_match: Option<&'a str>,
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
        if_none_match: None,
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
        } else if name.eq_ignore_ascii_case("if-none-match") {
            Some(&mut request.if_none_match)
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
    bytes: Arc<[u8]>,
    head_only: bool,
    etag: Option<String>,
    location: Option<String>,
    cache_control: &'static str,
}

impl Response {
    fn bytes(content_type: &'static str, bytes: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type,
            bytes: bytes.into(),
            head_only: false,
            etag: None,
            location: None,
            cache_control: "no-store",
        }
    }

    fn revalidate(content_type: &'static str, bytes: Vec<u8>, condition: Option<&str>) -> Self {
        Self::asset(content_type, &Asset::new(bytes), condition)
    }

    fn asset(content_type: &'static str, asset: &Asset, condition: Option<&str>) -> Self {
        let unchanged = condition.is_some_and(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == asset.etag)
        });
        Self {
            status: if unchanged { 304 } else { 200 },
            content_type,
            bytes: if unchanged { Arc::from([]) } else { Arc::clone(&asset.bytes) },
            head_only: false,
            etag: Some(asset.etag.clone()),
            location: None,
            cache_control: "no-cache",
        }
    }

    fn immutable_asset(content_type: &'static str, asset: &Asset, condition: Option<&str>) -> Self {
        let mut response = Self::asset(content_type, asset, condition);
        response.cache_control = IMMUTABLE_CACHE;
        response
    }

    fn redirect(location: String) -> Self {
        let mut response = Self::bytes("text/plain; charset=utf-8", Vec::new()).with_status(308);
        response.location = Some(location);
        response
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
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
            self.status,
            reason(self.status),
            self.content_type,
            self.cache_control,
        )?;
        if self.status != 304 {
            write!(out, "Content-Length: {}\r\n", self.bytes.len())?;
        }
        if self.status == 405 {
            write!(out, "Allow: GET, HEAD\r\n")?;
        }
        if let Some(etag) = self.etag {
            write!(out, "ETag: {etag}\r\n")?;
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
        304 => "Not Modified",
        308 => "Permanent Redirect",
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

fn entity_tag(bytes: &[u8]) -> String {
    let hash = sha256(bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    format!("\"{hash}\"")
}

fn configured_html(
    template: &[u8],
    bindings: bool,
    base_path: &str,
    runtime_path: &str,
    assets: &BTreeMap<String, Asset>,
) -> Result<Vec<u8>, String> {
    let template = std::str::from_utf8(template).map_err(|_| "installed HTML is not UTF-8")?;
    if template.matches(START_OPTIONS).count() != 1 {
        return Err("installed HTML must contain exactly one Desen start options placeholder".into());
    }
    if template.matches("</head>").count() != 1 {
        return Err("installed HTML must contain exactly one head closing tag".into());
    }
    let mut options = vec![
        ("package".into(), Json::String(format!("{base_path}app.dsnpkg"))),
        ("wasm".into(), Json::String(format!("{runtime_path}desen_shell_web.wasm"))),
        ("fallback".into(), Json::Bool(false)),
        ("basePath".into(), Json::String(base_path.into())),
        ("runtimePath".into(), Json::String(runtime_path.into())),
    ];
    options.push((
        "bindings".into(),
        if bindings { Json::String(format!("{base_path}bindings.json")) } else { Json::Null },
    ));
    // JSON is data inside a script element, so an HTML end tag must never
    // be able to terminate it, including when URL mounting is configured.
    let json = Json::Object(options)
        .to_text()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    let escaped_path = runtime_path.replace('&', "&amp;").replace('"', "&quot;");
    let mut preload = String::new();
    for path in assets.keys().filter(|path| path.ends_with(".js")) {
        let name = path
            .trim_start_matches('/')
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        preload.push_str(&format!("<link rel=\"modulepreload\" href=\"{escaped_path}{name}\">\n"));
    }
    preload.push_str(&format!(
        "<link rel=\"preload\" href=\"{escaped_path}desen_shell_web.wasm\" as=\"fetch\" type=\"application/wasm\" crossorigin=\"anonymous\">\n</head>"
    ));
    Ok(template
        .replace("</head>", &preload)
        .replace(
            START_OPTIONS,
            &format!("<script type=\"application/json\" id=\"desen-start-options\">{json}</script>"),
        )
        .into_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Source(PathBuf);

    impl Source {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let root =
                std::env::temp_dir().join(format!("desen-package-snapshot-{}-{index}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("desen.package/pages")).unwrap();
            let root = root.canonicalize().unwrap();
            fs::write(
                root.join("desen.package/package.dsn"),
                "desen 1\n\npackage example/preview\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
            )
            .unwrap();
            fs::write(
                root.join("desen.package/pages/home.dsn"),
                "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  navigation.route: \"/example\"\n  navigation.transition: instant\n",
            )
            .unwrap();
            Self(root)
        }

        fn runtime(&self) -> Runtime {
            let directory = self.0.join("desen.package");
            let selected = selected_package(&directory).unwrap();
            let assets = BTreeMap::from([(
                "/index.html".into(),
                Asset::new(format!("<html><head></head><body>{START_OPTIONS}</body></html>").into_bytes()),
            )]);
            let asset_version = runtime_version(&assets);
            Runtime {
                directory,
                bindings: self.0.join("bindings.json"),
                explicit_bindings: false,
                base_path: "/".into(),
                assets,
                asset_version,
                package: Mutex::new(selected),
            }
        }
    }

    impl Drop for Source {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn response(runtime: &Runtime, method: &str, target: &str, condition: Option<&str>) -> Response {
        let condition = condition.map_or(String::new(), |tag| format!("If-None-Match: {tag}\r\n"));
        let head = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:1\r\n{condition}\r\n");
        runtime.response(&request(&head).unwrap(), "http://127.0.0.1:1").unwrap()
    }

    #[test]
    fn runtime_reuses_one_verified_package_for_unchanged_get_head_and_route_requests() {
        PACKAGE_CHECKS.with(|checks| checks.set(0));
        let source = Source::new();
        let runtime = source.runtime();
        let first = response(&runtime, "GET", "/app.dsnpkg", None);
        let second = response(&runtime, "GET", "/app.dsnpkg", None);
        let conditional = response(&runtime, "GET", "/app.dsnpkg", first.etag.as_deref());
        let head = response(&runtime, "HEAD", "/app.dsnpkg", None);
        let route = response(&runtime, "GET", "/example", None);
        assert_eq!((first.status, second.status, head.status, route.status), (200, 200, 200, 200));
        assert_eq!(conditional.status, 304);
        assert!(conditional.bytes.is_empty());
        PACKAGE_CHECKS.with(|checks| {
            assert_eq!(checks.get(), 1, "unchanged requests must reuse the startup validation and archive")
        });
        assert!(Arc::ptr_eq(&first.bytes, &second.bytes));
        assert!(Arc::ptr_eq(&first.bytes, &head.bytes));
    }
    #[test]
    fn run_startup_validation_accepts_a_real_vendored_library() {
        let files = [
            (
                "package.dsn",
                "desen 1\n\npackage test/library-run\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@0.1.0\"\n",
            ),
            (
                "pages/home.dsn",
                "page home\n\nthing home\n  structure.screen: true\n\n  thing item\n    structure.instance: ui::badge\n",
            ),
            (
                "packages/ui/package.dsn",
                "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
            ),
            ("packages/ui/templates/badge.dsn", "thing badge\n  structure.template: true\n"),
        ];
        let source = PackageSource {
            files: files.into_iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect(),
            not_regular: Vec::new(),
        };
        let result = checked_package(source);
        assert!(result.is_ok(), "{}", result.err().unwrap_or_default());
    }
}
